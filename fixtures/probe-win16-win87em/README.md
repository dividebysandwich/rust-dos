# What WIN87EM's __fpMath does

`__fpMath` (WIN87EM.DLL, ordinal 1) takes a function in BX. Microsoft's
16-bit C and Visual Basic 3 programs call it. Visual Basic's `Int` and
`Fix` are its function 6. This probe logs what each function does on a
machine with a coprocessor (#4987).

`em.c` and `fp.asm` (`EM16.EXE`) call the functions in a program's order,
then function 6 for 26 values, with each rounding control in AX and two
control words, and function 7 for the same values rounded to the nearest
and for five of them with the other roundings. Then come functions with
none, two and eight values on the stack and with exception flags set.
Last, a second task asks for the control word while the first one runs. A
line has the registers and the coprocessor's state (control, status and
tag word, and the stack from its top) before the call and after it, with
the carry flag.

Functions 6 and 7 are left out where they are invalid operations and the
control word leaves those unmasked, so what they do then isn't measured.
An earlier version of the probe that divided by zero with that exception
unmasked ended in an error box of Windows'. Its log wasn't kept.

## Building and running

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-win16-win87em/em16.exe='C:\EM16.EXE' \
        --run 'C:\EM16.EXE' --log 'C:\EM.LOG' --done done \
        --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0, on
that script's standard machine, a Pentium II, with the exact FPU
(`fpu_softfloat = 1` in the machine's `[Machine]` section). 86Box's other
FPU keeps values as doubles and has other tag words.

## What it found

| BX | What it does | Returns |
|---|---|---|
| 0, start | empties the stack, loads control word 1332h | AX 0 |
| 1, reset | the same | AX 0, CF set |
| 2, end | empties the stack, loads control word 1332h | AX 0, CF set |
| 3, set the error handler | takes DX:AX | DX the AX given, AX 253Eh both times |
| 4, set the control word | loads AX, less bits 0, 1, 6 and 7 | AX as loaded |
| 5, get the control word | | the AX given to 4 last, or 1332h |
| 6, round | FRNDINT by bits 10 and 11 of AX | AX the control word with those bits, CX without |
| 7, to a long | FISTP of a long, by bits 10 and 11 of AX | DX:AX, CX the control word without rounding control |
| 10, count | | AX and DX the values on the stack, CX 0 |
| 11, coprocessor | | AX 1 |

- Functions 6 and 7 leave the control word as it was, and the exception
  flags their instruction sets. The start, the reset and the end clear
  the flags.
- WIN87EM has one control word for all tasks: function 5 answers what
  another task set. The coprocessor's own is each task's.
- Loading WIN87EM gives the task that loads it first the control word
  1332h too. Before that, a task has 037Fh.
- The control word reads back with bit 6 set and bits 13 to 15 clear.
- BX comes back changed: twice the function, but 12 for function 10, and 4
  for the first start. CX after most functions and function 0's DX hold
  other values, probably selectors, since they differ from run to run.

Functions 8 and 9 aren't called, nor is the handler that function 3 sets:
rust-dos's x87 doesn't raise unmasked exceptions yet (#914).

## On rust-dos

The unit test `fp_math_does_what_windows_98_s_win87em_does` replays each
call from the state before it. CX after most functions, function 0's DX
and function 3's AX keep what the program had there. rust-dos doesn't load
a control word with WIN87EM, and a task starts with 027Fh (#4994).

Run on rust-dos, the probe differs from Windows 98 SE in two more ways,
both in the x87 and outside `__fpMath` (#5001). After its own FLDCW of
1332h, the control word reads back as 1332h and not 1372h, which shows in
AX after function 6 and in CX after 6 and 7. And its plain FISTP and FDIV
don't set the precision flag.
