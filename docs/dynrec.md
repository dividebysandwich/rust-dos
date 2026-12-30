# The dynamic recompiler

`src/dynrec` translates blocks of the program's code into host machine code
and runs them in place of the interpreter, as DOSBox's dynamic core does.
It is **exact**: every instruction sees the same instruction count (the
emulated clock), interrupts arrive between the same instructions, and
faults leave the same state as with the interpreter. The two cores can
therefore be run side by side and compared after every batch, which is how
the recompiler is tested (see [Testing](#testing)).

It generates code for x86-64 hosts (`x64.rs`) and ARM64 hosts (`a64.rs`).
On other hosts and in the browser,
`dynrec::AVAILABLE` is false and the interpreter runs everything.

## Choosing the core

The `core` setting (`[emulator]` in the configuration file, `--core`, the
settings window's Emulator page) picks what runs the instructions:

| `core` | Runs |
|---|---|
| `auto` (default) | The recompiler where translated code can run on the host (`dynrec::usable`), else the interpreter. |
| `dynamic` | The recompiler wherever it has a code generator (`dynrec::AVAILABLE`). |
| `normal` | The interpreter. |

`Cpu::dynamic_active()` says which applies. `run_batch` picks its loop by
it at the start of a batch. The debugger's hooks that need every
instruction (stepping, tracing, watchpoints) run on the interpreter. A
hook whose `ExecHook::per_instruction` is false sees the instructions the
execution loop dispatches, which include every HLT and those at the page
offsets it names (`ExecHook::stop_offsets`): no block holds an instruction
at one (`DynState::stop_at`). The debugger does that while only
breakpoints, a run-to target or overrides are set. An address's low 12
bits are the same in linear and physical memory, so the offset of a stop
finds its instruction wherever its page is mapped, and the hook then looks
at the whole address.

`RUST_DOS_CORE=dynamic|normal|auto` in the environment sets the core
`Cpu::new` starts with. That is how the whole test suite runs on the
recompiler; the front ends set the configured core. `RUST_DOS_FPU=fast`
does the same for fast FPU arithmetic (see [Fast mode](#fast-mode)).

## How it runs

`exec::run` checks the timer deadline, delivers interrupts and serves the
shell before each dispatch, as the interpreter's loop does. Then
`exec::dynamic` finds the instruction at CS:EIP (`fetch_location`, the
interpreter's own code) and hands it to `DynState::run`. That looks up or
translates the block starting there and enters it. The interpreter runs
the instruction instead when no block can start there, or when the block
doesn't fit before the next timer event.

### What a block holds

A block (`block.rs`) is a run of instructions in one page, at most 64 of
them. It holds exactly the instructions the interpreter would fetch
through its code window (`exec::CodeWindow`):

- one starting in the last 15 bytes of the page only as said below;
- none less than 15 bytes before the CS limit;
- never linear page 0, where the interpreter watches for jumps into the
  interrupt table.

Everything else goes through `locate`, whose page walks, Accessed bits,
CR2 and tripwire the recompiler never needs to reproduce.

A block goes on into the page's last 15 bytes, with the instructions
that end in the page (`BlockData::in_tail`), and may start there too,
where `locate` found the instruction. There `locate` looks the
instruction's page up again, and the next page in case it runs on into
it, which with paging may walk the page tables (setting their Accessed
bits and filling the TLB). With paging on, the code leaves the block
before such an instruction (`EXIT_NEXT_PAGE`) unless the TLB holds both
pages, and its own where the block's bytes were read from. The lookups
change nothing then. Otherwise the interpreter runs it. Code at the end
of a page then runs in blocks and their links rather than in the
interpreter, where DOS extenders map a program's pages apart from each
other in physical memory, as through VCPI, and a function that returns
to a place in the tail returns through a link. Blocks aren't made in the
shell's code, or in the page of the mouse driver's stub, which clears a
byte of RAM that decides whether the next mouse event can be delivered.

A block stops **before** an instruction the interpreter must run itself:
an invalid encoding (the emulator's service traps, FE 38 to 3B, are ones)
and HLT. The built-in Windows's traps (FE 3E) are the exception, below.

It stops **after** one that may change anything the execution loop checks
between instructions:

| Instructions | What they can change |
|---|---|
| Control transfers: jumps, calls, returns, INT, IRET, LOOP, JCXZ (but see below for conditional ones) | Where execution goes |
| String port I/O (INS, OUTS) | Devices, their interrupts, the timer deadline, the A20 gate, the reset line |
| IRET | IF and the interrupt shadow |
| Writes to CR0, CR3, DRn, TRn, LMSW, CLTS, INVLPG, LTR | The mode, paging, the TLB, the task register |

IN, OUT, STI, POPF, MOV SS, POP SS and LSS can change the same, but
programs run them so often (a timer read, a sound driver's status, a CLI
and STI or a PUSHF and POPF around each, a switch to a stack of its own)
that the block goes on after them where they changed none of it. They run
in the block (IN, OUT, STI and POPF translated, POPF outside real mode,
with IN and OUT through `jit_port`, MOV SS and POP SS outside real mode
through `jit_load_seg`; the others through their handlers and
`jit_fallback`), which stops after the instruction (`EXIT_AFTER`) only
if:

- after IN or OUT, an interrupt can be delivered (a device raised one, or
  the PIC let one through, with IF set), the timer deadline or the A20
  gate changed, the rest of the block no longer fits before the deadline
  (a port access takes emulated time), a reset was asked for, or the CPU
  no longer runs;
- after STI, an interrupt waits: the execution loop runs the next
  instruction, in the interrupt shadow, and delivers it. Where none waits
  the shadow ends in the block, at the next instruction;
- after POPF, TF is set, or IF is set with an interrupt waiting;
- after a load of SS, the stack's width changed, which the block was
  translated for (its key's stack bit; `Uop::SsLoaded` checks it where
  the load is translated). Otherwise the interrupt shadow ends in the
  block, at the next instruction.

**Calls of the built-in Windows.** A program calls a function of the
built-in DLLs through its stub, a trap and a RET
([builtin-windows-architecture.md](builtin-windows-architecture.md)). In
32-bit code at privilege level 3 the trap is an instruction of a block,
so the program's CALL links to the stub's block and the stub's RET back,
without the execution loop. `jit_fallback` runs it (`helpers::win32_call`)
through the interpreter's own `exec::win32_trap`, at the same instruction
count, and whether it is a trap of the running process's is asked there
each time. The function may do anything: switch threads, call the program
back, change its page tables, wait, or write over the stub. The block
goes on only where all that the execution loop looks at before an
instruction, and all that the code after it was translated for, is as
before: EIP on the stub's RET, the TLB's epoch (which everything that
changes a translation, CR3 included, moves on), the CS base, the mode of
the blocks (`Key::mode`: code and stack size, paging, CPL, the segments),
the timer deadline, no interrupt to deliver, no loop watched by
`idle_skip`, no HLT, reset, single step or breakpoint, and the block's
own bytes. Otherwise it stops after the trap (`EXIT_AFTER`). Which thread
runs isn't asked: all of a thread's state is in the `Cpu`, where the code
after the trap reads it.

OpenGL's immediate-mode calls (glBegin, glVertex, glColor, glNormal,
glTexCoord, glMultiTexCoordARB and glEnd) don't go through
`exec::win32_trap` where nothing has to look at them:
`opengl32::direct::call` reads their arguments and the values they point
at, changes the context and goes on in the block. It leaves a call to
`win32_trap`, with nothing changed, where a display list is being
compiled, the 3D trace is on, a proof watches the run, the call is an
error, the memory it reads isn't in the TLB and in plain RAM, or the call
log has more to do than to count it. A glEnd is done this way only where
its draw joins those that wait for the card (`draw::Waiting`), and not
with `cycles=max`, which charges a draw the time it took the host.
A stub's trap for one of these functions calls `helpers::jit_direct`
in place of `jit_fallback`. What a call has to ask that the calls done
this way can't change (the running process's stub pages, the thread's
context, the list, the trace, the proof and the log) is asked once and
kept in `JitCtx::ready`. It is forgotten each time translated code is
entered, and before each call that goes through `win32_trap`.
`/api/stats` counts the calls done this way (`dynrec.calls.win32_direct`)
and those of the same functions left to `win32_trap` (`win32_declined`).
A page that only the function reads isn't in the TLB, so such a call is
left to it each time: reading it here would fill the TLB where the
interpreter doesn't.

Because of this, whether an interrupt can be delivered never changes
inside a block, or in a chain of linked blocks: the execution loop has
just found none deliverable, and only these instructions could change
that. So blocks need no interrupt checks. (LGDT, LIDT and LLDT don't stop
a block: the descriptor tables matter only to segment loads, which read
them as they run, and to interrupts and faults, which the execution loop
delivers after the block.) A block that ends with STI or a
load of SS, whose interrupt shadow covers the next instruction, goes back
to the execution loop rather than through a link: the loop runs that
instruction, which ends the shadow.

**Conditional jumps.** A block goes on after a conditional jump forward
(Jcc, LOOPcc, JCXZ) that its code translates (`BlockData::build`), so
that code with `if`s runs in fewer, longer blocks:

- A jump to an instruction later in the block (`BlockData::target`) goes
  there in the code. Where taken, the code brings the counts to where they
  are at the target but for the instructions it skipped (the instruction
  count is counted per position in the block, so it takes the skipped
  ones off), and the cached registers and flags to where the code at the
  target has them; that code knows only what holds both ways (an FPU
  guard's checks). The flags plan computes the flags at the target
  (`flags::plan`).
- A jump out of the block leaves through a link of its own where taken
  (`SIDE_LINK`, up to `SIDE_EXITS` of them), with the counts of the
  instructions up to it. The block ends at the one after them.
- A jump backward ends the block, and a block stops before an instruction
  a jump in it goes back to (a loop's start), which starts a block of its
  own: otherwise each loop's code would be translated again in the block
  that leads into it.

**Blocks that start inside others.** Execution comes back to the middle
of a block's code after the interpreter ran up to a timer deadline the
block didn't fit before, and where Windows switches back to a thread or
an interrupt returns. A block that starts inside another block of its
mode stops before the next place a block starts in its page
(`Engine::stop_for`), so that such blocks divide the code between them.
Otherwise one would start at almost every instruction of a program's
busy code, each with up to `MAX_BLOCK` instructions of it: IGI 2's sound
thread filled the code memory every minute or two that way (#3912).
Only blocks whose bytes are as they were translated count, not those of
code that other code was loaded over. A loop that goes back to the new
block's first instruction keeps its whole code: a loop that the block
before it runs into starts inside that block, and would otherwise leave
its own block every time round. The code is decoded once for both: the
block stopped is the start of the whole one, within the same limits.
Each page keeps its block starts in order of address, so finding the
block around a place and the next start looks only at the starts near
it.

The prologue checks that the whole block fits before the timer deadline,
however many of its instructions run.

**Loops that fill memory.** A block that is a loop writing one value to
address after address (`mov [eax],ebp`, `add eax,4`, `dec edx`, `jne`),
as compilers make of a fill, has most of its iterations done at once
(`fill.rs`), as a REP STOS has them. `FillLoop::of` finds such a loop as
it is translated: 32-bit code of up to eight instructions in flat
segments, with one store of a register, a constant or a value loaded from
the same place each time, steps of registers by constants that move the
address by the store's size, up or down, and a counter or a comparison
that ends it. The prologue then has a call of `jit_fill` after it, where
16 iterations or more are left. `fill::run` does the iterations whose
stores are in one page, but not the last one, and leaves the registers,
the flags, the instruction count, the bus time and the counts for
`cycles=auto` as the iterations one by one would. It does none, and the
code runs an iteration as ever:

- where the TLB doesn't hold the page written;
- where the value it loads isn't in one page of RAM that the TLB holds;
- into RAM with code in it, or over the value it loads;
- into other memory than RAM and the linear frame buffer;
- into the frame buffer while commands wait for a ToadForce: the first
  write there runs them, and the next timer event may come sooner then;
- where fewer than eight iterations are left in the page or before the
  timer deadline, which no store or check of theirs may come close to;
- while a proof of an idle loop watches what the program does.

After an answer about the memory (the second to the fourth) the code runs
64 iterations before it asks again. `/api/stats` counts the runs
(`dynrec.calls.fills`) and their iterations (`filled`).

### Exactness at run time

Each block's prologue checks three things:

1. **The deadline:** it fits before the next timer event,
   `icount + n <= deadline`. While the idle skip waits for the CPU to
   come to a loop's head (`Observe::head_ahead`), blocks run one at a
   time: `Engine::run` makes this check itself, enters the block past it
   (`Code::fits`) and puts a stop at the current count
   (`Clock::stop_here`), so that the next block's check returns to the
   execution loop. A block with the head in it is left to the
   interpreter.
2. **The CS limit:** it is at least what the block needs to be fetched
   through the code window. Code for a CS with a 4 GB limit has no check
   of it (see [Environments](#environments)).
3. **The code:** its bytes are unchanged. The sum of the code generations
   (`Bus::page_gen`, one per 64-byte chunk, see [Code chunks](#code-chunks))
   of its chunks is the one it was translated with. If the sum differs,
   `jit_revalidate` compares the bytes, and the block goes on if only
   something else in its chunks was written, or only its watched bytes
   (see [Poked code](#poked-code)).
   On hosts that let code be written in place, the block's code has the
   sum it compares with as a constant (in two instructions on ARM64),
   which `BlockData::note_gens` changes whenever `gen_sum` changes. The
   8th time (`block::SUM_PATCHES`) the code goes over to `gen_sum` in the
   block's data, as on the other hosts: ARM64's two instructions are made
   to load it, and on x86-64 the block is translated again without the
   constant (`BlockData::worn`). So a program that keeps writing beside
   its code doesn't make the host fetch changed code each time. The block
   translated again ends where it did, whatever blocks have started inside
   it since, until its bytes change (`Several::end`). On x86-64 two kinds
   of block never have the constant. One of 16-bit code that counts as 386
   code (`BlockData::sized386`) would be counted once more in
   `Cpu::code386` when translated again. One with watched bytes, translated
   again while a RET is poked over one of its instructions, would stop
   before that from then on.

A block translated for one stack top of the FPU checks that as well (see
[The FPU](#the-fpu)). If any check fails, the block stops before
its first instruction.

Other exactness rules:

- **Counters.** The instruction count is brought up to date before every
  call into Rust that could read it (devices read the time from it at port
  access), and at every exit. The code keeps no count of the executed
  instructions: the instruction count goes up by as many, but for what
  `Clock::stalled` has too and what a handler lets pass. The execution
  loop, `jit_fallback` and `win32_call` work it out from that
  (`JitCtx::executed`).
- **Faults.** An instruction that faults is undone as the interpreter
  undoes it: every instruction checks what can fault before it changes
  anything, and ESP is restored. It leaves the block with its index. The
  execution loop sets EIP, delivers the fault through the interpreter's
  own tail (`exec::after_fault`), and counts it.
- **Self-modifying code.** A store that hits the block's later bytes stops
  the block after the storing instruction, unless those bytes are still as
  translated but for watched ones (see [Poked code](#poked-code)), which
  `jit_smc_check` compares. Native stores into a chunk with code compare
  their physical address with those bytes; instructions run through their
  handlers compare the code generations and then the bytes. A block that
  stops is translated again next time.

### Code chunks

The code generations only matter for RAM that code was decoded from:
the interpreter's decoded-instruction cache and the blocks check the
generations of the chunks their bytes are in. So the bus marks those
chunks (`Bus::code_blocks`) where the interpreter decodes an instruction
and where the recompiler translates a block or finds none can start, and
a chunk stays marked. The chunk before one with code is marked as well:
a write of up to 4 bytes that reaches into a chunk with code starts in it
or in the chunk before.

The bus bumps the generations of every chunk it writes. The code
generators' stores check the mark of the chunk their first byte is in,
and write a chunk without code directly, without bumping its generation:
the stores of programs that keep their data apart from their code (the
pixels a texture mapper draws, the stack) cost one byte's test. A store
into a chunk with code goes out of line, bumping the generations and
checking for a store into the block's later bytes. The code generations
of the two cores therefore differ, and the lockstep test doesn't compare
them.

### Poked code

Some programs change bytes of their code over and over: Doom-engine
games poke a RET into an unrolled loop at the end of every span they
draw and put the byte back, and SkyNET's texture mappers store each
span's steps into the immediates of their loops. Translating every block
over those bytes again each time would take more time than the drawing.
So where a block goes stale or writes over itself with its changed bytes
in at most 16 runs of at most four bytes (pokes of immediates or addresses,
as Riverworld pokes the twelve factors of a transform into one block; new
code over the old changes longer runs), the engine counts those bytes, per
physical page (`Engine::pokes`). Once a byte has been counted twice
(`block::WATCH_AFTER`), blocks translated over it watch it:

- The instruction the byte is in compares it with the byte it was
  translated from before it runs. If they differ, the block leaves before
  the instruction (`EXIT_WATCHED`), with the instructions before it done,
  and the interpreter runs whatever is there now.
- Where the watched bytes are all in the immediate of a MOV, an ALU
  operation or a three-operand IMUL (the Doom engine also pokes each
  column's and span's step into the `ADD EBP, imm32` of its drawing
  loops, and Riverworld the factors of its transforms into IMULs), the
  instruction reads the immediate from RAM instead
  (`translate::live_immediate`, `Uop::LoadCode`), and never leaves the
  block for it. An MMX shift by a constant whose count is poked (Delta
  Force's terrain loop) reads the count the same way and shifts by it as
  by a register (`translate::live_shift`), and so does a shift or rotate
  of a dword by an immediate (Witchaven's masked columns poke the count
  of their `SHR EBX, imm8`), whose count of 0 changes nothing, as one
  by CL does (`translate::live_shift_count`, `uop::Count::Code`). Shifts
  of bytes and words still leave the block, as a count of their width
  or more runs through the handler. Where the watched bytes are all in
  the displacement of a memory operand (the Build engine pokes the addresses
  of each column's palette and texture into the `MOV AL, [EAX+disp32]`
  of its drawing loops, Unreal's Fire.dll those of its textures into its
  loads), the address is computed without it and the displacement read
  from RAM is added (`translate::live_displacement`).
- The block's own checks leave the watched bytes out, so it stays valid
  while only they change. That holds for its own stores too: a block that
  pokes the immediates of its later instructions just ahead of running
  them, as SkyNET's texture mappers do for every span, goes on after the
  stores rather than stopping to be translated again.
- A watched instruction that ends the block where it is now (the poked
  RET itself) isn't put in a block: the block stops before it and goes
  on through a link, and the interpreter runs it.

### Translation

Each instruction becomes one of two things:

- **Native code.** `translate.rs` turns the common forms into operations
  (`uop.rs`), which the code generator turns into host code:
  - MOV, the ALU operations, INC, DEC, NEG and NOT;
  - shifts and rotates but RCL and RCR, by a constant or CL, of registers
    and memory (RCL and RCR by 1 on x86-64 hosts);
  - SHLD and SHRD by a constant or CL;
  - MUL and IMUL in all their forms, DIV and IDIV;
  - LEA, MOVZX, MOVSX, XCHG, CBW, CWD, CWDE and CDQ;
  - the flag instructions, SAHF and SETcc;
  - NOP, and on a P6 the hinting NOPs (0F 18 to 0F 1F, PREFETCHh among
    them), as operations of nothing;
  - PUSH and POP of registers, memory (not addressed through ESP, for POP)
    and constants, PUSHA and POPA, ENTER with nesting level 0 (but a 32-bit
    frame pointer on a 16-bit stack) and LEAVE;
  - MOV and PUSH of segment registers (reading their selectors), and CLI;
  - on x86-64 hosts, MOV and POP into segment registers but CS, and SS
    in real mode (through `jit_load_seg`, which runs
    `Cpu::load_segment`), IN and OUT (through `jit_port`, see
    [What a block holds](#what-a-block-holds)), STI, LODS without REP
    going up, and MOVS and STOS going up, with REP a loop of the
    iterations where the count is at most 16 (programs copy and fill in
    small pieces often, and the handler does more at once, see
    `instructions::string`);
  - LAR of a register in protected mode (through `jit_lar`, which runs
    the handler's `system::descriptor_word`): DOS/4GW's thunks into its
    16-bit code check the stack's width with it on every interrupt they
    pass on;
  - RDTSC (through `jit_tsc`, with the instruction count up to date),
    but where CR4.TSD is set, which the handler looks at, and SFENCE,
    which does nothing: Unreal Engine 2 times its own parts with the
    first, thousands of times a frame;
  - near JMP and CALL (of a register or memory too), RET, Jcc, LOOPcc and
    JCXZ;
  - BT, BTS, BTR and BTC of a register, or of memory with an immediate bit
    offset (CF, and OF as a 386 leaves it);
  - the FPU instructions programs run all the time (see
    [The FPU](#the-fpu));
  - on x86-64 hosts, most MMX and SSE instructions (see
    [MMX and SSE](#mmx-and-sse)).

  Each does what the instruction's interpreter handler does, in the same
  order, flags included. Where a form has rare cases the operations don't
  cover (a byte or word shifted by CL past its width), a `Bail` operation
  checks for them first and runs the instruction through its handler
  instead (so does a REP with DF or TF set, or a larger count).
- **A call of its interpreter handler.** Everything else runs through
  `jit_fallback`, which does what `exec::execute_at` does. Every
  instruction works in a block from the start; translating more forms only
  makes them faster. REPE and REPNE CMPS and SCAS are among them: their
  handler compares the elements in plain RAM at once (see
  `instructions::string`).

### The FPU

The interpreter computes products, quotients, loads, stores and
comparisons with doubles, and sums and differences on the registers' 80
bits (`F80::add`), or as doubles rounded to the control word's precision
(see [Sums and the control word](#sums-and-the-control-word)). So each FPU
register keeps the double it comes to beside its 80 bits
(`f80::FpuRegs`): an instruction that gives a register a double stores
only that, and the 80 bits are made from it when something asks for them
(a sum, FSTP of 10 bytes, FSAVE, a saved state). The double is always
what the 80 bits would come to (`f80::canon_f64`: a NaN quiet, as a
double that went through 80 bits always was; a denormal double is a
normal number in 80 bits, and comes back as it was).

`dynrec/fpu.rs` translates these forms, which then run on the doubles
with SSE2 on x86-64 hosts and the FP instructions on ARM64 hosts (which
compute what the handlers' own doubles do there), as their handlers do:

- FLD, FST and FSTP of a single and of ST(i), FLD1, FLDZ, FXCH;
- FILD, FIST and FISTP of a word and a dword (converted inline where the
  control word rounds to nearest or chops and the result fits, else by
  `fpu::data::st0_int_bits`, which takes all 80 bits);
- FILD and FISTP of a qword, so the 8-byte copies MSVC makes with the
  pair stay in translated code: FILD pushes the qword's exact 80 bits
  and the double they round to, as its handler does; FISTP stores the
  integer the 80 bits hold where it is from 2^53 to 2^63, converts the
  register's double inline where the control word rounds to nearest or
  chops and the 80 bits round to the same integer (they hold no more
  than the double, or the double is under 2^52 and neither an integer
  nor halfway between two), and leaves the rest to the handler's own
  `fpu::data::st0_int_bits`. FISTP stores into a card's memory as well,
  as two dwords, since games copy their frames into locked surfaces with
  the pair (MageSlayer); one across a page's end is its handler's;
- FMUL, FDIV, FDIVR and their popping forms, with a single or ST(i) (a
  division by 0 through `fpu::arithmetic::divided_by_zero`);
- FADD, FSUB, FSUBR and their popping forms, and FIADD, FISUB and
  FISUBR: a routine of the trampoline's (`fpu_addsub`) that adds as the
  handlers' `fpu::arithmetic::addsub_st` and `addsub_value` do, rounded
  as the control word says, as a double or on the 80 bits, and leaves
  infinities, NaNs, denormals, formats a 387 doesn't take, empty
  registers and results outside a double's range to the handlers;
- FCOM, FCOMP, FCOMPP and the FUCOMs with a single or ST(i), FNSTSW AX,
  FLDCW and FNSTCW;
- FCHS, FABS, FSQRT, FRNDINT, FSIN, FCOS, FPTAN, FSINCOS, FYL2X, F2XM1,
  FSCALE, FPATAN, FLDPI, FLDL2E, FLDL2T, FLDLG2 and FLDLN2, which call their
  handlers' code through `helpers::jit_fpu_reg_op` and stay in the block.
  FCHS and FABS are inline, as is the root of a double above 0, and on
  x86-64 FRNDINT's rounding to nearest of a register that holds only a
  double below 2^52.

Each starts with an `FpuGuard` operation, which runs the instruction
through its handler instead where CR0 has EM or TS set (#NM), or a
register it reads is empty (it then reads as the real indefinite), and
stops the block after it. So the code of a block checks CR0 once, and a
register's tag once, or not at all where the block pushed it
(`x64::Gen::fpu_known`): what one instruction found holds for those
after it, until a handler's call. On x86-64 the check of CR0 also finds
whether translated MMX code left registers without their double, and comes
again where it may have (`Cpu::fpu_late`, see
[MMX and SSE](#mmx-and-sse)).

An instruction takes a register's double from the host register (XMM6 to
XMM14, on ARM64 D8 to D15) that an earlier one of the block left it in, and
loads it only where there is none (`values.rs`, `Gen::values`). Every double
is also stored in the `Cpu` where it is made, with its tag and the stack
top, so a fault, a handler's call and the block's ways out have nothing to
write back. The host registers are named by ST(i) and move with it: a push,
a pop and FXCH change only which one stands for which ST(i). A pass over the
block's operations finds the registers that are read again before they are
written (`values::live_after`), and only those are kept.

- Calls into Rust keep ARM64's host registers, and lose those of x86-64.
  After an instruction that ran through its handler on a slow path, they are
  loaded from the `Cpu` again, on x86-64 also after any other call on a slow
  path (an operand that isn't plain RAM, a store beside code). After a
  handler's call in the block's own path they are forgotten. FRNDINT changes
  ST(0) alone, and only that is forgotten.
- They are also forgotten where a jump of the block comes in, and by
  whatever changes the registers without an operation of its own: FNINIT,
  FRSTOR, FFREE and FINCSTP, which run in handlers.
- The double of a loaded single is marked. FST and FSTP of it as a single
  convert it back without looking at the rounding: that is exact, and a
  NaN is quiet since FLD.
- A sum's routine takes its operands from the `Cpu`. The result goes to a
  host register from there.

Memory operands are checked as the handlers check them, before anything
changes. Operands of 8 and 10 bytes and the other instructions go
through the handlers. ARM64's conversions to integers saturate and make a
NaN 0 where the FPU stores the integer indefinite, so a NaN and either
limit go through the handler's conversion there.

Two NaNs with different payloads meeting in one multiplication or
division may come out as either one, depending on which operand the
compiler made the destination in the handler; nothing else differs.

The lockstep tests compare the FPU's registers (their 80 bits), tags,
stack top, status and control words after every batch.

A block of 32-bit code with several FPU instructions is translated for the
stack top it runs with then (`BlockData::fpu_top`). The code checks it as
the block starts, and has each register at a fixed place in the `Cpu`. It
still stores every new stack top, so what doesn't know it reads it there:
helpers, code after a handler ran an instruction, and code that two ways
reach with different ones. A block that starts with another stack top
leaves before it runs anything (`EXIT_TOP`), and the engine translates it
again for any (`Engine::any_top`).

Where one of its operations depends on the control word's precision or
rounding (`uop::rounds`), such a block is also translated for those, and
checks them with the stack top (`BlockData::fpu_rounding`). Its sums then
don't look at the control word, and FST as a single and FIST of 16 or 32
bits have only the code for rounding to nearest, where that is set. On
x86-64 that FIST also has only the code for rounding toward zero, where
that is. An FLDCW in the block ends this, and so does an instruction that
its handler runs: the code after it reads the control word again. A block
that starts with another precision or rounding is translated again for any,
with its sums inline for the one it had first, unless only the other one
has inline sums.

#### Sums and the control word

A 387 rounds a sum once to the precision its control word asks for (64,
53 or 24 bits of significand, keeping its 15 bits of exponent) as the
rounding field says (to nearest, down, up or toward zero). DOS programs
mostly run at 64 bits and round to nearest. Win32 programs run at 53
bits (the C runtime) or 24 (Direct3D). Quake's rasterizer runs at 24
bits chopped, with rounding up for some of its edge steps: in its
640x480 timedemo 94% of the sums are chopped to 24 bits.

`F80::add` gives that sum from any two 80-bit operands: the smaller's
significand shifted down with a sticky bit for what falls out, the sum
or difference on 128 bits, and one rounding to the precision. Where both
operands are doubles and no more (`FpuRegs::only_double`),
`fpu::arithmetic::narrow_sum` gives the same sum without the 80 bits,
whenever it is a zero or a normal double: the two doubles added on the
host, and what that rounding left out (exact, by Knuth's two-sum)
deciding the cases where it matters. At 53 bits the double sum is the
sum rounded to nearest, and a directed rounding takes its neighbour on
the exact sum's side. At 24 bits a double sum with any of its low 28
bits set rounds as the exact sum does; one with them all clear (a
single, or halfway between two) is first moved to its odd neighbour on
the exact sum's side. At 64 bits it takes only exact sums. The rest
goes to the 80 bits: a sum at 64 bits that needs more than 53 bits, an
operand with more than a double's bits, an infinity or a NaN, a
denormal or a format a 387 doesn't take (an unnormal, a pseudo-zero),
and a sum below or above the normal doubles, which a 387 keeps with its
15 bits of exponent.

The trampoline's `fpu_addsub` does both, case for case: its narrow part
(`narrow_addsub`) as `narrow_sum`, its wide part as `F80::add` for
normal and zero operands and results in a double's range, and the
handlers the rest. So a register holds a double alone, or 80 bits, the
same way on both cores. A register that holds a double alone keeps the
stores, compares and conversions after it in translated code, where a
sum on 80 bits leaves bits a double hasn't and sends them to the
handlers. The routine checks the control word on every call, so one
block serves threads that run with different control words.

A block has the common case of its sums inline (`fpu_sum` in both code
generators) where the control word rounded to nearest or chopped at 24 or
53 bits as the block was translated: registers that hold doubles alone, and
a sum that is a zero or a normal double. ARM64 rounds to 24 bits to nearest
by converting the double sum to a single and back, so there it takes only
zeros and sums from 2^-126 to below 2^127, and none that lies halfway
between two singles. A chopped sum steps the double sum down by one where
the exact sum is nearer to zero, and at 24 bits then clears the low 29 bits.
The step takes no branch, since a game's sums go either way. At 24 bits a
branch skips it where any of those 29 bits is set, as it can't change the
result there. Each sum checks that the control word still asks for that
rounding, and calls the routine otherwise.

#### Fast mode

`fpu=fast` (`Cpu::fpu_fast`, off by default; `RUST_DOS_FPU=fast` sets it
for the tests) is the one setting that isn't exact. Sums and differences
are then the doubles' too (`fpu::arithmetic::sum`, rounded to nearest
whatever the control word says, as products and quotients always are),
and FXCH swaps only the doubles, leaving both registers' 80 bits stale.
The interpreter does the same, so the two cores still agree and lockstep
runs compare them in fast mode as well. Blocks are translated for one
mode (`translate`'s `fast_fpu`): `Cpu::set_fpu_fast` flushes them when
it changes. Saved states hold the registers' 80 bits, which load in
either mode.

Both code generators keep the guest's registers in the `Cpu`, and its
arithmetic flags (CF, PF, AF, ZF, SF, OF) in a host register, from block
to block:

- **Where they go back.** The flags go back into the `Cpu` wherever
  anything else may read them: where the block returns to the execution
  loop and before a handler runs. Blocks start with them in the register
  (the trampoline loads it), so a block leaving through a link keeps them
  there. An exit that may come with them only there (an instruction that
  stops the block, a fault, a store into its later bytes, and the ways out
  of a prologue or through a link's stub) sets `EXIT_FLAGS` in its exit
  code instead: the trampoline leaves the register in the `JitCtx`, and
  the execution loop puts it back.
- **Only the live ones.** `flags.rs` finds, for each operation, which of
  the flags it sets are read before another operation sets them again:
  by a condition, a carry in, or anything outside the block, which sees
  all of them wherever the block may leave, a fault included. The
  others aren't computed.
- **Recorded for the rare ways out.** Where an addition, subtraction,
  logic operation or NEG has flags that only a fault, a store into the
  block's later bytes, or an exit before an instruction could see before
  an operation that sets them all again (`flags::plan`), it computes only
  the flags something reads, and stores its kind, size and operands in
  the `JitCtx` (`JitCtx::lazy`). The exits before an instruction
  (`BlockData::exits_before`) are those at the page's end
  (`EXIT_NEXT_PAGE`) and where watched bytes changed (`EXIT_WATCHED`).
  Those ways out work the flags out from the record with the
  interpreter's own `cpu::alu` (`jit_lazy_flags`). Memory operands, which
  may fault, then no longer keep every flag before them alive.
- **On x86-64** they come from the host's own flags, from host
  instructions of the operand's size, where they match the interpreter's
  (`cpu::alu`): LAHF takes SF, ZF, AF, PF and CF, and SETO OF where it is
  live (PUSHF takes several times as long, and only hosts without LAHF in
  64-bit mode use it). They are fixed up where the interpreter defines
  what the host leaves undefined: AF of the logic operations, OF of
  shifts by more than 1 (worked out from the result; by 1 the host's OF
  is defined and the guest's, and rotates by 1 take only SETC and SETO),
  and the 386's AF of SHL and SHR.
  The multiplications' CF and OF are both the host's OF. INC and DEC get
  the guest's CF into the host's first.
- **On ARM64**, which has neither a parity nor an auxiliary carry flag,
  they are computed as `cpu::alu` defines them. For additions and
  subtractions (ADD, SUB, CMP, INC, DEC, NEG), ADDS or SUBS of the operands
  shifted to the top of the register give SF, ZF, CF and OF for the
  operand's size, which a table in the `JitCtx` turns from the host's NZCV
  into the guest's (a borrow clears AArch64's carry); PF comes from a
  parity table and AF from the operands' bit 4. The other operations
  compute theirs one by one.
- Memory operands are checked inline against the segment's precomputed
  limits and rights. With paging on, the code looks the page up in the
  TLB as `Cpu::lin_to_phys` does. Plain RAM within a page is then read and
  written directly, with the code generations bumped as the bus bumps
  them where the chunk holds code (see [Code chunks](#code-chunks)). The
  code is translated for what the block runs under (see
  [Environments](#environments)): through a flat segment, with paging
  off and the A20 gate open, an operand is plain RAM if none of its bytes
  is in the video memory or ROMs and it ends before the end of RAM, two
  compares with constants.
- Operands off the same register in the same segment share one lookup in
  the TLB on x86-64 hosts (`group::Plan`), as long as the register holds
  the same value and their bytes are within 1 KB of each other
  (`group::SPAN`: further apart, they are too often in two pages). The
  first looks up the page of all their bytes, and if they are in one page
  of RAM, keeps what the lookup added to the address and sets a mark. The
  others test the mark and add that. A function that can walk the page
  tables clears the marks (`JitCtx::forget_pages`), as the walk may push
  the page out of the TLB. Without the mark, an operand looks its page up
  by itself.
- Anything else (a TLB miss, page-crossing operands, a fault) goes
  through `jit_memref`, which runs the real `Cpu::mem_ref`. It returns
  the physical address when the operand turns out to be plain RAM, so the
  loads and stores after it are direct as well.
- An operand within one page that isn't plain RAM (video memory, a frame
  buffer, a card's registers, the ROMs, nothing at all) is its physical
  address too, marked as one the bus must access (`helpers::DEV_BIT`):
  the code finds it without a call with paging off (and, looking up a
  page the TLB holds as `Cpu::lin_to_phys` does, with paging on), and
  its loads and stores each call `jit_dev_read` or `jit_dev_write`,
  which read and write it as `Cpu::mem_read` and `mem_write` do. Where
  writes to the VGA's graphics window are plain ones into its planes, as
  mode X programs write every pixel (Doom's columns and spans), the code
  writes them itself: the context has the planes the map mask selects
  (`helpers::vga_state`, `Bus::plain_planes`), found where the code is
  entered and again after each port access, handler and device write in
  it, and the code counts the write in the bus's `Activity` as
  `video_write` does (leaving a write that starts a burst of its own to
  `jit_dev_write`). The execution loop marks the picture changed after
  code that wrote there (`JitCtx::vga_wrote`).
- A Banshee's or Voodoo3's memory through BAR1 below the tile base, where
  a software renderer reads and writes the pixels of a locked DirectDraw
  surface one at a time, is the card's memory in order. An access there
  is its bytes and what the card does around them: the drawing queued
  before is done first, what only the OpenGL renderer has is read back,
  and a write marks the picture changed and tells the recording.
  `jit_dev_read` and `jit_dev_write` do that without the bus's way
  through every window and the card's registers
  (`Bus::read_banshee_linear`, `write_banshee_linear`). On x86-64 hosts,
  while there is nothing of it to do (`Voodoo::banshee_direct`: nothing
  queued for the render workers, no swap held back by the frame rate cap,
  the software rasterizer drawing the picture), the load and store
  routines move the bytes from and into the card's memory on the host
  themselves (`helpers::card_state`, found at the same points as
  `vga_state`). A byte for each 4 KB page of the BAR says where the code
  may write: the pages of the desktop shown, whose writes count in
  `Activity`, and of a command FIFO's ring stay `jit_dev_write`'s. The
  execution loop marks the card's picture changed after code that wrote
  there (`JitCtx::card_wrote`), and adds the accesses to a profile's
  count of device memory accesses.
- The VESA linear frame buffer (a ToadForce's, an S3's, a mach64's or
  the VBE's own BAR), where a game draws into a locked surface a pixel
  at a time, is handled the same way where the code doesn't write a
  Banshee's memory itself (`Bus::lfb_direct`): no ToadForce commands
  queued, no observer, no Vérité byte swapping, no card registers
  inside the window, and a picture `cycles=auto` knows the bytes of. A
  write there through the bus counts in `Activity`, counts the page
  for the ToadForce host renderer's copies (`gpu::Pages::wrote`) and,
  in a surface the host drew into, notes the bytes as card memory's
  (`gpu::Written`). The store routines do all of that themselves for
  bytes, words, dwords and the 8 and 16 bytes of an MMX or SSE store,
  on pages out of the picture shown: each page's byte says whether the
  code writes it, whether it reads it (the pages of a surface the host
  has newer pixels of stay `jit_dev_read`'s), whether the bytes count
  as those of the picture `cycles=auto` knows, and which of up to seven
  surfaces ahead on the host notes them (the pages of any more are the
  bus's to write, up to 16, past which all of the frame buffer is). A
  write that starts a burst, one that spans two words of a surface's
  bits, and the first into a surface without its bits yet go to the
  bus.

On x86-64, the four guest registers a block's operations use most (twice
or more) stay in host registers within it (`x64::Cache`). An instruction
loads those it uses from the `Cpu` as it starts, if they aren't there
yet, so where they are doesn't change within it; the changed ones go back
into the `Cpu` where the block leaves and before a handler's call, after
which they are loaded again, and those loaded where an instruction stops
the block (it changes none before it may fault). The slow paths keep them
around their calls into Rust.

A block's slow paths for its memory operands are short: they put the
operand in a few registers and call a routine of the trampoline (`Thunk`
in both generators), which finds a page in the TLB, writes the VGA's
planes, or calls into Rust. The routines are there once, on neighbouring
cache lines, so the blocks take less of the processor's instruction
cache. ARM64's blocks have two of these steps in their own code: the call
of `jit_memref` where a segment's check fails, or with paging off or the
A20 gate closed, and with those the handle of an operand that isn't in
plain RAM.

On ARM64, a block's code has two parts: the hot one, from the prologue to
the links' jumps, with the address of the block's data, which each run
reads, behind them, and the cold one, with the slow paths, the links'
stubs and the other ways out that seldom run. The code memory
(`codemem.rs`) is divided into pieces of 1 MB, which the hot parts fill
from the start and the cold ones from the end. The hot code of many blocks
then shares the processor's cache lines and pages, and a conditional
branch still reaches from one part to the other. `a64::Code::place`
adjusts those branches once both have their places.

Registers while translated code runs:

| Holds | x86-64 | ARM64 |
|---|---|---|
| the `Cpu` | RBX | X19, and X27 for its fields past X19's offsets' reach |
| the `JitCtx` | R12 | X20 |
| RAM | R13 | X21 |
| the code generations | | X22 |
| which chunks hold code (`Bus::code_blocks`) | R14 | in the `JitCtx`, from X20 |
| set when a store hit the block's later bytes | `JitCtx::smc` | W23 |
| the TLB's entries | in the `Cpu`, from RBX | in the `JitCtx`, from X20 |
| the guest's arithmetic flags | EBP | W28 |
| the operations' temporaries | R8–R10 (saved around calls) | W24–W26 (kept by calls) |
| an FPU instruction's doubles and the FPU registers' | XMM6–XMM14 (loaded again after calls), XMM2–XMM5 and XMM15 scratch | D8–D15 (kept by calls) |
| an MMX or SSE instruction's operands | XMM0, XMM1 (XMM2 scratch) | |
| the guest registers the block uses most | R11, RSI, RDI (saved around calls), R15 (kept by calls) | |

On x86-64, calls into Rust use the System V convention, which Rust offers
on every x86-64 host, Windows included; on ARM64 the platform's own. ARM64
code never touches X18, which macOS reserves.

### MMX and SSE

On x86-64 hosts, `dynrec/simd.rs` translates the MMX and SSE
instructions that games' inner loops are made of into the host's SSE2
instructions on XMM0 and XMM1: MOVD, MOVQ and the packed integer
instructions on MMX registers, with SSE's additions to them (PSHUFW,
PAVGB, PMOVMSKB and the rest but PINSRW and MASKMOVQ), the moves,
logical instructions and shuffles on XMM registers, and the arithmetic
on singles: ADD, SUB, MUL, DIV, MIN, MAX, SQRT and CMP, packed and
scalar, COMISS and UCOMISS, and the conversions CVTPS2PI, CVTTPS2PI,
CVTPI2PS, CVTSS2SI, CVTTSS2SI and CVTSI2SS. The arithmetic runs with the
host's MXCSR set to the guest's rounding and flush to zero, every
exception masked, and the exceptions it raised are added to the guest's
MXCSR; where one of them is unmasked in the guest's MXCSR, the handler
runs the instruction instead and raises it. With underflow unmasked, an
exact tiny result underflows too, which the host doesn't report, so ADD,
SUB, MUL and DIV go to the handler. The host's MXCSR is then set back to
Rust's, with its exception flags clear. Loading MXCSR is slow, so where
the guest masks every exception and has the host's rounding, flush to
zero and DAZ, and every flag set in the host's MXCSR is set in the
guest's too, the operation runs under the host's MXCSR as it is, without
either load: the flags it sets that the guest hasn't are those it
raised.

The approximations of RCPSS, RCPPS, RSQRTSS and RSQRTPS, which the
host's own instructions don't match, are computed as the handlers
compute them: the reciprocal (a division) or the reciprocal square root
(on doubles) rounded to the nearest single, with a denormal operand
counted as zero, a result below the normals flushed to zero and no
exception flag set. The host's MXCSR is set to that for the operation
and back to Rust's after it. PINSRW, MASKMOVQ, LDMXCSR and STMXCSR go
through their handlers, and so does everything on ARM64 hosts.

An MMX register is the significand of an FPU register, and a write gives the
register its 80 bits. The double they come to is left out: only FPU
instructions read it, and few programs run one on what MMX wrote.
`Cpu::fpu_late` then says that registers may lack their double. Where it is
false, every register has it, whatever its tag. The first FPU instruction of
a block, and the first after an MMX instruction, tests it together with
CR0's EM and TS (`Gen::fpu_guard`), makes the doubles that may be missing,
and the block goes on. Rust code reads the doubles through `Cpu`'s
functions, which work a missing one out. A handler that writes an MMX
register makes the double (`mmx::set_mm`) and leaves `fpu_late` as it is, so
programs whose MMX or 3DNow! code runs in handlers don't pay for making
doubles again. Where a handler runs one of a block's translated MMX
instructions on a slow path, the code sets `fpu_late` after it, as what
follows in the block counts on it. Save states hold the 80 bits only, and a
load makes the doubles. On ARM64 nothing sets `fpu_late`.

Each instruction starts with a `SimdGuard`, which leaves CR0's EM and TS,
CR4's OSFXSR clear and an MMX register whose 80 bits the FPU left to be made
from its double (`f80::FpuRegs`) to the handler. A memory operand of 8 or 16
bytes is read and written by the code where it is plain RAM within a page
(written a dword at a time where its block of RAM has code), else by the
handler; a 16-byte operand that must be aligned and isn't goes to the
handler, which raises #GP(0).

A block stores and checks once what its MMX instructions leave the same
(`x64::MmxKnown`): the stack top of 0 and the valid tags, and for each MMn
that it isn't stale and that its sign and exponent are all ones. The same
goes for `fpu_late`. The `Cpu` holds all of it after every instruction, so
nothing has to be written back where the block leaves. An x87 instruction,
EMMS and an instruction that its handler runs end it, and where a jump of
the block comes in, only what holds both ways stays.

The lockstep tests compare the XMM registers, MXCSR and the FPU
registers' doubles too.

### Environments

Blocks are translated for what their memory operands go through, which
is part of their key (`Key::mode`, the `ENV_*` bits of `dynrec::Env`)
along with the code and stack sizes:

- paging, and with it CPL 3 (the TLB's user entries);
- the A20 gate;
- which segment registers are flat: base 0, every offset within their
  limits, readable and writable, as DOS extenders' data and stack
  segments are. Such a segment's offset is the linear address, and it
  needs no limit check but for a wraparound past 4 GB, which the check
  for the end of RAM catches;
- which are plain: expand-up, readable and writable, with any base and
  limit, as a texture's segment is. An access through one checks only
  the end of the limit (and a wraparound), and adds the base;
- whether CS has a 4 GB limit, as Windows' and most DOS extenders' code
  has. Neither the block's start nor its jumps, calls and returns then
  compare an EIP with the limit.

The execution loop finds the block for the environment it runs in, and
none of it changes within a block or a chain of linked blocks: paging
and CPL change only in instructions that end the block without a link,
and the A20 gate stops the block after the port access that changed it
(`EXIT_AFTER`). A segment load (MOV, POP, LDS, LES, LFS or LGS) doesn't
stop the block: `jit_fallback` notes which segments are flat after it
(`JitCtx::flat`), the rest of the block checks the segment's accesses as
it does a segment's that isn't flat, and its links are taken only where
the segments are flat as the block's environment has them; elsewhere it
goes on through the links a return takes, to the blocks for the segments
as they are (`check_flat`). Code that loads a data segment and puts it
back within a block or chain (as 16-bit drivers do) goes on in
translated code.
The code generators leave out what the environment makes unnecessary:
the limit checks and base of flat segments, the TLB lookup with paging
off, the A20 mask with the gate open, and then the check for an operand
in two pages, whose RAM is contiguous.

With paging on and the A20 gate open, they look the page up in the TLB's
set for the CPL, whose 32-byte entries (in the `Cpu`) they index with the
linear address shifted and masked. They compare the entry's tag for their
code with the page of the operand's last byte, which an entry of the first
byte's page never holds for an operand in two pages, nor one of a page
that isn't plain RAM (`TlbEntry::jit_read` and `jit_write`), and add the
entry's difference between the physical and linear page to the address.

With paging off or the gate closed, they check that the operand is in
plain RAM with two range checks of its physical address, extended memory
first in 32-bit code and conventional memory first in 16-bit code. (With
paging on, that address comes from the entry's `read_tag` or `write_tag`
and `phys`.) In each case they make the handle of an operand that isn't in
plain RAM (`DEV_BIT`) out of line.

ARM64's code checks several accesses at constant distances from the same
value, such as a routine's locals at `[esp+n]` or the fields of a vertex,
as one range (`dynrec/ranges.rs`, `a64::Gen::ranged`). The first access
looks up the TLB entry of the range's first byte, whose tag must be the
page of its last, for writing if one of the accesses writes. The range's
address in RAM then stays in a register for the others. Where that check
fails, the register is 0, and each access makes its own check, in a routine
of the trampoline: the check of a range never faults and never sets an
Accessed or Dirty bit, and an access that faults does so in its turn. After
every call, of Rust or of one of the trampoline's routines, the registers
are 0 as well, since it may have changed the TLB or what a page is. (The
routine that checks an access of such a run leaves them where the TLB has
the access in RAM, as nothing changed then.) So an operation whose code
always calls one, such as FRNDINT, ends the runs, and the accesses after
it are checked anew. A store still looks up whether its 64 bytes have
code.

A link to another page checks the TLB's translation of its target, but not
the A20 gate and paging, which are as when the link was made.

### Linking

A block leaves to another block without the execution loop through its
links (`BlockData::links`): two for exits to a known EIP (a jump's target,
a conditional jump's next instruction), six for the conditional jumps out
of the block it goes on after, and four for a return or a call or jump
through a register or memory, to the last places it went to: a function
called from two places in turn returns to each through its own link.
A link is a direct jump in the code (JMP rel32, B), which the engine
points where `links` says (`BlockData::sites`, `patch_link`):

- A link starts at a stub that returns to the execution loop.
- On ARM64 a link to a known EIP leaves the CPU's EIP as it is, which a
  store and up to two instructions for the constant would set. A handler's
  call sets it, so does the link's stub, and the execution loop where the
  next block stops before its first instruction.
- The execution loop then finds or translates the block at the target and
  sets the link.
- When a block is thrown away, the links to it are set back to their stubs
  (`Block::backlinks`).

Nothing a chain of blocks can do changes what the execution loop checks
before a block (see [What a block holds](#what-a-block-holds)), so a
linked block only needs its own prologue. Where the next block's code is
takes more care:

- **Within the block's page.** The link is taken as it is. The page's
  translation, CS, CPL and A20 only change through instructions that end
  a block without a link, so the next block is where it was. (One that
  starts in the page's last 15 bytes checks that by itself, above.)
- **To another page, and returns.** The link keeps a `Guard`: the CS base,
  the A20 gate and paging when it was made, with paging the target page's
  physical page in the TLB, and for a return its target EIP. The code
  takes the link only while all of these are the same. Fetching the target
  then goes as the interpreter's fetch would: to the same physical page,
  without walking the page tables. Otherwise it goes back to the execution
  loop through the stub.
  - The execution loop makes these links when the block it runs next is
    at the stub's target (`Pending`): its own fetch just found the target,
    under the translation the guard records.
  - A guard that finds its page not in the TLB (the page tables were
    loaded again since, as Windows does between virtual machines) looks it
    up as the interpreter's fetch of the target would (`jit_fetch`), which
    comes next where the timer deadline isn't reached yet, and checks
    again; a lookup that would fault is left to the interpreter.
    A return within the page the code runs in, whose translation a read
    pushed out of the TLB, looks nothing up, as the interpreter's fetch
    there doesn't.
  - A return, indirect call or jump to none of the EIPs its links were made to
    looks in the engine's table of places returns went to (`Return`, by
    the EIP's low bits), made as its links are, in the block's mode, and
    goes there where the guard holds. Otherwise it
    leaves through a stub of its own (`RETURN_MISS`), and the execution
    loop links one it hasn't made yet, or else the one after the one it
    made last, and puts the place in the table. A block that goes takes
    its places in the table with it. So a function called from more
    places in turn than its return has links goes back to each without
    the execution loop.
    On ARM64 the table comes first, through a routine the blocks share
    (`a64::return_routine`): the check of four links in each block that
    returns took 440 bytes. A near call has the host fetch the table's entry
    for its return address, which the return might wait for otherwise: the
    table's 512 KB compete with the program for a small host's caches. The
    block's own links, for places that take each other's entry in the table,
    are looked at in Rust (`jit_return`), which gives the place it finds
    there its entry back.
  - A return after a segment load in its block may have links to blocks of
    more than one mode at the same EIP, as the load leaves the segments
    flat or not: it takes only the one made in the mode it is in
    (`Guard::mode`), as after a far transfer.
  - After a chain that crossed pages, the execution loop's code window is
    moved to the page the last instruction was in, as the interpreter's
    would have been (`CodeWindow::moved`).

**Far transfers in real and virtual-8086 mode.** In real mode (the
environment's `ENV_REAL`), far CALL and JMP, direct and through memory,
and RETF are translated: once CS is a plain data-like segment, as a load
in real mode leaves it, loading it changes only its selector and base
(`Uop::CsReal`, `LoadCsReal`; elsewhere the handler runs the instruction),
and the block leaves for the target through the links a return takes.
Loads of DS, ES, FS and GS in real mode (MOV, POP, LES, LDS, LFS, LGS)
are translated the same way on both hosts, and a load that would change
more than the selector and base runs through its handler and stops the
block after it. A segment with a 4 GB limit ("big real mode", as HIMEM
leaves them) becomes flat when it is loaded with 0 and stops being flat
when it is loaded with anything else, as Ultima VII's memory manager
does around each copy to and from extended memory: where the block's
environment has the segment big (`Gen::big_load`), the code notes in
`JitCtx::flat` whether it is flat after the load, as `jit_load_seg`
does, and the block goes on, checking the segment's accesses as a
segment's that isn't flat and taking its links only where the segments
are flat as they were (`check_flat`).
INT and IRET, and far transfers in virtual-8086 and protected mode, run
through their handlers and end their block, but where that leaves
translated code nothing to check (`helpers::far_goes_on`: still in the
same mode, TF clear, no interrupt that IRET let through; in real and
virtual-8086 mode CS's environment bits and code size as the chain was
entered with, and not into an emulator service trap; in protected mode no
task switch and the whole environment as it was, CPL and every segment),
the block goes on to where it went through the links a return takes,
whose guards hold the CS base. Blocks the engine then links within a page
are translated under CS as it is (its limit and base). The engine then
works out the page each block ran in from the CS base it ran under: the
one the code was entered with or went to (`JitCtx::far_block`).

Loops, and calls and returns between pages, run in translated code until
the next timer event.

### Code memory

`codemem.rs` reserves 128 MB:

- read, write and execute where the host allows it;
- otherwise executable, with the pages made writable for each copy;
- MAP_JIT and `pthread_jit_write_protect_np` on Apple Silicon.

Blocks are assembled with dynasm-rs into a buffer and copied in. On
x86-64 the memory is one piece, and a block goes into the smallest space a
thrown-away block left that it fits, else after everything. On ARM64 it
goes into the first piece with room for both of its parts (above), each
part into the smallest space left by one of its kind, else next to the
others of its kind. Links are patched in place (`CodeMemory::patch`),
which the 128 MB keeps within an ARM64 B's reach. A block whose bytes
changed gives its space back: code that is rewritten with new code over
and over would otherwise fill the memory. When nothing fits, everything
is thrown away (with the counts of poked bytes) and translation starts
over. So it is at the shell prompt (`load_shell`), and when the CPU model
changes.

## Statistics

`/api/stats` on the debug server has `core`, `recompiler` (whether it runs
now) and `dynrec`:

| Field | Counts |
|---|---|
| `blocks`, `instructions` | Blocks translated and their instructions |
| `native` | Instructions translated into host code (the rest call handlers) |
| `live_blocks`, `code_bytes`, `links` | Blocks translated now, their host code, and the links between them |
| `flushes` | Times all translated code was thrown away |
| `runs` | Blocks entered from the execution loop |
| `deadline` | Blocks that stopped at once for the timer |
| `stale` | Blocks that stopped at once because their bytes changed |
| `smc` | Blocks whose later bytes an instruction changed |
| `watched` | Blocks that stopped at an instruction whose watched bytes had changed |

The settings window's Stats page says whether the instructions are
recompiled or interpreted.

For profiling, `RUST_DOS_PERF_MAP=1` writes where each block's code is to
`/tmp/perf-PID.map`, which Linux `perf report` reads, naming blocks
`block_PHYS_EIP_COUNT`, and ARM64's cold parts of them
`cold_PHYS_EIP_COUNT`; with `RUST_DOS_JIT_DUMP=DIR` as well, each block's
guest bytes and host code go to `DIR/block_PHYS_EIP.guest`, `.host` and
`.cold`, for `objdump -D -b binary -m i386` (or `i386:x86-64`,
`aarch64`).

## Testing

**Lockstep.** `tests/common/dyndiff` runs two machines side by side in
batches and compares them after each:

- the registers, CR0, CR2, CR3 and CPL;
- the FPU's registers, tags, stack top, status and control words;
- the instruction counts and exceptions;
- RAM, video memory, the palette and the debug console;
- the TLB: a translation that only one of them lost shows in a program
  that changed the page tables without a flush.

The host's time is fixed for both (`hosttime::fix`).

| Test | Checks |
|---|---|
| `tests/cpu/dyndiff_tests.rs` | A protected-mode program with a fast timer interrupt, two pages that push each other out of the TLB, and that the comparison itself reports a difference between the TLBs |
| `tests/cpu/dynrec_tests.rs` | Stores into the rest of a block, faults and page faults in the middle of one, interrupt shadows, an interrupt a POPF lets through, a switch to a stack of another width, timer reads, a full code memory, `core=auto` in real mode, rewriting a linked block, a RET poked into an unrolled loop, also with the flags read after it, immediates poked before each loop, immediates poked into three and into twelve places of a block, the counts of dword shifts poked before each call, bytes poked into sign-extended immediates, displacements of 32, 16 and 8 bits poked before each loop, a ModRM changed under a displacement read from RAM, an immediate, an IMUL's factor and an address a block pokes just ahead of itself, and an address poked with its opcode, the translated FPU instructions on singles of every kind under each rounding mode, on empty registers, without the coprocessor and past a segment's limit, returns and indirect calls to several places, a return to more places than it has links, indirect jumps, flags set in one block and read in the next, and across every way out of a block that hasn't touched them, stack operations faulting after the instructions before them, REP MOVS and STOS of a few elements, faulting part of the way, over the rest of their block and into the video memory, video memory, ROMs and unmapped addresses read and written with paging off and through the TLB, PUSHAD and POPAD past the stack's limit, a smaller CS limit under a link, conditional jumps within a block and out of it (counts, cached registers, flags, a fault after one), STI ending a full block, and plain writes into the VGA's planes as the map mask and write mode change, far calls, returns and interrupts in real and protected mode going on in translated code, returns and jumps through a register after a segment load that leaves the segment flat, with a base, short or read-only, segment loads in big real mode, LAR and stack switches like DOS/4GW's thunks into 16-bit code, a link to a page the TLB lost, operands that share a page lookup and what ends that, and the translated MMX and SSE instructions on singles of every kind under each rounding mode and flush to zero, with exceptions MXCSR unmasks, misaligned operands, MMX registers the FPU left stale, stores into video memory and a block of RAM with code, and random MMX sequences among x87 instructions, EMMS, jumps, faults, #NM, save states and thread switches |

Local DOS programs run in lockstep opt-in, from the git-ignored
`programs/` directory:

```sh
DYNDIFF_PROGRAMS="D1SW:DCNTSHR,STUNTS:STUNTS" DYNDIFF_BATCHES=3000 \
  cargo test --release --test cpu dyndiff_tests::local_programs_in_lockstep -- --ignored --nocapture
```

Each entry is a directory under `programs/` and the command that starts
the program there. `DYNDIFF_CORE=normal` compares the interpreter with
itself, which shows the comparison is deterministic. `DYNDIFF_KEYS`
presses keys before given batches, as `BATCH:KEY` pairs with the debug
server's key names, to get a program past its menus: Descent's first
demo, from the registered version's directory, is

```sh
DYNDIFF_PROGRAMS=Descent:DESCENTR DYNDIFF_BATCHES=9000 \
  DYNDIFF_KEYS="3600:enter,3800:down,3820:down,3840:down,3860:down,3880:down,3950:enter,4150:enter"
```

which plays from about batch 4500. `DYNDIFF_EMS=1` gives the machines
expanded memory and upper memory blocks, as the front ends have them by
default: DOS extenders then switch modes through VCPI, with paging on.
`DYNDIFF_DPMI=0` takes the built-in DPMI host away, so that a program
starts the one it brings (CWSDPMI, DOS/4GW). The output says how many
batches ended with translations in the TLB: with none, the program ran
without paging, and comparing the TLBs said nothing.

**The whole suite on the recompiler.** `RUST_DOS_CORE=dynamic cargo test`
runs every test on the recompiler. `Cpu::step` translates one-instruction
blocks, so the instruction tests go through the code generator too.

**Conformance suites.** They run on the recompiler the same way (see
[cpu-tests.md](cpu-tests.md)):

```sh
RUST_DOS_CORE=dynamic SST386_DIR=target/sst386/v1_ex_real_mode \
  cargo test --release --test cpu sst386:: -- --ignored --nocapture
RUST_DOS_CORE=dynamic TEST386_DIR=target/test386 \
  cargo test --release --test cpu test386:: -- --ignored --nocapture
```

**x87 values in host registers.** A mistake in `values.rs` or in the FPU
operations of `a64.rs` or `x64.rs` gives a program wrong results without a
crash. CI runs the same 250 random sequences each time, so after a change
there, run a long one once on each host whose code changed (ARM64 natively,
or under qemu as below), from a first sequence that nobody has run:

```sh
FPU_SEQUENCES=100000 FPU_SEQUENCES_FROM=100000 cargo test --release --test cpu fpu_values_kept
```

It takes two to four hours on a handheld. The code also checks itself in the
tests: before each instruction, every host register it keeps has to hold the
double the `Cpu` has, and what the code knows about the values (that one is
a single's, or that its 80 bits are stale) and about the MMX state
(`x64::MmxKnown`) has to be true. `RUST_DOS_CHECK_FPU_VALUES=1` turns that
on for any program, which then stops at the first difference and names the
instruction.

**ARM64 on an x86-64 machine.** The tests run under qemu's user-mode
emulation, with an aarch64 cross linker (Arch: `qemu-user` and
`aarch64-linux-gnu-gcc`) and `rustup target add aarch64-unknown-linux-gnu`.
The test binaries don't use SDL, but the emulator binary built with them
links it, so a stub library stands in:

```sh
mkdir -p /tmp/a64stub && aarch64-linux-gnu-gcc -shared -o /tmp/a64stub/libSDL3.so -x c /dev/null
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER="qemu-aarch64 -L /usr/aarch64-linux-gnu"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-L /tmp/a64stub -C link-arg=-Wl,--unresolved-symbols=ignore-all"
RUST_DOS_CORE=dynamic cargo test --release --target aarch64-unknown-linux-gnu
```

The lockstep and conformance commands above take the same `--target`. CI
runs every test on both cores on Linux x86-64 and ARM64 runners, and the
recompiler's own tests on macOS and Windows.

**Speed.** `compute_speed` runs CPU-bound protected-mode programs (a
CRC-32, a bubble sort, shifts and rotates) on both cores in lockstep and
prints their speeds. `local_program_alone` runs one program on one core,
for profiling, with the keys of `DYNDIFF_KEYS`:

```sh
cargo test --release --test cpu dyndiff_tests::compute_speed -- --ignored --nocapture
DYNDIFF_PROGRAMS=TD3:TD3 cargo test --release --test cpu dyndiff_tests::local_program_alone -- --ignored --nocapture
```

It times only the batches from `DYNDIFF_TIME_FROM` on (`4500` for the
Descent demo above), and `DYNDIFF_SHOTS=N` saves the screen every N
batches into `target/dyndiff/<dir>/`, to find where a program gets to.

## Translating another instruction form

1. Add the form to `translate::translate`. Its operations must do what
   the instruction's handler does, in the same order: everything that can
   fault (`MemRef`, `CheckLimit`) before anything that changes state
   (`Set`, `Store`, flags). The exception is where the handler itself
   writes memory before it faults, as CALL does.
2. If it needs an operation the code generators don't have, add one to
   `uop.rs` and its code to `x64.rs` and `a64.rs`, and say in
   `Uop::flags_set` and `Uop::flags_used` (`flags.rs`) which flags it sets
   and which must be right before it: those it reads, and all of them if
   it may leave the block. Take flags from the host only where they match
   `cpu::alu`'s; compute the rest, and only the live ones.
3. Run `dynrec_tests`, the lockstep tests, and SingleStepTests with
   `RUST_DOS_CORE=dynamic`, whose report must be the interpreter's, on
   both hosts (ARM64 under qemu, see [Testing](#testing)).
