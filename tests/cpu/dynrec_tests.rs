//! The dynamic recompiler's hard cases, each run on the interpreter and on
//! the recompiler side by side (tests/dyndiff), which must agree after
//! every batch: code that rewrites the block it is in, faults in the
//! middle of a block, interrupt shadows, the timer deadline, a full code
//! memory, and `core=auto` in real mode.

use crate::dyndiff;
use crate::pmrig;

use chrono::NaiveDate;
use dyndiff::{State, lockstep_with};
use iced_x86::code_asm::*;
use iced_x86::{Decoder, Instruction, Mnemonic, OpKind};
use pmrig::*;
use rust_dos::cpu::{CoreMode, Cpu};
use rust_dos::dynrec::{AVAILABLE, DynStats, TAIL_STARTS};
use rust_dos::exec::{ExecHook, PageOffsets, StopReason, run_batch};

const GP: u8 = 13;
const NM: u8 = 7;
const PF: u8 = 14;
const UD: u8 = 6;

/// Two rigs set up by `setup`, the second on the recompiler, both in
/// protected mode at CODE. They see the same fixed time: DOS stamps its
/// file table with it, so rigs made a moment apart could differ.
fn twins(setup: impl Fn(&mut Rig)) -> (Rig, Rig) {
    rust_dos::hosttime::fix(NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56));
    let mut a = Rig::new();
    let mut b = Rig::new();
    a.cpu.core = CoreMode::Normal;
    b.cpu.core = CoreMode::Dynamic;
    // Every x87 value in a host register is compared with the `Cpu`'s as
    // the tests run (ARM64).
    b.cpu.dynrec.check_fpu_values(true);
    for rig in [&mut a, &mut b] {
        setup(rig);
        rig.enter_pm();
    }
    (a, b)
}

/// Run both in lockstep until they halt (small batches, so the
/// comparisons come often), and return the recompiler's counts.
fn run_both(a: &mut Rig, b: &mut Rig) -> DynStats {
    lockstep_with(&mut a.cpu, &mut b.cpu, 2000, 997, true, |_, _| {}).unwrap();
    assert!(halted(&a.cpu), "no HLT: CS:EIP {:04X}:{:08X}", a.cpu.cs(), a.cpu.eip());
    let stats = b.cpu.dynrec.stats();
    if AVAILABLE {
        assert!(stats.runs > 0, "no translated code ran: {:?}", stats);
    }
    stats
}

/// The next instruction is a HLT (a halted CPU in a batch goes on at the
/// next timer event, so this is the test's end).
fn halted(cpu: &Cpu) -> bool {
    cpu.bus.read_8(cpu.seg_cache(rust_dos::cpu::Seg::CS).base.wrapping_add(cpu.eip()) as usize) == 0xF4
}

#[test]
fn a_sum_that_was_once_in_a_blocks_code_isnt_right_again_for_other_bytes() {
    // The byte beside the loop is written before each batch, until the code
    // has had the sum of its chunk's generations changed for the last time
    // (`block::SUM_PATCHES`). Then the loop's ADD becomes a SUB, and the
    // generation the one whose sum the code had last, as after 2^32 more
    // writes.
    let (lp, beside) = (CODE + 0x100, CODE as usize + 0x120);
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(eax, eax)?;
                a.mov(ecx, 100_000u32)?;
                a.jmp(lp as u64)
            }),
        );
        rig.load(
            lp,
            &asm32(lp, |a| {
                a.add(eax, ecx)?; // 01 C8
                a.dec(ecx)?;
                a.jnz(lp as u64)?;
                a.hlt()
            }),
        );
    });
    let gen_at = beside >> rust_dos::bus::GEN_SHIFT;
    let mut last = None;
    // (Each batch ends where the loop's block does.)
    lockstep_with(&mut a.cpu, &mut b.cpu, 30, 3 * 333, true, |n, cpu| {
        // (Only the first time: on x86-64 the count stays at 7, while the
        // sum in the block's data goes on with the generations.)
        if last.is_none()
            && cpu.core == CoreMode::Dynamic
            && cpu.dynrec.calls().is_some_and(|c| c.sum_patches == 7)
        {
            last = Some(cpu.bus.page_gen[gen_at]);
        }
        if n < 20 {
            cpu.bus.write_8(beside, n as u8);
        } else if n == 20 {
            cpu.bus.write_8(lp as usize, 0x29);
            if let (CoreMode::Dynamic, Some(last)) = (cpu.core, last) {
                cpu.bus.page_gen[gen_at] = last;
            }
        }
    })
    .unwrap();
    if AVAILABLE {
        assert!(last.is_some(), "{:?}", b.cpu.dynrec.calls());
    }
}

#[test]
fn a_block_that_writes_over_itself_what_is_there_is_translated_once_more() {
    // Each pass writes the ADD's immediate as it is, in the same block: the
    // store finds the bytes unchanged and notes the generations, until the
    // sum in the block's code has been changed often enough.
    let lp = CODE + 0x100;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(eax, eax)?;
                a.mov(ecx, 5000u32)?;
                a.mov(edx, 7u32)?;
                a.jmp(lp as u64)
            }),
        );
        rig.load(
            lp,
            &asm32(lp, |a| {
                // 6 bytes, then ADD EAX, imm8 with its immediate at +8.
                a.mov(byte_ptr(lp as u64 + 8), dl)?;
                a.db(&[0x83, 0xC0, 0x07])?;
                a.dec(ecx)?;
                a.jnz(lp as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax(), 7 * 5000);
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap();
        assert!(calls.smc_check > 4000 && calls.sum_patches < 100, "{calls:?}");
        assert!(calls.sums_left > 0 && stats.stale <= 4, "{stats:?} {calls:?}");
    }
}

#[test]
fn a_block_translated_again_for_its_many_sums_ends_where_it_did() {
    // A function of 30 INC EBX and a RET is called at its start, 10 bytes
    // in and 20 bytes in: the second block starts inside the first and runs
    // to the RET, and the third starts inside both. Then a byte beside the
    // function is written before each call 10 bytes in, until x86-64
    // translates that block again (`BlockData::worn`). It has its 21
    // instructions again: stopped where the third block starts, as a new
    // block there would be, it would leave for that one in every call.
    let f = CODE + 0x1000;
    let program = |third: u32| {
        move |rig: &mut Rig| {
            let mut code = vec![0x43u8; 30]; // inc ebx
            code.push(0xC3); // ret
            rig.load(f, &code);
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    let mut top = a.create_label();
                    a.xor(ebx, ebx)?;
                    for at in [f, f + 10, third] {
                        a.call(at as u64)?;
                    }
                    a.mov(ecx, 10u32)?;
                    a.set_label(&mut top)?;
                    a.mov(byte_ptr(f + 40), cl)?;
                    a.call(f as u64 + 10)?;
                    a.dec(ecx)?;
                    a.jnz(top)?;
                    a.hlt()
                }),
            );
        }
    };
    let (mut a, mut b) = twins(program(f + 20));
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 30 + 20 + 10 + 10 * 20);
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap();
        assert!(calls.sums_left > 0, "{calls:?}");
    }
    // The same without a block 20 bytes in.
    let (mut a, mut b) = twins(program(f + 10));
    let base = run_both(&mut a, &mut b);
    if AVAILABLE {
        // The third block alone.
        let ours = (
            stats.blocks as i64 - base.blocks as i64,
            stats.instructions as i64 - base.instructions as i64,
        );
        assert_eq!(ours, (1, 11), "{stats:?} {base:?}");
    }
}

#[test]
fn a_block_that_wrote_new_code_over_itself_isnt_cut_where_the_old_code_ended() {
    // f: MOV [f+9], DL / 3 INC EBX / f+9: RET / 10 INC EBX / RET. Its block
    // ends at the first RET, which 12 calls write as it is, until x86-64
    // translates the block again to end there (`BlockData::worn`). Then the
    // RET becomes an INC EBX, and the block stops after the MOV. In the
    // next call the block from f runs to the second RET: stopped where the
    // old code ended, it would run as two.
    let f = CODE + 0x1000;
    let program = |last: u32| {
        move |rig: &mut Rig| {
            rig.load(
                f,
                &asm32(f, |a| {
                    a.mov(byte_ptr(f + 9), dl)?; // 6 bytes
                    a.db(&[0x43, 0x43, 0x43, 0xC3])?; // inc ebx, 3 times; ret
                    a.db(&[0x43; 10])?;
                    a.ret()
                }),
            );
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    let mut top = a.create_label();
                    a.xor(ebx, ebx)?;
                    a.mov(edx, 0xC3u32)?;
                    a.mov(ecx, 12u32)?;
                    a.set_label(&mut top)?;
                    a.call(f as u64)?;
                    a.dec(ecx)?;
                    a.jnz(top)?;
                    a.mov(edx, last)?;
                    a.call(f as u64)?;
                    a.call(f as u64)?;
                    a.hlt()
                }),
            );
        }
    };
    let (mut a, mut b) = twins(program(0x43));
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 12 * 3 + 2 * 14);
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap();
        assert!(calls.sums_left > 0 && stats.smc == 1, "{stats:?} {calls:?}");
    }
    // The same with the RET left as it is.
    let (mut a, mut b) = twins(program(0xC3));
    let base = run_both(&mut a, &mut b);
    if AVAILABLE {
        // The rest of the function after the MOV, 15 instructions, and all
        // 16 from f.
        let ours = (
            stats.blocks as i64 - base.blocks as i64,
            stats.instructions as i64 - base.instructions as i64,
        );
        assert_eq!(ours, (2, 31), "{stats:?} {base:?}");
    }
}

#[test]
fn a_store_into_the_rest_of_its_block_is_seen() {
    // The loop patches the immediate of the ADD after it, in the same
    // block, with the count: EAX sums 100..1.
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.xor(eax, eax)?;
            a.mov(ecx, 100u32)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let lp = asm32(CODE + 0x100, |a| {
            // mov [CODE+0x108], cl: 6 bytes, then ADD EAX, imm8 at +6.
            a.mov(byte_ptr(CODE as u64 + 0x108), cl)?;
            a.db(&[0x83, 0xC0, 0x00])?;
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 0x100)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &lp);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax(), 5050);
    if AVAILABLE {
        assert!(stats.smc > 0, "{:?}", stats);
    }
}

#[test]
fn a_block_whose_neighbour_is_written_many_times_still_sees_new_code() {
    // Each pass writes a dword just before the loop's code, in its first 64
    // bytes, so the block finds its bytes' chunk written every time: more
    // often than the sum in its code is changed before the code loads it
    // (`block::SUM_PATCHES`). Another block makes its ADD a SUB on the
    // third pass, while the code still has the sum. In the second round it
    // makes it an ADD again at the count of 50, long after.
    let (data, lp) = (CODE + 0x100, CODE + 0x104);
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(eax, eax)?;
                a.mov(ecx, 100u32)?;
                a.mov(edx, 98u32)?;
                a.jmp(lp as u64)
            }),
        );
        rig.load(
            lp,
            &asm32(lp, |a| {
                let mut top = a.create_label();
                let mut poke = a.create_label();
                let mut next = a.create_label();
                let mut done = a.create_label();
                a.set_label(&mut top)?;
                // 2 bytes, ADD EAX, ECX or SUB EAX, ECX.
                a.db(&[0x01, 0xC8])?;
                a.mov(dword_ptr(data), ecx)?;
                a.cmp(ecx, edx)?;
                a.je(poke)?;
                a.jmp(next)?;
                a.set_label(&mut next)?;
                a.dec(ecx)?;
                a.jnz(top)?;
                a.cmp(edx, 50)?;
                a.je(done)?;
                a.mov(ecx, 100u32)?;
                a.mov(edx, 50u32)?;
                a.jmp(top)?;
                a.set_label(&mut poke)?;
                a.xor(byte_ptr(lp), 0x28)?;
                a.jmp(next)?;
                a.set_label(&mut done)?;
                a.hlt()
            }),
        );
    });
    run_both(&mut a, &mut b);
    // 100 to 98 added and the rest taken off, then 100 to 50 taken off and
    // the rest added.
    let sum = |from: u32, to: u32| (from..=to).sum::<u32>();
    let expected = (sum(98, 100).wrapping_sub(sum(1, 97)))
        .wrapping_sub(sum(50, 100))
        .wrapping_add(sum(1, 49));
    assert_eq!(b.cpu.eax(), expected);
    // The loop's code has used the sum in its data since long before: on
    // ARM64 the 8th change made it, on x86-64 another translation.
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap();
        assert!(calls.sums_left > 0 && calls.sum_patches >= 7 * calls.sums_left, "{calls:?}");
        assert!(calls.sum_patches < 100, "{calls:?}");
    }
}

#[test]
fn the_translated_code_counts_the_instructions_it_runs() {
    // A loop of 3 instructions, 10000 times: the Stats page's share of
    // them the recompiler ran.
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.xor(eax, eax)?;
            a.mov(ecx, 10000u32)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let lp = asm32(CODE + 0x100, |a| {
            a.add(eax, ecx)?;
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 0x100)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &lp);
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.dynrec.counts().executed, 0, "the interpreter ran them all");
    if AVAILABLE {
        let translated = b.cpu.dynrec.counts().executed;
        assert!(translated > 29_000 && translated <= b.cpu.executed, "{} of {}", translated, b.cpu.executed);
    }
}

#[test]
fn rep_stos_over_the_next_instruction_is_seen() {
    // REP STOSB turns the MOV BL after it into NOPs.
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.mov(ax, DATA32 as u32)?;
            a.mov(es, ax)?;
            a.xor(ebx, ebx)?;
            a.mov(edi, CODE + 0x100 + 12)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let body = asm32(CODE + 0x100, |a| {
            a.mov(al, 0x90)?; // 2 bytes
            a.mov(ecx, 2u32)?; // 5 bytes
            a.cld()?; // 1
            a.nop()?; // 1
            a.rep().stosb()?; // 2
            a.nop()?; // 1: +12 is next
            a.mov(bl, 0x55)?; // 2 bytes at +12
            a.inc(ebx)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &body);
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 1, "the MOV became NOPs");
}

#[test]
fn a_fault_in_the_middle_of_a_block_leaves_the_instructions_before_it_done() {
    // (The recording handler uses EAX, ECX, ESI and EDI.)
    let before = |a: &mut CodeAssembler| {
        a.mov(ax, FREE as u32)?;
        a.mov(ds, ax)?;
        a.mov(ebx, 1u32)?;
        a.add(ebp, 2)?;
        a.push(0x1234u32)
    };
    let faulting = CODE + asm32(CODE, before).len() as u32;
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        // A data segment of 256 bytes at 40000h.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        let code = asm32(CODE, |a| {
            a.xor(ebp, ebp)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let body = asm32(CODE + 0x100, |a| {
            before(a)?;
            a.mov(eax, dword_ptr(0x200))?;
            a.mov(edx, 3u32)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &body);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, GP as u32);
    assert_eq!(stack[1], faulting + 0x100, "EIP of the faulting instruction");
    assert_eq!((b.cpu.ebx(), b.cpu.ebp()), (1, 2));
    assert_ne!(b.cpu.edx(), 3);
    assert_eq!(b.cpu.read_linear_u16(STACK0_TOP - 4), 0x1234, "the PUSH before it happened");
}

#[test]
fn a_page_fault_in_the_middle_of_a_block_reports_its_address() {
    let (mut a, mut b) = twins(|rig| {
        // Identity-mapped first 4 MB, but for page 55000h.
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        rig.record(PF);
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let body = asm32(CODE + 0x100, |a| {
            a.mov(ebx, 7u32)?;
            a.inc(ebx)?;
            a.mov(dword_ptr(0x55123), ebx)?;
            a.mov(edx, 9u32)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &body);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0]), (PF as u32, 2));
    assert_eq!(stack[1], CODE + 0x100 + 6);
    assert_eq!(b.cpu.cr2, 0x55123);
    assert_eq!(b.cpu.ebx(), 8);
    assert_ne!(b.cpu.edx(), 9);
}

/// The arithmetic flags of EFLAGS.
const ARITH: u32 = 0x8D5;

#[test]
fn flags_the_code_keeps_in_a_register_reach_a_fault_handler() {
    // SUB sets CF (and AF and SF); INC then sets the rest but leaves CF,
    // and the load faults before the block puts the flags back.
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.mov(ecx, 0x7Fu32)?;
            a.mov(ebx, 5u32)?;
            a.sub(ebx, 7)?;
            a.inc(ecx)?;
            a.mov(eax, dword_ptr(0x200))?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, GP as u32);
    assert_eq!(stack[3] & ARITH, 0x11, "CF from the SUB, AF from the INC: EFLAGS {:08X}", stack[3]);
}

#[test]
fn flags_the_code_keeps_in_a_register_survive_a_store_into_the_block() {
    let prefix = |a: &mut CodeAssembler| {
        a.mov(ecx, 0x7Fu32)?;
        a.mov(ebx, 5u32)?;
        a.sub(ebx, 7)?;
        a.inc(ecx)?;
        a.mov(byte_ptr(0), 0x42)
    };
    // The MOV's displacement is where the next instruction's immediate is.
    let patch = CODE + asm32(CODE, prefix).len() as u32 + 1;
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.mov(ecx, 0x7Fu32)?;
            a.mov(ebx, 5u32)?;
            a.sub(ebx, 7)?;
            a.inc(ecx)?;
            a.mov(byte_ptr(patch as u64), 0x42)?;
            a.mov(edx, 0x1111_1111u32)?;
            a.pushfd()?;
            a.pop(esi)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.edx(), 0x1111_1142, "the patched immediate");
    assert_eq!(b.cpu.esi() & ARITH, 0x11, "EFLAGS {:08X}", b.cpu.esi());
    if AVAILABLE {
        assert!(stats.smc > 0, "the store stopped the block: {:?}", stats);
    }
}

#[test]
fn flags_recorded_for_a_fault_reach_its_handler() {
    // The ADD's flags matter only if the load faults (the SUB sets them
    // all again): the code records the ADD, and the fault works its flags
    // out from that.
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.mov(ebx, 0x1234_5690u32)?;
            a.add(bl, 0x90)?;
            a.mov(eax, dword_ptr(0x200))?;
            a.sub(ecx, ecx)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, GP as u32);
    // 90h + 90h = 120h: CF, OF; 20h has one bit set: PF clear.
    assert_eq!(stack[3] & ARITH, 0x801, "EFLAGS {:08X}", stack[3]);
}

#[test]
fn flags_recorded_before_a_shift_reach_a_faults_handler() {
    // As above, with a shift by a constant setting the flags again.
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.mov(ebx, 0x1234_5690u32)?;
            a.add(bl, 0x90)?;
            a.mov(eax, dword_ptr(0x200))?;
            a.shr(ecx, 25)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, GP as u32);
    assert_eq!(stack[3] & ARITH, 0x801, "EFLAGS {:08X}", stack[3]);
}

#[test]
fn flags_recorded_for_a_store_into_the_block_reach_the_code_after_it() {
    // The ADD's flags die at the XOR, but the store turns the XOR into
    // NOPs: the block leaves after the store, with the ADD's flags.
    let prefix = |a: &mut CodeAssembler| {
        a.mov(ebx, 0x1234_5690u32)?;
        a.add(bl, 0x90)?;
        a.mov(word_ptr(0), 0x9090)
    };
    // The MOV's displacement is where the XOR is.
    let xor_at = CODE + asm32(CODE, prefix).len() as u32;
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.mov(ebx, 0x1234_5690u32)?;
            a.add(bl, 0x90)?;
            a.mov(word_ptr(xor_at as u64), 0x9090)?;
            a.xor(eax, eax)?;
            a.pushfd()?;
            a.pop(esi)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esi() & ARITH, 0x801, "EFLAGS {:08X}", b.cpu.esi());
    if AVAILABLE {
        assert!(stats.smc > 0, "the store stopped the block: {:?}", stats);
    }
}

#[test]
fn flags_are_exact_where_handlers_read_them_and_after_flags_nothing_reads() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            // CF from the SUB through the INC into the ADC.
            a.mov(eax, ecx)?;
            a.sub(eax, 1000)?;
            a.inc(ebx)?;
            a.adc(esi, 0)?;
            // Flags set again before anything reads them.
            a.shr(eax, 3)?;
            a.sar(ebx, 2)?;
            a.rol(edx, 5)?;
            a.add(ebp, eax)?;
            // Handlers that read them in the middle of a block.
            a.cmp(eax, ebx)?;
            a.pushfd()?;
            a.pop(edx)?;
            a.test(ecx, 3)?;
            a.lahf()?;
            a.xor(edx, eax)?;
            // CF set and complemented in the register, and read.
            a.stc()?;
            a.cmc()?;
            a.adc(ebp, 0)?;
            a.neg(eax)?;
            a.sbb(esi, eax)?;
            a.shl(ebp, 1)?;
            a.rcr(esi, 1)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
}

#[test]
fn divisions_and_their_faults_are_the_interpreters() {
    let (mut a, mut b) = twins(|rig| {
        // #DE: skip the division (ESI holds its length) and count it.
        rig.handler(0, 0, |a| {
            a.add(dword_ptr(esp), esi)?;
            a.inc(dword_ptr(RESULT))?;
            a.iretd()
        });
        with_timer(rig, |a| {
            // Dividends and divisors from the loop count, some of them 0,
            // some quotients too big, and the most negative ones by -1.
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x9E37_79B1u32 as i32)?;
            a.mov(ebx, ecx)?;
            a.and(ebx, 0x1F)?;
            a.sub(ebx, 3)?;
            a.mov(dword_ptr(DATA), ebx)?;
            a.mov(edx, eax)?;
            a.sar(edx, 7)?;
            a.add(ebp, eax)?;
            // The flags each leaves count too (a 486's, which the code
            // generators work out only where they are read).
            let div = |a: &mut CodeAssembler, len: u32, f: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
                a.mov(esi, len)?;
                f(a)?;
                a.pushfd()?;
                a.pop(edi)?;
                a.add(ebp, edi)?;
                a.xor(ebp, eax)?;
                a.add(ebp, edx)
            };
            div(a, 2, &|a| a.idiv(ebx))?;
            a.mov(edx, ecx)?;
            a.shr(edx, 9)?;
            div(a, 2, &|a| a.div(ebx))?;
            div(a, 6, &|a| a.idiv(dword_ptr(DATA)))?;
            a.mov(edx, eax)?;
            div(a, 3, &|a| a.idiv(bx))?;
            div(a, 3, &|a| a.div(bx))?;
            a.mov(eax, ecx)?;
            div(a, 2, &|a| a.idiv(bl))?;
            div(a, 2, &|a| a.div(bl))?;
            // -2^31 / -1, -2^15 / -1, -2^7 / -1.
            a.mov(edx, 0x8000_0000u32)?;
            a.xor(eax, eax)?;
            a.mov(ebx, 0xFFFF_FFFFu32)?;
            div(a, 2, &|a| a.idiv(ebx))?;
            a.mov(edx, 0x8000u32)?;
            div(a, 3, &|a| a.idiv(bx))?;
            a.mov(eax, 0x8000u32)?;
            div(a, 2, &|a| a.idiv(bl))
        });
    });
    run_both(&mut a, &mut b);
    let faults = b.read32(RESULT);
    assert!(faults > 100, "#DE came {} times", faults);
}

#[test]
fn setcc_sees_the_flags_wherever_they_are() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            // Every condition, on flags in the register and in the CPU
            // (after a handler), into byte registers high and low and
            // memory, summed into EBP.
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x9E37_79B1u32 as i32)?;
            a.mov(ebx, ecx)?;
            a.shl(ebx, 20)?;
            macro_rules! set {
                ($m:ident, $k:expr) => {
                    match $k % 3 {
                        0 => a.$m(dl)?,
                        1 => a.$m(dh)?,
                        _ => a.$m(byte_ptr(DATA + $k))?,
                    }
                };
            }
            for k in 0..16u32 {
                if k % 4 == 0 {
                    a.cmp(eax, ebx)?;
                } else if k % 4 == 2 {
                    a.sub(ebx, eax)?;
                    a.pushfd()?;
                    a.popfd()?;
                }
                match k {
                    0 => set!(seto, k),
                    1 => set!(setno, k),
                    2 => set!(setb, k),
                    3 => set!(setae, k),
                    4 => set!(sete, k),
                    5 => set!(setne, k),
                    6 => set!(setbe, k),
                    7 => set!(seta, k),
                    8 => set!(sets, k),
                    9 => set!(setns, k),
                    10 => set!(setp, k),
                    11 => set!(setnp, k),
                    12 => set!(setl, k),
                    13 => set!(setge, k),
                    14 => set!(setle, k),
                    _ => set!(setg, k),
                }
                a.add(ebp, edx)?;
                a.rol(ebp, 3)?;
            }
            a.add(ebp, dword_ptr(DATA))
        });
    });
    run_both(&mut a, &mut b);
}

#[test]
fn cmovcc_sees_the_flags_wherever_they_are() {
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        with_timer(rig, |a| {
            // Every condition, on flags in the register and in the CPU
            // (after a handler), from a register or memory into a dword
            // or a word register, summed into EBP.
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x9E37_79B1u32 as i32)?;
            a.mov(ebx, ecx)?;
            a.shl(ebx, 20)?;
            a.mov(dword_ptr(DATA), eax)?;
            macro_rules! cmov {
                ($m:ident, $k:expr) => {
                    match $k % 4 {
                        0 => a.$m(edx, ebx)?,
                        1 => a.$m(edx, dword_ptr(DATA))?,
                        2 => a.$m(dx, bx)?,
                        _ => a.$m(dx, word_ptr(DATA + 2))?,
                    }
                };
            }
            for k in 0..16u32 {
                if k % 4 == 0 {
                    a.cmp(eax, ebx)?;
                } else if k % 4 == 2 {
                    a.sub(ebx, eax)?;
                    a.pushfd()?;
                    a.popfd()?;
                }
                a.mov(edx, ebp)?;
                match k {
                    0 => cmov!(cmovo, k),
                    1 => cmov!(cmovno, k),
                    2 => cmov!(cmovb, k),
                    3 => cmov!(cmovae, k),
                    4 => cmov!(cmove, k),
                    5 => cmov!(cmovne, k),
                    6 => cmov!(cmovbe, k),
                    7 => cmov!(cmova, k),
                    8 => cmov!(cmovs, k),
                    9 => cmov!(cmovns, k),
                    10 => cmov!(cmovp, k),
                    11 => cmov!(cmovnp, k),
                    12 => cmov!(cmovl, k),
                    13 => cmov!(cmovge, k),
                    14 => cmov!(cmovle, k),
                    _ => cmov!(cmovg, k),
                }
                a.add(ebp, edx)?;
                a.rol(ebp, 3)?;
            }
            Ok(())
        });
    });
    run_both(&mut a, &mut b);
}

#[test]
fn cmovcc_runs_in_translated_code() {
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        rig.write32(DATA, 0x1234_5678);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.mov(ecx, 100u32)?;
            a.xor(ebx, ebx)?;
            a.set_label(&mut again)?;
            a.mov(eax, ecx)?;
            a.test(ecx, 1)?;
            a.cmovz(eax, dword_ptr(DATA))?;
            a.cmovnz(bx, ax)?;
            a.add(ebx, eax)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn cmovcc_reads_its_memory_operand_where_it_doesnt_move() {
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        rig.record(GP);
        // A data segment of 256 bytes at 40000h.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.xor(eax, eax)?;
            a.mov(ebx, 1u32)?;
            a.cmovnz(ecx, dword_ptr(0xFE).fs())?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.recorded().0, b.cpu.ebx()), (GP as u32, 1));
}

#[test]
fn cmovcc_before_the_p6_faults_in_its_block() {
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::Pentium;
        rig.record(UD);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ebx, 1u32)?;
            a.cmove(eax, ecx)?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], b.cpu.ebx()), (UD as u32, CODE + 5, 1));
}

#[test]
fn shifts_by_cl_and_of_memory_are_the_interpreters() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            // CL, the loop count's low byte, takes every count: 0, and
            // those past a byte's and a word's width, which a 386 shifts
            // its own way.
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x9E37_79B1u32 as i32)?;
            a.mov(ebx, eax)?;
            a.ror(ebx, 7)?;
            a.mov(edx, ebx)?;
            a.not(edx)?;
            a.mov(dword_ptr(DATA), eax)?;
            a.mov(dword_ptr(DATA + 4), ebx)?;
            a.mov(dword_ptr(DATA + 8), edx)?;
            macro_rules! all {
                ($m:ident) => {
                    a.$m(eax, cl)?;
                    a.adc(ebp, eax)?;
                    a.$m(bx, cl)?;
                    a.$m(dl, cl)?;
                    a.$m(dh, cl)?;
                    a.pushfd()?;
                    a.pop(esi)?;
                    a.xor(ebp, esi)?;
                    a.$m(dword_ptr(DATA), cl)?;
                    a.$m(word_ptr(DATA + 4), cl)?;
                    a.$m(byte_ptr(DATA + 6), cl)?;
                    a.$m(dword_ptr(DATA + 8), 5)?;
                    a.$m(byte_ptr(DATA + 9), 1)?;
                    a.adc(ebp, ebx)?;
                    a.sbb(ebp, edx)?;
                };
            }
            all!(shl);
            all!(shr);
            all!(sar);
            all!(rol);
            all!(ror);
            a.shld(eax, ebx, cl)?;
            a.adc(ebp, eax)?;
            a.shrd(ebx, edx, cl)?;
            a.shld(si, bx, cl)?;
            a.shrd(word_ptr(DATA + 4), ax, cl)?;
            a.shld(dword_ptr(DATA), edx, cl)?;
            a.adc(ebp, esi)?;
            a.add(ebp, dword_ptr(DATA))?;
            a.add(ebp, dword_ptr(DATA + 4))?;
            a.add(ebp, dword_ptr(DATA + 8))?;
            a.add(ebp, ebx)?;
            a.add(ebp, edx)
        });
    });
    run_both(&mut a, &mut b);
}

#[test]
fn shifts_and_rotates_by_1_set_the_interpreters_flags() {
    // By 1 the host's OF is used: every shift and rotate of every width,
    // with all flags read (PUSHFD), then a 32-bit shift through a carry
    // chain as 16-bit code does it, its flags read by the next block.
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x9E37_79B1u32 as i32)?;
            a.mov(ebx, eax)?;
            a.ror(ebx, 9)?;
            a.mov(edx, ebx)?;
            a.not(edx)?;
            macro_rules! all {
                ($m:ident) => {
                    a.$m(eax, 1)?;
                    a.pushfd()?;
                    a.pop(esi)?;
                    a.xor(ebp, esi)?;
                    a.$m(bx, 1)?;
                    a.pushfd()?;
                    a.pop(esi)?;
                    a.add(ebp, esi)?;
                    a.$m(dh, 1)?;
                    a.pushfd()?;
                    a.pop(esi)?;
                    a.xor(ebp, esi)?;
                    a.$m(dl, 1)?;
                    a.adc(ebp, eax)?;
                    a.$m(byte_ptr(DATA + 9), 1)?;
                    a.pushfd()?;
                    a.pop(esi)?;
                    a.sub(ebp, esi)?;
                };
            }
            all!(shl);
            all!(shr);
            all!(rol);
            all!(ror);
            all!(rcl);
            all!(rcr);
            a.shl(ax, 1)?;
            a.rcl(dx, 1)?;
            a.rcl(bx, 1)?;
            a.adc(ebp, edx)?;
            a.add(ebp, ebx)?;
            a.add(ebp, eax)
        });
    });
    run_both(&mut a, &mut b);
}

#[test]
fn a_shift_by_a_cl_of_0_still_checks_its_operand_for_writing() {
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        // A read-only data segment.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, 0x90, 0x4));
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.xor(ecx, ecx)?;
            a.shl(dword_ptr(0x10), cl)?;
            a.mov(edx, 3u32)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, GP as u32);
    assert_ne!(b.cpu.edx(), 3);
}

/// IRQ 0's handler, which counts the interrupts in EDI.
fn timer_handler(rig: &mut Rig) {
    rig.handler(0x08, 0, |a| {
        a.push(eax)?;
        a.inc(edi)?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.pop(eax)?;
        a.iretd()
    });
}

/// Unmask IRQ 0, start the timer with a short period, and STI; EDI = 0 and
/// ECX = 3000 for the loop after it.
fn start_timer(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(al, 0xFE)?;
    a.out(0x21, al)?;
    a.mov(al, 0x34)?;
    a.out(0x43, al)?;
    a.mov(al, 0x61)?;
    a.out(0x40, al)?;
    a.mov(al, 0x00)?;
    a.out(0x40, al)?;
    a.xor(edi, edi)?;
    a.mov(ecx, 3000u32)?;
    a.sti()
}

/// A program with IRQ 0 firing often, running `body` in a loop.
fn with_timer(rig: &mut Rig, body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) {
    timer_handler(rig);
    let code = asm32(CODE, |a| {
        start_timer(a)?;
        let mut top = a.create_label();
        a.set_label(&mut top)?;
        body(a)?;
        a.dec(ecx)?;
        a.jnz(top)?;
        a.cli()?;
        a.hlt()
    });
    rig.load(CODE, &code);
}

#[test]
fn interrupts_wait_out_the_shadows_of_sti_and_mov_ss() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.cli()?;
            a.inc(esi)?;
            a.inc(esi)?;
            a.sti()?;
            a.inc(ebp)?;
            a.mov(ax, ss)?;
            a.mov(ss, ax)?;
            a.inc(ebp)?;
            a.pushfd()?;
            a.popfd()?;
            a.inc(ebp)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
}

/// How many times the recompiler's machine ran instructions of `mnemonic`
/// through their handler.
fn handled(rig: &Rig, mnemonic: iced_x86::Mnemonic) -> u64 {
    rig.cpu.dynrec.calls().map_or(0, |calls| calls.fallback[mnemonic as usize])
}

#[test]
fn lar_runs_in_translated_code() {
    // LAR of a code, data and system segment, of a call gate, and of
    // selectors it finds no descriptor for (null, an interrupt gate, one a
    // selector's RPL may not see, one past the GDT's limit), into 32-bit
    // and 16-bit registers, with the timer interrupting: ZF and the
    // destinations go into ESI, and CF must stay as STC set it.
    const TABLE: u32 = DATA;
    let selectors = [CODE32, DATA16, 0, TSS_SEL, FREE, FREE + 8, CODE32 | 3, 0x800];
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, gate_desc(CODE32, CODE, INT_GATE32, 0, 0));
        rig.set_gdt(FREE + 8, gate_desc(CODE32, CODE, CALL_GATE32, 3, 2));
        for (i, &sel) in selectors.iter().enumerate() {
            rig.write16(TABLE + 2 * i as u32, sel);
        }
        with_timer(rig, |a| {
            a.mov(eax, ecx)?;
            a.and(eax, 7)?;
            a.movzx(ebx, word_ptr(TABLE + eax * 2))?;
            a.mov(edx, 0x1234_5678u32)?;
            a.stc()?;
            a.lar(edx, ebx)?;
            a.setz(al)?;
            a.adc(esi, edx)?;
            a.movzx(eax, al)?;
            a.add(esi, eax)?;
            a.rol(esi, 3)?;
            a.mov(dx, 0x5555u32)?;
            a.lar(dx, bx)?;
            a.setz(al)?;
            a.add(esi, edx)?;
            a.add(esi, eax)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Lar), 0);
    }
}

#[test]
fn rdtsc_and_sfence_run_in_translated_code() {
    // RDTSC at several places of a block, with registers and flags before
    // and after it that it must keep, while the timer interrupts: at a
    // fixed speed, where it counts instructions, and at one that changes,
    // where it counts at the model's clock rate. With CR4.TSD its handler
    // runs it, which level 0 may.
    use rust_dos::timer::CpuSpeed;
    for (speed, tsd) in [
        (CpuSpeed::Fixed(3000), false),
        (CpuSpeed::Max, false),
        (CpuSpeed::Fixed(3000), true),
        (CpuSpeed::Max, true),
    ] {
        let (mut a, mut b) = twins(|rig| {
            rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
            rig.cpu.cr4 = if tsd { rust_dos::cpu::CR4_TSD } else { 0 };
            rig.cpu.set_tsc_speed(speed);
            // Past 32 bits soon, so EDX changes.
            rig.cpu.set_tsc(0xFFFF_FFFF - 5_000);
            with_timer(rig, |a| {
                a.rdtsc()?;
                a.add(esi, eax)?;
                a.adc(esi, edx)?;
                a.mov(ebx, eax)?;
                a.sfence()?;
                a.stc()?;
                a.rdtsc()?;
                // CF is still the STC's.
                a.adc(esi, edx)?;
                a.sub(eax, ebx)?;
                a.rol(esi, 3)?;
                a.xor(esi, eax)
            });
        });
        run_both(&mut a, &mut b);
        assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
        assert!(b.cpu.tsc() > 0xFFFF_FFFF, "{speed:?}: {:X}", b.cpu.tsc());
        if AVAILABLE {
            assert_eq!(handled(&b, iced_x86::Mnemonic::Sfence), 0);
            assert_eq!(handled(&b, iced_x86::Mnemonic::Rdtsc) > 0, tsd, "{speed:?}");
        }
    }
}

#[test]
fn rdtsc_and_sfence_fault_in_a_block_as_in_their_handlers() {
    // RDTSC at level 3 with CR4.TSD raises #GP(0) with the registers as
    // they were. A Pentium II has no SFENCE: #UD.
    use rust_dos::cpu::CpuModel;
    for (model, vector) in [(CpuModel::PentiumIII, GP), (CpuModel::PentiumII, UD)] {
        let (mut a, mut b) = twins(|rig| {
            rig.cpu.model = model;
            rig.record(vector);
            rig.cpu.cr4 = rust_dos::cpu::CR4_TSD;
            rig.ring3(|a| {
                a.mov(eax, 0x1111u32)?;
                a.mov(edx, 0x2222u32)?;
                a.inc(ebx)?;
                if model == CpuModel::PentiumIII {
                    a.sfence()?;
                    a.rdtsc()?;
                } else {
                    a.sfence()?;
                }
                a.mov(eax, 0x3333u32)?;
                a.hlt()
            });
            rig.load(CODE, &asm32(CODE, to_ring3));
        });
        run_both(&mut a, &mut b);
        assert_eq!(b.recorded().0, vector as u32);
        assert_eq!(b.recorded(), a.recorded());
    }
}

#[test]
fn xlat_runs_in_translated_code() {
    // XLAT through a table of 256 bytes at DATA with 32-bit addresses, and
    // with a 16-bit address size (67 D7), where BX + AL wraps at 64K and
    // EBX's top half doesn't count, with the timer interrupting: the bytes
    // add up in ESI, and AL's neighbours in EAX must stay as they were.
    let (mut a, mut b) = twins(|rig| {
        let table: Vec<u8> = (0..=255u8).map(|i| i.wrapping_mul(37) ^ 0x5A).collect();
        rig.load(DATA, &table);
        with_timer(rig, |a| {
            a.mov(eax, ecx)?;
            a.mov(ebx, DATA)?;
            a.xlatb()?;
            a.add(esi, eax)?;
            a.rol(esi, 3)?;
            a.lea(eax, ecx * 8 + 0x5600)?;
            a.mov(ebx, 0x1234_FFC0u32)?;
            a.db(&[0x67, 0xD7])?;
            a.add(esi, eax)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Xlatb), 0);
    }
}

#[test]
fn xlat_reads_through_its_segment_override_and_faults_past_the_limit() {
    // FS XLAT (64 D7) in a loop over a data segment of 256 bytes at 48000h
    // (DS's bytes at the same offsets are others), then one whose BX + AL
    // is past the limit: #GP, with EBX as the XLAT left it. The sum goes
    // in EDX, as the #GP handler uses ESI.
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x48000, 0xFF, DATA_R0, 0x4));
        let table: Vec<u8> = (0..=255u8).map(|i| i.wrapping_mul(37) ^ 0x5A).collect();
        rig.load(0x48000, &table);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            let mut top = a.create_label();
            a.xor(edx, edx)?;
            a.mov(ecx, 300u32)?;
            a.set_label(&mut top)?;
            a.mov(eax, ecx)?;
            a.mov(ebx, 0x10u32)?;
            a.and(eax, 0xEFu32)?;
            a.db(&[0x64, 0xD7])?;
            a.add(edx, eax)?;
            a.rol(edx, 3)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.mov(ebx, 0xF0u32)?;
            a.mov(eax, 0x10u32)?;
            a.db(&[0x64, 0xD7])?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.recorded().0, b.cpu.ebx(), b.cpu.eax()), (GP as u32, 0xF0, 0x10));
    let expected = (1..=300u32).rev().fold(0u32, |s, c| {
        let byte = ((c & 0xEF) as u8 + 0x10).wrapping_mul(37) ^ 0x5A;
        s.wrapping_add(byte as u32).rotate_left(3)
    });
    assert_eq!(b.cpu.edx(), expected);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Xlatb), 0);
    }
}

#[test]
fn stack_switches_run_in_translated_code() {
    // As DOS/4GW's thunks into 16-bit code: MOV SS to a 16-bit stack and
    // back (the block stops after each, as the stack's width changes), and
    // POP SS of the stack it is on, with the timer interrupting on either.
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.mov(ebp, esp)?;
            a.mov(bx, ss)?;
            a.mov(ax, DATA16 as u32)?;
            a.mov(ss, ax)?;
            a.mov(esp, 0x9000u32)?;
            a.push(ecx)?;
            a.push(ss)?;
            a.pop(ss)?;
            a.inc(edx)?;
            a.pop(eax)?;
            a.add(esi, eax)?;
            a.mov(ss, bx)?;
            a.mov(esp, ebp)?;
            a.add(esi, edx)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    assert_ne!(b.cpu.esi(), 0);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Pop), 0);
        // (But the rig's MOV from and to CR0, into protected mode.)
        assert_eq!(handled(&b, iced_x86::Mnemonic::Mov), 2);
    }
}

#[test]
fn a_stack_switch_that_faults_leaves_the_instructions_before_it_done() {
    // POP SS of a null selector: #GP(0) at the POP, after the PUSH before
    // it.
    let before = |a: &mut CodeAssembler| {
        a.mov(ebx, 1u32)?;
        a.push(0u32)
    };
    let faulting = CODE + 0x100 + asm32(CODE + 0x100, before).len() as u32;
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.load(CODE, &asm32(CODE, |a| a.jmp(CODE as u64 + 0x100)));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            before(a)?;
            a.pop(ss)?;
            a.mov(edx, 3u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], stack[1]), (GP as u32, 0, faulting));
    assert_eq!(b.cpu.ebx(), 1);
    assert_ne!(b.cpu.edx(), 3);
}

#[test]
fn code_traced_with_tf_takes_a_single_step_trap_after_every_instruction() {
    // A loop runs translated, then traced by a #DB handler that counts
    // the traps, as programs that decrypt themselves step by step do.
    let (mut a, mut b) = twins(|rig| {
        rig.handler(1, 0, |a| {
            a.inc(esi)?;
            a.iretd()
        });
        let code = asm32(CODE, |a| {
            a.xor(esi, esi)?;
            a.mov(edx, 2u32)?;
            let mut pass = a.create_label();
            a.set_label(&mut pass)?;
            a.mov(ecx, 50u32)?;
            let mut untraced = a.create_label();
            a.set_label(&mut untraced)?;
            a.inc(ebx)?;
            a.dec(ecx)?;
            a.jnz(untraced)?;
            // TF on: the trap comes after the MOV after the POPFD.
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x100)?;
            a.popfd()?;
            a.mov(ecx, 50u32)?;
            let mut traced = a.create_label();
            a.set_label(&mut traced)?;
            a.inc(ebx)?;
            a.dec(ecx)?;
            a.jnz(traced)?;
            // TF off: the POPFD that clears it still traps.
            a.pushfd()?;
            a.and(dword_ptr(esp), !0x100)?;
            a.popfd()?;
            a.dec(edx)?;
            a.jnz(pass)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    // Per pass: the MOV, 50 times around the loop, and PUSHFD, AND, POPFD.
    assert_eq!(b.cpu.esi(), 2 * (1 + 150 + 3));
}

#[test]
fn popf_at_ring_0_runs_in_translated_code() {
    // As Windows' VMM saves and restores the flags: the arithmetic flags,
    // DF, IOPL and IF through POPFD, and the low word through POPF.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(ecx, 100u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.stc()?;
            a.pushfd()?;
            a.clc()?;
            a.popfd()?;
            a.adc(ebx, 0)?;
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x3400)?;
            a.and(dword_ptr(esp), !0x200)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(eax)?;
            a.add(esi, eax)?;
            a.pushfd()?;
            a.and(dword_ptr(esp), !0x3401)?;
            a.or(dword_ptr(esp), 0x200)?;
            a.popfd()?;
            a.cmp(ebx, ecx)?;
            a.pushf()?;
            a.xor(word_ptr(esp), 0x8C5)?;
            a.popf()?;
            a.setb(dl)?;
            a.add(edi, edx)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.pushfd()?;
            a.pop(ebp)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 100);
    assert_eq!(b.cpu.ebp() & 0x3600, 0x0200, "IOPL 0 and IF set at the end");
    if AVAILABLE {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
    }
}

#[test]
fn popfd_that_sets_if_lets_a_waiting_interrupt_in_after_it() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.pushfd()?;
            a.and(dword_ptr(esp), !0x200)?;
            a.popfd()?;
            for _ in 0..20 {
                a.inc(esi)?;
            }
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x200)?;
            a.popfd()?;
            a.inc(ebp)?;
            a.add(ebx, ebp)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
}

#[test]
fn popf_at_ring_3_runs_in_translated_code() {
    // As a DOS extender's program under a DPMI host with IOPL 3 saves and
    // restores the flags (Aliens: A Comic Book Adventure's video player):
    // IF loads, IOPL stays 3 whatever the value has.
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x3000)?;
            a.popfd()?;
            to_ring3(a)
        });
        rig.load(CODE, &code);
        rig.ring3(|a| {
            a.xor(ebx, ebx)?;
            a.mov(ecx, 100u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.stc()?;
            a.pushfd()?;
            a.clc()?;
            a.popfd()?;
            a.adc(ebx, 0)?;
            a.pushfd()?;
            a.and(dword_ptr(esp), !0x3200)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(eax)?;
            a.add(esi, eax)?;
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x200)?;
            a.popfd()?;
            a.pushf()?;
            a.xor(word_ptr(esp), 0x8C5)?;
            a.popf()?;
            a.setb(dl)?;
            a.add(edi, edx)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.pushfd()?;
            a.pop(ebp)?;
            a.hlt()
        });
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 100);
    assert_eq!(b.cpu.ebp() & 0x3200, 0x3200, "IOPL 3 and IF set at the end");
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popfd), 0);
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popf), 0);
    }
}

#[test]
fn popfd_where_it_cant_load_if_or_iopl_keeps_them() {
    // At ring 3 with IOPL 0 or 2 (CPL > IOPL), IF and IOPL stay as they
    // were, in translated code.
    for iopl in [0, 2] {
        popfd_above_iopl(iopl);
    }
}

fn popfd_above_iopl(iopl: u32) {
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.pushfd()?;
            a.and(dword_ptr(esp), !0x3000)?;
            a.or(dword_ptr(esp), 0x200 | iopl << 12)?;
            a.popfd()?;
            to_ring3(a)
        });
        rig.load(CODE, &code);
        rig.ring3(|a| {
            a.mov(ecx, 50u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.pushfd()?;
            a.xor(dword_ptr(esp), 0x3201)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(eax)?;
            a.or(edi, eax)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        });
    });
    run_both(&mut a, &mut b);
    let kept = 0x0201 | iopl << 12;
    assert_eq!(b.cpu.edi() & 0x3201, kept, "IOPL {iopl}: IF and IOPL kept, CF loaded");
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popfd), 0);
    }
}

#[test]
fn popfd_that_flips_id_runs_as_its_handler() {
    // A POPFD that flips ID (CPUID's detection, on a Pentium) goes to the
    // handler, at ring 0 and at ring 3.
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::Pentium;
        rig.load(CODE, &asm32(CODE, |a| {
            a.pushfd()?;
            a.xor(dword_ptr(esp), 0x20_0000)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(esi)?;
            to_ring3(a)
        }));
        rig.ring3(|a| {
            a.pushfd()?;
            a.xor(dword_ptr(esp), 0x20_0000)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(edi)?;
            a.hlt()
        });
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esi() & 0x20_0000, 0x20_0000, "ID flipped at ring 0");
    assert_eq!(b.cpu.edi() & 0x20_0000, 0, "ID flipped back at ring 3");
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popfd), 2);
    }
}

#[test]
fn jumps_within_a_block_and_out_of_it_keep_the_counts() {
    // The block from LOOP goes on after its conditional jumps: one to a
    // later instruction in it (past two), every other time around, and one
    // out of it, to code that comes back to BACK. The timer interrupts the
    // loop all over it, and the interrupts read the counts.
    let (top, back, out) = (CODE + 0x100, CODE + 0x180, CODE + 0x800);
    let (mut a, mut b) = twins(|rig| {
        timer_handler(rig);
        rig.load(CODE, &asm32(CODE, |a| {
            start_timer(a)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            let mut skip = a.create_label();
            a.inc(esi)?;
            a.add(ebx, 1)?;
            a.test(esi, 1)?;
            a.jz(skip)?;
            a.add(ebp, esi)?;
            // (Run by its handler, with the registers in the CPU.)
            a.bsf(edx, esi)?;
            a.imul_3(edx, edx, 7)?;
            a.set_label(&mut skip)?;
            a.add(ebx, ebp)?;
            a.test(esi, 6)?;
            a.jnz(out as u64)?;
            a.sub(eax, 3)?;
            a.jmp(back as u64)
        }));
        rig.load(back, &asm32(back, |a| {
            a.xor(ebx, edx)?;
            a.add(eax, ebx)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.cli()?;
            a.hlt()
        }));
        rig.load(out, &asm32(out, |a| {
            a.add(eax, 5)?;
            a.jmp(back as u64)
        }));
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
}

#[test]
fn a_fault_after_a_jump_within_the_block_counts_what_ran() {
    // Every other time around, a jump in the block skips two of its
    // instructions; the load after them faults the 256th time (even).
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(DATA, 0xFFF, DATA_R0, 0x4));
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            let mut skip = a.create_label();
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.xor(ecx, ecx)?;
            a.xor(ebx, ebx)?;
            a.set_label(&mut top)?;
            a.inc(ecx)?;
            a.test(cl, 1)?;
            a.jz(skip)?;
            a.add(ebx, 3)?;
            a.add(ebx, ecx)?;
            a.set_label(&mut skip)?;
            a.mov(eax, ecx)?;
            a.shl(eax, 4)?;
            a.add(ebx, 1)?;
            a.mov(edx, dword_ptr(eax))?;
            a.add(esi, edx)?;
            a.cmp(ecx, 1000)?;
            a.jne(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, GP as u32);
    // 3 + i for odd i up to 255, and 1 for each i up to 256.
    assert_eq!(b.cpu.ebx(), 128 * 3 + 128 * 128 + 256);
}

#[test]
fn sti_at_the_end_of_a_full_block_holds_interrupts_for_one_instruction() {
    // The loop's first block is 64 instructions long and ends with STI
    // (IF was clear): the shadow covers the next instruction only, in the
    // block linked after it as anywhere.
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.cli()?;
            for _ in 0..62 {
                a.inc(esi)?;
            }
            a.sti()?;
            a.inc(ebp)?;
            a.add(ebx, ebp)
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
}

/// A DOS program (`T.COM`) on the interpreter and on the recompiler, from
/// directories of their own, run in lockstep to its end: in real mode, or
/// with `ems` in virtual-8086 mode under the built-in monitor. Returns the
/// two machines. They are boxed: a debug build on Windows makes copies of
/// a `Cpu` on the stack, and two of them by value overflow a test thread's
/// 2 MB.
fn com_in_lockstep(test: &str, code: &[u8], ems: bool) -> (Box<Cpu>, Box<Cpu>) {
    rust_dos::hosttime::fix(NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56));
    let machine = |name: &str, core: CoreMode| {
        let dir = std::path::Path::new("target/dynrec_tests").join(test).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("T.COM"), code).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.core = core;
        rust_dos::ems::set_enabled(&mut cpu.bus, ems);
        cpu.load_shell();
        cpu.pending_command = Some("T".to_string());
        cpu
    };
    let (mut a, mut b) = (machine("a", CoreMode::Normal), machine("b", CoreMode::Dynamic));
    lockstep_with(&mut a, &mut b, 400, 997, false, |_, _| {}).unwrap();
    (a, b)
}

#[test]
fn far_calls_returns_and_interrupts_in_real_mode_go_on_in_translated_code() {
    // A loop far-calls a function in the next 4 KB (as a segment of its
    // own) through a pointer, which calls INT 60h, a handler of the
    // program's, and returns; the timer, at a high rate, interrupts all of
    // it. Then the program ends and leaves the sum in the PSP's command
    // line.
    const FAR_AT: usize = 0xF00;
    const HANDLER: u32 = 0x0C00;
    const PTR: u64 = 0x0E00;
    let main = {
        let mut a = CodeAssembler::new(16).unwrap();
        let mut top = a.create_label();
        let mut done = a.create_label();
        a.mov(ax, cs).unwrap();
        a.add(ax, 0x100).unwrap();
        a.mov(word_ptr(PTR), 0).unwrap();
        a.mov(word_ptr(PTR + 2), ax).unwrap();
        a.xor(ax, ax).unwrap();
        a.mov(es, ax).unwrap();
        a.mov(word_ptr(0x180).es(), HANDLER).unwrap();
        a.mov(word_ptr(0x182).es(), cs).unwrap();
        // The timer at about 8 kHz.
        a.mov(al, 0x36).unwrap();
        a.out(0x43, al).unwrap();
        a.mov(al, 150).unwrap();
        a.out(0x40, al).unwrap();
        a.xor(al, al).unwrap();
        a.out(0x40, al).unwrap();
        a.xor(si, si).unwrap();
        a.xor(di, di).unwrap();
        a.mov(cx, 20000).unwrap();
        a.set_label(&mut top).unwrap();
        a.mov(bx, cx).unwrap();
        a.call(dword_ptr(PTR)).unwrap();
        a.add(si, ax).unwrap();
        a.loop_(top).unwrap();
        a.jmp(done).unwrap();
        a.set_label(&mut done).unwrap();
        a.mov(al, 0x36).unwrap();
        a.out(0x43, al).unwrap();
        a.xor(al, al).unwrap();
        a.out(0x40, al).unwrap();
        a.out(0x40, al).unwrap();
        a.mov(word_ptr(0x80), si).unwrap();
        a.mov(word_ptr(0x82), di).unwrap();
        a.mov(ax, 0x4C00).unwrap();
        a.int(0x21).unwrap();
        a.assemble(0x100).unwrap()
    };
    let far = {
        let mut a = CodeAssembler::new(16).unwrap();
        a.mov(ax, bx).unwrap();
        a.imul_3(ax, ax, 7).unwrap();
        a.int(0x60).unwrap();
        a.xor(ax, di).unwrap();
        a.retf().unwrap();
        a.assemble(0).unwrap()
    };
    let handler = {
        let mut a = CodeAssembler::new(16).unwrap();
        a.add(di, bx).unwrap();
        a.rol(di, 3).unwrap();
        a.iret().unwrap();
        a.assemble(HANDLER as u64).unwrap()
    };
    assert!(main.len() < HANDLER as usize - 0x100);
    let mut code = main;
    code.resize(HANDLER as usize - 0x100, 0x90);
    code.extend(&handler);
    code.resize(FAR_AT, 0x90);
    code.extend(&far);
    let (_, b) = com_in_lockstep("far", &code, false);
    let stats = b.dynrec.stats();
    if AVAILABLE {
        // Far transfers went on through the links, not the execution loop.
        assert!(stats.runs < 20000, "{:?}", stats);
    }
}

/// A COM program whose loop loads segment registers every way a real-mode
/// program does (MOV, POP, LES and LDS, MOV and POP SS) and makes far
/// calls, jumps and returns, with INT 60h and the timer interrupting it.
fn segment_loop_program() -> Vec<u8> {
    const FAR_AT: usize = 0xF00;
    const HANDLER: u32 = 0x0C00;
    const PTR: u64 = 0x0E00;
    const DPTR: u64 = 0x0E04;
    const JPTR: u64 = 0x0E08;
    let main = {
        let mut a = CodeAssembler::new(16).unwrap();
        let mut top = a.create_label();
        a.mov(ax, cs).unwrap();
        a.add(ax, 0x100).unwrap();
        a.mov(word_ptr(PTR), 0).unwrap();
        a.mov(word_ptr(PTR + 2), ax).unwrap();
        a.mov(word_ptr(JPTR), 0x80).unwrap();
        a.mov(word_ptr(JPTR + 2), ax).unwrap();
        a.add(ax, 0x100).unwrap();
        a.mov(word_ptr(DPTR), 0).unwrap();
        a.mov(word_ptr(DPTR + 2), ax).unwrap();
        a.xor(ax, ax).unwrap();
        a.mov(es, ax).unwrap();
        a.mov(word_ptr(0x180).es(), HANDLER).unwrap();
        a.mov(word_ptr(0x182).es(), cs).unwrap();
        // The timer at about 8 kHz.
        a.mov(al, 0x36).unwrap();
        a.out(0x43, al).unwrap();
        a.mov(al, 150).unwrap();
        a.out(0x40, al).unwrap();
        a.xor(al, al).unwrap();
        a.out(0x40, al).unwrap();
        a.xor(si, si).unwrap();
        a.xor(di, di).unwrap();
        a.mov(cx, 20000).unwrap();
        a.set_label(&mut top).unwrap();
        a.mov(bx, cx).unwrap();
        // ES and then DS on the data segment, and back.
        a.les(ax, dword_ptr(DPTR)).unwrap();
        a.add(word_ptr(0).es(), bx).unwrap();
        a.push(ds).unwrap();
        a.push(es).unwrap();
        a.pop(ds).unwrap();
        a.add(si, word_ptr(0)).unwrap();
        a.pop(ds).unwrap();
        a.lds(dx, dword_ptr(DPTR)).unwrap();
        a.mov(ax, cs).unwrap();
        a.mov(ds, ax).unwrap();
        // The same stack again, by MOV and POP.
        a.mov(ax, ss).unwrap();
        a.mov(ss, ax).unwrap();
        a.push(ss).unwrap();
        a.pop(ss).unwrap();
        a.call(dword_ptr(PTR)).unwrap();
        a.add(si, ax).unwrap();
        a.loop_(top).unwrap();
        a.mov(al, 0x36).unwrap();
        a.out(0x43, al).unwrap();
        a.xor(al, al).unwrap();
        a.out(0x40, al).unwrap();
        a.out(0x40, al).unwrap();
        a.mov(word_ptr(0x80), si).unwrap();
        a.mov(word_ptr(0x82), di).unwrap();
        a.mov(ax, 0x4C00).unwrap();
        a.int(0x21).unwrap();
        a.assemble(0x100).unwrap()
    };
    // The far function: INT 60h, then a far jump through a pointer to its
    // RETF.
    let far = {
        let mut a = CodeAssembler::new(16).unwrap();
        a.mov(ax, bx).unwrap();
        a.imul_3(ax, ax, 7).unwrap();
        a.int(0x60).unwrap();
        a.xor(ax, di).unwrap();
        a.jmp(dword_ptr(JPTR)).unwrap();
        let mut code = a.assemble(0).unwrap();
        code.resize(0x80, 0x90);
        let mut b = CodeAssembler::new(16).unwrap();
        b.inc(ax).unwrap();
        b.retf().unwrap();
        code.extend(b.assemble(0x80).unwrap());
        code
    };
    let handler = {
        let mut a = CodeAssembler::new(16).unwrap();
        a.add(di, bx).unwrap();
        a.rol(di, 3).unwrap();
        a.iret().unwrap();
        a.assemble(HANDLER as u64).unwrap()
    };
    assert!(main.len() < HANDLER as usize - 0x100);
    let mut code = main;
    code.resize(HANDLER as usize - 0x100, 0x90);
    code.extend(&handler);
    code.resize(FAR_AT, 0x90);
    code.extend(&far);
    // The data segment, 2 KB on.
    code.resize(0x2000 - 0x100 + 2, 0);
    code
}

#[test]
fn segment_loads_and_far_transfers_under_the_v86_monitor_run_in_translated_code() {
    // With EMS the program runs in virtual-8086 mode under the built-in
    // monitor, as under EMM386, and without in real mode. Its segment
    // loads and far transfers run in translated code in both, as the
    // interpreter runs them, without a call into Rust for each load.
    let code = segment_loop_program();
    for ems in [true, false] {
        let (_, b) = com_in_lockstep(if ems { "segs_v86" } else { "segs_real" }, &code, ems);
        assert_eq!(b.v86(), ems, "EMS {ems}");
        if !AVAILABLE {
            continue;
        }
        let stats = b.dynrec.stats();
        let calls = b.dynrec.calls().unwrap();
        assert_eq!(calls.load_seg, 0, "segment loads through jit_load_seg, EMS {ems}");
        use iced_x86::Mnemonic::*;
        for m in [Mov, Pop, Les, Lds, Call, Jmp, Retf] {
            let n = calls.fallback[m as usize];
            assert!(n < 100, "{n} {m:?} through their handlers, EMS {ems}");
        }
        // Far transfers went on through the links, not the execution loop.
        assert!(stats.runs < 20000, "EMS {ems}: {stats:?}");
    }
}

#[test]
fn segment_loads_in_big_real_mode_keep_the_limits_and_flatness() {
    // Back in real mode from protected mode, the data segments keep their
    // 4 GB limit ("big real mode", as HIMEM leaves them). A loop loads DS
    // with selectors 0 to 3000h in turn, making it flat (base 0) and not,
    // and reads and writes through it above 1 MB; then pops 0 into ES and
    // DS's selector after it, as Ultima VII's memory manager loads and
    // restores its segments around each copy. The loads run in
    // translated code, which goes on after them, not through their
    // handlers.
    const PM16: u32 = 0x8000;
    const REAL: u32 = 0x9000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.db(&[0xEA])?;
            a.dd(&[PM16])?;
            a.dw(&[CODE16])
        }));
        rig.load(PM16, &asm16(PM16, |a| {
            a.mov(eax, cr0)?;
            a.and(eax, 0xFFFF_FFFEu32 as i32)?;
            a.mov(cr0, eax)?;
            a.db(&[0xEA])?;
            a.dw(&[0, (REAL >> 4) as u16])
        }));
        rig.load(REAL, &asm16(0, |a| {
            let mut top = a.create_label();
            a.mov(cx, 3000)?;
            a.xor(si, si)?;
            a.set_label(&mut top)?;
            a.mov(ax, cx)?;
            a.and(ax, 3)?;
            a.shl(ax, 12)?;
            a.mov(ds, ax)?;
            a.mov(ebx, 0x20_0000u32)?;
            a.add(word_ptr(ebx), cx)?;
            a.mov(dx, ds)?;
            a.add(si, dx)?;
            a.add(si, word_ptr(ebx))?;
            a.push(ds)?;
            a.xor(dx, dx)?;
            a.push(dx)?;
            a.pop(es)?;
            a.add(di, word_ptr(ebx).es())?;
            a.pop(es)?;
            a.add(di, word_ptr(ebx).es())?;
            a.loop_(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_ne!(b.cpu.esi() & 0xFFFF, 0);
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap();
        use iced_x86::Mnemonic::*;
        for m in [Mov, Pop] {
            let n = calls.fallback[m as usize];
            assert!(n < 100, "{n} {m:?} through their handlers");
        }
    }
}

#[test]
fn far_transfers_after_a_load_in_big_real_mode_run_code_for_the_segments_as_they_are() {
    // In big real mode a loop loads DS with 0 and 1000h in turn, which
    // makes it flat and not, and after each load, in the same block,
    // calls an interrupt handler (INT, which runs through its handler) or
    // a far procedure (CALL FAR, which is translated) that add through
    // DS above 1 MB. Both go
    // on through the links a return takes, to blocks translated for DS
    // as it is after the load, not as it was when the block was entered.
    const PM16: u32 = 0x8000;
    const REAL: u32 = 0x9000;
    const FAR: u32 = 0xA000;
    const IVT_PTR: u32 = 0x5100;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.db(&[0xEA])?;
                a.dd(&[PM16])?;
                a.dw(&[CODE16])
            }),
        );
        rig.load(
            PM16,
            &asm16(PM16, |a| {
                a.mov(eax, cr0)?;
                a.and(eax, 0xFFFF_FFFEu32 as i32)?;
                a.mov(cr0, eax)?;
                a.db(&[0xEA])?;
                a.dw(&[0, (REAL >> 4) as u16])
            }),
        );
        rig.load(
            REAL,
            &asm16(0, |a| {
                let mut top = a.create_label();
                // The real-mode interrupt vectors at 0.
                a.xor(ax, ax)?;
                a.mov(ds, ax)?;
                a.lidt(ptr(IVT_PTR))?;
                a.mov(cx, 2000)?;
                a.xor(si, si)?;
                a.mov(ebx, 0x20_0000u32)?;
                a.set_label(&mut top)?;
                a.mov(ax, cx)?;
                a.and(ax, 1)?;
                a.shl(ax, 12)?;
                a.mov(ds, ax)?;
                a.int(0x60)?;
                a.xor(ax, 0x1000)?;
                a.mov(ds, ax)?;
                a.db(&[0x9A])?;
                a.dw(&[0, (FAR >> 4) as u16])?;
                a.xor(ax, 0x1000)?;
                a.mov(ds, ax)?;
                a.loop_(top)?;
                a.hlt()
            }),
        );
        rig.load(
            FAR,
            &asm16(0, |a| {
                a.add(word_ptr(ebx), cx)?;
                a.add(si, word_ptr(ebx))?;
                a.retf()
            }),
        );
        rig.load(
            FAR + 0x100,
            &asm16(0x100, |a| {
                a.add(word_ptr(ebx), si)?;
                a.iret()
            }),
        );
        rig.load(0x60 * 4, &[0x00, 0x01, (FAR >> 4) as u8, (FAR >> 12) as u8]);
        rig.load(IVT_PTR, &[0xFF, 0x03, 0, 0, 0, 0]);
    });
    run_both(&mut a, &mut b);
    assert_ne!(b.cpu.bus.read_16(0x21_0000), 0);
}

#[test]
fn far_calls_between_code_segments_in_protected_mode_go_on_in_translated_code() {
    // The loop calls a function in a code segment of its own (another
    // base and limit) and back, with the timer interrupting all of it.
    const FUNC: u32 = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0, 0x4));
        with_timer(rig, |a| {
            a.mov(ebx, ecx)?;
            a.db(&[0x9A])?;
            a.dd(&[FUNC & 0xFFF])?;
            a.dw(&[FREE])?;
            a.add(esi, eax)
        });
        rig.load(FUNC, &asm32(FUNC & 0xFFF, |a| {
            a.mov(eax, ebx)?;
            a.imul_3(eax, eax, 13)?;
            a.xor(eax, edi)?;
            a.retf()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        assert!(stats.runs < 3000, "{:?}", stats);
    }
}

/// RETFs in protected mode in a loop, to the same code segment (with bytes
/// released), into 16-bit code and back, then `tail`; #GP and #NP
/// recorded.
fn retf_twins(tail: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> (Rig, Rig) {
    const FUNC: u32 = CODE + 0x3000;
    twins(|rig| {
        rig.record(GP);
        rig.record(11);
        rig.set_gdt(FREE, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0, 0x0));
        rig.set_gdt(FREE + 8, seg_desc(0x40000, 0xFFFF, DATA_R0, 0x4));
        rig.set_gdt(FREE + 16, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0 & !0x80, 0x0));
        let (top, t1, t2, back3) = (CODE + 0x100, CODE + 0x1000, CODE + 0x1800, CODE + 0x2000);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ecx, 50u32)?;
            a.xor(esi, esi)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.mov(ebx, ecx)?;
            a.push(CODE32 as u32)?;
            a.push(t1)?;
            a.retf()
        }));
        rig.load(t1, &asm32(t1, |a| {
            a.push(0x5555u32)?;
            a.push(CODE32 as u32)?;
            a.push(t2)?;
            a.retf_1(4)
        }));
        rig.load(t2, &asm32(t2, |a| {
            a.push(FREE as u32)?;
            a.push(FUNC & 0xFFF)?;
            a.retf()
        }));
        rig.load(back3, &asm32(back3, |a| {
            a.add(esi, ebx)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            tail(a)?;
            a.mov(ebx, 0xDEADu32)?;
            a.hlt()
        }));
        // 16-bit code: O32 PUSH CODE32, O32 PUSH back3, O32 RETF.
        let mut f = vec![0x66, 0x68];
        f.extend_from_slice(&(CODE32 as u32).to_le_bytes());
        f.extend_from_slice(&[0x66, 0x68]);
        f.extend_from_slice(&back3.to_le_bytes());
        f.extend_from_slice(&[0x66, 0xCB]);
        rig.load(FUNC, &f);
    })
}

#[test]
fn retf_in_protected_mode_runs_as_its_handler() {
    let (mut a, mut b) = retf_twins(|_| Ok(()));
    run_both(&mut a, &mut b);
    assert_eq!((b.cpu.esi(), b.cpu.ebx()), ((1..=50).sum::<u32>(), 0xDEAD));
    // A data segment (#GP), a segment not present (#NP), an offset past the
    // limit (#GP(0)).
    for (sel, offset, vector) in [(FREE + 8, 0, GP), (FREE + 16, 0, 11), (FREE, 0x5000, GP)] {
        let (mut a, mut b) = retf_twins(move |a| {
            a.mov(ebx, 1u32)?;
            a.push(sel as u32)?;
            a.push(offset)?;
            a.retf()?;
            a.mov(ebx, 2u32)
        });
        run_both(&mut a, &mut b);
        assert_eq!((b.recorded().0, b.cpu.ebx()), (vector as u32, 1));
    }
    // To ring 3: its handler's.
    let (mut a, mut b) = retf_twins(|a| {
        a.push(DATA32_R3 as u32)?;
        a.push(STACK3_TOP)?;
        a.push(CODE32_R3 as u32)?;
        a.push(RING3)?;
        a.retf()
    });
    a.ring3(|a| {
        a.mov(ebx, 7u32)?;
        a.hlt()
    });
    b.ring3(|a| {
        a.mov(ebx, 7u32)?;
        a.hlt()
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.cpu.ebx(), b.cpu.cpl), (7, 3));
}

/// Far CALLs in protected mode in a loop: direct and through memory to a
/// 32-bit function, and into 16-bit code, then `tail`; #GP and #NP
/// recorded.
fn far_call_twins(tail: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> (Rig, Rig) {
    const FUNC: u32 = CODE + 0x3000;
    const FUNC32: u32 = CODE + 0x2800;
    twins(|rig| {
        rig.record(GP);
        rig.record(11);
        rig.set_gdt(FREE, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0, 0x0));
        rig.set_gdt(FREE + 8, seg_desc(0x40000, 0xFFFF, DATA_R0, 0x4));
        rig.set_gdt(FREE + 16, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0 & !0x80, 0x0));
        rig.set_gdt(FREE + 24, gate_desc(CODE32, FUNC32, CALL_GATE32, 0, 0));
        rig.write32(DATA + 0x100, FUNC32);
        rig.write32(DATA + 0x104, CODE32 as u32);
        rig.load(FUNC32, &asm32(FUNC32, |a| {
            a.add(edi, ebx)?;
            a.retf()
        }));
        // 16-bit: ADD DI, 3 and O32 RETF.
        rig.load(FUNC, &[0x83, 0xC7, 0x03, 0x66, 0xCB]);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            a.mov(ecx, 40u32)?;
            a.xor(edi, edi)?;
            a.set_label(&mut top)?;
            a.mov(ebx, ecx)?;
            a.db(&[0x9A])?;
            a.dd(&[FUNC32])?;
            a.dw(&[CODE32])?;
            a.call(fword_ptr(DATA + 0x100))?;
            a.db(&[0x9A])?;
            a.dd(&[FUNC & 0xFFF])?;
            a.dw(&[FREE])?;
            a.dec(ecx)?;
            a.jnz(top)?;
            tail(a)?;
            a.mov(ebx, 0xDEADu32)?;
            a.hlt()
        }));
    })
}

#[test]
fn far_calls_in_protected_mode_run_as_their_handler() {
    let (mut a, mut b) = far_call_twins(|_| Ok(()));
    run_both(&mut a, &mut b);
    assert_eq!((b.cpu.edi(), b.cpu.ebx()), (2 * (1..=40).sum::<u32>() + 3 * 40, 0xDEAD));
    // A data segment (#GP), a segment not present (#NP), an offset past the
    // limit (#GP(0)), and through a call gate (its handler's).
    for (sel, offset, vector) in [(FREE + 8, 0, GP as u32), (FREE + 16, 0, 11), (FREE, 0x5000, GP as u32), (FREE + 24, 0, 0)] {
        let (mut a, mut b) = far_call_twins(move |a| {
            a.mov(ebx, 1u32)?;
            a.db(&[0x9A])?;
            a.dd(&[offset])?;
            a.dw(&[sel])?;
            a.mov(ebx, 2u32)
        });
        run_both(&mut a, &mut b);
        if vector != 0 {
            assert_eq!((b.recorded().0, b.cpu.ebx()), (vector, 1));
        } else {
            assert_eq!(b.cpu.ebx(), 0xDEAD);
        }
    }
}

#[test]
fn far_calls_into_16_bit_code_that_loads_es_go_on_in_the_blocks_for_them() {
    // The loop calls a function in a 16-bit code segment, which leaves ES
    // not flat every other time, and back, with the timer interrupting:
    // each far transfer changes the code size, some the segments too.
    const FUNC: u32 = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(FUNC & !0xFFF, 0x1FFF, CODE_R0, 0x0));
        rig.set_gdt(FREE + 8, seg_desc(0x40000, 0xFFFF, DATA_R0, 0x4));
        with_timer(rig, |a| {
            a.mov(ebx, ecx)?;
            a.db(&[0x9A])?;
            a.dd(&[FUNC & 0xFFF])?;
            a.dw(&[FREE])?;
            a.add(esi, eax)?;
            // ES: ADD [100h], ESI
            a.db(&[0x26])?;
            a.add(dword_ptr(0x100), esi)?;
            let mut keep = a.create_label();
            a.test(ecx, 2)?;
            a.jz(keep)?;
            a.mov(dx, DATA32 as u32)?;
            a.mov(es, dx)?;
            a.set_label(&mut keep)?;
            Ok(())
        });
        rig.load(FUNC, &asm16(FUNC & 0xFFF, |a| {
            let (mut skip, mut sum) = (a.create_label(), a.create_label());
            a.mov(ax, bx)?;
            a.imul_3(ax, ax, 13)?;
            a.xor(ax, di)?;
            // A loop: its block is linked to in the page, from code whose
            // size the engine went on with.
            a.mov(dx, 3u32)?;
            a.set_label(&mut sum)?;
            a.add(ax, dx)?;
            a.dec(dx)?;
            a.jnz(sum)?;
            a.test(cx, 1)?;
            a.jz(skip)?;
            a.mov(dx, (FREE + 8) as u32)?;
            a.mov(es, dx)?;
            a.set_label(&mut skip)?;
            // O32 RETF
            a.db(&[0x66, 0xCB])
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        // (The far transfers went on through the return links, to the
        // blocks of the mode they went to.)
        assert!(stats.exits[15] == 0 && stats.return_misses < 100, "{:?}", stats);
    }
}

/// Where `segment_load_twins` puts its loop, at offset 0 of a segment in
/// 16-bit code.
const LOOP_AT: u32 = CODE + 0x1000;

/// How `segment_load_twins`' loop runs: in a flat 32-bit code segment, in a
/// 16-bit one, or in real mode with segments of 4 GB ("big real mode").
#[derive(Clone, Copy, PartialEq)]
enum LoopIn {
    Code32,
    Code16,
    BigReal,
}

/// How `segment_load_twins`' function leaves: by a near return, by a jump
/// through a register, or by a far return to the same code segment.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LeaveBy {
    Ret,
    Jump,
    FarRet,
}

/// A loop that loads ES with `outer`, then calls a function that loads it
/// with `inner` and `outer` in turn, and leaves by `leave`. Where it goes
/// on, code adds through ES, and so does the code that it jumps to from
/// there. #GP is recorded.
///
/// The function's block is entered with `outer` in ES. So the links it
/// leaves through are made to blocks for both, at one EIP.
fn segment_load_twins(how: LoopIn, leave: LeaveBy, outer: u16, inner: u16) -> (Rig, Rig) {
    const PM16: u32 = 0x8000;
    // From the loop's start.
    const FUNC: u32 = 0x100;
    const ODD: u32 = 0x200;
    const EVEN: u32 = 0x300;
    const NEXT: u32 = 0x400;
    let add = |a: &mut CodeAssembler, at: u64| -> Result<(), IcedError> {
        // ES: ADD [at], ECX and ES: ADD ESI, [at]
        a.db(&[0x26])?;
        a.add(dword_ptr(at), ecx)?;
        a.db(&[0x26])?;
        a.add(esi, dword_ptr(at))
    };
    twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(LOOP_AT, 0xFFFF, CODE_R0, 0));
        rig.set_gdt(BASED, seg_desc(DATA, 0xFFFF, DATA_R0, 0x4));
        rig.set_gdt(BIG_BASED, seg_desc(DATA, 0xFFFFF, DATA_R0, G32));
        rig.set_gdt(SHORT, seg_desc(0, 0xFF, DATA_R0, 0x4));
        rig.set_gdt(READ_ONLY, seg_desc(0, 0xFFFFF, DATA_R0 & !2, G32));
        let (far, offset) = match how {
            LoopIn::Code32 => (CODE32, LOOP_AT),
            LoopIn::Code16 => (FREE, 0),
            LoopIn::BigReal => (CODE16, PM16),
        };
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebx, ebx)?;
                a.xor(esi, esi)?;
                a.mov(ecx, 400u32)?;
                a.db(&[0xEA])?;
                a.dd(&[offset])?;
                a.dw(&[far])
            }),
        );
        rig.load(
            PM16,
            &asm16(PM16, |a| {
                a.mov(eax, cr0)?;
                a.and(eax, 0xFFFF_FFFEu32 as i32)?;
                a.mov(cr0, eax)?;
                a.db(&[0xEA])?;
                a.dw(&[0, (LOOP_AT >> 4) as u16])
            }),
        );
        let org = if how == LoopIn::Code32 { LOOP_AT } else { 0 };
        let mut part = |at: u32, code: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
            let bytes = match how {
                LoopIn::Code32 => asm32(org + at, code),
                _ => asm16(org + at, code),
            };
            rig.load(LOOP_AT + at, &bytes);
        };
        let to = |at: u32| (org + at) as u64;
        part(0, &|a| {
            let mut load = a.create_label();
            a.mov(eax, outer as u32)?;
            a.mov(es, ax)?;
            a.mov(edx, inner as u32)?;
            a.test(bl, 1)?;
            a.jz(load)?;
            a.mov(edx, outer as u32)?;
            a.set_label(&mut load)?;
            if leave == LeaveBy::FarRet {
                // CS, above the near call's return address.
                a.push(cs)?;
            }
            a.call(to(FUNC))?;
            add(a, 0x100)?;
            // EBX counts from 0: ODD with `inner`, EVEN with `outer`, EVEN
            // with `inner`, ODD with `outer`. So the jump to EVEN is linked
            // with `outer` in ES.
            a.lea(eax, dword_ptr(ebx + 1))?;
            a.test(al, 2)?;
            a.jz(to(ODD))?;
            a.jmp(to(EVEN))
        });
        part(FUNC, &|a| {
            a.mov(es, dx)?;
            match leave {
                LeaveBy::Ret => a.ret(),
                LeaveBy::FarRet => a.retf(),
                // (Its width is the code's.)
                LeaveBy::Jump if how == LoopIn::Code32 => {
                    a.pop(eax)?;
                    a.jmp(eax)
                }
                LeaveBy::Jump => {
                    a.pop(ax)?;
                    a.jmp(ax)
                }
            }
        });
        for at in [ODD, EVEN] {
            part(at, &|a| {
                add(a, at as u64)?;
                a.jmp(to(NEXT))
            });
        }
        part(NEXT, &|a| {
            a.inc(ebx)?;
            a.dec(ecx)?;
            a.jnz(to(0))?;
            a.hlt()
        });
    })
}

/// Selectors of `segment_load_twins`: a base and 64 KB, a base and 4 GB,
/// 256 bytes at 0, and 4 GB at 0 that may only be read.
const BASED: u16 = FREE + 8;
const BIG_BASED: u16 = FREE + 16;
const SHORT: u16 = FREE + 24;
const READ_ONLY: u16 = FREE + 32;

/// Run `segment_load_twins` for each pair of ES before the function and in
/// it, leaving in each way, and check the machine with `check`. A failure
/// names every case that went wrong.
fn segment_loads_agree(how: LoopIn, pairs: &[(u16, u16)], check: impl Fn(&Rig) -> bool) {
    let mut wrong = Vec::new();
    for &(outer, inner) in pairs {
        for leave in [LeaveBy::Ret, LeaveBy::Jump, LeaveBy::FarRet] {
            let (mut a, mut b) = segment_load_twins(how, leave, outer, inner);
            let ran = lockstep_with(&mut a.cpu, &mut b.cpu, 2000, 997, true, |_, _| {});
            let stats = b.cpu.dynrec.stats();
            // (The returns go on through links, to blocks of both modes.)
            let linked = !AVAILABLE || stats.runs > 0 && stats.return_misses < 100;
            let why = match ran {
                Err(e) => e,
                Ok(_) if !halted(&a.cpu) || !check(&a) => "the program went wrong".to_string(),
                Ok(_) if !linked => format!("not through links: {stats:?}"),
                Ok(_) => continue,
            };
            wrong.push(format!("ES {outer:X}, then {inner:X}, {leave:?}: {why}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether code reached by `segment_load_twins`' jumps added behind `DATA`.
fn added_behind_the_base(rig: &Rig) -> bool {
    [0x100, 0x200, 0x300]
        .iter()
        .all(|at| rig.cpu.bus.read_32(DATA as usize + at) != 0)
}

#[test]
fn a_return_after_a_load_of_a_segment_with_a_base_adds_the_base() {
    // The block for a flat ES leaves the base out.
    let pairs = [(BASED, DATA32), (BIG_BASED, DATA32)];
    segment_loads_agree(LoopIn::Code32, &pairs, added_behind_the_base);
}

#[test]
fn code_after_a_return_with_a_flat_segment_isnt_taken_for_one_with_a_base() {
    // The function is entered with a flat ES. The block for an ES with a
    // base would do for a flat one, but the jumps it leaves by must not be
    // linked to blocks for a flat ES, which it takes with the base too.
    let pairs = [(DATA32, BASED), (DATA32, BIG_BASED)];
    segment_loads_agree(LoopIn::Code32, &pairs, added_behind_the_base);
}

#[test]
fn a_return_after_a_load_of_a_short_or_read_only_segment_checks_it() {
    // The blocks for a flat ES, and for one with a base and 4 GB, leave
    // out the limit and the rights. The one for a base and 64 KB leaves
    // out the rights.
    let pairs = [
        (SHORT, DATA32),
        (SHORT, BIG_BASED),
        (READ_ONLY, DATA32),
        (READ_ONLY, BASED),
    ];
    segment_loads_agree(LoopIn::Code32, &pairs, |rig| rig.recorded().0 == GP as u32);
}

#[test]
fn a_return_after_a_segment_load_in_16_bit_code_adds_the_base() {
    let pairs = [(BASED, DATA32), (DATA32, BASED)];
    segment_loads_agree(LoopIn::Code16, &pairs, added_behind_the_base);
}

#[test]
fn a_return_after_a_segment_load_in_big_real_mode_adds_the_base() {
    // (ES with 0 is flat there.)
    const SEGMENT: u16 = (DATA >> 4) as u16;
    segment_loads_agree(
        LoopIn::BigReal,
        &[(SEGMENT, 0), (0, SEGMENT)],
        added_behind_the_base,
    );
}

#[test]
fn bit_tests_set_cf_and_of_as_the_interpreter_does() {
    // BT, BTS, BTR and BTC of registers and memory, by registers and
    // immediates, 16 and 32 bits wide, with every bit offset (and past
    // the operand's width): the flags after each go into a checksum.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            let flags = |a: &mut CodeAssembler| -> Result<(), IcedError> {
                a.pushfd()?;
                a.pop(edx)?;
                a.and(edx, 0x8D5)?;
                a.add(edi, edx)?;
                a.rol(edi, 5)
            };
            a.mov(ecx, 300u32)?;
            a.mov(esi, 0x8001_7F35u32)?;
            a.mov(dword_ptr(DATA), 0x4000_C001u32)?;
            a.set_label(&mut top)?;
            a.bt(esi, ecx)?;
            flags(a)?;
            a.bts(esi, ecx)?;
            flags(a)?;
            a.btr(si, cx)?;
            flags(a)?;
            a.btc(esi, 31)?;
            flags(a)?;
            a.bt(si, 14)?;
            flags(a)?;
            a.bts(dword_ptr(DATA), 7)?;
            flags(a)?;
            a.btr(word_ptr(DATA), 15)?;
            flags(a)?;
            a.btc(dword_ptr(DATA), 30)?;
            flags(a)?;
            a.add(esi, ecx)?;
            a.ror(esi, 3)?;
            a.add(dword_ptr(DATA), esi)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.edi(), b.cpu.edi());
}

#[test]
fn bit_tests_of_memory_by_registers_and_bit_scans_run_in_translated_code() {
    // BT, BTS, BTR and BTC of memory by a register, whose signed offset
    // picks a dword or word before or after the operand, 32 and 16 bits
    // wide, and BT of [BX] with a 16-bit address size (67 0F A3 17),
    // where BX and the offset wrap at 64K; then BSF and BSR of registers
    // and memory, with sources of 0 among them, which leave the
    // destination as it was. The flags and results go into a checksum.
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut top = a.create_label();
                let flags = |a: &mut CodeAssembler| -> Result<(), IcedError> {
                    a.pushfd()?;
                    a.pop(edx)?;
                    a.and(edx, 0x8D5)?;
                    a.add(edi, edx)?;
                    a.rol(edi, 5)
                };
                a.mov(ecx, 300u32)?;
                a.mov(esi, 0x8001_7F35u32)?;
                a.mov(ebx, DATA + 0x40)?;
                a.set_label(&mut top)?;
                // Offsets from -150 to 149.
                a.lea(edx, ecx - 150)?;
                a.bt(dword_ptr(ebx), edx)?;
                flags(a)?;
                a.bts(dword_ptr(ebx), edx)?;
                flags(a)?;
                a.btc(dword_ptr(ebx + 4), edx)?;
                flags(a)?;
                a.btr(dword_ptr(ebx + ecx), edx)?;
                flags(a)?;
                a.bts(word_ptr(ebx + 2), dx)?;
                flags(a)?;
                a.btc(word_ptr(ebx), dx)?;
                flags(a)?;
                a.push(ebx)?;
                a.mov(ebx, 0x1234_0010u32)?;
                a.db(&[0x67, 0x0F, 0xA3, 0x17])?;
                flags(a)?;
                a.pop(ebx)?;
                a.mov(eax, ecx)?;
                a.bsf(eax, esi)?;
                flags(a)?;
                a.add(edi, eax)?;
                a.bsr(ax, si)?;
                flags(a)?;
                a.add(edi, eax)?;
                a.bsf(eax, dword_ptr(ebx + ecx))?;
                flags(a)?;
                a.add(edi, eax)?;
                a.bsr(eax, dword_ptr(ebx - 8))?;
                flags(a)?;
                a.add(edi, eax)?;
                a.mov(edx, esi)?;
                a.and(edx, 0x0F00_0000u32)?;
                a.bsr(eax, edx)?;
                flags(a)?;
                a.add(edi, eax)?;
                a.bsf(dx, dx)?;
                flags(a)?;
                a.add(edi, edx)?;
                a.add(esi, ecx)?;
                a.ror(esi, 3)?;
                a.add(dword_ptr(ebx), esi)?;
                a.dec(ecx)?;
                a.jnz(top)?;
                a.hlt()
            }),
        );
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.edi(), b.cpu.edi());
    if AVAILABLE {
        use iced_x86::Mnemonic::{Bsf, Bsr, Bt, Btc, Btr, Bts};
        for m in [Bt, Bts, Btr, Btc, Bsf, Bsr] {
            assert_eq!(handled(&b, m), 0, "{m:?}");
        }
    }
}

#[test]
fn a_bit_test_of_memory_by_a_register_faults_at_the_dword_its_offset_picks() {
    // BTS [EBX],EDX with EBX 10h below the missing page 55000h and EDX
    // 160: the dword the offset picks is 20 bytes on, at 55004h, which is
    // where the page fault is reported, as a write. The dword at EBX stays.
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        rig.write32(0x54FF0, 0x1234_5678);
        rig.record(PF);
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let body = asm32(CODE + 0x100, |a| {
            a.mov(ebx, 0x54FF0u32)?;
            a.mov(edx, 160u32)?;
            a.bts(dword_ptr(ebx), edx)?;
            a.mov(esi, 9u32)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &body);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0]), (PF as u32, 2), "a write to a page not present");
    assert_eq!(stack[1], CODE + 0x100 + 10, "EIP of the BTS");
    assert_eq!(b.cpu.cr2, 0x55004);
    assert_ne!(b.cpu.esi(), 9);
    assert_eq!(b.read32(0x54FF0), 0x1234_5678);
}

#[test]
fn xadd_of_registers_and_memory_runs_in_translated_code() {
    // XADD of registers of each size, of AH and AL and of one register with
    // itself (the sum stays), then of memory: with LOCK, a word and a byte
    // at a scaled index, through FS (based at 1000h), and with a 16-bit
    // address, [BX+6000h]. The flags and results go into a checksum.
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(0x1000, 0xF_FFFF, DATA_R0, G32));
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            let flags = |a: &mut CodeAssembler| -> Result<(), IcedError> {
                a.pushfd()?;
                a.pop(edx)?;
                a.and(edx, 0x8D5)?;
                a.add(edi, edx)?;
                a.rol(edi, 5)
            };
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.mov(ecx, 300u32)?;
            a.mov(esi, 0x8001_7F35u32)?;
            a.mov(ebx, DATA + 0x40)?;
            a.set_label(&mut top)?;
            a.imul_3(eax, ecx, 0x9E37_79B1u32 as i32)?;
            a.mov(edx, esi)?;
            a.xadd(edx, eax)?;
            flags(a)?;
            a.add(esi, edx)?;
            a.mov(edx, esi)?;
            a.xadd(ax, dx)?;
            flags(a)?;
            a.xadd(ah, al)?;
            flags(a)?;
            a.mov(edx, esi)?;
            a.xadd(dl, dh)?;
            flags(a)?;
            a.add(esi, edx)?;
            a.xadd(eax, eax)?;
            flags(a)?;
            a.lock().xadd(dword_ptr(ebx), esi)?;
            flags(a)?;
            a.xadd(word_ptr(ebx + ecx * 2), ax)?;
            flags(a)?;
            a.xadd(byte_ptr(ebx + ecx + 1), ah)?;
            flags(a)?;
            // XADD FS:[EBX+8], EAX.
            a.db(&[0x64, 0x0F, 0xC1, 0x43, 0x08])?;
            flags(a)?;
            // XADD [BX+6000h], EAX.
            a.db(&[0x67, 0x0F, 0xC1, 0x87, 0x00, 0x60])?;
            flags(a)?;
            a.add(edi, eax)?;
            a.add(edi, esi)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.edi(), b.cpu.edi());
    assert_eq!(a.read32(DATA + 0x40), b.read32(DATA + 0x40));
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Xadd), 0);
    }
}

#[test]
fn xadd_into_a_missing_page_faults_with_its_register_as_it_was() {
    // LOCK XADD [EBX],EDX with EBX in the missing page 55000h: #PF for a
    // write, EDX and the flags not changed.
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        rig.handler(PF, 0, |a| {
            a.mov(dword_ptr(RESULT + 0x40), edx)?;
            a.pushfd()?;
            a.pop(dword_ptr(RESULT + 0x44))?;
            record_code(a, PF)
        });
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.jmp(CODE as u64 + 0x100)
        });
        rig.load(CODE, &code);
        let body = asm32(CODE + 0x100, |a| {
            a.mov(ebx, 0x55010u32)?;
            a.mov(edx, 0x1234_5678u32)?;
            a.xor(eax, eax)?;
            a.lock().xadd(dword_ptr(ebx), edx)?;
            a.mov(edx, 9u32)?;
            a.hlt()
        });
        rig.load(CODE + 0x100, &body);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0]), (PF as u32, 2), "a write to a page not present");
    assert_eq!(stack[1], CODE + 0x100 + 12, "EIP of the XADD");
    assert_eq!(b.cpu.cr2, 0x55010);
    assert_eq!(b.read32(RESULT + 0x40), 0x1234_5678);
    assert_eq!(b.read32(RESULT + 0x44) & 0x8D5, 0x44, "ZF and PF of the XOR");
}

/// Virtual-8086 code at 3000:0000 that pushes the flags after an ADD,
/// 500 times, then enters ring 0 through INT 40h; entered with IOPL
/// `iopl`. Returns the recompiler's machine.
fn pushf_in_v86(iopl: u32) -> Rig {
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.handler(0x40, 3, |a| record_code(a, 0x40));
        rig.load(0x30000, &asm16(0x30000, |a| {
            let mut top = a.create_label();
            a.mov(cx, 500)?;
            a.set_label(&mut top)?;
            a.add(bx, cx)?;
            a.pushf()?;
            a.pop(dx)?;
            a.add(si, dx)?;
            a.loop_(top)?;
            a.int(0x40)
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            for v in [0u32, 0, 0, 0, 0x2000, 0xFFFE, 0x0002_0002 | iopl << 12, 0x3000, 0] {
                a.push(v)?;
            }
            a.iretd()
        }));
    });
    run_both(&mut a, &mut b);
    b
}

#[test]
fn pushf_in_virtual_8086_mode_faults_below_iopl_3() {
    let b = pushf_in_v86(3);
    assert_eq!(b.recorded().0, 0x40);
    assert_ne!(b.cpu.esi() & 0xFFFF, 0);
    let b = pushf_in_v86(0);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[2]), (GP as u32, 0x3000));
}

#[test]
fn popf_in_virtual_8086_mode_at_iopl_3_runs_in_translated_code() {
    // POPF and POPFD in virtual-8086 code with IOPL 3, 300 times, then
    // INT 40h into ring 0. They load IF and the arithmetic flags; IOPL
    // stays 3 and VM stays set (POPFD never loads it), so the code goes on
    // in virtual-8086 mode. SI and EBP gather what each kept.
    let (mut a, mut b) = twins(|rig| {
        rig.handler(0x40, 3, |a| record_code(a, 0x40));
        rig.load(0x30000, &asm16(0x30000, |a| {
            let mut top = a.create_label();
            a.mov(cx, 300)?;
            a.mov(si, 0xFFFF)?;
            a.mov(ebp, 0xFFFF_FFFFu32)?;
            a.set_label(&mut top)?;
            a.pushf()?;
            a.pop(dx)?;
            a.xor(dx, 0x3201)?;
            a.push(dx)?;
            a.popf()?;
            a.pushf()?;
            a.pop(ax)?;
            a.and(si, ax)?;
            a.pushfd()?;
            a.pop(edx)?;
            a.xor(edx, 0x0002_3001)?;
            a.push(edx)?;
            a.popfd()?;
            a.pushfd()?;
            a.pop(eax)?;
            a.and(ebp, eax)?;
            a.loop_(top)?;
            a.int(0x40)
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            for v in [0u32, 0, 0, 0, 0x2000, 0xFFFE, 0x0002_3002, 0x3000, 0] {
                a.push(v)?;
            }
            a.iretd()
        }));
    });
    run_both(&mut a, &mut b);
    // PUSHFD stores VM as 0; the INT 40h frame has the flags as they are.
    let (vector, stack) = b.recorded();
    assert_eq!(vector, 0x40);
    assert_eq!(stack[2] & 0x2_0000, 0x2_0000, "VM stays");
    assert_eq!(b.cpu.esi() & 0x3000, 0x3000, "IOPL stays 3 after POPF");
    assert_eq!(b.cpu.ebp() & 0x3000, 0x3000, "IOPL stays 3 after POPFD");
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popf), 0);
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popfd), 0);
    }
}

#[test]
fn stack_switches_in_virtual_8086_mode_run_in_translated_code() {
    // MOV SS and POP SS in virtual-8086 code, which loads SS as real mode
    // does, in the translated code itself, 200 times, then INT 40h into
    // ring 0.
    let (mut a, mut b) = twins(|rig| {
        rig.handler(0x40, 3, |a| record_code(a, 0x40));
        rig.load(0x30000, &asm16(0x30000, |a| {
            let mut top = a.create_label();
            a.mov(cx, 200)?;
            a.set_label(&mut top)?;
            a.mov(ax, ss)?;
            a.mov(bx, 0x4000)?;
            a.mov(ss, bx)?;
            a.mov(sp, 0x1000)?;
            a.push(cx)?;
            a.push(ss)?;
            a.pop(ss)?;
            a.pop(dx)?;
            a.add(bp, dx)?;
            a.mov(ss, ax)?;
            a.mov(sp, 0xFFFE)?;
            a.loop_(top)?;
            a.int(0x40)
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            for v in [0u32, 0, 0, 0, 0x2000, 0xFFFE, 0x0002_3002, 0x3000, 0] {
                a.push(v)?;
            }
            a.iretd()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, 0x40);
    assert_eq!(b.cpu.ebp() & 0xFFFF, (1..=200u32).sum::<u32>() & 0xFFFF);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Pop), 0);
        // The loop's 800 loads of SS; the rig's protected-mode code loads
        // a few segments through `jit_load_seg`.
        let calls = b.cpu.dynrec.calls().unwrap().load_seg;
        assert!(calls < 50, "{calls} through jit_load_seg");
    }
}

#[test]
fn port_io_that_lets_an_interrupt_through_stops_the_block_after_it() {
    // Blocks go on past IN, OUT and STI where they change nothing the
    // execution loop checks. Here the loop masks IRQ 0 and unmasks it in
    // the middle of a block, and reads the mask, in turn: once IRQ 0 is
    // waiting, the unmasking OUT lets it in before the next instruction,
    // as the interpreter does, and the IN in its shadow changes nothing.
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            a.mov(al, 0xFF)?;
            a.out(0x21, al)?;
            a.inc(esi)?;
            a.inc(esi)?;
            a.mov(al, 0xFE)?;
            a.out(0x21, al)?;
            a.mov(ebx, edi)?;
            a.in_(al, 0x21)?;
            a.add(ebp, ebx)
        });
    });
    let stats = run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        // Going back to the execution loop at every IN and OUT would take
        // over 9000 runs.
        assert!(stats.runs < 2000, "{:?}", stats);
    }
}

#[test]
fn timer_reads_and_reprogramming_between_blocks_keep_the_time() {
    let (mut a, mut b) = twins(|rig| {
        with_timer(rig, |a| {
            // Latch and read the count, and add it up.
            a.mov(al, 0x00)?;
            a.out(0x43, al)?;
            a.in_(al, 0x40)?;
            a.movzx(edx, al)?;
            a.in_(al, 0x40)?;
            a.add(esi, edx)?;
            a.imul_3(ebx, esi, 3)?;
            a.xor(ebx, ecx)
        });
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.esi(), b.cpu.esi());
}

#[test]
fn a_full_code_memory_starts_over() {
    let (mut a, mut b) = twins(|rig| {
        // Many little blocks: a chain of 400 jumps, twice around.
        let mut code = Vec::new();
        for i in 0..400u32 {
            let at = CODE + 0x100 + i * 16;
            let next = if i == 399 { CODE + 0x100 + 400 * 16 } else { at + 16 };
            let mut block = asm32(at, |a| {
                a.inc(esi)?;
                a.jmp(next as u64)
            });
            block.resize(16, 0x90);
            code.extend(block);
        }
        code.extend(asm32(CODE + 0x100 + 400 * 16, |a| {
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 0x100)?;
            a.hlt()
        }));
        rig.load(CODE + 0x100, &code);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ecx, 2u32)?;
            a.jmp(CODE as u64 + 0x100)
        }));
    });
    b.cpu.dynrec.set_code_size(16 << 10);
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esi(), 800);
    if AVAILABLE {
        assert!(stats.flushes > 0, "{:?}", stats);
    }
}

#[test]
fn the_shell_starts_over_in_real_mode_after_a_protected_mode_program() {
    let mut rig = Rig::new();
    rig.load(CODE, &asm32(CODE, |a| a.hlt()));
    rig.enter_pm();
    assert!(rig.cpu.pm_latched);
    rig.cpu.load_shell();
    assert!(!rig.cpu.pm_latched, "`cycles` treats what runs next as a real-mode program");
}

#[test]
fn auto_runs_real_mode_programs_on_the_recompiler() {
    const REAL: u32 = 0x9000;
    let run = |core| {
        let mut rig = Rig::new();
        rig.cpu.core = core;
        rig.load(REAL, &asm16(0, |a| {
            let mut top = a.create_label();
            a.xor(ax, ax)?;
            a.mov(cx, 1000)?;
            a.set_label(&mut top)?;
            a.add(ax, cx)?;
            a.loop_(top)?;
            a.hlt()
        }));
        rig.cpu.set_cs((REAL >> 4) as u16);
        rig.cpu.set_ip(0);
        assert!(!rig.cpu.pe());
        rig.run_batched_to_halt();
        assert_eq!(rig.cpu.ax(), (500_500 % 65_536) as u16);
        rig.cpu.dynrec.stats().executed
    };
    assert_eq!(run(CoreMode::Normal), 0);
    assert_eq!(run(CoreMode::Auto) > 0, rust_dos::dynrec::usable());
}

#[test]
fn changing_a_linked_block_unlinks_it() {
    // Two passes of a loop whose blocks link to each other; between them
    // the code rewrites the ADD's immediate in the block the jump leads
    // to, 1 then 16: EBX = 5 + 80.
    let b_at = CODE + 0x80;
    let (mut a, mut b) = twins(|rig| {
        let head = asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(esi, 2u32)?;
            a.mov(ecx, 5u32)?;
            a.inc(edx)?;
            a.jmp(b_at as u64)
        });
        rig.load(CODE, &head);
        // The loop's top: the INC EDX (at 12 = 2 + 5 + 5).
        let top = CODE + 12;
        let body = asm32(b_at, |a| {
            a.db(&[0x83, 0xC3, 0x01])?; // add ebx, 1
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.mov(byte_ptr(b_at as u64 + 2), 0x10)?;
            a.mov(ecx, 5u32)?;
            a.dec(esi)?;
            a.jnz(top as u64)?;
            a.hlt()
        });
        rig.load(b_at, &body);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 85);
    if AVAILABLE {
        assert!(stats.stale > 0, "{:?}", stats);
    }
}

/// Code that writes CL into every byte of the immediates of `add ebx,
/// imm32` and `add edx, imm32` at `at`, and makes the second a SUB where
/// CL is odd: each change of CL changes five bytes in a row, which the
/// engine takes for new code (more than `POKE_BYTES`).
fn rewrite_immediates(a: &mut CodeAssembler, at: u32) -> Result<(), IcedError> {
    a.movzx(eax, cl)?;
    a.imul_3(eax, eax, 0x0101_0101)?;
    a.mov(dword_ptr(at as u64 + 2), eax)?;
    a.mov(dword_ptr(at as u64 + 8), eax)?;
    // ModRM C2h (ADD EDX) or EAh (SUB EDX).
    a.mov(eax, ecx)?;
    a.and(eax, 1)?;
    a.imul_3(eax, eax, 0x28)?;
    a.add(eax, 0xC2)?;
    a.mov(byte_ptr(at as u64 + 7), al)
}

/// What EBX sums to after `add ebx, imm32` with CL in every byte of the
/// immediate, for CL of `count` down to 1.
fn replicated_sum(count: u32) -> u32 {
    (1..=count).fold(0u32, |sum, i| sum.wrapping_add((i & 0xFF).wrapping_mul(0x0101_0101)))
}

#[test]
fn a_block_translated_again_takes_the_place_of_the_one_it_replaces() {
    // A loop that rewrites two immediates in the block it jumps to on each
    // of its 1000 passes: 1000 translations of that block, in room for far
    // fewer.
    let b_at = CODE + 0x80;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            rewrite_immediates(a, b_at)?;
            a.jmp(b_at as u64)
        }));
        rig.load(b_at, &asm32(b_at, |a| {
            a.db(&[0x81, 0xC3, 0, 0, 0, 0])?; // add ebx, imm32
            a.db(&[0x81, 0xC2, 0, 0, 0, 0])?; // add edx, imm32
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    // (The translations that live at once took nearly all of the 16 KB
    // this test gave them, and outgrew it once memory operands got their
    // device handle inline. 1000 of them still need far more than 24 KB.)
    b.cpu.dynrec.set_code_size(24 << 10);
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), replicated_sum(1000));
    if AVAILABLE {
        assert!(stats.stale >= 900, "{:?}", stats);
        assert_eq!(stats.flushes, 0, "{:?}", stats);
    }
}

#[test]
fn a_return_linked_to_one_place_after_another_leaves_none_behind() {
    // A function in another page returns to two places in turn, 500 times
    // each, so its return is linked to each in turn; and the loop rewrites
    // the function's immediates on every pass, so its block is translated
    // again every time. Neither the links made before nor the blocks
    // thrown away may stay in the backlinks of the places.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            a.db(&[0x81, 0xC3, 0, 0, 0, 0])?; // add ebx, imm32
            a.db(&[0x81, 0xC2, 0, 0, 0, 0])?; // add edx, imm32
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(ecx, 500u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            rewrite_immediates(a, f)?;
            a.call(f as u64)?;
            a.call(f as u64)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), replicated_sum(500).wrapping_mul(2));
    if AVAILABLE {
        assert!(stats.stale >= 450, "{:?}", stats);
        // At most six links from each block: none left from before.
        assert!(stats.links <= 6 * stats.live_blocks, "{:?}", stats);
    }
}

#[test]
fn a_function_returning_to_two_places_in_turn_goes_back_to_each_through_its_links() {
    // A function in another page called from two places in a loop, 1000
    // times each: its return is linked to both, so the translated code
    // runs the loop without the execution loop.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            a.add(ebx, eax)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(eax, 1u32)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.call(f as u64)?;
            a.inc(eax)?;
            a.call(f as u64)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), (1..=1000u32).map(|i| 2 * i + 1).sum::<u32>());
    if AVAILABLE {
        assert!(stats.runs < 200, "the returns went through the execution loop: {:?}", stats);
    }
}

#[test]
fn a_function_returning_to_many_places_goes_back_through_the_engines_table() {
    // A function in another page called from twelve places in a loop, 500
    // times each: more places than its return has links, so it goes back
    // to them through the engine's table of places (`Return`), without the
    // execution loop. The instruction at the sixth place is rewritten on
    // every pass, an ADD and an IMUL in turn (too many bytes for a poke),
    // so the block there is translated again each time, to another place
    // in the code memory: its place in the table must go with it.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    // The instruction after the sixth call: after the stores (40 bytes),
    // five calls and INCs (6 bytes each) and the call (5).
    let at = top + 40 + 5 * 6 + 5;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            a.add(ebx, eax)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(edx, 1u32)?;
            a.mov(eax, 1u32)?;
            a.mov(ecx, 500u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            // movzx esi, cl; imul esi, esi, 01010101h; mov [at + 2], esi
            a.db(&[0x0F, 0xB6, 0xF1, 0x69, 0xF6, 1, 1, 1, 1, 0x89, 0x35])?;
            a.db(&(at + 2).to_le_bytes())?;
            // movzx edi, cl; and edi, 1; imul edi, edi, 0FE8h;
            // add edi, 0C281h: 81 C2 (add edx) or 69 D2 (imul edx, edx)
            a.db(&[0x0F, 0xB6, 0xF9, 0x83, 0xE7, 0x01, 0x69, 0xFF, 0xE8, 0x0F, 0, 0, 0x81, 0xC7, 0x81, 0xC2, 0, 0])?;
            // mov [at], di
            a.db(&[0x66, 0x89, 0x3D])?;
            a.db(&at.to_le_bytes())?;
            for k in 0..12 {
                a.call(f as u64)?;
                if k == 5 {
                    a.db(&[0x81, 0xC2, 0, 0, 0, 0])?; // add edx, imm32
                }
                a.db(&[0x40])?; // inc eax
            }
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), (1..=6000u32).sum::<u32>());
    let product = (1..=500u32).rev().fold(1u32, |sum, i| {
        let v = (i & 0xFF).wrapping_mul(0x0101_0101);
        if i & 1 != 0 { sum.wrapping_mul(v) } else { sum.wrapping_add(v) }
    });
    assert_eq!(b.cpu.edx(), product);
    if AVAILABLE {
        assert!(stats.stale >= 450, "{:?}", stats);
        assert!(stats.runs < 2500, "the returns went through the execution loop: {:?}", stats);
    }
}

#[test]
fn two_places_that_share_an_entry_of_the_engines_table_are_each_returned_to() {
    // A function in another page returns to `a_at` once and to `b_at` twice
    // on each of 500 passes. The two are 4000h apart, so they share an entry
    // in the engine's table of places (`Return`) and take it from each other.
    // The instruction at `b_at` is rewritten on every pass, an ADD and an
    // IMUL in turn, so its block is translated again: the entry must not
    // lead the second return there to the code thrown away.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    // After the stores (40 bytes) and the call (5).
    let a_at = top + 40 + 5;
    let b_at = a_at + 0x4000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            a.add(ebx, eax)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.mov(edx, 1u32)?;
            a.mov(eax, 1u32)?;
            a.mov(ecx, 500u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            // movzx esi, cl; imul esi, esi, 01010101h; mov [b_at + 2], esi
            a.db(&[0x0F, 0xB6, 0xF1, 0x69, 0xF6, 1, 1, 1, 1, 0x89, 0x35])?;
            a.db(&(b_at + 2).to_le_bytes())?;
            // movzx edi, cl; and edi, 1; imul edi, edi, 0FE8h;
            // add edi, 0C281h: 81 C2 (add edx) or 69 D2 (imul edx, edx)
            a.db(&[0x0F, 0xB6, 0xF9, 0x83, 0xE7, 0x01, 0x69, 0xFF, 0xE8, 0x0F, 0, 0])?;
            a.db(&[0x81, 0xC7, 0x81, 0xC2, 0, 0])?;
            // mov [b_at], di
            a.db(&[0x66, 0x89, 0x3D])?;
            a.db(&b_at.to_le_bytes())?;
            a.call(f as u64)?;
            a.inc(eax)?;
            a.mov(ebp, 2u32)?;
            a.jmp(b_at as u64 - 5)
        }));
        rig.load(b_at - 5, &asm32(b_at - 5, |a| {
            a.call(f as u64)?;
            a.db(&[0x81, 0xC2, 0, 0, 0, 0])?; // add edx, imm32
            a.inc(eax)?;
            a.dec(ebp)?;
            a.jnz(b_at as u64 - 5)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), (1..=1500u32).sum::<u32>());
    if AVAILABLE {
        assert!(stats.stale >= 450, "{:?}", stats);
    }
}

#[test]
fn indirect_calls_are_translated_and_linked_to_where_they_go() {
    // A loop that calls two functions in another page in turn through a
    // table of pointers, and one of them through a register, 1000 times:
    // each call's link leads to the functions it went to.
    let f = CODE + 0x1000;
    let g = CODE + 0x1010;
    let table = CODE + 0x800;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            a.add(ebx, 1)?;
            a.ret()
        }));
        rig.load(g, &asm32(g, |a| {
            a.add(ebx, 100)?;
            a.ret()
        }));
        rig.write32(table, f);
        rig.write32(table + 4, g);
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.xor(esi, esi)?;
            a.mov(edx, g)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.call(dword_ptr(esi * 4 + table))?;
            a.xor(esi, 1)?;
            a.call(edx)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 500 + 500 * 100 + 1000 * 100);
    if AVAILABLE {
        assert!(stats.runs < 200, "the calls went through the execution loop: {:?}", stats);
    }
}

#[test]
fn indirect_jumps_are_translated_and_linked_to_where_they_go() {
    // A loop that jumps through a table of three places in another page,
    // in turn, and from each back through a register, 1000 times; one
    // jump is past the CS limit at the end: #GP, with the instructions
    // before it done.
    let cases = CODE + 0x1000;
    let table = CODE + 0x800;
    let top = CODE + 0x40;
    let back = CODE + 0x80;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..3u32 {
            let at = cases + 0x10 * k;
            rig.load(at, &asm32(at, |a| {
                a.add(ebx, 1 << (8 * k))?;
                a.jmp(edx)
            }));
            rig.write32(table + 4 * k, at);
        }
        rig.write32(table + 12, 0xFFFF_0000);
        rig.record(13);
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.xor(esi, esi)?;
            a.mov(edx, back)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.jmp(dword_ptr(esi * 4 + table))
        }));
        rig.load(back, &asm32(back, |a| {
            let mut next = a.create_label();
            a.inc(esi)?;
            a.cmp(esi, 3)?;
            a.jne(next)?;
            a.xor(esi, esi)?;
            a.set_label(&mut next)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.mov(esi, 3u32)?;
            a.mov(ebp, 7u32)?;
            a.jmp(dword_ptr(esi * 4 + table))
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 334 + (333 << 8) + (333 << 16));
    let (vector, _) = b.recorded();
    assert_eq!(vector, 13);
    assert_eq!(b.cpu.ebp(), 7);
    if AVAILABLE {
        assert!(stats.runs < 200, "the jumps went through the execution loop: {:?}", stats);
    }
}

#[test]
fn rep_movs_and_stos_of_a_few_elements_run_as_translated_loops() {
    // REP MOVS and STOS of each size with counts of 0 to 17 (the last more
    // than a translated loop does, which the handler runs), overlapping
    // moves, MOVS and STOS without REP, going down (DF set), and with
    // 16-bit addressing wrapping around at 64 KB, 100 times over.
    let (mut a, mut b) = twins(|rig| {
        let bytes: Vec<u8> = (0..0x800u32).map(|i| (i * 7 + 3) as u8).collect();
        rig.load(DATA, &bytes);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            let mut inner = a.create_label();
            a.xor(ebx, ebx)?;
            a.mov(ebp, 100u32)?;
            a.set_label(&mut top)?;
            a.xor(edx, edx)?;
            a.set_label(&mut inner)?;
            a.mov(esi, DATA + 0x100)?;
            a.mov(edi, DATA + 0x2000)?;
            a.mov(ecx, edx)?;
            a.rep().movsb()?;
            a.mov(esi, DATA + 0x100)?;
            a.mov(edi, DATA + 0x3001)?;
            a.mov(ecx, edx)?;
            a.rep().movsd()?;
            a.mov(ecx, edx)?;
            a.rep().movsw()?;
            // Each byte onto the next.
            a.mov(esi, DATA + 0x400)?;
            a.lea(edi, dword_ptr(esi + 1))?;
            a.mov(ecx, edx)?;
            a.rep().movsb()?;
            a.mov(edi, DATA + 0x5000)?;
            a.imul_3(eax, edx, 0x0101_0101)?;
            a.mov(ecx, edx)?;
            a.rep().stosw()?;
            a.mov(ecx, edx)?;
            a.rep().stosd()?;
            a.mov(ecx, edx)?;
            a.rep().stosb()?;
            a.movsd()?;
            a.stosb()?;
            a.movsb()?;
            a.add(ebx, esi)?;
            a.add(ebx, edi)?;
            a.add(ebx, ecx)?;
            a.inc(edx)?;
            a.cmp(edx, 18)?;
            a.jb(inner)?;
            // Going down.
            a.std()?;
            a.mov(esi, DATA + 0x10F)?;
            a.mov(edi, DATA + 0x600F)?;
            a.mov(ecx, 5u32)?;
            a.rep().movsb()?;
            a.movsw()?;
            a.stosb()?;
            a.cld()?;
            // 16-bit addressing: ADDR16 REP MOVSB, REP STOSW.
            a.mov(esi, 0x1234_FFFAu32)?;
            a.mov(edi, 0x5678_FFFCu32)?;
            a.mov(ecx, 0xABCD_0009u32)?;
            a.db(&[0x67, 0xF3, 0xA4])?;
            a.mov(edi, 0xFFFBu32)?;
            a.mov(ecx, 3u32)?;
            a.db(&[0x67, 0xF3, 0x66, 0xAB])?;
            a.add(ebx, esi)?;
            a.add(ebx, edi)?;
            a.dec(ebp)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // The first bytes moved, and the first byte over and over.
    assert_eq!(b.read32(DATA + 0x2000), a.read32(DATA + 0x100));
    assert_eq!(b.read32(DATA + 0x400), u32::from_le_bytes([b.read32(DATA + 0x400) as u8; 4]));
}

#[test]
fn repe_and_repne_cmps_and_scas_of_a_few_elements_run_as_translated_loops() {
    // REPE and REPNE CMPS and SCAS of each size with counts of 0 to 16,
    // over two buffers that differ in every fifth byte, from 16 places:
    // each loop ends where the count runs out or where ZF says. CMPS and
    // SCAS without REP, a REPE CMPSB of 0 right after DAA (whose handler
    // leaves the flags in the CPU), REPE CMPSB going down (DF set), and
    // with 16-bit addressing wrapping around at 64 KB. The flags after
    // each, and the indexes, go into a checksum, 100 times over. Then a
    // REPNE SCASB from an ECX of FFFFFFFFh for the zero 219 bytes on (a C
    // runtime's strlen), which the handler runs.
    let (mut a, mut b) = twins(|rig| {
        let bytes: Vec<u8> = (0..0x800u32).map(|i| (i * 7 + 3) as u8).collect();
        let other: Vec<u8> =
            bytes.iter().enumerate().map(|(i, &x)| if i % 5 == 4 { x ^ 1 } else { x }).collect();
        rig.load(DATA, &bytes);
        rig.load(DATA + 0x1000, &other);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            let mut inner = a.create_label();
            // The flags and indexes into EBX.
            let sum = |a: &mut CodeAssembler| -> Result<(), IcedError> {
                a.pushfd()?;
                a.pop(eax)?;
                a.add(ebx, eax)?;
                a.add(ebx, esi)?;
                a.add(ebx, edi)?;
                a.add(ebx, ecx)?;
                a.rol(ebx, 1)
            };
            // ESI and EDI at the same place of the two buffers.
            let at = |a: &mut CodeAssembler| -> Result<(), IcedError> {
                a.mov(esi, ebp)?;
                a.and(esi, 15)?;
                a.lea(edi, dword_ptr(esi + (DATA + 0x1100)))?;
                a.add(esi, DATA + 0x100)?;
                a.mov(ecx, edx)
            };
            a.xor(ebx, ebx)?;
            a.mov(ebp, 100u32)?;
            a.set_label(&mut top)?;
            a.xor(edx, edx)?;
            a.set_label(&mut inner)?;
            at(a)?;
            a.repe().cmpsb()?;
            sum(a)?;
            at(a)?;
            a.repe().cmpsw()?;
            sum(a)?;
            at(a)?;
            a.repe().cmpsd()?;
            sum(a)?;
            at(a)?;
            a.repne().cmpsb()?;
            sum(a)?;
            at(a)?;
            a.repne().cmpsd()?;
            sum(a)?;
            at(a)?;
            a.repne().cmpsw()?;
            sum(a)?;
            // SCAS for the byte, word and dword at ESI's place.
            at(a)?;
            a.mov(eax, dword_ptr(esi))?;
            a.mov(edi, DATA + 0x100)?;
            a.repne().scasb()?;
            sum(a)?;
            at(a)?;
            a.mov(eax, dword_ptr(esi))?;
            a.mov(edi, DATA + 0x100)?;
            a.repne().scasw()?;
            sum(a)?;
            at(a)?;
            a.mov(eax, dword_ptr(DATA + 0x100))?;
            a.mov(edi, DATA + 0x100)?;
            a.repe().scasd()?;
            sum(a)?;
            at(a)?;
            a.mov(eax, dword_ptr(esi))?;
            a.repe().scasb()?;
            sum(a)?;
            at(a)?;
            a.mov(eax, dword_ptr(esi))?;
            a.repe().scasw()?;
            sum(a)?;
            at(a)?;
            a.mov(eax, dword_ptr(esi))?;
            a.mov(edi, DATA + 0x100)?;
            a.repne().scasd()?;
            sum(a)?;
            at(a)?;
            a.cmpsb()?;
            sum(a)?;
            a.scasd()?;
            sum(a)?;
            // A count of 0 right after DAA, which the handler runs: the
            // flags it left in the CPU stay.
            a.mov(eax, edx)?;
            a.daa()?;
            a.mov(ecx, 0u32)?;
            a.repe().cmpsb()?;
            sum(a)?;
            a.inc(edx)?;
            a.cmp(edx, 17)?;
            a.jb(inner)?;
            // Going down.
            a.std()?;
            a.mov(esi, DATA + 0x10F)?;
            a.mov(edi, DATA + 0x110F)?;
            a.mov(ecx, 5u32)?;
            a.repe().cmpsb()?;
            sum(a)?;
            a.cld()?;
            // 16-bit addressing: ADDR16 REPE CMPSB and REPNE SCASW.
            a.mov(esi, 0x1234_FFFAu32)?;
            a.mov(edi, 0x5678_FFFCu32)?;
            a.mov(ecx, 0xABCD_0009u32)?;
            a.db(&[0x67, 0xF3, 0xA6])?;
            sum(a)?;
            a.mov(edi, 0xFFFBu32)?;
            a.mov(ecx, 3u32)?;
            a.db(&[0x67, 0xF2, 0x66, 0xAF])?;
            sum(a)?;
            // strlen.
            a.mov(edi, DATA + 0x600)?;
            a.xor(eax, eax)?;
            a.mov(ecx, 0xFFFF_FFFFu32)?;
            a.repne().scasb()?;
            sum(a)?;
            a.dec(ebp)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.ebx(), b.cpu.ebx());
    if AVAILABLE {
        use iced_x86::Mnemonic::{Cmpsb, Cmpsd, Cmpsw, Scasd, Scasw};
        for m in [Cmpsb, Cmpsw, Cmpsd, Scasw, Scasd] {
            assert_eq!(handled(&b, m), 0, "{m:?}");
        }
        // Only the strlen's, once a time round.
        assert_eq!(handled(&b, iced_x86::Mnemonic::Scasb), 100);
    }
}

#[test]
fn a_translated_repe_cmps_into_a_missing_page_faults_with_the_last_comparisons_flags() {
    // REPE CMPSD of 8 equal dwords, the second string from 54FF0h with page
    // 55000h not present: #PF in the fifth iteration, with ECX, ESI and
    // EDI past the four before it and ZF set by the fourth comparison
    // (clear before the instruction).
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        record_indexes(rig, PF);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.mov(esi, 0x53000u32)?;
            a.mov(edi, 0x54FF0u32)?;
            a.mov(ecx, 8u32)?;
            a.or(eax, 1)?;
            a.repe().cmpsd()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, PF as u32);
    assert_eq!(b.cpu.cr2, 0x55000);
    assert_eq!(recorded_indexes(&b), (4, 0x53010, 0x55000));
    // EFLAGS after the error code, EIP and CS.
    assert_eq!(stack[3] & 0x40, 0x40, "ZF");
    if AVAILABLE {
        // The fault came from the translated loop: the handler never ran.
        assert_eq!(handled(&b, iced_x86::Mnemonic::Cmpsd), 0);
    }
}

/// A handler for `vector` that keeps ECX, ESI and EDI at RESULT + 40h, 44h
/// and 48h, then records it (`Rig::record`).
fn record_indexes(rig: &mut Rig, vector: u8) {
    rig.handler(vector, 0, |a| {
        a.mov(dword_ptr(RESULT + 0x40), ecx)?;
        a.mov(dword_ptr(RESULT + 0x44), esi)?;
        a.mov(dword_ptr(RESULT + 0x48), edi)?;
        record_code(a, vector)
    });
}

/// ECX, ESI and EDI as `record_indexes` kept them.
fn recorded_indexes(rig: &Rig) -> (u32, u32, u32) {
    (rig.read32(RESULT + 0x40), rig.read32(RESULT + 0x44), rig.read32(RESULT + 0x48))
}

#[test]
fn a_translated_rep_stos_past_the_segment_limit_faults_where_it_is_reached() {
    // REP STOSD of 8 dwords from 1FF0h in an ES of 8 KB: #GP in the fifth
    // iteration, with the four before it done and counted.
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(0x60000, 0x1FFF, DATA_R0, 0x4));
        record_indexes(rig, GP);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(es, ax)?;
            a.mov(esi, 0x1234u32)?;
            a.mov(edi, 0x1FF0u32)?;
            a.mov(ecx, 8u32)?;
            a.mov(eax, 0x5555_AAAAu32)?;
            a.rep().stosd()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, GP as u32);
    assert_eq!(recorded_indexes(&b), (4, 0x1234, 0x2000));
    assert_eq!((b.read32(0x61FFC), b.read32(0x62000)), (0x5555_AAAA, 0));
}

#[test]
fn a_translated_rep_movs_into_a_missing_page_faults_where_it_is_reached() {
    // REP MOVSD of 8 dwords from 54FF0h with page 55000h not present: #PF
    // in the fifth iteration, with CR2 on it.
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        record_indexes(rig, PF);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.mov(esi, 0x53000u32)?;
            a.mov(edi, 0x54FF0u32)?;
            a.mov(ecx, 8u32)?;
            a.rep().movsd()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, PF as u32);
    assert_eq!(b.cpu.cr2, 0x55000);
    assert_eq!(recorded_indexes(&b), (4, 0x53010, 0x55000));
}

#[test]
fn movs_stos_and_lods_going_down_run_in_translated_code() {
    // With DF set: MOVS, STOS and LODS of each size without REP, REP MOVSD
    // and REP STOSW of 0 to 7 elements, and a MOVSD from FS (based 1000h
    // above DS). Then with 16-bit addressing, into an ES based at DATA +
    // 4000h: MOVSW, MOVSB, STOSB and REP MOVSB from SI and DI 1, which wrap
    // below 0 to FFFFh and keep the upper halves of ESI, EDI and ECX. The
    // indexes and the values loaded go into a checksum, 100 times over.
    let (mut a, mut b) = twins(|rig| {
        let bytes: Vec<u8> = (0..0x4000u32).map(|i| (i * 13 + 5) as u8).collect();
        rig.load(DATA, &bytes);
        rig.set_gdt(FREE, seg_desc(DATA + 0x4000, 0xFFFF, DATA_R0, 0x4));
        rig.set_gdt(FREE + 8, seg_desc(0x1000, 0xF_FFFF, DATA_R0, G32));
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            a.xor(ebx, ebx)?;
            a.mov(ax, FREE as u32 + 8)?;
            a.mov(fs, ax)?;
            a.mov(ebp, 100u32)?;
            a.set_label(&mut top)?;
            a.std()?;
            a.mov(esi, DATA + 0x300)?;
            a.mov(edi, DATA + 0x3000)?;
            a.imul_3(eax, ebp, 0x0101_0101)?;
            a.movsd()?;
            a.movsw()?;
            a.movsb()?;
            a.stosd()?;
            a.stosw()?;
            a.stosb()?;
            a.lodsd()?;
            a.add(ebx, eax)?;
            a.lodsw()?;
            a.lodsb()?;
            a.add(ebx, eax)?;
            a.mov(ecx, ebp)?;
            a.and(ecx, 7)?;
            a.rep().movsd()?;
            a.mov(ecx, ebp)?;
            a.and(ecx, 3)?;
            a.rep().stosw()?;
            // FS: MOVSD.
            a.db(&[0x64, 0xA5])?;
            a.add(ebx, esi)?;
            a.add(ebx, edi)?;
            a.rol(ebx, 3)?;
            a.add(ebx, dword_ptr(DATA + 0x2FF0))?;
            // 16-bit addressing.
            a.mov(ax, FREE as u32)?;
            a.mov(es, ax)?;
            a.mov(esi, 0x1234_0001u32)?;
            a.mov(edi, 0x5678_0001u32)?;
            a.db(&[0x67, 0x66, 0xA5])?;
            a.db(&[0x67, 0xA4])?;
            a.db(&[0x67, 0xAA])?;
            a.mov(ecx, 0xABCD_0002u32)?;
            a.db(&[0x67, 0xF3, 0xA4])?;
            a.add(ebx, esi)?;
            a.add(ebx, edi)?;
            a.add(ebx, ecx)?;
            a.add(ebx, dword_ptr(DATA + 0x4000 + 0xFFFC))?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(es, ax)?;
            a.cld()?;
            a.dec(ebp)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.ebx(), b.cpu.ebx());
    if AVAILABLE {
        use iced_x86::Mnemonic::{Lodsb, Lodsd, Lodsw, Movsb, Movsd, Movsw, Stosb, Stosd, Stosw};
        for m in [Movsb, Movsw, Movsd, Stosb, Stosw, Stosd, Lodsb, Lodsw, Lodsd] {
            assert_eq!(handled(&b, m), 0, "{m:?}");
        }
    }
}

#[test]
fn a_translated_rep_movs_going_down_into_a_missing_page_faults_where_it_is_reached() {
    // STD, then REP MOVSD of 8 dwords down from 56008h with page 55000h not
    // present: #PF in the fourth iteration, at 55FFCh, with the three
    // before it done and counted.
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        record_indexes(rig, PF);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.std()?;
            a.mov(esi, 0x53020u32)?;
            a.mov(edi, 0x56008u32)?;
            a.mov(ecx, 8u32)?;
            a.rep().movsd()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, PF as u32);
    assert_eq!(b.cpu.cr2, 0x55FFC);
    assert_eq!(recorded_indexes(&b), (5, 0x53014, 0x55FFC));
}

#[test]
fn a_stos_going_down_past_offset_0_faults_and_keeps_its_index() {
    // STD, then STOSD at EDI 4 and 0 in an ES of 8 KB, and a third at
    // FFFFFFFCh, past the limit: #GP with EDI there, the two before it
    // written.
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(0x60000, 0x1FFF, DATA_R0, 0x4));
        record_indexes(rig, GP);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(es, ax)?;
            a.std()?;
            a.mov(esi, 0x1234u32)?;
            a.mov(edi, 4u32)?;
            a.mov(eax, 0x5555_AAAAu32)?;
            a.stosd()?;
            a.stosd()?;
            a.stosd()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.recorded().0, GP as u32);
    assert_eq!(recorded_indexes(&b).2, 0xFFFF_FFFC);
    assert_eq!((b.read32(0x60000), b.read32(0x60004)), (0x5555_AAAA, 0x5555_AAAA));
}

#[test]
fn a_translated_rep_stos_over_the_rest_of_its_block_leaves_after_it() {
    // REP STOSB of 5 NOPs over the MOV EAX, 1 after it in the block: the
    // MOV doesn't run.
    let at = CODE + 0x200;
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, 7u32)?;
            a.jmp(at as u64)
        }));
        let mut code = vec![0xBF];
        code.extend((at + 14).to_le_bytes()); // mov edi, at + 14
        code.extend([0xB0, 0x90]); // mov al, 90h
        code.extend([0xB9, 5, 0, 0, 0]); // mov ecx, 5
        code.extend([0xF3, 0xAA]); // rep stosb
        code.extend([0xB8, 1, 0, 0, 0]); // mov eax, 1
        code.push(0xF4);
        rig.load(at, &code);
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax() & 0xFFFF_FF00, 0);
    assert_eq!(b.cpu.eax(), 0x90);
}

#[test]
fn translated_rep_movs_and_stos_reach_the_video_memory() {
    // REP STOSB and MOVSD into the video memory (chained, at A0000h as
    // mode 13h has it), and REP MOVSB back out of it into RAM, a few
    // elements at a time.
    let (mut a, mut b) = twins(|rig| {
        let bytes: Vec<u8> = (0..0x100u32).map(|i| (i * 5 + 1) as u8).collect();
        rig.load(DATA, &bytes);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(dx, 0x3C4u32)?;
            a.mov(ax, 0x0F02u32)?;
            a.out(dx, ax)?;
            a.mov(ax, 0x0E04u32)?;
            a.out(dx, ax)?;
            a.mov(dx, 0x3CEu32)?;
            a.mov(ax, 0x0506u32)?;
            a.out(dx, ax)?;
            a.mov(ax, 0x4005u32)?;
            a.out(dx, ax)?;
            a.mov(edi, 0xA0000u32)?;
            a.mov(ecx, 9u32)?;
            a.mov(al, 0x3Cu32)?;
            a.rep().stosb()?;
            a.mov(esi, DATA)?;
            a.mov(ecx, 5u32)?;
            a.rep().movsd()?;
            a.mov(esi, 0xA0000u32)?;
            a.mov(edi, DATA + 0x200)?;
            a.mov(ecx, 16u32)?;
            a.rep().movsb()?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // Nine bytes stored, then the dwords moved after them.
    assert_eq!((b.read32(DATA + 0x200), b.read32(DATA + 0x204)), (0x3C3C_3C3C, 0x3C3C_3C3C));
    assert_eq!(b.read32(DATA + 0x208) & 0xFF, 0x3C);
    assert_eq!(b.read32(DATA + 0x209), b.read32(DATA));
}

#[test]
fn flags_set_in_one_block_reach_the_blocks_linked_after_it() {
    // Blocks that end right after setting the flags (by an instruction
    // its handler runs, RCL, too), and blocks linked after them that start
    // by reading them: ADC, a conditional jump in another page, and RCR,
    // 3000 times. The timer deadline stops the chain before each of them
    // in turn.
    let top = CODE + 0x40;
    let second = CODE + 0x100;
    let third = CODE + 0x1000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.xor(esi, esi)?;
            a.xor(ebp, ebp)?;
            a.mov(edi, 0x9E37_79B9u32)?;
            a.mov(ecx, 3000u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.add(edi, 0x6D2B_79F5u32)?;
            a.rcl(edx, 1)?;
            a.jmp(second as u64)
        }));
        rig.load(second, &asm32(second, |a| {
            a.adc(ebx, 0)?;
            a.add(esi, edi)?;
            a.jmp(third as u64)
        }));
        rig.load(third, &asm32(third, |a| {
            let mut skip = a.create_label();
            a.jae(skip)?;
            a.inc(ebp)?;
            a.set_label(&mut skip)?;
            a.rcr(eax, 1)?;
            a.sub(ecx, 1)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // Carries both ways.
    assert!((1..3000).contains(&b.cpu.ebx()), "{}", b.cpu.ebx());
    assert!((1..3000).contains(&b.cpu.ebp()), "{}", b.cpu.ebp());
}

type Code<'a> = &'a dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>;

/// Sum the arithmetic flags in EAX's EFLAGS into EBP.
fn sum_flags(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.and(eax, ARITH as i32)?;
    a.imul_3(ebp, ebp, 33)?;
    a.add(ebp, eax)
}

/// Set all the arithmetic flags, to other values nearly each time, from
/// the numbers EDI counts through (a byte's addition: CF, PF, AF, ZF, SF
/// and OF all come and go). EDX is changed.
fn other_flags(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.imul_3(edi, edi, 0x0019_660D)?;
    a.add(edi, 0x3C6E_F35Fu32 as i32)?;
    a.mov(edx, edi)?;
    a.shr(edx, 12)?;
    a.and(edx, 0xCACA)?;
    a.add(dl, dh)
}

/// The block that `body` is in, and the one before it, which sets the
/// flags and jumps to it.
const FLAGS_BODY: u32 = CODE + 0x400;
const FLAGS_TOP: u32 = CODE + 0x100;

/// Twins with a loop of three blocks, linked to each other, which runs 3000
/// times, with IRQ 0 interrupting it often: `before` and `other_flags`;
/// `body`, which leaves the flags alone; and one in another page that adds
/// EFLAGS up. FS is a segment of 256 bytes at DATA.
fn flags_twins(setup: impl Fn(&mut Rig), before: Code, body: Code) -> (Rig, Rig) {
    let tail = CODE + 0x1000;
    twins(|rig| {
        rig.set_gdt(FREE, seg_desc(DATA, 0xFF, DATA_R0, 0x4));
        timer_handler(rig);
        setup(rig);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.cld()?;
            a.fninit()?;
            a.xor(ebp, ebp)?;
            start_timer(a)?;
            a.jmp(FLAGS_TOP as u64)
        }));
        rig.load(FLAGS_TOP, &asm32(FLAGS_TOP, |a| {
            before(a)?;
            other_flags(a)?;
            a.jmp(FLAGS_BODY as u64)
        }));
        rig.load(FLAGS_BODY, &asm32(FLAGS_BODY, |a| {
            body(a)?;
            a.jmp(tail as u64)
        }));
        rig.load(tail, &asm32(tail, |a| {
            a.pushfd()?;
            a.pop(eax)?;
            sum_flags(a)?;
            a.dec(ecx)?;
            a.jnz(FLAGS_TOP as u64)?;
            a.cli()?;
            a.hlt()
        }));
    })
}

/// Run `flags_twins`.
fn flags_into(setup: impl Fn(&mut Rig), before: Code, body: Code) -> (Rig, DynStats) {
    let (mut a, mut b) = flags_twins(setup, before, body);
    let stats = run_both(&mut a, &mut b);
    (b, stats)
}

/// AL = the opcode byte of MOV EBX, EAX or MOV EAX, EBX (89 C3 or 8B C3),
/// each for four passes in turn: long enough for the blocks around it to be
/// linked again.
fn changing_mov(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(eax, ecx)?;
    a.shr(eax, 2)?;
    a.and(eax, 1)?;
    a.lea(eax, ptr(eax * 2 + 0x89))
}

#[test]
fn flags_of_the_block_before_reach_the_blocks_after_a_plain_one() {
    // (The timer deadline stops the chain before each block in turn.)
    let (_, stats) = flags_into(|_| {}, &|_| Ok(()), &|a| a.mov(ebx, ecx));
    if AVAILABLE {
        // `EXIT_DEADLINE` and `EXIT_UNLINKED`.
        assert!(stats.exits[5] > 10 && stats.exits[9] > 0, "{:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_are_in_the_cpu_wherever_the_code_stops() {
    // In single steps, whose blocks hold one instruction and have no links.
    let body: Code = &|a| {
        a.mov(eax, CODE + 0x1000)?;
        a.jmp(eax)
    };
    let (mut a, mut b) = flags_twins(|_| {}, &|_| Ok(()), body);
    for step in 0..3000 {
        a.cpu.step();
        b.cpu.step();
        assert_eq!(State::of(&a.cpu), State::of(&b.cpu), "step {step}");
    }
    if AVAILABLE {
        assert!(b.cpu.dynrec.stats().runs > 1000);
    }
    // And with a state saved and loaded again after every batch, each
    // ending elsewhere in the loop.
    let (mut a, mut b) = flags_twins(|_| {}, &|_| Ok(()), body);
    let load = |_, cpu: &mut Cpu| {
        let state = rust_dos::savestate::machine::save(cpu);
        rust_dos::savestate::machine::load(cpu, &state).unwrap();
    };
    lockstep_with(&mut a.cpu, &mut b.cpu, 50, 997, true, load).unwrap();
}

#[test]
fn flags_of_the_block_before_reach_the_handler_of_a_fault() {
    // The block's first memory operand is past FS's limit: the handler
    // adds the frame's flags up and goes on after the instruction.
    let faulting = |a: &mut CodeAssembler| a.mov(ebx, dword_ptr(0x200).fs());
    let len = asm32(0, faulting).len() as i32;
    let (_, stats) = flags_into(
        |rig| {
            rig.handler(GP, 0, |a| {
                a.add(esp, 4)?;
                a.mov(eax, dword_ptr(esp + 8))?;
                sum_flags(a)?;
                a.add(dword_ptr(esp), len)?;
                a.iretd()
            })
        },
        &|_| Ok(()),
        &faulting,
    );
    if AVAILABLE {
        // `EXIT_FAULT`.
        assert!(stats.exits[1] > 100, "{:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_survive_a_store_into_the_rest_of_the_block() {
    let store = |a: &mut CodeAssembler, at: u32| a.mov(byte_ptr(at), al);
    let len = asm32(0, |a| store(a, FLAGS_BODY)).len() as u32;
    let (_, stats) = flags_into(|_| {}, &changing_mov, &|a| {
        store(a, FLAGS_BODY + len)?;
        a.db(&[0x89, 0xC3])
    });
    if AVAILABLE {
        assert!(stats.smc > 0, "{:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_survive_a_block_that_is_translated_again() {
    // The block before rewrites the body, which it is linked to, and whose
    // code finds that as it starts.
    let (_, stats) = flags_into(
        |_| {},
        &|a| {
            changing_mov(a)?;
            a.mov(byte_ptr(FLAGS_BODY), al)
        },
        &|a| a.db(&[0x89, 0xC3]),
    );
    if AVAILABLE {
        assert!(stats.stale > 0, "{:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_reach_an_interrupt_that_the_block_lets_through() {
    // With IRQ 0 waiting, the OUT that unmasks it, and the STI, stop the
    // block after them, and the interrupt's frame has the flags.
    let (b, stats) = flags_into(
        |_| {},
        &|a| {
            a.mov(al, 0xFF)?;
            a.out(0x21, al)
        },
        &|a| {
            a.mov(al, 0xFE)?;
            a.out(0x21, al)?;
            a.mov(ebx, ecx)
        },
    );
    assert!(b.cpu.dynrec.calls().is_none_or(|calls| calls.port > 1000));
    if AVAILABLE {
        // `EXIT_AFTER`.
        assert!(stats.exits[12] > 10, "OUT: {:?}", stats);
    }
    let (_, stats) = flags_into(|_| {}, &|a| a.cli(), &|a| {
        a.sti()?;
        a.mov(ebx, ecx)?;
        a.mov(ebx, eax)
    });
    if AVAILABLE {
        assert!(stats.exits[12] > 10, "STI: {:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_reach_the_interpreters_handlers() {
    // SMSW and DAA run through their handlers: SMSW leaves the flags as
    // they are, and DAA reads CF and AF. A REP STOSB and a REPE CMPSB too
    // long for the translated loop, the second of which sets the flags, and
    // an FCOM of empty registers, are translated, but run through theirs
    // after all.
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.smsw(bx)?;
        a.mov(eax, ecx)?;
        a.daa()
    });
    if AVAILABLE {
        assert!(handled(&b, Mnemonic::Smsw) > 1000 && handled(&b, Mnemonic::Daa) > 1000);
    }
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.push(ecx)?;
        a.push(edi)?;
        a.mov(edi, DATA)?;
        a.mov(ecx, 100u32)?;
        a.rep().stosb()?;
        a.pop(edi)?;
        a.pop(ecx)
    });
    if AVAILABLE {
        assert!(handled(&b, Mnemonic::Stosb) > 1000);
    }
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.push(ecx)?;
        a.push(edi)?;
        a.mov(esi, DATA)?;
        a.mov(edi, DATA + 0x800)?;
        a.mov(ecx, 100u32)?;
        a.repe().cmpsb()?;
        a.pop(edi)?;
        a.pop(ecx)
    });
    if AVAILABLE {
        assert!(handled(&b, Mnemonic::Cmpsb) > 1000);
    }
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.fcom_2(st0, st1)?;
        a.mov(ebx, ecx)
    });
    if AVAILABLE {
        assert!(handled(&b, Mnemonic::Fcom) > 1000);
    }
}

#[test]
fn flags_of_the_block_before_stay_as_an_instruction_leaves_them() {
    // A shift by CL of 0, and REPE CMPSB of no bytes, keep them.
    flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.push(ecx)?;
        a.mov(ecx, 0u32)?;
        a.shl(ebx, cl)?;
        a.repe().cmpsb()?;
        a.pop(ecx)
    });
}

#[test]
fn flags_of_the_block_before_survive_the_end_of_a_block_without_a_link() {
    // The block's 64th and last instruction is a MOV SS: the execution
    // loop runs the next one, as it is in the interrupt shadow.
    flags_into(|_| {}, &|_| Ok(()), &|a| {
        a.mov(dx, ss)?;
        for _ in 0..62 {
            a.mov(ebx, ecx)?;
        }
        a.mov(ss, dx)?;
        a.mov(ebx, eax)
    });
    // And one that ends for its length alone, which has a link.
    flags_into(|_| {}, &|_| Ok(()), &|a| (0..80).try_for_each(|_| a.mov(ebx, ecx)));
}

#[test]
fn flags_of_the_block_before_survive_another_stack_top() {
    // The body is translated for one stack top, and finds another in the
    // second half of the passes.
    let (_, stats) = flags_into(
        |_| {},
        &|a| {
            let mut same = a.create_label();
            a.cmp(ecx, 1500)?;
            a.jne(same)?;
            a.fincstp()?;
            a.set_label(&mut same)?;
            a.mov(ebx, ecx)
        },
        &|a| {
            a.fld1()?;
            a.fadd_2(st0, st0)?;
            a.fstp(dword_ptr(DATA + 0x100))
        },
    );
    if AVAILABLE {
        // `EXIT_TOP`.
        assert!(stats.exits[16] > 0, "{:?}", stats);
    }
}

#[test]
fn flags_are_where_the_code_after_a_jump_within_the_block_has_them() {
    // The jump goes past an SMSW, which its handler runs: the flags are in
    // the register at the jump, and in the CPU after the handler.
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        let mut skip = a.create_label();
        a.jb(skip)?;
        a.smsw(bx)?;
        a.set_label(&mut skip)?;
        a.mov(ebx, ecx)
    });
    if AVAILABLE {
        let ran = handled(&b, Mnemonic::Smsw);
        assert!((500..2500).contains(&ran), "SMSW ran {ran} times");
    }
    // The other way round: DAA's handler leaves other flags than those in
    // the register in the CPU, where they are at the jump, and the INC it
    // goes past puts them in the register.
    let (b, _) = flags_into(|_| {}, &|_| Ok(()), &|a| {
        let mut skip = a.create_label();
        a.mov(eax, edi)?;
        a.daa()?;
        a.jb(skip)?;
        a.inc(esi)?;
        a.set_label(&mut skip)?;
        a.mov(ebx, ecx)
    });
    let ran = b.cpu.esi();
    assert!((500..2500).contains(&ran), "INC ran {ran} times");
    if AVAILABLE {
        assert!(handled(&b, Mnemonic::Daa) > 1000);
    }
}

#[test]
fn flags_of_the_block_before_go_through_calls_returns_and_interrupts() {
    // A call through a register and its return, a far call within the code
    // segment and its return, and INT 60h, whose handler adds the frame's
    // flags up.
    let (near, far) = (CODE + 0x2000, CODE + 0x3000);
    flags_into(
        |rig| {
            rig.load(near, &asm32(near, |a| a.ret()));
            rig.load(far, &asm32(far, |a| {
                a.mov(ebx, ecx)?;
                a.retf()
            }));
            rig.handler(0x60, 0, |a| {
                a.mov(eax, dword_ptr(esp + 8))?;
                sum_flags(a)?;
                a.iretd()
            });
        },
        &|_| Ok(()),
        &|a| {
            a.mov(eax, near)?;
            a.call(eax)?;
            a.db(&[0x9A])?;
            a.dd(&[far])?;
            a.dw(&[CODE32])?;
            a.int(0x60)
        },
    );
}

#[test]
fn flags_a_handler_leaves_reach_the_next_block_whichever_way_the_block_ends() {
    // DAA runs through its handler, which leaves the flags in the CPU;
    // then the block goes on to the next by a jump, a jump through a
    // register, a call, a return, conditional jumps that are taken or
    // not (the block goes on after them, or ends with them as its 64th
    // instruction), a JECXZ, and a far return.
    let next = CODE + 0x1800;
    let fill = |a: &mut CodeAssembler| (0..62).try_for_each(|_| a.mov(edx, ecx));
    let to_next: [(&str, Code); 12] = [
        ("jmp", &|a| a.jmp(next as u64)),
        ("jmp register", &|a| a.jmp(ebx)),
        ("call", &|a| a.call(next as u64)),
        ("call register", &|a| a.call(ebx)),
        ("ret", &|a| a.ret()),
        ("jc", &|a| a.jb(next as u64)),
        ("jbe", &|a| a.jbe(next as u64)),
        ("jl", &|a| a.jl(next as u64)),
        ("jc at the end", &|a| {
            fill(a)?;
            a.jb(next as u64)
        }),
        ("jbe at the end", &|a| {
            fill(a)?;
            a.jbe(next as u64)
        }),
        ("jecxz", &|a| a.jecxz(FLAGS_BODY as u64 + 0x40)),
        ("retf", &|a| a.retf()),
    ];
    for (way, end) in to_next {
        let (b, _) = flags_into(
            |rig| {
                rig.load(next, &asm32(next, |a| {
                    a.pushfd()?;
                    a.pop(eax)?;
                    a.mov(esp, esi)?;
                    sum_flags(a)?;
                    a.jmp(FLAGS_BODY as u64 + 0x180)
                }));
                rig.load(FLAGS_BODY + 0x180, &asm32(FLAGS_BODY + 0x180, |a| a.jmp(CODE as u64 + 0x1000)));
            },
            &|a| {
                a.mov(esi, esp)?;
                a.push(CODE32 as u32)?;
                a.push(next)?;
                a.mov(ebx, next)?;
                a.mov(eax, edi)
            },
            &|a| {
                a.daa()?;
                end(a)?;
                // Conditional jumps not taken: as `next`, from here.
                a.pushfd()?;
                a.pop(eax)?;
                a.mov(esp, esi)?;
                sum_flags(a)
            },
        );
        if AVAILABLE {
            assert!(handled(&b, Mnemonic::Daa) > 1000, "{way}");
        }
    }
}

#[test]
fn flags_a_function_leaves_reach_each_place_it_returns_to() {
    // A function returns to twelve places in turn, more than its return
    // has links for, with other flags each time. The instruction at the
    // sixth changes every four passes, so the block there goes and the
    // return's link to it ends.
    let f = CODE + 0x1000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &asm32(f, |a| {
            other_flags(a)?;
            a.ret()
        }));
        // MOV [at], AL is the first instruction after `changing_mov`.
        let top = CODE + 0x40;
        let start = |a: &mut CodeAssembler, at: u32| {
            changing_mov(a)?;
            a.mov(byte_ptr(at), al)
        };
        let place = |a: &mut CodeAssembler| {
            a.pushfd()?;
            a.pop(eax)?;
            sum_flags(a)
        };
        let len = |code: Code| asm32(top, code).len() as u32;
        let one = len(&|a| a.call(f as u64)) + len(&place);
        let at = top + len(&|a| start(a, CODE)) + 5 * one + len(&|a| a.call(f as u64));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebp, ebp)?;
            a.mov(ecx, 500u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            start(a, at)?;
            for k in 0..12 {
                a.call(f as u64)?;
                if k == 5 {
                    a.db(&[0x89, 0xC3])?;
                }
                place(a)?;
            }
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    if AVAILABLE {
        assert!(stats.stale > 0 && stats.return_misses > 0, "{:?}", stats);
    }
}

#[test]
fn flags_of_the_block_before_reach_a_fault_at_the_code_segments_limit() {
    // Two blocks run linked under a code segment that holds both, then
    // under one that ends within the second: it doesn't start, and the
    // interpreter runs it up to the #GP(0), whose frame has the flags the
    // first block set.
    let (first, second) = (CODE + 0x100, CODE + 0x200);
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0, 0x1_FFFF, CODE_R0, 0x4));
        rig.set_gdt(FREE + 8, seg_desc(0, second + 6, CODE_R0, 0x4));
        let far_jump = |a: &mut CodeAssembler, selector: u16| {
            a.db(&[0xEA])?;
            a.dd(&[first])?;
            a.dw(&[selector])
        };
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ecx, 50u32)?;
            far_jump(a, FREE)
        }));
        rig.load(first, &asm32(first, |a| {
            a.cmp(ecx, 2)?;
            a.jmp(second as u64)
        }));
        rig.load(second, &asm32(second, |a| {
            // 5 bytes and 5: the limit is in the second.
            a.mov(ebx, 1u32)?;
            a.mov(ebx, 2u32)?;
            a.dec(ecx)?;
            a.cmp(ecx, 1)?;
            a.jne(first as u64)?;
            far_jump(a, FREE + 8)
        }));
    });
    let stats = run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[1]), (GP as u32, second + 5));
    // 1 - 2: CF, PF, AF and SF. (The CMP before the far jump set ZF and PF.)
    assert_eq!(stack[3] & ARITH, 0x95, "EFLAGS {:08X}", stack[3]);
    if AVAILABLE {
        // `EXIT_LIMIT`.
        assert!(stats.exits[8] > 0, "{:?}", stats);
    }
}

#[test]
fn the_instructions_before_a_deadline_a_block_doesnt_fit_get_no_blocks_of_their_own() {
    // A loop of 41 instructions, 3000 times, in batches of 25 rounds: the
    // end of each comes at the same place in it, where the block doesn't
    // fit, and the interpreter runs the instructions up to it without a
    // block starting at each.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            a.mov(ecx, 3000u32)?;
            a.set_label(&mut top)?;
            for k in 0..39u32 {
                a.add(eax, k)?;
            }
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    lockstep_with(&mut a.cpu, &mut b.cpu, 2000, 41 * 25, true, |_, _| {}).unwrap();
    assert!(halted(&a.cpu));
    let stats = b.cpu.dynrec.stats();
    if AVAILABLE {
        assert!(stats.deadline > 100, "{:?}", stats);
        assert!(stats.live_blocks < 30, "{:?}", stats);
    }
}

#[test]
fn a_block_that_starts_inside_another_stops_where_the_next_block_starts() {
    // A loop of 41 instructions, 3000 times, in batches of 997: each batch
    // ends, and the next starts, at another place in the loop, as a timer
    // event or a thread switch leaves a game's code (#3912). Each place
    // gets a block, and without a stop each of those translated the rest
    // of the loop again: about 41 * 41 / 2 instructions in all. A block
    // that starts inside another stops where the next block starts, so
    // the blocks share the loop out between them.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            let mut top = a.create_label();
            a.mov(ecx, 3000u32)?;
            a.set_label(&mut top)?;
            for k in 0..39u32 {
                a.add(eax, k)?;
            }
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    lockstep_with(&mut a.cpu, &mut b.cpu, 2000, 997, true, |_, _| {}).unwrap();
    assert!(halted(&a.cpu));
    let stats = b.cpu.dynrec.stats();
    if AVAILABLE {
        assert!(stats.live_blocks > 20, "too few starts inside the loop: {:?}", stats);
        assert!(stats.instructions < 200, "{:?}", stats);
    }
}

#[test]
fn a_loop_that_the_block_before_it_runs_into_runs_in_one_block() {
    // Ten instructions lead into a loop of 60, so the block from the
    // first ends after 54 of the loop's (`MAX_BLOCK`, 64), and the next
    // block has the other 6. The loop's start is inside the first block,
    // but the loop's own block holds all 60: stopped where the next
    // block starts, after 54, it would leave its block every time round.
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut top = a.create_label();
                a.mov(ecx, 10u32)?;
                for k in 0..9u32 {
                    a.add(ebx, k)?;
                }
                a.set_label(&mut top)?;
                for k in 0..58u32 {
                    a.add(eax, k)?;
                }
                a.dec(ecx)?;
                a.jnz(top)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    // The blocks that getting to CODE takes.
    let (mut a, mut b) = twins(|rig| rig.load(CODE, &asm32(CODE, |a| a.hlt())));
    let setup = run_both(&mut a, &mut b);
    if AVAILABLE {
        // Blocks of 64, 6 and 60 instructions. (The run ends in its first
        // batch: no deadline in the loop adds a block there.)
        let ours = (
            stats.blocks - setup.blocks,
            stats.instructions - setup.instructions,
        );
        assert_eq!(ours, (3, 130), "{:?}", stats);
    }
}

#[test]
fn code_copied_over_old_code_isnt_cut_where_the_old_blocks_started() {
    // A function of 20 NOPs in another page is called at its start and
    // 10 bytes in, which get blocks. Then 30 INC EBX and a RET are copied
    // over it and called 5 bytes in: inside the old block at the start,
    // with the other old block's start on an instruction of the new code.
    // Neither old block's code is there any more, and the new block runs
    // to the RET. Cut where the old block started, it would run into
    // that block, find it stale and translate the code again.
    let f = CODE + 0x1000;
    let (mut a, mut b) = twins(|rig| {
        let mut code = vec![0x43u8; 30]; // inc ebx
        code.push(0xC3); // ret
        rig.load(DATA, &code);
        rig.load(
            f,
            &asm32(f, |a| {
                for _ in 0..20 {
                    a.nop()?;
                }
                a.ret()
            }),
        );
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebx, ebx)?;
                a.call(f as u64)?;
                a.call(f as u64 + 10)?;
                a.mov(esi, DATA)?;
                a.mov(edi, f)?;
                a.mov(ecx, 31u32)?;
                a.rep().movsb()?;
                a.call(f as u64 + 5)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 25);
    if AVAILABLE {
        assert_eq!(stats.stale, 0, "{:?}", stats);
    }
}

#[test]
fn a_block_that_starts_inside_another_is_decoded_once() {
    // A function of 30 INC EBX and a RET is called at its start, 20
    // bytes in and then 10 bytes in. The last block starts inside the
    // first and stops where the second starts, after 10 instructions.
    // Seeing that it doesn't loop back to its start takes decoding the
    // 21 instructions up to the RET, and the 10 it keeps are among
    // them: decoding them again, to build the block stopped, would make
    // 31.
    let f = CODE + 0x1000;
    let calls = |offs: &'static [u64]| {
        move |rig: &mut Rig| {
            let mut code = vec![0x43u8; 30]; // inc ebx
            code.push(0xC3); // ret
            rig.load(f, &code);
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    a.xor(ebx, ebx)?;
                    for &off in offs {
                        a.call(f as u64 + off)?;
                    }
                    a.hlt()
                }),
            );
        }
    };
    let (mut a, mut b) = twins(calls(&[0, 20, 10]));
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 30 + 10 + 20);
    // The same without the call 10 bytes in.
    let (mut a, mut b) = twins(calls(&[0, 20]));
    let base = run_both(&mut a, &mut b);
    if AVAILABLE {
        // The block 10 bytes in, and the one after its CALL.
        let ours = (
            stats.instructions - base.instructions,
            stats.decoded - base.decoded,
        );
        assert_eq!(ours, (10 + 1, 21 + 1), "{:?}", stats);
    }
}

#[test]
fn a_stop_past_a_loops_start_doesnt_take_the_block_into_the_loop() {
    // f: CMP EAX,1 / JE out / NOP, NOP / X: 4 NOPs / H: NOP, NOP / S:
    // NOP, NOP, NOP / DEC ECX / JNZ H / out: RET. Called with EAX = 1,
    // its block runs from f to the loop's start H, which ends it, and
    // leaves at the JE: H gets no block. Called at S, the loop's second
    // part gets a block. Called at X, inside the first block, the new
    // block stops before H as the first did, and doesn't run on to S,
    // the next start in the page: that would hold H's first two NOPs,
    // which H's own block translates again.
    let f = CODE + 0x1000;
    let (x, h, s) = (f + 7, f + 11, f + 13);
    let program = |last: u32| {
        move |rig: &mut Rig| {
            let mut code = vec![0x83, 0xF8, 0x01, 0x74, 0x0E]; // cmp eax,1; je out
            code.extend([0x90; 11]); // nops: f+5..f+15
            code.extend([0x49, 0x75, 0xF8]); // dec ecx; jnz H
            code.push(0xC3); // out: ret
            rig.load(f, &code);
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    a.mov(eax, 1u32)?;
                    a.call(f as u64)?;
                    a.xor(eax, eax)?;
                    a.mov(ecx, 1u32)?;
                    a.call(s as u64)?;
                    a.mov(ecx, 3u32)?;
                    a.call(last as u64)?;
                    a.hlt()
                }),
            );
        }
    };
    let (mut a, mut b) = twins(program(x));
    let stats = run_both(&mut a, &mut b);
    // The same, with the last call at H.
    let (mut a, mut b) = twins(program(h));
    let base = run_both(&mut a, &mut b);
    if AVAILABLE {
        // The block from X: its four NOPs. (Each run translates H's block
        // once, from H to the JNZ.)
        let ours = (
            stats.blocks as i64 - base.blocks as i64,
            stats.instructions as i64 - base.instructions as i64,
        );
        assert_eq!(ours, (1, 4), "{:?}", stats);
    }
}

#[test]
fn finding_where_a_block_stops_looks_at_the_starts_near_it() {
    // 300 functions of INC EBX and RET, 2 bytes each in one page, are
    // called in turn: each call translates a block in a page with all
    // the blocks of the functions before it. Finding whether the new
    // block starts inside one of them looks only at the blocks that
    // could hold it, a few, not at all the others: about 300 * 300 / 2
    // in all.
    let f = CODE + 0x1000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(f, &[0x43, 0xC3].repeat(300)); // inc ebx; ret
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebx, ebx)?;
                for k in 0..300u64 {
                    a.call(f as u64 + 2 * k)?;
                }
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 300);
    if AVAILABLE {
        assert!(stats.scanned < 300 * 4, "{:?}", stats);
    }
}

#[test]
fn translated_stack_operations_that_fault_leave_the_stack_pointer_as_it_was() {
    // After a few instructions in the block: POP into memory past DS's
    // limit, PUSH of memory there, ENTER with a frame past SS's limit
    // (after pushing, where the fault's frame then goes), and LEAVE with a
    // frame pointer past it. The fault's handler keeps EBP and ESP.
    for case in 0..4 {
        let (mut a, mut b) = twins(|rig| {
            // DS: 4 KB at DATA; SS: 64 KB at 60000h.
            rig.set_gdt(FREE, seg_desc(DATA, 0xFFF, DATA_R0, 0x4));
            rig.set_gdt(FREE + 8, seg_desc(0x60000, 0xFFFF, DATA_R0, 0x4));
            for vector in [GP, 12] {
                rig.handler(vector, 0, |a| {
                    a.mov(ax, DATA32 as u32)?;
                    a.mov(es, ax)?;
                    a.mov(dword_ptr(RESULT + 0x40).es(), ebp)?;
                    a.mov(dword_ptr(RESULT + 0x44).es(), esp)?;
                    record_code(a, vector)
                });
            }
            rig.load(CODE, &asm32(CODE, |a| {
                a.mov(ax, FREE as u32)?;
                a.mov(ds, ax)?;
                a.mov(ax, (FREE + 8) as u32)?;
                a.mov(ss, ax)?;
                a.mov(esp, 0x100u32)?;
                a.mov(ebp, 0x80u32)?;
                a.push(0x1234_5678u32)?;
                a.inc(ebx)?;
                match case {
                    0 => a.pop(dword_ptr(0xFFE))?,
                    1 => a.push(dword_ptr(0xFFE))?,
                    2 => a.enter(0x200u32, 0u32)?,
                    _ => {
                        a.mov(ebp, 0x1_0000u32)?;
                        a.leave()?
                    }
                }
                a.hlt()
            }));
        });
        run_both(&mut a, &mut b);
        let (vector, _) = b.recorded();
        assert_eq!(vector, if case < 2 { GP } else { 12 } as u32, "case {}", case);
        // The handler's ESP: the faulting one less the frame (EFLAGS, CS,
        // EIP, error code).
        let frame = if case == 3 { 0x1_0000 } else { 0x80 };
        assert_eq!((b.read32(RESULT + 0x40), b.read32(RESULT + 0x44)), (frame, 0xFC - 16), "case {}", case);
    }
}

#[test]
fn an_indirect_call_through_a_pointer_it_cant_read_pushes_nothing() {
    // CALL [200h] in a data segment of 256 bytes: #GP before the return
    // address is pushed, after the instructions before it in the block.
    let before = |a: &mut CodeAssembler| {
        a.mov(ax, FREE as u32)?;
        a.mov(ds, ax)?;
        a.mov(ebx, 1u32)?;
        a.push(0x1234u32)
    };
    let faulting = CODE + 0x100 + asm32(CODE + 0x100, before).len() as u32;
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        rig.load(CODE, &asm32(CODE, |a| a.jmp(CODE as u64 + 0x100)));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            before(a)?;
            a.call(dword_ptr(0x200))?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!(vector, GP as u32);
    assert_eq!(stack[1], faulting, "EIP of the faulting CALL");
    assert_eq!(b.cpu.ebx(), 1);
    assert_eq!(b.cpu.read_linear_u16(STACK0_TOP - 4), 0x1234, "the PUSH before it happened");
}

#[test]
fn pushad_and_popad_are_translated() {
    // A loop that saves the registers, changes them and loads them back,
    // 1000 times, with PUSHA and POPA of 16 bits once.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, 1u32)?;
            a.mov(ebx, 2u32)?;
            a.mov(edx, 3u32)?;
            a.mov(ebp, 4u32)?;
            a.mov(esi, 5u32)?;
            a.mov(edi, 6u32)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.pushad()?;
            a.add(dword_ptr(esp + 28), 1)?; // EAX's slot
            a.xor(eax, eax)?;
            a.xor(ebx, ebx)?;
            a.popad()?;
            a.pusha()?;
            a.popa()?;
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 0x100)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!((b.cpu.eax(), b.cpu.ebx(), b.cpu.esp()), (1001, 2, STACK0_TOP));
    if AVAILABLE {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
    }
}

/// A loop on a 16-bit stack (ESP 1_9000h, so SP is 9000h) of PUSHAD,
/// a change to EAX's slot and POPAD, 100 times, on a CPU of `model`.
fn popad_on_a_16_bit_stack(model: rust_dos::cpu::CpuModel) -> (Rig, Rig) {
    twins(|rig| {
        rig.cpu.model = model;
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(ax, DATA16 as u32)?;
                a.mov(ss, ax)?;
                a.mov(esp, 0x1_9000u32)?;
                a.xor(eax, eax)?;
                a.mov(ecx, 100u32)?;
                a.jmp(CODE as u64 + 0x100)
            }),
        );
        rig.load(
            CODE + 0x100,
            &asm32(CODE + 0x100, |a| {
                a.pushad()?;
                // The slots at SS:SP, through EBP (ESP is past the limit).
                a.movzx(ebp, sp)?;
                a.add(dword_ptr(ebp + 28), 1)?; // EAX's slot
                a.mov(dword_ptr(ebp + 12), 0x0002_1234u32)?; // ESP's image
                a.xor(ebx, ebx)?;
                a.popad()?;
                a.dec(ecx)?;
                a.jnz(CODE as u64 + 0x100)?;
                a.hlt()
            }),
        );
    })
}

#[test]
fn popad_on_a_16_bit_stack_is_translated_on_a_486() {
    // A 486 moves SP alone: the upper half of ESP stays.
    let (mut a, mut b) = popad_on_a_16_bit_stack(rust_dos::cpu::CpuModel::I486);
    let stats = run_both(&mut a, &mut b);
    assert_eq!((b.cpu.eax(), b.cpu.esp()), (100, 0x1_9000));
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popad), 0, "{:?}", stats);
    }
}

#[test]
fn popad_on_a_16_bit_stack_of_a_386_loads_the_upper_half_of_esp() {
    // A 386 takes the upper half of ESP from the image POPAD skips: its
    // handler runs it.
    let (mut a, mut b) = popad_on_a_16_bit_stack(rust_dos::cpu::CpuModel::I386);
    run_both(&mut a, &mut b);
    assert_eq!((b.cpu.eax(), b.cpu.esp()), (100, 0x2_9000));
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Popad), 100);
    }
}

/// Ring 3 code on a stack of `limit` + 1 bytes at 50000h from ESP
/// `stack_top`, which runs `body` with the registers set to 11h, 22h, ...,
/// and the #SS it raises recorded.
fn on_a_small_stack(limit: u32, stack_top: u32, body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> (Rig, Rig) {
    twins(|rig| {
        rig.record(12);
        rig.set_gdt(FREE, seg_desc(0x50000, limit, DATA_R3, 0x4));
        for i in 0..16u32 {
            rig.write32(0x50FF0 + 4 * i, 0xA0 + i);
        }
        rig.load(CODE, &asm32(CODE, to_ring3));
        rig.ring3(|a| {
            a.mov(ax, (FREE | 3) as u32)?;
            a.mov(ss, ax)?;
            a.mov(esp, stack_top)?;
            a.mov(eax, 0x11u32)?;
            a.mov(ecx, 0x22u32)?;
            a.mov(edx, 0x33u32)?;
            a.mov(ebx, 0x44u32)?;
            a.mov(ebp, 0x66u32)?;
            a.mov(esi, 0x77u32)?;
            a.mov(edi, 0x88u32)?;
            body(a)?;
            a.hlt()
        });
    })
}

#[test]
fn a_pushad_past_the_stack_limit_writes_the_slots_below_it() {
    // Slots from EDI's at FF0h up; ECX's at 1008h is past the limit.
    let (mut a, mut b) = on_a_small_stack(0x1007, 0x1010, |a| a.pushad());
    run_both(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, 12);
    assert_eq!((b.read32(0x50FF0), b.read32(0x51004)), (0x88, 0x33), "EDI's and EDX's slots");
    assert_eq!(b.read32(0x51008), 0xA6, "ECX's slot isn't written");
}

#[test]
fn a_popad_past_the_stack_limit_loads_the_registers_below_it() {
    // EDI, ESI, EBP and ESP's image from FF0h up, EBX's at 1000h is past
    // the limit. (The recording handler changes EAX, ECX, ESI and EDI.)
    let (mut a, mut b) = on_a_small_stack(0xFFF, 0xFF0, |a| a.popad());
    run_both(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, 12);
    assert_eq!((b.cpu.ebp(), b.cpu.ebx(), b.cpu.edx()), (0xA2, 0x44, 0x33));
}

/// How many instructions of a run went through their handlers beyond
/// what getting to protected mode takes.
fn untranslated(stats: &DynStats) -> u64 {
    let (mut a, mut b) = twins(|rig| rig.load(CODE, &asm32(CODE, |a| a.nop().and_then(|_| a.hlt()))));
    let setup = run_both(&mut a, &mut b);
    (stats.instructions - stats.native) - (setup.instructions - setup.native)
}

#[test]
fn selectors_are_read_and_pushed_in_translated_code() {
    // MOV r/m, Sreg and PUSH Sreg of both sizes (a 32-bit push writes the
    // selector's word of the slot), and CLI, 100 times.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ecx, 100u32)?;
            a.mov(ebx, 0xFFFF_FFFFu32)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.mov(word_ptr(DATA), ds)?;
            a.mov(ebx, ss)?;
            a.mov(si, es)?;
            a.push(0xFFFF_FFFFu32)?;
            a.pop(eax)?;
            a.push(fs)?; // PUSHD FS over the slot of FFFFFFFFh
            a.pop(eax)?;
            a.db(&[0x66, 0x0F, 0xA8])?; // PUSHW GS
            a.pop(dx)?;
            a.cli()?;
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 0x100)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax(), 0xFFFF_0000 | DATA32 as u32, "PUSHD FS writes the low word");
    assert_eq!((b.cpu.ebx(), b.cpu.esi() & 0xFFFF), (DATA32 as u32, DATA32 as u32));
    assert_eq!(b.read32(DATA) & 0xFFFF, DATA32 as u32);
    if AVAILABLE {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
    }
}

/// Ring 3 code that runs CLI with IOPL `iopl`, and the #GP it may raise
/// recorded.
fn cli_at_ring_3(iopl: u32) -> Rig {
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.load(CODE, &asm32(CODE, |a| {
            a.pushfd()?;
            a.or(dword_ptr(esp), (iopl << 12) as i32)?;
            a.popfd()?;
            to_ring3(a)
        }));
        rig.ring3(|a| {
            a.mov(ebx, 1u32)?;
            a.cli()?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        });
    });
    run_both(&mut a, &mut b);
    b
}

#[test]
fn cli_above_iopl_is_a_general_protection_fault() {
    let b = cli_at_ring_3(3);
    assert_eq!((b.recorded().0, b.cpu.ebx()), (0, 2), "no fault");
    let b = cli_at_ring_3(0);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[1], b.cpu.ebx()), (GP as u32, RING3 + 5, 1), "#GP at the CLI");
}

#[test]
fn a_ret_poked_into_an_unrolled_loop_is_run_where_it_is_not_translated_again() {
    // The Doom engine's spans: a RET poked over the first byte of one of
    // an unrolled loop's groups, the loop called, the byte put back, for
    // each group in turn, 50 times over. After a few translations the
    // blocks watch those bytes instead: they stop where the RET is, and
    // the interpreter runs it.
    const GROUPS: u32 = 32;
    let unrolled = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(unrolled, &asm32(unrolled, |a| {
            for _ in 0..GROUPS {
                a.add(eax, ebx)?; // 01 D8
                a.inc(ebx)?;
            }
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(eax, eax)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, 50u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            let mut inner = a.create_label();
            a.xor(esi, esi)?;
            a.set_label(&mut inner)?;
            a.mov(byte_ptr(esi + unrolled), 0xC3)?;
            a.call(unrolled as u64)?;
            a.mov(byte_ptr(esi + unrolled), 0x01)?;
            a.add(esi, 3)?;
            a.cmp(esi, (GROUPS * 3) as i32)?;
            a.jb(inner)?;
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    // Each call runs 0 to 31 groups: EBX counts them.
    assert_eq!(b.cpu.ebx(), 50 * (0..GROUPS).sum::<u32>());
    if AVAILABLE {
        assert!(stats.watched > 1000, "{:?}", stats);
        assert!(stats.blocks < 300, "translated again and again: {:?}", stats);
    }
}

#[test]
fn flags_are_right_where_a_poked_ret_leaves_an_unrolled_loop() {
    // As in the test before, but the code after the call reads the flags.
    // They are those of the group before the RET. Where there is no RET,
    // the next group sets them all again before anything reads them. The
    // code computes an INC's flags for the way out before the RET, and
    // records an ADD's operands (`flags::Plan::record`).
    const GROUPS: u32 = 32;
    let unrolled = CODE + 0x1000;
    let top = CODE + 0x40;
    for inc in [true, false] {
        // ADD EAX, EBX (01 D8), and INC EBX or ADD EBX, 1.
        let group = if inc { 3 } else { 5 };
        let (mut a, mut b) = twins(|rig| {
            rig.load(
                unrolled,
                &asm32(unrolled, |a| {
                    for _ in 0..GROUPS {
                        a.add(eax, ebx)?;
                        if inc {
                            a.inc(ebx)?;
                        } else {
                            a.add(ebx, 1)?;
                        }
                    }
                    a.ret()
                }),
            );
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    a.xor(eax, eax)?;
                    a.xor(ebp, ebp)?;
                    a.mov(ebx, 0x7654_3210u32)?;
                    a.mov(ecx, 50u32)?;
                    a.jmp(top as u64)
                }),
            );
            rig.load(
                top,
                &asm32(top, |a| {
                    let mut inner = a.create_label();
                    a.xor(esi, esi)?;
                    a.set_label(&mut inner)?;
                    a.mov(byte_ptr(esi + unrolled), 0xC3)?;
                    a.call(unrolled as u64)?;
                    a.pushfd()?;
                    a.pop(edi)?;
                    a.and(edi, 0x8D5)?;
                    a.rol(ebp, 1)?;
                    a.add(ebp, edi)?;
                    a.mov(byte_ptr(esi + unrolled), 0x01)?;
                    a.add(esi, group)?;
                    a.cmp(esi, GROUPS as i32 * group)?;
                    a.jb(inner)?;
                    a.dec(ecx)?;
                    a.jnz(top as u64)?;
                    a.hlt()
                }),
            );
        });
        let stats = run_both(&mut a, &mut b);
        if AVAILABLE {
            assert!(stats.watched > 1000, "{stats:?}");
        }
    }
}

#[test]
fn an_immediate_poked_before_each_loop_is_read_where_it_is() {
    // The Doom engine's columns: the step poked into the immediate of the
    // loop's ADD before each run of it; and likewise a MOV's, an AND's on
    // memory and a sign-extended one's. Blocks translated once those bytes
    // are watched read them, and run without leaving at them.
    let fns = [CODE + 0x1000, CODE + 0x1100, CODE + 0x1200, CODE + 0x1300];
    let top = CODE + 0x40;
    let data = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(fns[0], &asm32(fns[0], |a| {
            let mut again = a.create_label();
            a.mov(ecx, 16u32)?;
            a.set_label(&mut again)?;
            a.add(ebp, 0x1234_5678)?; // 81 C5 imm32, at + 5
            a.dec(ecx)?;
            a.jnz(again)?;
            a.ret()
        }));
        rig.load(fns[1], &asm32(fns[1], |a| {
            a.mov(edx, 0x0BAD_F00Du32)?; // BA imm32
            a.add(edi, edx)?;
            a.ret()
        }));
        rig.load(fns[2], &asm32(fns[2], |a| {
            a.and(dword_ptr(data), 0x7FFF_FFFF)?; // 81 25 disp32 imm32
            a.ret()
        }));
        rig.load(fns[3], &asm32(fns[3], |a| {
            a.sub(esi, 0x12)?; // 83 EE imm8
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebp, ebp)?;
            a.xor(edi, edi)?;
            a.xor(esi, esi)?;
            a.mov(dword_ptr(data), 0xFFFF_FFFFu32 as i32)?;
            a.mov(ebx, 200u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.imul_3(eax, ebx, 0x0101_0101)?;
            a.mov(dword_ptr(fns[0] + 7), eax)?;
            a.mov(dword_ptr(fns[1] + 1), eax)?;
            a.mov(dword_ptr(fns[2] + 6), eax)?;
            a.mov(byte_ptr(fns[3] + 2), al)?;
            for f in fns {
                a.call(f as u64)?;
            }
            a.dec(ebx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    let steps = (1..=200u32).map(|n| n.wrapping_mul(0x0101_0101));
    let sum = steps.clone().fold(0u32, |s, v| s.wrapping_add(v));
    assert_eq!((b.cpu.ebp(), b.cpu.edi()), (sum.wrapping_mul(16), sum));
    let bytes = steps.clone().fold(0u32, |s, v| s.wrapping_sub(v as u8 as i8 as u32));
    assert_eq!(b.cpu.esi(), bytes);
    assert_eq!(b.cpu.bus.read_32(data as usize), steps.fold(!0, |s, v| s & v));
    if AVAILABLE {
        assert!(stats.watched < 20, "left at the poked immediates: {:?}", stats);
        assert!(stats.blocks < 100, "translated again and again: {:?}", stats);
    }
}

#[test]
fn displacements_poked_before_each_loop_are_read_where_they_are() {
    // The Build engine's columns (Witchaven): the address of each
    // column's palette poked into the displacement of the loop's
    // `MOV AL, [ESI+disp32]` before each run of it; and likewise a byte
    // displacement, sign-extended, and a 16-bit address's, which wraps at
    // 64 KB. Blocks translated once those bytes are watched read them, and
    // run without leaving at them.
    let fns = [CODE + 0x1000, CODE + 0x1100, CODE + 0x1200];
    let top = CODE + 0x40;
    let table = CODE + 0x3000;
    let low = 0x9000u32;
    let code = |at: u32, load: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
        asm32(at, |a| {
            a.xor(eax, eax)?;
            load(a)?;
            a.add(edi, eax)?;
            a.ret()
        })
    };
    let fn0 = code(fns[0], &|a| a.mov(al, byte_ptr(esi + 0x1234_5678))); // 8A 86 disp32
    let fn1 = code(fns[1], &|a| a.mov(al, byte_ptr(edx + 0x55))); // 8A 42 disp8
    let fn2 = code(fns[2], &|a| a.mov(al, byte_ptr(bx + 0x5A5A))); // 67 8A 87 disp16
    let marker =
        |bytes: &[u8], m: &[u8]| bytes.windows(m.len()).position(|w| w == m).unwrap() as u32;
    let at0 = fns[0] + marker(&fn0, &0x1234_5678u32.to_le_bytes());
    let at1 = fns[1] + marker(&fn1, &[0x55]);
    let at2 = fns[2] + marker(&fn2, &0x5A5Au16.to_le_bytes());
    let (mut a, mut b) = twins(|rig| {
        for i in 0..0x400u32 {
            rig.write32(table + 4 * i, i.wrapping_mul(0x0305_0709));
        }
        for i in 0..0x80u32 {
            rig.write32(low + 4 * i, i.wrapping_mul(0x0B0D_1113));
        }
        rig.load(fns[0], &fn0);
        rig.load(fns[1], &fn1);
        rig.load(fns[2], &fn2);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(edi, edi)?;
                a.mov(esi, 5u32)?;
                a.mov(edx, table + 0x200)?;
                // BX + disp16 = low + n, past 64 KB before the wrap.
                a.mov(ebx, 0xF000u32)?;
                a.mov(ecx, 200u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(
            top,
            &asm32(top, |a| {
                // EAX = table + 3 * n; the byte displacement -0x80 + n.
                a.lea(eax, dword_ptr(ecx + ecx * 2 + table))?;
                a.mov(dword_ptr(at0), eax)?;
                a.lea(eax, dword_ptr(ecx - 0x80))?;
                a.mov(byte_ptr(at1), al)?;
                a.lea(eax, dword_ptr(ecx + (low + 0x1000) as i32))?;
                a.mov(word_ptr(at2), ax)?;
                for f in fns {
                    a.call(f as u64)?;
                }
                a.dec(ecx)?;
                a.jnz(top as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let byte = |addr: u32| b.cpu.bus.read_8(addr as usize) as u32;
    let sum = (1..=200u32)
        .map(|n| {
            let d8 = (n.wrapping_sub(0x80) as u8 as i8) as i32;
            byte(table + 3 * n + 5)
                + byte((table as i32 + 0x200 + d8) as u32)
                + byte((0xF000 + low + 0x1000 + n) & 0xFFFF)
        })
        .sum::<u32>();
    assert_eq!(b.cpu.edi(), sum);
    if AVAILABLE {
        assert!(
            stats.watched < 20,
            "left at the poked displacements: {:?}",
            stats
        );
        assert!(
            stats.blocks < 100,
            "translated again and again: {:?}",
            stats
        );
    }
}

#[test]
fn immediates_poked_into_one_block_before_each_call_are_read_where_they_are() {
    // SkyNET's span setup: the steps poked into the immediates of three
    // ADDs of one block before each call of it, twelve bytes in three
    // places. Those are pokes too: the block is translated once they are
    // watched, and not again.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            f,
            &asm32(f, |a| {
                a.db(&[0x81, 0xC5, 0, 0, 0, 0])?; // add ebp, imm32
                a.db(&[0x81, 0xC7, 0, 0, 0, 0])?; // add edi, imm32
                a.db(&[0x81, 0xC6, 0, 0, 0, 0])?; // add esi, imm32
                a.ret()
            }),
        );
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebp, ebp)?;
                a.xor(edi, edi)?;
                a.xor(esi, esi)?;
                a.mov(ebx, 300u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(
            top,
            &asm32(top, |a| {
                a.imul_3(eax, ebx, 0x0101_0101)?;
                a.mov(dword_ptr(f + 2), eax)?;
                a.mov(dword_ptr(f + 8), ebx)?;
                a.not(eax)?;
                a.mov(dword_ptr(f + 14), eax)?;
                a.call(f as u64)?;
                a.dec(ebx)?;
                a.jnz(top as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let steps = (1..=300u32).map(|n| n.wrapping_mul(0x0101_0101));
    let sum = steps.clone().fold(0u32, |s, v| s.wrapping_add(v));
    let nots = steps.fold(0u32, |s, v| s.wrapping_add(!v));
    assert_eq!(
        (b.cpu.ebp(), b.cpu.edi(), b.cpu.esi()),
        (sum, (1..=300).sum(), nots)
    );
    if AVAILABLE {
        assert!(stats.stale < 10, "{:?}", stats);
        assert!(
            stats.watched < 10,
            "left at the poked immediates: {:?}",
            stats
        );
    }
}

#[test]
fn twelve_immediates_poked_into_one_block_are_read_where_they_are() {
    // Riverworld's transform setup: the twelve factors of a matrix poked
    // into the immediates of one block before each call of it. Those
    // are pokes too, however many runs of them a block has, up to
    // `block::POKES`.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            f,
            &asm32(f, |a| {
                for _ in 0..12 {
                    a.db(&[0x81, 0xC5, 0, 0, 0, 0])?; // add ebp, imm32
                }
                a.ret()
            }),
        );
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebp, ebp)?;
                a.mov(ebx, 300u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(
            top,
            &asm32(top, |a| {
                for i in 0..12u32 {
                    a.imul_3(eax, ebx, 0x0101_0101 * (i as i32 + 1))?;
                    a.mov(dword_ptr(f + 2 + 6 * i), eax)?;
                }
                a.call(f as u64)?;
                a.dec(ebx)?;
                a.jnz(top as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let sum: u32 = (1..=300).sum();
    assert_eq!(b.cpu.ebp(), sum.wrapping_mul(78 * 0x0101_0101));
    if AVAILABLE {
        assert!(stats.stale < 10, "{:?}", stats);
        assert!(
            stats.watched < 10,
            "left at the poked immediates: {:?}",
            stats
        );
    }
}

#[test]
fn byte_immediates_poked_into_one_block_are_sign_extended() {
    // A byte poked into the sign-extended immediates of a three-operand
    // IMUL of registers, its 16-bit form and a 16-bit ADD, half the time
    // negative. Read where they are, they are sign-extended as decoded.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            f,
            &asm32(f, |a| {
                a.db(&[0x6B, 0xC3, 0])?; // imul eax, ebx, imm8
                a.db(&[0x01, 0xC5])?; // add ebp, eax
                a.db(&[0x66, 0x6B, 0xC3, 0])?; // imul ax, bx, imm8
                a.db(&[0x66, 0x01, 0xC7])?; // add di, ax
                a.db(&[0x66, 0x83, 0xC6, 0])?; // add si, imm8
                a.ret()
            }),
        );
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebp, ebp)?;
                a.xor(edi, edi)?;
                a.xor(esi, esi)?;
                a.mov(ebx, 300u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(
            top,
            &asm32(top, |a| {
                a.imul_3(ecx, ebx, 37)?;
                a.mov(byte_ptr(f + 2), cl)?;
                a.mov(byte_ptr(f + 8), cl)?;
                a.mov(byte_ptr(f + 15), cl)?;
                a.call(f as u64)?;
                a.dec(ebx)?;
                a.jnz(top as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let factor = |n: u32| n.wrapping_mul(37) as u8 as i8 as i32 as u32;
    let products = (1..=300u32).fold(0u32, |s, n| s.wrapping_add(n.wrapping_mul(factor(n))));
    let factors = (1..=300u32).fold(0u16, |s, n| s.wrapping_add(factor(n) as u16));
    assert_eq!(
        (b.cpu.ebp(), b.cpu.edi(), b.cpu.esi()),
        (products, products & 0xFFFF, factors as u32)
    );
    if AVAILABLE {
        assert!(stats.stale < 10, "{:?}", stats);
        assert!(
            stats.watched < 10,
            "left at the poked immediates: {:?}",
            stats
        );
    }
}

/// A loop at `top`, one block, that works out a value into ECX
/// (`value`), stores it twice into the dword of its own later
/// instructions (`body`) that holds `marker` as assembled (the second
/// store changing nothing), and runs them, EBX times.
fn self_poking_loop(
    top: u32,
    marker: u32,
    value: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy,
    body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy,
) -> Vec<u8> {
    let code = |poke: u32| {
        asm32(top, |a| {
            value(a)?;
            a.mov(dword_ptr(poke), ecx)?; // 89 0D disp32
            a.mov(dword_ptr(poke), ecx)?;
            body(a)?;
            a.dec(ebx)?;
            a.jnz(top as u64)?;
            a.hlt()
        })
    };
    let first = code(top);
    let at = first
        .windows(4)
        .rposition(|w| w == marker.to_le_bytes())
        .expect("the marker");
    code(top + at as u32)
}

#[test]
fn an_immediate_a_block_pokes_just_ahead_of_itself_is_read_where_it_is() {
    // SkyNET's texture mappers: each span's step stored into the
    // immediate of an ADD after the store, in the same block, which then
    // runs. Once those bytes are watched, the store no longer stops the
    // block to have it translated again: it goes on and reads them.
    let top = CODE + 0x40;
    let data = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebp, ebp)?;
                a.mov(dword_ptr(data), 0)?;
                a.mov(ebx, 300u32)?;
                a.jmp(top as u64)
            }),
        );
        let step = |a: &mut CodeAssembler| a.imul_3(ecx, ebx, 0x0101_0101);
        let body = |a: &mut CodeAssembler| {
            a.add(dword_ptr(data), ebp)?;
            a.add(ebp, 0x1234_5678) // 81 C5 imm32
        };
        rig.load(top, &self_poking_loop(top, 0x1234_5678, step, body));
    });
    let stats = run_both(&mut a, &mut b);
    let steps: Vec<u32> = (1..=300u32)
        .rev()
        .map(|n| n.wrapping_mul(0x0101_0101))
        .collect();
    let (mut total, mut sum) = (0u32, 0u32);
    for s in steps {
        sum = sum.wrapping_add(total);
        total = total.wrapping_add(s);
    }
    assert_eq!(
        (b.cpu.ebp(), b.cpu.bus.read_32(data as usize)),
        (total, sum)
    );
    if AVAILABLE {
        assert!(stats.smc < 10, "stopped at the stores: {:?}", stats);
        assert!(stats.blocks < 60, "translated again and again: {:?}", stats);
    }
}

#[test]
fn an_imul_factor_a_block_pokes_just_ahead_of_itself_is_read_where_it_is() {
    // Riverworld's transforms: the factors poked into three-operand
    // IMULs (of memory here, which needs all three temporaries) just
    // ahead of them. The IMULs read them where they are, without
    // leaving the block.
    let top = CODE + 0x40;
    let data = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(ebp, ebp)?;
                a.mov(dword_ptr(data), 3)?;
                a.mov(ebx, 300u32)?;
                a.jmp(top as u64)
            }),
        );
        let factor = |a: &mut CodeAssembler| a.imul_3(ecx, ebx, 0x0101_0101);
        let body = |a: &mut CodeAssembler| {
            a.imul_3(eax, dword_ptr(data), 0x1234_5678)?; // 69 05 disp32 imm32
            a.add(ebp, eax)
        };
        rig.load(top, &self_poking_loop(top, 0x1234_5678, factor, body));
    });
    let stats = run_both(&mut a, &mut b);
    let sum = (1..=300u32).fold(0u32, |s, n| {
        s.wrapping_add(n.wrapping_mul(0x0101_0101).wrapping_mul(3))
    });
    assert_eq!(b.cpu.ebp(), sum);
    if AVAILABLE {
        assert!(stats.watched < 10, "left at the poked factor: {:?}", stats);
        assert!(stats.blocks < 60, "translated again and again: {:?}", stats);
    }
}

#[test]
fn mmx_shift_counts_poked_before_each_loop_are_read_where_they_are() {
    // Delta Force's terrain loop: the counts of its PSLLDs poked before
    // each run of it, here with a PSRAW too and counts from 1 to 200
    // (PSLLD) and 0 to 127 (PSRAW), most of them past the lanes' width
    // and many past 63. The shifts read them where they are, without
    // leaving the block at them.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        rig.load(f, &asm32(f, |a| {
            let mut again = a.create_label();
            a.mov(ecx, 8u32)?; // B9 imm32
            a.set_label(&mut again)?;
            a.movq(mm0, mm2)?; // 0F 6F C2, at + 5
            a.pslld(mm0, 3)?; // 0F 72 F0 imm8, at + 8
            a.movq(mm3, mm2)?; // 0F 6F DA, at + 12
            a.psraw(mm3, 1)?; // 0F 71 E3 imm8, at + 15
            a.paddd(mm1, mm0)?;
            a.paddw(mm1, mm3)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.pxor(mm1, mm1)?;
            a.mov(ebx, 200u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.imul_3(eax, ebx, 0x8765_4321u32 as i32)?;
            a.movd(mm2, eax)?;
            a.punpckldq(mm2, mm2)?;
            a.mov(byte_ptr(f + 11), bl)?;
            a.mov(eax, ebx)?;
            a.xor(eax, 0x40)?;
            a.mov(byte_ptr(f + 18), al)?;
            a.call(f as u64)?;
            a.dec(ebx)?;
            a.jnz(top as u64)?;
            a.movd(eax, mm1)?;
            a.psrlq(mm1, 32)?;
            a.movd(edx, mm1)?;
            a.emms()?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    // MM1's lanes as the program adds them up.
    let (mut lo, mut hi) = (0u32, 0u32);
    for n in (1..=200u32).rev() {
        let v = n.wrapping_mul(0x8765_4321);
        let d = if n < 32 { v << n } else { 0 };
        let w = |x: u16| {
            let sh = (n ^ 0x40).min(15);
            ((x as i16) >> sh) as u16
        };
        let words = [w(v as u16), w((v >> 16) as u16)];
        for _ in 0..8 {
            let add = |acc: u32| {
                let acc = acc.wrapping_add(d);
                let l = (acc as u16).wrapping_add(words[0]);
                let h = ((acc >> 16) as u16).wrapping_add(words[1]);
                l as u32 | (h as u32) << 16
            };
            lo = add(lo);
            hi = add(hi);
        }
    }
    assert_eq!((b.cpu.eax(), b.cpu.edx()), (lo, hi));
    // The ARM64 back end translates no MMX, and leaves at the shifts as
    // at any SIMD instruction.
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.watched < 10, "left at the poked counts: {:?}", stats);
        assert!(stats.blocks < 60, "translated again and again: {:?}", stats);
    }
}

#[test]
fn shift_counts_poked_before_each_call_are_read_where_they_are() {
    // Witchaven's masked columns: the count of their `SHR EBX, imm8`
    // poked before each run of the loop. Here a SHR and a SAR of a
    // register, a ROL of memory, and a SHL whose flags the code pushes
    // right after it, with counts made from the loop's 200 down to 1
    // (masked to 5 bits, so some are 0, which leaves the operand and the
    // flags as they were). Blocks translated once those bytes are watched
    // read the counts where they are, and run without leaving at them.
    let fns = [CODE + 0x1000, CODE + 0x1100, CODE + 0x1200, CODE + 0x1300];
    let top = CODE + 0x40;
    let data = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(fns[0], &asm32(fns[0], |a| {
            a.mov(eax, edx)?; // 2 bytes
            a.shr(eax, 3)?; // C1 E8 imm8, at + 2
            a.add(ebx, eax)?;
            a.ret()
        }));
        rig.load(fns[1], &asm32(fns[1], |a| {
            a.mov(eax, edx)?;
            a.sar(eax, 3)?; // C1 F8 imm8, at + 2
            a.add(esi, eax)?;
            a.ret()
        }));
        rig.load(fns[2], &asm32(fns[2], |a| {
            a.rol(dword_ptr(data), 3)?; // C1 05 disp32 imm8
            a.ret()
        }));
        rig.load(fns[3], &asm32(fns[3], |a| {
            a.cmp(edx, ebp)?; // 2 bytes
            a.mov(eax, edx)?; // 2 bytes
            a.shl(eax, 3)?; // C1 E0 imm8, at + 4
            a.pushfd()?;
            a.adc(edi, eax)?;
            a.pop(eax)?;
            a.and(eax, 0x8D5)?;
            a.add(ebp, eax)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(ebx, ebx)?;
            a.xor(esi, esi)?;
            a.xor(edi, edi)?;
            a.xor(ebp, ebp)?;
            a.mov(dword_ptr(data), 0x1234_5678)?;
            a.mov(ecx, 200u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            a.imul_3(edx, ecx, 0x8765_4321u32 as i32)?;
            a.mov(byte_ptr(fns[0] + 4), cl)?;
            a.mov(eax, ecx)?;
            a.xor(eax, 0x5A)?;
            a.mov(byte_ptr(fns[1] + 4), al)?;
            a.mov(byte_ptr(fns[2] + 6), dl)?;
            a.mov(eax, ecx)?;
            a.and(eax, 0x21)?;
            a.mov(byte_ptr(fns[3] + 6), al)?;
            for f in fns {
                a.call(f as u64)?;
            }
            a.dec(ecx)?;
            a.jnz(top as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    let (mut shr, mut sar, mut rol) = (0u32, 0u32, 0x1234_5678u32);
    for n in (1..=200u32).rev() {
        let v = n.wrapping_mul(0x8765_4321);
        shr = shr.wrapping_add(v >> (n & 31));
        sar = sar.wrapping_add(((v as i32) >> ((n ^ 0x5A) & 31)) as u32);
        rol = rol.rotate_left(v & 31);
    }
    assert_eq!((b.cpu.ebx(), b.cpu.esi()), (shr, sar));
    assert_eq!(b.cpu.bus.read_32(data as usize), rol);
    if AVAILABLE {
        assert!(stats.watched < 20, "left at the poked counts: {:?}", stats);
        assert!(stats.blocks < 100, "translated again and again: {:?}", stats);
    }
}

#[test]
fn a_displacement_a_block_pokes_just_ahead_of_itself_is_read_where_it_is() {
    // The same with the address of an ADD's operand: once its bytes are
    // watched, the block reads the address where it is, rather than
    // being translated again for each new one or leaving before the ADD.
    let top = CODE + 0x40;
    let table = CODE + 0x3000;
    let (mut a, mut b) = twins(|rig| {
        for i in 0..=200u32 {
            rig.write32(table + 4 * i, i * 3 + 1);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(edx, edx)?;
                a.mov(ebx, 200u32)?;
                a.jmp(top as u64)
            }),
        );
        let entry = |a: &mut CodeAssembler| a.lea(ecx, dword_ptr(ebx * 4 + table));
        // ADD EDX, [disp32]: 03 15 disp32.
        let body = |a: &mut CodeAssembler| a.add(edx, dword_ptr(0x1234_5678u64));
        rig.load(top, &self_poking_loop(top, 0x1234_5678, entry, body));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.edx(), (1..=200u32).map(|i| i * 3 + 1).sum::<u32>());
    if AVAILABLE {
        assert!(stats.watched < 20, "left at the poked address: {:?}", stats);
        assert!(stats.blocks < 60, "translated again and again: {:?}", stats);
    }
}

#[test]
fn an_opcode_poked_with_the_displacement_ahead_of_the_block_is_run_as_it_is_now() {
    // As above, but the loop also turns the ADD into a SUB and back
    // (03 15 and 2B 15 disp32) each time round. Once the opcode is
    // watched too, the displacement isn't read where it is: the block
    // leaves before the instruction where its watched bytes changed, and
    // the interpreter runs whichever is there.
    let top = CODE + 0x40;
    let table = CODE + 0x3000;
    let code = |op: u32, disp: u32| {
        asm32(top, |a| {
            a.lea(ecx, dword_ptr(ebx * 4 + table))?;
            a.mov(dword_ptr(disp), ecx)?;
            // AL = 2B (SUB) for an odd count, 03 (ADD) for an even one.
            a.mov(eax, ebx)?;
            a.and(eax, 1)?;
            a.imul_3(eax, eax, 0x28)?;
            a.add(eax, 3)?;
            a.mov(byte_ptr(op), al)?;
            a.add(edx, dword_ptr(0x1234_5678u64))?; // 03 15 disp32
            a.dec(ebx)?;
            a.jnz(top as u64)?;
            a.hlt()
        })
    };
    let first = code(top, top);
    let at = top
        + first
            .windows(4)
            .rposition(|w| w == 0x1234_5678u32.to_le_bytes())
            .unwrap() as u32;
    let (mut a, mut b) = twins(|rig| {
        for i in 0..=200u32 {
            rig.write32(table + 4 * i, i * 3 + 1);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(edx, edx)?;
                a.mov(ebx, 200u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(top, &code(at - 2, at));
    });
    let stats = run_both(&mut a, &mut b);
    let sum = (1..=200u32).fold(0u32, |sum, i| {
        if i % 2 == 1 {
            sum.wrapping_sub(i * 3 + 1)
        } else {
            sum.wrapping_add(i * 3 + 1)
        }
    });
    assert_eq!(b.cpu.edx(), sum);
    if AVAILABLE {
        assert!(stats.watched > 150, "{:?}", stats);
        assert!(stats.blocks < 60, "translated again and again: {:?}", stats);
    }
}

#[test]
fn a_modrm_changed_under_a_live_displacement_is_seen() {
    // A loop pokes the displacement of a `MOV AL, [ESI+disp32]` before
    // each call, as the Build engine does, and halfway through changes
    // its ModRM once, to `MOV AL, [EDX+disp32]`. The blocks read the
    // displacement where it is, but the ModRM isn't watched: the block
    // check sees it change, and the block is translated again.
    let f = CODE + 0x1000;
    let top = CODE + 0x40;
    let table = CODE + 0x3000;
    let func = asm32(f, |a| {
        a.xor(eax, eax)?;
        a.mov(al, byte_ptr(esi + 0x1234_5678))?; // 8A 86 disp32
        a.add(edi, eax)?;
        a.ret()
    });
    let disp = f + func
        .windows(4)
        .position(|w| w == 0x1234_5678u32.to_le_bytes())
        .unwrap() as u32;
    let (mut a, mut b) = twins(|rig| {
        for i in 0..0x400u32 {
            rig.write32(table + 4 * i, i.wrapping_mul(0x0305_0709));
        }
        rig.load(f, &func);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.xor(edi, edi)?;
                a.mov(esi, 5u32)?;
                a.mov(edx, 0x100u32)?;
                a.mov(ecx, 200u32)?;
                a.jmp(top as u64)
            }),
        );
        rig.load(
            top,
            &asm32(top, |a| {
                let mut same = a.create_label();
                a.lea(eax, dword_ptr(ecx + ecx * 2 + table))?;
                a.mov(dword_ptr(disp), eax)?;
                a.cmp(ecx, 100)?;
                a.jne(same)?;
                a.mov(byte_ptr(disp - 1), 0x82)?;
                a.set_label(&mut same)?;
                a.call(f as u64)?;
                a.dec(ecx)?;
                a.jnz(top as u64)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let byte = |addr: u32| b.cpu.bus.read_8(addr as usize) as u32;
    let sum = (1..=200u32)
        .map(|n| byte(table + 3 * n + if n > 100 { 5 } else { 0x100 }))
        .sum::<u32>();
    assert_eq!(b.cpu.edi(), sum);
    if AVAILABLE {
        assert!(
            stats.watched < 20,
            "left at the poked displacement: {:?}",
            stats
        );
        assert!(
            stats.blocks < 100,
            "translated again and again: {:?}",
            stats
        );
    }
}

#[test]
fn a_smaller_cs_limit_stops_a_linked_block() {
    // A loop of two linked blocks runs under a flat code segment, then
    // the same code under one whose limit ends inside the JNZ: #GP(0)
    // there, as the interpreter has it.
    let b_at = CODE + 0x80;
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0, b_at + 1, CODE_R0, 0x4));
        let head = asm32(CODE, |a| {
            a.mov(ecx, 100u32)?;
            a.xor(esi, esi)?;
            a.inc(edx)?;
            a.jmp(b_at as u64)
        });
        rig.load(CODE, &head);
        let top = CODE + 7;
        let body = asm32(b_at, |a| {
            a.dec(ecx)?; // 1 byte, at the limit - 1
            a.jnz(top as u64)?; // 2 bytes: its last is past the limit
            a.inc(esi)?;
            a.mov(ecx, 100u32)?;
            a.cmp(esi, 1)?;
            a.jne(0x10400u64)?;
            // The second time around: under the small segment.
            a.db(&[0xEA])?;
            a.dd(&[top])?;
            a.dw(&[FREE])?;
            a.hlt()
        });
        rig.load(b_at, &body);
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], stack[1]), (GP as u32, 0, b_at + 1));
}

#[test]
fn a_jump_past_a_smaller_cs_limit_faults_after_running_under_a_flat_one() {
    // Code that leaves for `far` 50 times under a flat code segment, whose
    // blocks check no limit, then once under a segment that ends before
    // `far`: #GP(0) on the instruction that leaves.
    let far = CODE + 0x800;
    for way in ["jmp", "jnz", "call", "ret", "jmp register", "call register"] {
        // INC and PUSH are a byte each.
        let leaves = CODE + 0x40;
        let at = leaves + 2;
        let (mut a, mut b) = twins(|rig| {
            rig.record(GP);
            rig.set_gdt(FREE, seg_desc(0, far - 1, CODE_R0, 0x4));
            let head = asm32(CODE, |a| {
                a.mov(ecx, 50u32)?;
                a.mov(eax, far)?;
                a.mov(ebp, esp)?;
                a.jmp(leaves as u64)
            });
            rig.load(CODE, &head);
            // (INC leaves ZF clear for the JNZ.)
            let code = asm32(leaves, |a| {
                a.inc(edx)?;
                a.push(eax)?;
                match way {
                    "jmp" => a.jmp(far as u64),
                    "jnz" => a.jnz(far as u64),
                    "call" => a.call(far as u64),
                    "ret" => a.ret(),
                    "jmp register" => a.jmp(eax),
                    _ => a.call(eax),
                }
            });
            rig.load(leaves, &code);
            let back = asm32(far, |a| {
                a.mov(esp, ebp)?;
                a.dec(ecx)?;
                a.jnz(leaves as u64)?;
                a.db(&[0xEA])?;
                a.dd(&[leaves])?;
                a.dw(&[FREE])
            });
            rig.load(far, &back);
        });
        run_both(&mut a, &mut b);
        let (vector, stack) = b.recorded();
        assert_eq!((vector, stack[0], stack[1]), (GP as u32, 0, at), "{way}");
        assert_eq!(b.cpu.edx(), 51, "{way}");
    }
}

/// A loop that calls a function in another page 50 times, then maps that
/// page to another function (with INVLPG if `flush`) and calls it 50 times
/// more. The links from the loop to the function and back are made under
/// the first translation; after the remap they must go wherever the
/// interpreter's fetch goes: to the new function after INVLPG, and without
/// it to the old one the TLB still has.
fn remapped_callee(flush: bool) -> u32 {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.load(0x31000, &asm32(0x31000, |a| {
            a.add(ebx, 1)?;
            a.ret()
        }));
        rig.load(0x32000, &asm32(0x31000, |a| {
            a.add(ebx, 100)?;
            a.ret()
        }));
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, 50u32)?;
            let mut first = a.create_label();
            a.set_label(&mut first)?;
            a.call(0x31000u64)?;
            a.dec(ecx)?;
            a.jnz(first)?;
            a.mov(dword_ptr(table + 0x31 * 4), 0x32003u32)?;
            if flush {
                a.invlpg(ptr(0x31000))?;
            }
            a.mov(ecx, 50u32)?;
            let mut second = a.create_label();
            a.set_label(&mut second)?;
            a.call(0x31000u64)?;
            a.dec(ecx)?;
            a.jnz(second)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    b.cpu.ebx()
}

#[test]
fn a_link_to_a_page_the_tlb_lost_looks_it_up_as_the_fetch_would() {
    // Each time around, the loop clears the Accessed bit of the callee's
    // page and loads CR3 again (the TLB forgets it), then calls the
    // function there: the link's guard looks the page up as the
    // interpreter's fetch of the call's target does, setting the bit. The
    // timer interrupts all of it.
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        // IRQ 0's handler counts in EDI, and sums the Accessed bit as it
        // finds it in EBP.
        rig.handler(0x08, 0, |a| {
            a.push(eax)?;
            a.inc(edi)?;
            a.mov(eax, dword_ptr(table + 0x31 * 4))?;
            a.and(eax, 0x20)?;
            a.add(ebp, eax)?;
            a.mov(al, 0x20)?;
            a.out(0x20, al)?;
            a.pop(eax)?;
            a.iretd()
        });
        rig.load(0x31000, &asm32(0x31000, |a| {
            a.add(ebx, esi)?;
            a.ret()
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            start_timer(a)?;
            a.mov(ecx, 20000u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.and(dword_ptr(table + 0x31 * 4), !0x20u32 as i32)?;
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.inc(esi)?;
            a.call(0x31000u64)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.cli()?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 10, "IRQ 0 came {} times", b.cpu.edi());
    if AVAILABLE {
        assert!(b.cpu.dynrec.calls().unwrap().fetch > 100, "{:?}", stats);
    }
}

/// Page tables that map the first 8 MB as they are, set up by `rig`, and
/// the code at CODE that turns paging on and jumps to `start`.
fn identity_map_of_8_mb(rig: &mut Rig, start: u32) {
    let (dir, tables) = (0x80000u32, 0x81000u32);
    rig.write32(dir, tables | 3);
    rig.write32(dir + 4, (tables + 0x1000) | 3);
    for i in 0..2048u32 {
        rig.write32(tables + 4 * i, (i << 12) | 3);
    }
    rig.load(
        CODE,
        &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.jmp(start as u64)
        }),
    );
}

/// A loop calls a function in its own page, which reads through EBX. After
/// 100 calls, which make the return's link, that is a page 4 MB above the
/// code's, whose translation takes the code's place in the TLB. The
/// interpreter's fetch goes on in its page without looking it up again, and
/// so must the return.
#[test]
fn a_return_within_its_page_leaves_the_tlb_alone() {
    let (mut a, mut b) = twins(|rig| {
        identity_map_of_8_mb(rig, 0x30000);
        rig.load(0x30800, &asm32(0x30800, |a| {
            a.add(edx, dword_ptr(ebx))?;
            a.ret()
        }));
        rig.load(0x30000, &asm32(0x30000, |a| {
            a.mov(ebx, DATA)?;
            a.mov(ecx, 3000u32)?;
            let (mut top, mut near) = (a.create_label(), a.create_label());
            a.set_label(&mut top)?;
            a.call(0x30800u64)?;
            a.cmp(ecx, 2900u32)?;
            a.jne(near)?;
            a.mov(ebx, 0x43_0000u32)?;
            a.set_label(&mut near)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 0x43_0000);
}

/// A block reads a page 4 MB above its own, whose translation takes its
/// page's place in the TLB, and runs on into its page's last 15 bytes. There
/// the interpreter's fetch looks its own page up as well as the next one.
/// The code then loops in another page, where batches end.
#[test]
fn code_in_its_pages_tail_looks_its_own_page_up_as_the_fetch_would() {
    let (mut a, mut b) = twins(|rig| {
        identity_map_of_8_mb(rig, 0x32000);
        rig.load(0x32000, &asm32(0x32000, |a| {
            a.mov(ecx, 60u32)?;
            // The next page's translation, which the tail's code needs.
            a.add(edx, dword_ptr(0x31000))?;
            a.jmp(0x30FE0u64)
        }));
        let tail = asm32(0x30FE0, |a| {
            a.add(edx, dword_ptr(0x43_0000))?;
            for _ in 0..15 {
                a.inc(edx)?;
            }
            a.jmp(0x32800u64)
        });
        assert!(0x30FE0 + tail.len() > 0x30FF5 && 0x30FE0 + tail.len() <= 0x31000);
        rig.load(0x30FE0, &tail);
        rig.load(0x32800, &asm32(0x32800, |a| {
            a.mov(esi, 700u32)?;
            let mut wait = a.create_label();
            a.set_label(&mut wait)?;
            a.add(edi, esi)?;
            a.dec(esi)?;
            a.jnz(wait)?;
            a.dec(ecx)?;
            a.jnz(0x30FE0u64)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ecx(), 0);
}

/// A block changes its own page's table entry, without a flush, and has the
/// TLB lose the page and get it again: the new one, whose code decrements
/// where the old one's increments. The interpreter goes on with the old
/// page's code up to the last 15 bytes, and looks the page up there.
#[test]
fn code_in_its_pages_tail_follows_the_pages_remapping() {
    let (mut a, mut b) = twins(|rig| {
        identity_map_of_8_mb(rig, 0x32000);
        rig.load(0x32000, &asm32(0x32000, |a| {
            a.mov(ecx, 60u32)?;
            a.xor(edx, edx)?;
            a.add(ebx, dword_ptr(0x31000))?;
            a.jmp(0x30FC0u64)
        }));
        for (page, down) in [(0x30000, false), (0x50000, true)] {
            let code = asm32(0x30FC0, |a| {
                a.mov(dword_ptr(0x81000 + 4 * 0x30), 0x50003u32)?;
                a.add(ebx, dword_ptr(0x43_0000))?;
                a.add(ebx, dword_ptr(0x30100))?;
                for _ in 0x30FD6..0x30FF9 {
                    if down { a.dec(edx)? } else { a.inc(edx)? }
                }
                a.jmp(0x32800u64)
            });
            assert_eq!(code.len(), 0x3E);
            rig.load(page + 0xFC0, &code);
        }
        rig.load(0x32800, &asm32(0x32800, |a| {
            // The old page again, and a loop where batches end.
            a.mov(dword_ptr(0x81000 + 4 * 0x30), 0x30003u32)?;
            a.mov(eax, cr3)?;
            a.mov(cr3, eax)?;
            a.mov(esi, 700u32)?;
            let mut wait = a.create_label();
            a.set_label(&mut wait)?;
            a.add(edi, esi)?;
            a.dec(esi)?;
            a.jnz(wait)?;
            a.add(ebx, dword_ptr(0x31000))?;
            a.dec(ecx)?;
            a.jnz(0x30FC0u64)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // 27 up to 30FF0h and 8 down after it, and more of them down in the few
    // rounds where a batch ends within the code, which ends the window.
    let up = b.cpu.edx();
    assert!(up > 1000 && up <= 60 * (27 - 8), "{up}");
}

#[test]
fn links_to_another_page_follow_its_remapping() {
    assert_eq!(remapped_callee(true), 50 + 5000);
    assert_eq!(remapped_callee(false), 100, "the TLB keeps the old translation");
}

/// A loop whose block runs on into the last 15 bytes of its page, where
/// the interpreter's fetch looks the next page up, which walks the page
/// tables the first time (setting its accessed bit), or every time where it
/// isn't there. Translated code must leave that to the interpreter where
/// the TLB doesn't hold the page. (The loop ends before the first batch
/// does, where the interpreter would run some of its instructions and look
/// the page up anyway.) Returns the next page's table entry.
fn loop_in_a_page_tail(next_present: bool) -> u32 {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        if !next_present {
            rig.write32(table + 0x31 * 4, 0);
        }
        // From 30FE8h to the page's last byte: the tail's instructions from
        // 30FF1h on, and the jump back at its end.
        let body = asm32(0x30FE8, |a| {
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.mov(eax, 0x1234_5678u32)?;
            a.add(ebx, 1)?;
            a.inc(edx)?;
            a.add(esi, 2)?;
            a.add(edi, 3)?;
            a.dec(ecx)?;
            a.jz(CODE as u64 + 0x100)?;
            a.jmp(top)
        });
        assert_eq!(body.len(), 0x31000 - 0x30FE8, "the loop ends at the page's end");
        rig.load(0x30FE8, &body);
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.mov(ecx, 20u32)?;
            a.jmp(0x30FE8u64)
        });
        rig.load(CODE, &code);
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| a.hlt()));
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.cpu.ebx(), b.cpu.edx(), b.cpu.edi()), (20, 20, 60));
    b.read32(table + 0x31 * 4)
}

#[test]
fn a_block_into_its_pages_tail_looks_the_next_page_up_as_the_interpreter_does() {
    assert_eq!(loop_in_a_page_tail(true), 0x31023, "the fetch set the next page's accessed bit");
    assert_eq!(loop_in_a_page_tail(false), 0);
}

/// A loop that calls a function in another page 1000 times from a call
/// whose return address is in the last 15 bytes of its page (30FF6h), as
/// compiled code's calls often are, with paging on and the next page's
/// table entry `next` (31003h: present, after it in RAM). Returns the
/// recompiler's counts and the entry after the run.
fn returns_into_a_page_tail(next: u32) -> (DynStats, u32) {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x31 * 4, next);
        rig.load(0x32000, &asm32(0x32000, |a| {
            a.add(ebx, ecx)?;
            a.ret()
        }));
        let body = asm32(0x30FE8, |a| {
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.add(esi, 2)?;
            a.add(edi, 3)?;
            a.inc(edx)?;
            a.call(0x32000u64)?;
            // 30FF6h: the return site, and the loop's end.
            a.pop(ebp)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.jmp(CODE as u64 + 0x100)
        });
        assert_eq!(body.len(), 0x31000 - 0x30FE8, "the loop ends at the page's end");
        rig.load(0x30FE8, &body);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.mov(ecx, 1000u32)?;
            a.jmp(0x30FE8u64)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| a.hlt()));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!((b.cpu.ebx(), b.cpu.edx()), ((1..=1000u32).sum(), 1000));
    (stats, b.read32(table + 0x31 * 4))
}

#[test]
fn a_return_into_a_pages_tail_goes_on_in_a_block_there() {
    // The next page after this one in RAM, elsewhere (as a DLL's pages
    // under Windows mostly are), and not there.
    for (next, after) in [(0x31003, 0x31023), (0x35003, 0x35023), (0, 0)] {
        let (stats, entry) = returns_into_a_page_tail(next);
        assert_eq!(entry, after, "the fetch sets the next page's accessed bit");
        if TAIL_STARTS && next != 0 {
            // The return links to a block at 30FF6h, whose jump goes back
            // to the loop's: the loop runs without the execution loop.
            assert!(stats.runs < 100, "the returns went through the execution loop: {:?}", stats);
        }
    }
}

#[test]
fn a_block_starts_in_the_tail_of_rams_last_page() {
    // Paging maps the page at 31000h to RAM's last one, and the code
    // starts 14 bytes before its end: the block's start is in the tail,
    // and the next page's bytes would be past the end of RAM.
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        let top = rig.cpu.bus.ram().len() as u32 - 0x1000;
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x31 * 4, top | 3);
        rig.load(top + 0xFF2, &asm32(0x31FF2, |a| {
            a.inc(edx)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.jmp(0x31FF2u64)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| a.hlt()));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.edx(), a.cpu.edx());
}

/// How `across_a_page_boundary` runs its loop.
#[derive(Clone, Copy, Default)]
struct Across {
    /// Paging on, the page at 31000h mapped to `next`; else at 31000h.
    paging: bool,
    next: u32,
    /// The physical page the loop maps 31000h to after 500 times around,
    /// with other bytes there for the ADD's immediate.
    remap: Option<u32>,
    /// Whether the loop's first instruction writes the low byte of ECX
    /// into the ADD's last byte, in the next page.
    poke: bool,
}

/// A loop 1000 times around, whose `ADD EBX, 04030201h` starts at 30FFDh
/// and ends in the next page, where the loop goes on. Returns the
/// recompiler's counts, EBX, and how many instructions the interpreter ran
/// on the recompiler's rig.
fn across_a_page_boundary(how: Across) -> (DynStats, u32, u64) {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x31 * 4, how.next | 3);
        let body = asm32(0x30FF0, |a| {
            let mut top = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut top)?;
            if how.poke {
                a.mov(byte_ptr(0x31002u64), cl)?;
            } else {
                a.mov(eax, 0x1111_1111u32)?;
                a.nop()?;
            }
            a.add(esi, 2)?;
            a.add(edi, 3)?;
            a.inc(edx)?;
            a.add(ebx, 0x0403_0201u32)?;
            // 31003h, in the next page.
            a.dec(ecx)?;
            a.jz(done)?;
            if let Some(remap) = how.remap {
                a.cmp(ecx, 500u32)?;
                a.jne(top)?;
                a.mov(dword_ptr(table as u64 + 0x31 * 4), remap | 3)?;
                a.invlpg(ptr(0x31000u64))?;
            }
            a.jmp(top)?;
            a.set_label(&mut done)?;
            a.jmp(CODE as u64 + 0x100)
        });
        let add = &body[13..16];
        assert_eq!(add, &[0x81, 0xC3, 0x01], "the ADD starts 3 bytes before the page's end");
        rig.load(0x30FF0, &body[..16]);
        rig.load(if how.paging { how.next } else { 0x31000 }, &body[16..]);
        if let Some(remap) = how.remap {
            let mut there = body[16..].to_vec();
            there[..3].copy_from_slice(&[0x12, 0x13, 0x14]);
            rig.load(remap, &there);
        }
        let code = asm32(CODE, |a| {
            if how.paging {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
            }
            a.mov(ecx, 1000u32)?;
            a.jmp(0x30FF0u64)
        });
        rig.load(CODE, &code);
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| a.hlt()));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.edx(), 1000);
    let interpreted = b.cpu.executed - b.cpu.dynrec.counts().executed;
    (stats, b.cpu.ebx(), interpreted)
}

#[test]
fn an_instruction_into_the_next_page_runs_translated() {
    // Without paging, and with paging the next page after this one in RAM
    // and elsewhere.
    for how in [
        Across { next: 0x31000, ..Across::default() },
        Across { paging: true, next: 0x31000, ..Across::default() },
        Across { paging: true, next: 0x35000, ..Across::default() },
    ] {
        let (stats, total, interpreted) = across_a_page_boundary(how);
        assert_eq!(total, 0x0403_0201u32.wrapping_mul(1000));
        if TAIL_STARTS {
            assert!(interpreted < 100, "the interpreter ran {interpreted} instructions: {stats:?}");
            assert!(stats.runs < 100, "the loop went through the execution loop: {:?}", stats);
        }
    }
}

#[test]
fn an_instruction_into_the_next_page_follows_its_remapping() {
    let how = Across { paging: true, next: 0x35000, remap: Some(0x36000), ..Across::default() };
    let (stats, total, interpreted) = across_a_page_boundary(how);
    let sum = 0x0403_0201u32.wrapping_mul(500).wrapping_add(0x1413_1201u32.wrapping_mul(500));
    assert_eq!(total, sum, "the ADD's last bytes came from the page mapped there");
    if TAIL_STARTS {
        assert!(interpreted < 100, "the interpreter ran {interpreted} instructions: {stats:?}");
    }
}

#[test]
fn an_instruction_into_a_remapped_next_page_sees_the_flags_before_it() {
    // A loop whose ADD EBX, 04030201h has only its opcode in its page, at
    // 30FFFh, and the rest in page 31000h, mapped to 35000h. After 500
    // times around, the loop maps 31000h to 36000h, where the same opcode
    // goes on as ADC EBX, 04030201h. The block translated for the ADD, which
    // reads no flags, stops before it, and the ADC there now adds the carry
    // of the ADD ESI just before.
    let (dir, table) = (0x80000u32, 0x81000u32);
    let pte = table + 0x31 * 4;
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(pte, 0x35000 | 3);
        let mut body = asm32(0x30FF0, |a| {
            let mut top = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut top)?;
            a.mov(eax, 0x1111_1111u32)?;
            a.inc(edx)?;
            a.nop()?;
            a.mov(esi, 0xFFFF_FFFFu32)?;
            a.add(esi, 1)?;
            a.add(ebx, 0x0403_0201u32)?;
            // 31005h, in the next page. The CMP leaves CF clear where the
            // page is mapped elsewhere.
            a.dec(ecx)?;
            a.jz(done)?;
            a.cmp(ecx, 500u32)?;
            a.jne(top)?;
            a.mov(dword_ptr(pte as u64), 0x36003u32)?;
            a.invlpg(ptr(0x31000u64))?;
            a.jmp(top)?;
            a.set_label(&mut done)?;
            a.jmp(CODE as u64 + 0x100)
        });
        assert_eq!(
            &body[15..17],
            &[0x81, 0xC3],
            "the ADD's opcode ends the page"
        );
        rig.load(0x30FF0, &body[..16]);
        rig.load(0x35000, &body[16..]);
        body[16] = 0xD3;
        rig.load(0x36000, &body[16..]);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
                a.mov(ecx, 1000u32)?;
                a.jmp(0x30FF0u64)
            }),
        );
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| a.hlt()));
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.edx(), 1000);
    let sum = 0x0403_0201u32.wrapping_mul(1000).wrapping_add(500);
    assert_eq!(b.cpu.ebx(), sum, "each ADC added the carry");
}

#[test]
fn a_store_into_the_next_pages_bytes_of_an_instruction_is_seen() {
    // The loop writes the ADD's last byte, in the next page, from the
    // block the ADD is in.
    let sum = (1..=1000u32).fold(0u32, |sum, n| sum.wrapping_add(0x0003_0201 | (n & 0xFF) << 24));
    let poke = Across { poke: true, ..Across::default() };
    for how in [Across { next: 0x31000, ..poke }, Across { paging: true, next: 0x35000, ..poke }] {
        let (stats, total, _) = across_a_page_boundary(how);
        assert_eq!(total, sum);
        // Once its bytes there are watched, the block stops before the ADD
        // instead of being translated again for every store.
        assert!(stats.blocks < 100, "translated again and again: {stats:?}");
    }
}

#[test]
fn an_instruction_into_a_next_page_made_not_present_faults_on_it() {
    // A loop whose ADD runs on from 30FFDh into page 31000h, mapped to
    // 35000h. After 500 times around, the loop marks 31000h not present
    // (in the ADD's block, before it): the ADD's fetch then faults, with
    // CR2 on the next page, EIP on the ADD, and EBX as the 500th ADD left
    // it.
    let (dir, table) = (0x80000u32, 0x81000u32);
    let pte = table + 0x31 * 4;
    let before = |a: &mut CodeAssembler| {
        let mut on = a.create_label();
        a.cmp(ecx, 500u32)?;
        a.jne(on)?;
        a.mov(dword_ptr(pte as u64), 0u32)?;
        a.invlpg(ptr(0x31000u64))?;
        a.set_label(&mut on)?;
        a.inc(edx)
    };
    let top = 0x30FFD - asm32(0x30F00, before).len() as u32;
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(pte, 0x35000 | 3);
        rig.record(PF);
        let body = asm32(top, |a| {
            before(a)?;
            a.add(ebx, 0x0403_0201u32)?;
            a.dec(ecx)?;
            a.jmp(top as u64)
        });
        let add = (0x30FFD - top) as usize;
        assert_eq!(&body[add..add + 3], &[0x81, 0xC3, 0x01]);
        rig.load(top, &body[..add + 3]);
        rig.load(0x35000, &body[add + 3..]);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
                a.mov(ecx, 1000u32)?;
                a.jmp(top as u64)
            }),
        );
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    // A fetch at level 0 from a page not present: error code 0.
    assert_eq!((vector, stack[0], stack[1]), (PF as u32, 0, 0x30FFD));
    assert_eq!(b.cpu.cr2, 0x31000);
    assert_eq!(b.cpu.edx(), 501);
    assert_eq!(b.cpu.ebx(), 0x0403_0201u32.wrapping_mul(500));
    if TAIL_STARTS {
        let interpreted = b.cpu.executed - b.cpu.dynrec.counts().executed;
        assert!(
            interpreted < 100,
            "the interpreter ran {interpreted} instructions"
        );
    }
}

#[test]
fn a_segment_load_that_changes_which_segments_are_flat_goes_on_in_its_block() {
    let (mut a, mut b) = twins(|rig| {
        // DS for 64 KB at 40000h: not flat.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFFFF, DATA_R0, 0x4));
        let code = asm32(CODE, |a| {
            // DS loaded and put back within the block: its accesses between
            // go through its base, and the loop's link is taken.
            a.mov(ecx, 100u32)?;
            a.xor(ebx, ebx)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.push(ds)?;
            a.mov(ax, FREE as u32)?;
            a.mov(ds, ax)?;
            a.mov(dword_ptr(0x10), ecx)?;
            a.add(ebx, dword_ptr(0x10))?;
            a.pop(ds)?;
            a.mov(dword_ptr(0x50000), ebx)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            // DS flat or not, as the iteration before left it: the loop's
            // block runs in both, and leaves through its link only where
            // they are as it was entered with.
            a.mov(ecx, 50u32)?;
            let (mut top2, mut even, mut set) = (a.create_label(), a.create_label(), a.create_label());
            a.set_label(&mut top2)?;
            a.add(dword_ptr(0x3F00), ecx)?;
            a.test(ecx, 1)?;
            a.jz(even)?;
            a.mov(ax, FREE as u32)?;
            a.jmp(set)?;
            a.set_label(&mut even)?;
            a.mov(ax, DATA32 as u32)?;
            a.set_label(&mut set)?;
            a.mov(ds, ax)?;
            a.dec(ecx)?;
            a.jnz(top2)?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(ds, ax)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.read32(0x50000), (1..=100).sum::<u32>());
    assert_eq!(b.read32(0x40010), 1);
    // An iteration after an odd one runs with DS at 40000h.
    assert_eq!(b.read32(0x43F00), (1..50).filter(|n| n % 2 == 0).sum::<u32>());
    assert_eq!(b.read32(0x3F00), 50 + (1..50).filter(|n| n % 2 == 1).sum::<u32>());
}

/// FS 4 GB from 50000h (big), GS 256 bytes at 58000h, then `tail`.
fn big_and_small(tail: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> (Rig, Rig) {
    twins(|rig| {
        rig.record(GP);
        rig.set_gdt(FREE, seg_desc(0x50000, 0xF_FFFF, DATA_R0, 0xC));
        rig.set_gdt(FREE + 8, seg_desc(0x58000, 0xFF, DATA_R0, 0x4));
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.mov(ax, (FREE + 8) as u32)?;
            a.mov(gs, ax)?;
            a.mov(ecx, 40u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            // Constant offsets and others, in a big segment, a small one and
            // the flat DS: in RAM, in the video memory and across its start.
            a.add(dword_ptr(0x10).fs(), ecx)?;
            a.mov(eax, dword_ptr(0x10).fs())?;
            a.mov(dword_ptr(ecx * 4 + 0x100).fs(), eax)?;
            a.mov(word_ptr(0xFE).gs(), cx)?;
            a.add(dword_ptr(0xFC).gs(), eax)?;
            a.mov(byte_ptr(0xFF).gs(), cl)?;
            a.mov(dword_ptr(0xA0000 + 0x40), eax)?;
            a.add(eax, dword_ptr(0xA0000 + 0x40))?;
            a.mov(dword_ptr(0x9FFFE), eax)?;
            a.add(dword_ptr(0x5FFF0), eax)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            tail(a)?;
            a.hlt()
        }));
    })
}

#[test]
fn big_segments_and_constant_offsets_are_checked_as_the_interpreter_does() {
    // A dword at the small segment's end, then past it.
    let (mut a, mut b) = big_and_small(|a| {
        a.mov(ebx, 1u32)?;
        a.mov(dword_ptr(0xFC).gs(), ebx)?;
        a.mov(ebx, 2u32)?;
        a.mov(dword_ptr(0xFD).gs(), ebx)?;
        a.mov(ebx, 3u32)
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.recorded().0, b.cpu.ebx()), (GP as u32, 2));
    assert_eq!(b.read32(0x50010), (1..=40).sum::<u32>());
    // A dword whose last byte is past 4 GB in the big segment, and one that
    // ends there.
    let (mut a, mut b) = big_and_small(|a| {
        a.mov(ebx, 1u32)?;
        a.mov(eax, dword_ptr(0xFFFF_FFF0u64).fs())?;
        a.mov(ebx, 2u32)?;
        a.mov(eax, dword_ptr(0xFFFF_FFFEu64).fs())?;
        a.mov(ebx, 3u32)
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.recorded().0, b.cpu.ebx()), (GP as u32, 2));
}

#[test]
fn a_block_whose_segment_load_changes_the_environment_goes_on_in_the_block_for_it() {
    let (mut a, mut b) = twins(|rig| {
        // DS read-only at 40000h every other pass, flat between, with a call
        // in the page after each load and the timer interrupting.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFFFF, 0x90, 0x4));
        rig.write32(0x10, 1);
        rig.write32(0x40010, 2);
        timer_handler(rig);
        let code = asm32(CODE, |a| {
            let (mut top, mut even, mut set, mut func) =
                (a.create_label(), a.create_label(), a.create_label(), a.create_label());
            start_timer(a)?;
            a.xor(ebx, ebx)?;
            a.set_label(&mut top)?;
            a.test(ecx, 1)?;
            a.jz(even)?;
            a.mov(ax, FREE as u32)?;
            a.jmp(set)?;
            a.set_label(&mut even)?;
            a.mov(ax, DATA32 as u32)?;
            a.set_label(&mut set)?;
            a.mov(ds, ax)?;
            a.call(func)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.cli()?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(ds, ax)?;
            a.mov(dword_ptr(0x50000), ebx)?;
            a.hlt()?;
            a.set_label(&mut func)?;
            a.add(ebx, dword_ptr(0x10))?;
            a.ret()
        });
        rig.load(CODE, &code);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.read32(0x50000), 1500 * 2 + 1500);
    if AVAILABLE {
        // (Through the links a return takes, to the blocks for the
        // segments as they are.)
        assert!(stats.exits[14] == 0 && stats.return_misses < 100, "{:?}", stats);
    }
}

#[test]
fn a_segment_load_that_faults_leaves_the_instructions_before_it_done() {
    // A selector past the GDT's limit (7FFh): #GP with the selector.
    const BAD: u32 = 0x0FF8;
    for pop in [false, true] {
        let (mut a, mut b) = twins(|rig| {
            rig.record(GP);
            let code = asm32(CODE, |a| {
                a.mov(ebx, 1u32)?;
                a.mov(eax, BAD)?;
                if pop {
                    a.push(eax)?;
                    a.mov(ebx, 2u32)?;
                    a.pop(ds)?;
                } else {
                    a.mov(ds, ax)?;
                }
                a.mov(ebx, 3u32)?;
                a.hlt()
            });
            rig.load(CODE, &code);
        });
        run_both(&mut a, &mut b);
        let (vector, stack) = b.recorded();
        assert_eq!((vector, stack[0]), (GP as u32, BAD));
        assert_eq!(b.cpu.ebx(), 1 + pop as u32);
        if pop {
            // Above the fault's frame (error code, EIP, CS, EFLAGS): ESP
            // didn't move past the selector.
            assert_eq!(stack[4], BAD, "the selector still on the stack");
        }
    }
}

#[test]
fn an_interrupt_popf_lets_through_comes_right_after_it() {
    // The handler adds EBP, which the loop counts up, so where the
    // interrupts come shows in EDI.
    let (mut a, mut b) = twins(|rig| {
        rig.handler(0x08, 0, |a| {
            a.push(eax)?;
            a.add(edi, ebp)?;
            a.mov(al, 0x20)?;
            a.out(0x20, al)?;
            a.pop(eax)?;
            a.iretd()
        });
        let code = asm32(CODE, |a| {
            a.mov(al, 0xFE)?;
            a.out(0x21, al)?;
            a.mov(al, 0x34)?;
            a.out(0x43, al)?;
            a.mov(al, 0x61)?;
            a.out(0x40, al)?;
            a.mov(al, 0x00)?;
            a.out(0x40, al)?;
            a.xor(edi, edi)?;
            a.xor(ebp, ebp)?;
            a.mov(ecx, 3000u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.cli()?;
            a.inc(ebp)?;
            a.inc(ebp)?;
            a.pushfd()?;
            a.or(dword_ptr(esp), 0x200)?;
            // IF from 0 to 1: a timer interrupt that waits comes now.
            a.popfd()?;
            a.inc(ebp)?;
            a.inc(ebp)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.cli()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.edi() > 100, "EDI {}", b.cpu.edi());
}

#[test]
fn a_stack_switch_to_another_width_stops_the_block_after_it() {
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            // ESP above 64 KB: a 16-bit stack pushes at SS:SP.
            a.mov(esp, 0x18000u32)?;
            a.mov(ecx, 100u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.mov(ax, DATA16 as u32)?;
            a.mov(ss, ax)?;
            a.push(ax)?;
            a.push(cx)?;
            a.pop(bx)?;
            a.pop(dx)?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(ss, ax)?;
            a.push(ecx)?;
            a.pop(esi)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esp(), 0x18000);
    // The 16-bit pushes of AX (the selector) and CX (1, the last time) at
    // SS:SP.
    assert_eq!(b.read32(0x7FFC), (DATA16 as u32) << 16 | 1);
}

/// Singles of every kind for the FPU tests: ordinary ones, zeros, a
/// denormal, infinities, a quiet and a signalling NaN, and ones that don't
/// fit a dword.
const SINGLES: [u32; 20] = [
    0x3FC0_0000, // 1.5
    0xC010_0000, // -2.25
    0x0000_0000,
    0x8000_0000,
    0x0000_1234, // a denormal
    0x7F80_0000,
    0xFF80_0000,
    0x7FC0_0000,
    0x7F80_0001,
    0x7F7F_FFFF,
    0x0DA2_4260, // 1e-30
    0x4B80_0001, // 16777218
    0x3F00_0000, // 0.5
    0x4020_0000, // 2.5
    0xBF00_0000, // -0.5
    0x501502F9, // 1e10
    0x4F00_0000, // 2^31
    0xCF00_0000, // -2^31
    0x46FF_FE00, // 32767
    0x4700_0000, // 32768
];
const INTS: [u32; 8] = [0, 1, 0xFFFF_FFFF, 0x7FFF, 0x8000, 0x1234_5678, 0x8000_0000, 0x7FFF_FFFF];

/// Run `body` once for every pair of `SINGLES` and control word (rounding
/// to nearest, down, up and chopping): ESI points at the two singles, a
/// dword and the control word; EDI at 64 bytes for results; EBX is the
/// body's to sum status words in. After FNINIT the stack holds what the
/// iteration before left.
fn fpu_loop(body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> (Rig, Rig, DynStats) {
    fpu_loop_in(false, body)
}

/// `fpu_loop` with the FPU in fast mode (`Cpu::fpu_fast`) or not.
fn fpu_loop_in(fast: bool, body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> (Rig, Rig, DynStats) {
    let (input, output) = (DATA, DATA + 0x10000);
    let n = SINGLES.len() as u32;
    let count = n * n * 4;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.set_fpu_fast(fast);
        for k in 0..count {
            let (i, j, rc) = (k % n, k / n % n, k / (n * n));
            let at = input + 16 * k;
            rig.write32(at, SINGLES[i as usize]);
            rig.write32(at + 4, SINGLES[j as usize]);
            rig.write32(at + 8, INTS[(k % 8) as usize]);
            rig.write32(at + 12, 0x037F | rc << 10);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, count)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            a.fldcw(word_ptr(esi + 12))?;
            body(a)?;
            a.add(esi, 16)?;
            a.add(edi, 64)?;
            a.and(edi, (output | 0xFFFF) as i32)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    (a, b, stats)
}

#[test]
fn fpu_loads_stores_and_products_run_as_their_handlers() {
    let (_, b, stats) = fpu_loop(|a| {
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fld(st1)?;
        a.fmul_2(st0, st1)?;
        a.fst(dword_ptr(edi))?;
        a.fmulp(st2, st0)?;
        // (FXAM sets C1 for a negative ST(0), FXCH clears it.)
        a.fxam()?;
        a.fxch(st0, st1)?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fmul(dword_ptr(esi))?;
        a.fmul_2(st1, st0)?;
        a.fild(dword_ptr(esi + 8))?;
        a.fild(word_ptr(esi + 8))?;
        a.fmul_2(st0, st1)?;
        a.fst(st3)?;
        a.fstp(dword_ptr(edi + 4))?;
        a.fistp(dword_ptr(edi + 8))?;
        a.fist(dword_ptr(edi + 12))?;
        a.fist(word_ptr(edi + 16))?;
        a.fld1()?;
        a.fldz()?;
        a.fxch(st0, st2)?;
        a.fistp(word_ptr(edi + 20))?;
        a.fstp(st1)?;
        a.fstp(dword_ptr(edi + 24))?;
        a.fnstcw(word_ptr(edi + 28))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(dword_ptr(edi + 32))?;
        a.fstp(st0)
    });
    assert_ne!(b.read32(DATA + 0x10000), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_stores_into_empty_registers_make_them_valid_on_both_cores() {
    let (_, b, _) = fpu_loop(|a| {
        a.fld(dword_ptr(esi))?;
        // FST ST(2) and FSTP ST(1) into empty registers, then both read.
        a.fst(st2)?;
        a.fstp(st1)?;
        a.fadd_2(st0, st1)?;
        a.fstp(dword_ptr(edi))?;
        a.fstp(dword_ptr(edi + 4))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)
    });
    assert_ne!(b.read32(DATA + 0x10000 + 4), 0xFFC0_0000);
}

#[test]
fn fpu_quotients_sums_and_comparisons_run_as_their_handlers() {
    let (_, b, _) = fpu_loop(|a| {
        a.fnclex()?;
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fild(dword_ptr(esi + 8))?;
        // Quotients, by 0 too.
        a.fld(st1)?;
        a.fdiv(dword_ptr(esi))?;
        a.fdivr(dword_ptr(esi + 4))?;
        a.fdiv_2(st0, st2)?;
        a.fdiv_2(st2, st0)?;
        a.fdivr_2(st0, st3)?;
        a.fdivr_2(st3, st0)?;
        a.fst(dword_ptr(edi))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fld(st1)?;
        a.fdivp(st2, st0)?;
        a.fld(st2)?;
        a.fdivrp(st1, st0)?;
        a.fstp(dword_ptr(edi + 4))?;
        // Sums and differences, on the registers' 80 bits.
        a.fld(dword_ptr(esi))?;
        a.fadd(dword_ptr(esi + 4))?;
        a.fsub(dword_ptr(esi))?;
        a.fsubr(dword_ptr(esi + 4))?;
        a.fadd_2(st0, st1)?;
        a.fadd_2(st1, st0)?;
        a.fsub_2(st0, st2)?;
        a.fsub_2(st2, st0)?;
        a.fsubr_2(st0, st1)?;
        a.fsubr_2(st1, st0)?;
        a.fst(dword_ptr(edi + 8))?;
        a.fld(st0)?;
        a.faddp(st2, st0)?;
        a.fld(st1)?;
        a.fsubp(st3, st0)?;
        a.fld(st2)?;
        a.fsubrp(st1, st0)?;
        a.fstp(dword_ptr(edi + 12))?;
        // Comparisons.
        a.fcom(dword_ptr(esi))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fcom_2(st0, st1)?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fucom(st0, st2)?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fcomp(dword_ptr(esi + 4))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fcomp_2(st0, st1)?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fcompp()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.mov(dword_ptr(edi + 16), ebx)
    });
    assert_ne!(b.cpu.ebx(), 0);
}

#[test]
fn fpu_integer_operands_run_as_their_handlers() {
    let (_, b, stats) = fpu_loop(|a| {
        a.fld(dword_ptr(esi))?;
        a.fimul(dword_ptr(esi + 8))?;
        a.fst(dword_ptr(edi))?;
        a.fimul(word_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 4))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fiadd(dword_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 8))?;
        a.fisub(word_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 12))?;
        a.fisubr(dword_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 16))?;
        a.fiadd(word_ptr(esi + 8))?;
        a.fisub(dword_ptr(esi + 8))?;
        a.fisubr(word_ptr(esi + 8))?;
        // Quotients, by 0 too.
        a.fld(dword_ptr(esi))?;
        a.fidiv(dword_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 28))?;
        a.fidivr(word_ptr(esi + 8))?;
        a.fst(dword_ptr(edi + 32))?;
        a.fidiv(word_ptr(esi + 8))?;
        a.fidivr(dword_ptr(esi + 8))?;
        a.fstp(dword_ptr(edi + 36))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(dword_ptr(edi + 20))?;
        a.fstp(dword_ptr(edi + 24))
    });
    let _ = b;
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_integer_comparisons_run_as_their_handlers() {
    // FICOM and FICOMP of words and dwords against every kind of single
    // (NaNs, infinities, a denormal), equal ones too: 0, 32767, -2^31,
    // and 32768 against the dword but not the word 8000h. The status
    // words, C0, C2 and C3 and the stack's top, summed in EBX.
    let (_, b, stats) = fpu_loop(|a| {
        a.fld(dword_ptr(esi))?;
        a.ficom(dword_ptr(esi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.ficom(word_ptr(esi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fld(dword_ptr(esi + 4))?;
        a.ficomp(dword_ptr(esi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fld(dword_ptr(esi + 4))?;
        a.ficomp(word_ptr(esi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(dword_ptr(edi))?;
        a.mov(dword_ptr(edi + 4), ebx)
    });
    assert_ne!(b.cpu.ebx(), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_square_roots_run_as_their_handlers() {
    let (_, b, stats) = fpu_loop(|a| {
        // Of every kind of single and its negation, and of the integers:
        // FXAM sets C1 for a negative ST(0), FSQRT clears it but for a
        // negative one.
        a.fld(dword_ptr(esi))?;
        a.fxam()?;
        a.fsqrt()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fst(dword_ptr(edi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fchs()?;
        a.fsqrt()?;
        a.fstp(qword_ptr(edi + 8))?;
        a.fild(dword_ptr(esi + 8))?;
        a.fsqrt()?;
        a.fmul_2(st0, st1)?;
        a.fstp(dword_ptr(edi + 16))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(dword_ptr(edi + 20))
    });
    assert_ne!(b.cpu.ebx(), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        // FXAM alone may run as its handler. (Counted by mnemonic: how
        // many blocks hold an instruction depends on where the timer's
        // deadlines start them, and a block that starts inside another
        // stops where the next one starts.)
        use iced_x86::Mnemonic::{Add, Fchs, Fild, Fld, Fmul, Fnstsw, Fsqrt, Fst, Fstp};
        for m in [Fld, Fsqrt, Fnstsw, Add, Fst, Fchs, Fstp, Fild, Fmul] {
            assert_eq!(handled(&b, m), 0, "{m:?} ran as its handler: {stats:?}");
        }
    }
}

#[test]
fn fpu_rounding_to_integers_and_absolute_values_run_as_their_handlers() {
    let (_, b, stats) = fpu_loop(|a| {
        // FRNDINT of every kind of single and its negation, in each of
        // `fpu_loop`'s rounding modes: C1 says whether the magnitude went
        // up, and PE whether the value wasn't an integer already.
        a.fld(dword_ptr(esi))?;
        a.frndint()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fst(dword_ptr(edi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fchs()?;
        a.frndint()?;
        // FRNDINT sets C1 where it rounded up, FABS clears it.
        a.fabs()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 8))?;
        // A sum whose 80 bits hold more than its double, which the handler
        // rounds from the 80 bits.
        a.fild(dword_ptr(esi + 8))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fadd_2(st0, st1)?;
        a.frndint()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 16))?;
        a.fstp(dword_ptr(edi + 24))?;
        a.fstp(dword_ptr(edi + 28))
    });
    assert_ne!(b.cpu.ebx(), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_sines_cosines_and_tangents_run_in_translated_code() {
    for fast in [false, true] {
        let (_, b, _) = fpu_loop_in(fast, |a| {
            // FSIN, FCOS, FPTAN and FSINCOS of every kind of single and of
            // its square, which is out of range (C2 set, nothing pushed)
            // from 1e10's on, and of a sum whose 80 bits hold more than its
            // double. The status words go into EBX, the results to EDI.
            a.fld(dword_ptr(esi))?;
            a.fsin()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fmul_2(st0, st0)?;
            a.fcos()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 8))?;
            a.fld(dword_ptr(esi))?;
            a.fmul_2(st0, st0)?;
            a.fptan()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            // The 1.0, or the operand out of range.
            a.fstp(qword_ptr(edi + 16))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fptan()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 24))?;
            a.fstp(qword_ptr(edi + 32))?;
            a.fild(dword_ptr(esi + 8))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fadd_2(st0, st1)?;
            a.fsincos()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 40))?;
            a.fstp(qword_ptr(edi + 48))?;
            a.fstp(dword_ptr(edi + 56))?;
            // Eight registers in use, so FPTAN's push wraps onto the
            // first: the stack as the handler leaves it.
            a.fninit()?;
            for _ in 0..7 {
                a.fld(dword_ptr(esi + 4))?;
            }
            a.fld(dword_ptr(esi))?;
            a.fptan()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            for k in 0..8 {
                a.fstp(dword_ptr(edi + 60 - 4 * k))?;
            }
            a.fninit()
        });
        assert_ne!(b.cpu.ebx(), 0);
        if AVAILABLE {
            use iced_x86::Mnemonic::{Fcos, Fptan, Fsin, Fsincos};
            for m in [Fsin, Fcos, Fptan, Fsincos] {
                assert_eq!(handled(&b, m), 0, "{m:?} (fast {fast})");
            }
        }
    }
}

#[test]
fn fpu_sines_of_empty_registers_and_after_80_bit_loads_are_the_handlers() {
    // FSIN and FPTAN of an empty ST(0), which the handlers run. Then FLD of
    // ST(1) and FLD of 80 bits before an add of ST(2), the register the
    // ST(0) before them became, which is empty every other 256
    // iterations: the add finds it empty, as its handler does.
    let (_, b, _) = fpu_loop_in(true, |a| {
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.ffree(st0)?;
        a.fsin()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fptan()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fninit()?;
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.test(ecx, 0x100)?;
        let mut keep = a.create_label();
        a.jnz(keep)?;
        a.ffree(st0)?;
        a.set_label(&mut keep)?;
        a.fld(st1)?;
        a.fld(tword_ptr(edi + 0x1000))?;
        a.fadd_2(st0, st2)?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi))?;
        a.fninit()
    });
    assert_ne!(b.cpu.ebx(), 0);
}

#[test]
fn fpu_logarithms_and_constants_run_in_translated_code() {
    for fast in [false, true] {
        let (_, b, _) = fpu_loop_in(fast, |a| {
            // FYL2X of every pair of singles, both ways round: zeros,
            // negative and infinite x and NaNs included. The status words
            // go into EBX, the results to EDI.
            a.fld(dword_ptr(esi + 4))?;
            a.fld(dword_ptr(esi))?;
            a.fyl2x()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi))?;
            a.fld(dword_ptr(esi))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fyl2x()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 8))?;
            // ln 2 times the logarithm, as programs take a natural one,
            // and of a sum whose 80 bits hold more than its double.
            a.fldln2()?;
            a.fld(dword_ptr(esi))?;
            a.fyl2x()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(tword_ptr(edi + 16))?;
            a.fld(dword_ptr(esi))?;
            a.fild(dword_ptr(esi + 8))?;
            a.fld(dword_ptr(esi + 4))?;
            a.faddp(st1, st0)?;
            a.fyl2x()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(tword_ptr(edi + 26))?;
            // The other constants, into a logarithm each.
            a.fldl2t()?;
            a.fldlg2()?;
            a.fyl2x()?;
            a.fldpi()?;
            a.fldl2e()?;
            a.fyl2x()?;
            a.faddp(st1, st0)?;
            a.fstp(tword_ptr(edi + 36))?;
            // Eight registers in use, so FLDLN2's push wraps onto the
            // first: the stack as the handler leaves it.
            a.fninit()?;
            for _ in 0..8 {
                a.fld(dword_ptr(esi + 4))?;
            }
            a.fldln2()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(tword_ptr(edi + 46))?;
            a.fstp(qword_ptr(edi + 56))?;
            a.fninit()
        });
        assert_ne!(b.cpu.ebx(), 0);
        if AVAILABLE {
            use iced_x86::Mnemonic::{Fldl2e, Fldl2t, Fldlg2, Fldln2, Fldpi, Fyl2x};
            for m in [Fyl2x, Fldpi, Fldl2e, Fldl2t, Fldlg2, Fldln2] {
                assert_eq!(handled(&b, m), 0, "{m:?} (fast {fast})");
            }
        }
    }
}

#[test]
fn fpu_powers_scales_and_arctangents_run_in_translated_code() {
    for fast in [false, true] {
        let (_, b, _) = fpu_loop_in(fast, |a| {
            // F2XM1 of every single, in range or not, and FSCALE and
            // FPATAN of every pair both ways round: zeros, infinities,
            // NaNs and powers past the 80 bits' range included. The status
            // words go into EBX, the results to EDI.
            a.fld(dword_ptr(esi))?;
            a.f2xm1()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(tword_ptr(edi))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fld(dword_ptr(esi))?;
            a.fscale()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(tword_ptr(edi + 10))?;
            a.fstp(qword_ptr(edi + 20))?;
            a.fld(dword_ptr(esi))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fscale()?;
            a.fstp(tword_ptr(edi + 28))?;
            a.fstp(st0)?;
            a.fld(dword_ptr(esi + 4))?;
            a.fld(dword_ptr(esi))?;
            a.fpatan()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 38))?;
            a.fld(dword_ptr(esi))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fpatan()?;
            a.fstp(qword_ptr(edi + 46))?;
            // 2^x as the C library's pow and exp take it: x split into
            // its integer and its fraction, F2XM1 of the fraction, 1
            // added, and FSCALE by the integer. Of a sum whose 80 bits
            // hold more than its double.
            a.fild(dword_ptr(esi + 8))?;
            a.fld(dword_ptr(esi))?;
            a.faddp(st1, st0)?;
            a.fldl2e()?;
            a.fmulp(st1, st0)?;
            a.fld(st0)?;
            a.frndint()?;
            a.fsub_2(st1, st0)?;
            a.fxch(st0, st1)?;
            a.f2xm1()?;
            a.fld1()?;
            a.faddp(st1, st0)?;
            a.fscale()?;
            a.fstp(st1)?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 54))?;
            a.fninit()
        });
        assert_ne!(b.cpu.ebx(), 0);
        if AVAILABLE {
            use iced_x86::Mnemonic::{F2xm1, Fpatan, Fscale};
            for m in [F2xm1, Fscale, Fpatan] {
                assert_eq!(handled(&b, m), 0, "{m:?} (fast {fast})");
            }
        }
    }
}

#[test]
fn fpu_powers_scales_and_arctangents_of_empty_registers_are_the_handlers() {
    // F2XM1 of an empty register, and FSCALE and FPATAN with an empty
    // ST(1), then with an empty ST(0).
    let (_, b, _) = fpu_loop(|a| {
        a.f2xm1()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi))?;
        a.fninit()?;
        a.fld(dword_ptr(esi))?;
        a.fscale()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 8))?;
        a.fninit()?;
        a.fld(dword_ptr(esi))?;
        a.fpatan()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 16))?;
        a.fninit()?;
        a.fld(dword_ptr(esi + 4))?;
        a.fld(dword_ptr(esi))?;
        a.ffree(st0)?;
        a.fscale()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 24))?;
        a.fninit()?;
        a.fld(dword_ptr(esi + 4))?;
        a.fld(dword_ptr(esi))?;
        a.ffree(st0)?;
        a.fpatan()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 32))?;
        a.fninit()
    });
    assert_ne!(b.cpu.ebx(), 0);
}

#[test]
fn fpu_logarithms_of_empty_registers_are_the_handlers() {
    // FYL2X with an empty ST(1), then with an empty ST(0): the handler
    // reads the real indefinite for it.
    let (_, b, _) = fpu_loop(|a| {
        a.fld(dword_ptr(esi))?;
        a.fyl2x()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi))?;
        a.fninit()?;
        a.fld(dword_ptr(esi + 4))?;
        a.fld(dword_ptr(esi))?;
        a.ffree(st0)?;
        a.fyl2x()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.fstp(qword_ptr(edi + 8))?;
        a.fninit()
    });
    assert_ne!(b.cpu.ebx(), 0);
}

/// FCOM, FNSTSW AX, SAHF and a branch on the flags, as MSVC compiles a
/// float compare, with OF set or clear before the SAHF (it stays), and a
/// FILD of a qword: of `fpu_loop`'s second single and integer, or with
/// `small` of the integer's top 21 bits, within 2^53 either way.
fn sahf_and_fild_qword(small: bool) -> (Rig, DynStats) {
    let (_, b, stats) = fpu_loop(|a| {
        let mut skip = a.create_label();
        if small {
            a.mov(eax, dword_ptr(esi + 8))?;
            a.sar(eax, 11)?;
            a.mov(dword_ptr(edi + 24), eax)?;
            a.mov(eax, dword_ptr(esi + 4))?;
            a.mov(dword_ptr(edi + 20), eax)?;
            a.fild(qword_ptr(edi + 20))?;
        } else {
            a.fild(qword_ptr(esi + 4))?;
        }
        a.fst(qword_ptr(edi))?;
        a.fld(dword_ptr(esi))?;
        a.fcom_2(st0, st1)?;
        a.fnstsw(ax)?;
        a.mov(edx, ecx)?;
        a.shl(edx, 25)?;
        a.add(edx, edx)?;
        a.sahf()?;
        a.pushfd()?;
        a.pop(edx)?;
        a.and(edx, 0x8D5)?;
        a.add(ebx, edx)?;
        a.fcomp_2(st0, st1)?;
        a.fnstsw(ax)?;
        a.sahf()?;
        a.jbe(skip)?;
        a.add(ebx, 0x100)?;
        a.set_label(&mut skip)?;
        a.fstp(qword_ptr(edi + 8))?;
        a.mov(dword_ptr(edi + 16), ebx)
    });
    assert_ne!(b.cpu.ebx(), 0);
    (b, stats)
}

#[test]
fn sahf_and_fild_of_a_qword_run_in_translated_code() {
    let (_, stats) = sahf_and_fild_qword(true);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fild_of_a_qword_past_2_to_the_53_runs_in_translated_code() {
    let (b, stats) = sahf_and_fild_qword(false);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fild), 0, "{:?}", stats);
    }
}

/// Qwords for FILD and FISTP: around 2^53, where a double stops holding
/// every integer (their 80 bits then hold more than their doubles), and
/// 2^63, of both signs, i64's limits, and singles and doubles as MSVC
/// copies them through the FPU.
const QWORDS: [i64; 24] = [
    0,
    1,
    -1,
    1 << 52,
    (1 << 53) - 1,
    1 << 53,
    (1 << 53) + 1,
    -(1 << 53) - 1,
    (1 << 54) + 3,
    -(1 << 54) - 3,
    (1 << 62) + 1,
    i64::MAX,
    -i64::MAX,
    i64::MIN,
    i64::MIN + 1,
    0x3F80_0000_4040_0000,           // the singles 3 and 1
    0x4049_0FDB_BF80_0000,           // the singles -1 and pi
    0x4009_21FB_5444_2D18,           // the double pi
    0xC009_21FB_5444_2D18u64 as i64, // and -pi
    0x7FF8_0000_0000_0001,           // a NaN's bits
    0xFFFF_FFFF_0000_0001u64 as i64,
    0x0000_0001_0000_0000,
    0x1234_5678_9ABC_DEF1,
    0x8000_0000_0000_0001u64 as i64,
];

#[test]
fn fild_and_fistp_of_qwords_copy_them_in_translated_code() {
    // MSVC's 8-byte copy (FILD, then FISTP of the qword), the value
    // through a sum with 0 and past an exchange, under all four
    // roundings: each comes back as it was, the status word summed in
    // EBX, and neither instruction goes to its handler.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = QWORDS.len() as u32;
    let count = n * 4;
    let other = |i: u32| QWORDS[((i * 7 + 3) % n) as usize] as u64;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..count {
            let (i, rc) = (k % n, k / n);
            let at = input + 32 * k;
            let (v, w) = (QWORDS[i as usize] as u64, other(i));
            rig.write32(at, v as u32);
            rig.write32(at + 4, (v >> 32) as u32);
            rig.write32(at + 8, w as u32);
            rig.write32(at + 12, (w >> 32) as u32);
            rig.write32(at + 16, 0x037F | rc << 10);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.xor(ebx, ebx)?;
                a.mov(ecx, count)?;
                a.set_label(&mut again)?;
                a.fldcw(word_ptr(esi + 16))?;
                a.fild(qword_ptr(esi))?;
                a.fistp(qword_ptr(edi))?;
                a.fild(qword_ptr(esi))?;
                a.fldz()?;
                a.faddp(st1, st0)?;
                a.fistp(qword_ptr(edi + 8))?;
                a.fild(qword_ptr(esi))?;
                a.fild(qword_ptr(esi + 8))?;
                a.fxch(st0, st1)?;
                a.fistp(qword_ptr(edi + 16))?;
                a.fistp(qword_ptr(edi + 24))?;
                a.fnstsw(ax)?;
                a.add(ebx, eax)?;
                a.add(esi, 32)?;
                a.add(edi, 32)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let read64 = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    for k in 0..count {
        let (v, w) = (QWORDS[(k % n) as usize] as u64, other(k % n));
        let at = output + 32 * k;
        let got = [read64(at), read64(at + 8), read64(at + 16), read64(at + 24)];
        assert_eq!(got, [v, v, v, w], "{:016X} under rounding {}", v, k / n);
    }
    if AVAILABLE {
        let handlers = (
            handled(&b, iced_x86::Mnemonic::Fild),
            handled(&b, iced_x86::Mnemonic::Fistp),
        );
        assert_eq!(handlers, (0, 0), "{:?}", stats);
    }
}

/// An unrolled copy of 256 bytes with FILD and FISTP of qwords: a block of
/// 64 instructions, the most there are in one. On ARM64 its slow paths take
/// more than the 32 KB a TBZ reaches, so a FISTP late in it that goes to its
/// handler's call with one can't be translated (dynasm's "Impossible
/// relocation").
#[test]
fn a_full_block_of_qword_copies_is_translated() {
    const PAIRS: u32 = 32;
    let (input, output) = (DATA, DATA + 0x8000);
    let value = |i: u32| QWORDS[i as usize % QWORDS.len()] as u64;
    let (mut a, mut b) = twins(|rig| {
        for i in 0..PAIRS {
            rig.write32(input + 8 * i, value(i) as u32);
            rig.write32(input + 8 * i + 4, (value(i) >> 32) as u32);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.mov(ecx, 16u32)?;
                a.set_label(&mut again)?;
                for i in 0..PAIRS {
                    a.fild(qword_ptr(esi + 8 * i))?;
                    a.fistp(qword_ptr(edi + 8 * i))?;
                }
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    for i in 0..PAIRS {
        let at = output + 8 * i;
        let got = b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
        assert_eq!(got, value(i), "qword {i}");
    }
    if AVAILABLE {
        let fistp = handled(&b, iced_x86::Mnemonic::Fistp);
        assert_eq!(fistp, 0, "{:?}", stats);
    }
}

/// The same for a block of FCOMPs, whose way to the handler is after the
/// whole block too: equal doubles, and one NaN at the end, whose compare
/// its handler runs.
#[test]
fn a_full_block_of_compares_is_translated() {
    const PAIRS: u32 = 31;
    let input = DATA;
    let (mut a, mut b) = twins(|rig| {
        for i in 0..PAIRS {
            let v = if i == PAIRS - 1 { f64::NAN } else { i as f64 + 0.5 };
            rig.write32(input + 8 * i, v.to_bits() as u32);
            rig.write32(input + 8 * i + 4, (v.to_bits() >> 32) as u32);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(ecx, 16u32)?;
                a.set_label(&mut again)?;
                for i in 0..PAIRS {
                    a.fld(qword_ptr(esi + 8 * i))?;
                    a.fcomp(qword_ptr(esi + 8 * i))?;
                }
                a.dec(ecx)?;
                a.jnz(again)?;
                a.fnstsw(ax)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    // Unordered.
    assert_eq!(b.cpu.eax() & 0x4500, 0x4500);
    if AVAILABLE {
        let fcomp = handled(&b, iced_x86::Mnemonic::Fcomp);
        assert_eq!(fcomp, 16, "{:?}", stats);
    }
}

/// 80-bit values for FISTP of a qword: (sign << 15 | exponent,
/// significand).
const EXTENDED_TO_INT: [(u16, u64); 20] = [
    (0x4034, 0x8000_0000_0000_0401), // 2^53 + 1 and 1/1024
    (0x4034, 0x8000_0000_0000_0600), // 2^53 + 1.5
    (0x4034, 0x8000_0000_0000_0200), // 2^53 + 0.5
    (0xC034, 0x8000_0000_0000_0600), // -(2^53 + 1.5)
    (0x403D, 0xFFFF_FFFF_FFFF_FFFF), // 2^63 - 0.5
    (0xC03D, 0xFFFF_FFFF_FFFF_FFFF), // -(2^63 - 0.5)
    (0xC03E, 0x8000_0000_0000_0000), // -2^63
    (0x403E, 0x8000_0000_0000_0000), // 2^63
    (0x403E, 0x8000_0000_0000_0001), // past 2^63
    (0x403C, 0x8000_0000_0000_0004), // 2^61 + 1
    (0x4035, 0xFFFF_FFFF_FFFF_FE00), // 2^55 - 1
    (0xC035, 0xFFFF_FFFF_FFFF_FE00), // -(2^55 - 1)
    (0x3FFE, 0xC000_0000_0000_0001), // 0.75 and a bit a double hasn't
    (0xBFFF, 0xC000_0000_0000_0001), // -1.5 and a bit
    (0x7FFF, 0xC000_0000_0000_0001), // a NaN
    (0xFFFF, 0x8000_0000_0000_0000), // -infinity
    (0x0000, 0x0000_0000_0000_0401), // a denormal
    (0x3FFF, 0x4000_0000_0000_0001), // an unnormal
    (0x3FFF, 0xA000_0000_0000_0001), // 1.25 and a bit
    (0xC000, 0xB000_0000_0000_0001), // -(2.75 and a bit)
];

#[test]
fn fistp_of_a_qword_rounds_80_bits_as_the_handler_in_translated_code() {
    // FISTP of a qword of 80-bit values that hold more than their
    // doubles, and of singles (registers that are their doubles), under
    // all four roundings and with precision control at 64, 53 and 24
    // bits, which neither FLD nor FISTP reads: the status word of each
    // stored too. None goes to the handler.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = EXTENDED_TO_INT.len() as u32;
    let count = n * 4;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..count {
            let (i, rc) = (k % n, k / n);
            let pc = [3, 2, 0][((k + rc) % 3) as usize];
            let at = input + 32 * k;
            let (se, man) = EXTENDED_TO_INT[i as usize];
            rig.write32(at, man as u32);
            rig.write32(at + 4, (man >> 32) as u32);
            rig.write32(at + 8, se as u32);
            rig.write32(at + 12, SINGLES[(k % SINGLES.len() as u32) as usize]);
            rig.write32(at + 16, 0x007F | pc << 8 | rc << 10);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.mov(ecx, count)?;
                a.set_label(&mut again)?;
                a.fldcw(word_ptr(esi + 16))?;
                a.fnclex()?;
                a.fld(tword_ptr(esi))?;
                a.fistp(qword_ptr(edi))?;
                a.fnstsw(ax)?;
                a.mov(dword_ptr(edi + 8), eax)?;
                a.fnclex()?;
                a.fld(dword_ptr(esi + 12))?;
                a.fistp(qword_ptr(edi + 12))?;
                a.fnstsw(ax)?;
                a.mov(dword_ptr(edi + 20), eax)?;
                a.add(esi, 32)?;
                a.add(edi, 32)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let read64 = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    // 2^53 + 1.5 to nearest (even) and down; -2^63 exactly, without IE;
    // 2^63 the integer indefinite, with it.
    let at = |i: u32, rc: u32| output + 32 * (rc * n + i);
    assert_eq!(read64(at(1, 0)), (1 << 53) + 2);
    assert_eq!(read64(at(1, 1)), (1 << 53) + 1);
    assert_eq!(
        (read64(at(6, 0)), b.read32(at(6, 0) + 8) & 1),
        (i64::MIN as u64, 0)
    );
    assert_eq!(
        (read64(at(7, 3)), b.read32(at(7, 3) + 8) & 1),
        (i64::MIN as u64, 1)
    );
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fistp), 0, "{:?}", stats);
    }
}

#[test]
fn fistp_of_a_qword_of_a_fraction_converts_the_double_in_translated_code() {
    // MSVC's `_ftol` (FISTP of a qword) of 80 bits with a fraction a
    // double hasn't, 1.25 and -2.75 and a bit, to nearest and chopped: the
    // doubles round as the 80 bits do, so the handlers' code doesn't run
    // but for the two FLDs of 80 bits before the loop.
    let (input, output) = (DATA, DATA + 0x8000);
    let (mut a, mut b) = twins(|rig| {
        let values: [(u32, u64); 2] = [
            (0x3FFF, 0xA000_0000_0000_0001),
            (0xC000, 0xB000_0000_0000_0001),
        ];
        for (k, (se, man)) in values.into_iter().enumerate() {
            let at = input + 16 * k as u32;
            rig.write32(at, man as u32);
            rig.write32(at + 4, (man >> 32) as u32);
            rig.write32(at + 8, se);
        }
        rig.write32(input + 32, 0x037F | 0x0F7F << 16);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.fld(tword_ptr(esi))?;
                a.fld(tword_ptr(esi + 16))?;
                a.mov(ecx, 1000)?;
                a.set_label(&mut again)?;
                a.fldcw(word_ptr(esi + 32))?;
                a.fld(st0)?;
                a.fistp(qword_ptr(edi))?;
                a.fld(st1)?;
                a.fistp(qword_ptr(edi + 8))?;
                a.fldcw(word_ptr(esi + 34))?;
                a.fld(st0)?;
                a.fistp(qword_ptr(edi + 16))?;
                a.fld(st1)?;
                a.fistp(qword_ptr(edi + 24))?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let read64 = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    let got = [
        read64(output),
        read64(output + 8),
        read64(output + 16),
        read64(output + 24),
    ];
    assert_eq!(got, [-3i64 as u64, 1, -2i64 as u64, 1]);
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().unwrap().fpu;
        assert!(
            calls <= 2,
            "the handlers' code ran {} times: {:?}",
            calls,
            stats
        );
    }
}

#[test]
fn fild_of_a_qword_onto_a_full_stack_runs_as_the_handler() {
    // Nine FILDs of a qword in a row, the ninth onto a full stack, then
    // eight FISTPs of a qword, with precision control at 24 bits to
    // nearest and at 53 bits chopped (FILD and FISTP read neither). The
    // interpreter doesn't model the stack overflow: its push overwrites
    // the register, and the recompiler's code must do the same, with
    // the same tags, TOP and status word. The seven values the overflow
    // doesn't touch come back as they were.
    let (input, output) = (DATA, DATA + 0x8000);
    let values: Vec<u64> = QWORDS[5..14].iter().map(|&v| v as u64).collect();
    let (mut a, mut b) = twins(|rig| {
        for (j, &v) in values.iter().enumerate() {
            rig.write32(input + 8 * j as u32, v as u32);
            rig.write32(input + 8 * j as u32 + 4, (v >> 32) as u32);
        }
        rig.write32(input + 72, 0x007F | 0x0E7F << 16);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.xor(ebx, ebx)?;
                a.mov(ecx, 100)?;
                a.set_label(&mut again)?;
                a.fninit()?;
                a.mov(eax, ecx)?;
                a.and(eax, 1)?;
                a.fldcw(word_ptr(esi + eax * 2 + 72))?;
                for j in 0..9 {
                    a.fild(qword_ptr(esi + 8 * j))?;
                }
                for j in 0..8 {
                    a.fistp(qword_ptr(edi + 8 * j))?;
                }
                a.fnstsw(ax)?;
                a.add(ebx, eax)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let read64 = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    for j in 1..8 {
        assert_eq!(read64(output + 8 * j), values[8 - j as usize], "store {}", j);
    }
    if AVAILABLE {
        let handlers = (
            handled(&b, iced_x86::Mnemonic::Fild),
            handled(&b, iced_x86::Mnemonic::Fistp),
        );
        assert_eq!(handlers, (0, 0), "{:?}", stats);
    }
}

/// 80-bit values for the sums: (sign << 15 | exponent, mantissa).
const EXTENDED: [(u16, u64); 14] = [
    (0x3FFF, 0x8000_0000_0000_0001), // 1 and a bit a double hasn't
    (0x3FFF, 0xFFFF_FFFF_FFFF_FFFF), // just under 2
    (0xBFFF, 0x8000_0000_0000_0000), // -1
    (0x4040, 0x8000_0000_0000_0000), // 2^65: anything small is gone
    (0x3FBF, 0xC000_0000_0000_0000), // 2^-64 * 1.5
    (0x0000, 0x0000_0000_0000_0000), // 0
    (0x8000, 0x0000_0000_0000_0000), // -0
    (0x0000, 0x0000_0000_1234_5678), // a denormal
    (0x7FFE, 0xFFFF_FFFF_FFFF_FFFF), // the largest
    (0x43FE, 0x8000_0000_0000_0000), // past a double's range
    (0x3C00, 0x8000_0000_0000_0000), // below a double's normals
    (0x7FFF, 0x8000_0000_0000_0000), // infinity
    (0x3FFF, 0x4000_0000_0000_0000), // an unnormal
    (0xC005, 0xA5A5_A5A5_A5A5_A5A5), // -41.29...
];

#[test]
fn fpu_square_roots_of_80_bit_values_run_as_their_handlers() {
    // The root of the register's double, on both cores; the handler's
    // where that is 0 though the 80 bits aren't (a denormal, a value
    // below a double's normals), or the value is negative.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = EXTENDED.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        for (k, (se, man)) in EXTENDED.iter().enumerate() {
            let at = input + 16 * k as u32;
            rig.write32(at, *man as u32);
            rig.write32(at + 4, (man >> 32) as u32);
            rig.write32(at + 8, *se as u32);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fld(tword_ptr(esi))?;
            a.fsqrt()?;
            a.fstp(tword_ptr(edi))?;
            a.fld(tword_ptr(esi))?;
            a.fchs()?;
            a.fsqrt()?;
            a.fstp(tword_ptr(edi + 10))?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.add(esi, 16)?;
            a.add(edi, 20)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // The root of 1 and a bit is 1.
    let one = (b.read32(output), b.read32(output + 4), b.read32(output + 8) & 0xFFFF);
    assert_eq!(one, (0, 0x8000_0000, 0x3FFF));
}

#[test]
fn fpu_signs_of_80_bit_values_change_as_in_their_handlers() {
    // FCHS and FABS of registers that hold 80 bits, of doubles and singles,
    // with C1 set before them and the stack top known and not (FLDENV
    // makes the block forget it), and their results used again.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = EXTENDED.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        for (k, (se, man)) in EXTENDED.iter().enumerate() {
            let at = input + 16 * k as u32;
            rig.write32(at, *man as u32);
            rig.write32(at + 4, (man >> 32) as u32);
            rig.write32(at + 8, *se as u32);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut round = a.create_label();
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(edx, 40)?;
            a.set_label(&mut round)?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fld(tword_ptr(esi))?;
            a.fchs()?;
            a.fst(qword_ptr(edi + 40))?;
            a.fstp(tword_ptr(edi))?;
            a.fld(tword_ptr(esi))?;
            a.fabs()?;
            a.fld(st0)?;
            a.fchs()?;
            a.fstp(tword_ptr(edi + 10))?;
            a.fstp(tword_ptr(edi + 20))?;
            a.fld(qword_ptr(esi))?;
            a.fchs()?;
            a.fabs()?;
            a.fchs()?;
            a.fstp(qword_ptr(edi + 48))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fchs()?;
            a.fst(dword_ptr(edi + 56))?;
            a.fmul_2(st0, st0)?;
            a.fnstsw(ax)?;
            a.mov(dword_ptr(edi + 60), eax)?;
            a.fnstenv(ptr(output + 0x4000))?;
            a.or(dword_ptr(output + 0x4004), 0x200)?;
            a.fldenv(ptr(output + 0x4000))?;
            a.fchs()?;
            a.fnstsw(ax)?;
            a.mov(dword_ptr(edi + 64), eax)?;
            a.fstp(tword_ptr(edi + 30))?;
            a.add(esi, 16)?;
            a.add(edi, 80)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.dec(edx)?;
            a.jnz(round)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
}

#[test]
fn fpu_signs_of_empty_registers_change_as_in_their_handlers() {
    // The masked stack fault gives the indefinite, not what the register
    // last held.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.mov(ecx, 40)?;
            a.set_label(&mut again)?;
            a.fninit()?;
            a.fchs()?;
            a.fstp(tword_ptr(DATA))?;
            a.fninit()?;
            a.fld1()?;
            a.ffree(st0)?;
            a.fchs()?;
            a.fstp(tword_ptr(DATA + 16))?;
            a.fld1()?;
            a.ffree(st0)?;
            a.fabs()?;
            a.fstp(tword_ptr(DATA + 32))?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let sign = |at| b.read32(at + 8) & 0xFFFF;
    assert_eq!([DATA, DATA + 16, DATA + 32].map(sign), [0x7FFF; 3]);
}

#[test]
fn fpu_sign_changes_call_no_handler() {
    const ROUNDS: u32 = 1000;
    let (mut a, mut b) = twins(|rig| {
        rig.write32(DATA, 1.5f32.to_bits());
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(ecx, ROUNDS)?;
            a.set_label(&mut again)?;
            a.fld(dword_ptr(DATA))?;
            a.fchs()?;
            a.fstp(dword_ptr(DATA))?;
            a.fld(dword_ptr(DATA))?;
            a.fabs()?;
            a.fchs()?;
            a.fstp(dword_ptr(DATA + 4))?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!([DATA, DATA + 4].map(|at| b.read32(at)), [1.5, -1.5].map(f32::to_bits));
    if AVAILABLE {
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.fpu);
        assert!(calls < ROUNDS as u64 / 10, "{calls} calls in {ROUNDS} rounds");
    }
}

#[test]
fn fpu_sums_of_80_bit_values_run_as_their_handlers() {
    // Also where the block's code has sums inline (translated to nearest
    // at 53 and 24 bits): registers that hold more than their doubles
    // take the routine there.
    for hint in [0x037F, 0x027F, 0x007F] {
        sums_of_80_bit_values(false, hint);
    }
}

#[test]
fn fpu_sums_of_80_bit_values_round_to_doubles_as_the_handlers_do() {
    // The sum's double (what FMUL computes with) rounds to nearest on both
    // cores: the 80 bits of 1 and a bit plus the others leave bits a
    // double hasn't, which round up or not.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = EXTENDED.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..n * n {
            let at = input + 32 * k;
            for (o, (se, man)) in [(0, EXTENDED[(k % n) as usize]), (16, EXTENDED[(k / n) as usize])] {
                rig.write32(at + o, man as u32);
                rig.write32(at + o + 4, (man >> 32) as u32);
                rig.write32(at + o + 8, se as u32);
            }
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n * n)?;
            a.set_label(&mut again)?;
            a.fld(tword_ptr(esi + 16))?;
            a.fld(tword_ptr(esi))?;
            a.fadd_2(st0, st1)?;
            a.fld1()?;
            a.fmulp(st1, st0)?;
            a.fstp(qword_ptr(edi))?;
            a.fld(tword_ptr(esi))?;
            a.fsubr_2(st0, st1)?;
            a.fld1()?;
            a.fmulp(st1, st0)?;
            a.fstp(qword_ptr(edi + 8))?;
            a.fstp(st0)?;
            a.add(esi, 32)?;
            a.add(edi, 16)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // 1 and a bit plus 0 rounds down to 1; just under 2 plus 0, and plus
    // 2^-64 * 1.5 (shifted out), round up to 2.
    let at = |i: usize, j: usize| output + 16 * (j * EXTENDED.len() + i) as u32;
    let read64 = |rig: &Rig, at: u32| rig.read32(at) as u64 | (rig.read32(at + 4) as u64) << 32;
    assert_eq!(read64(&b, at(0, 5)), 1f64.to_bits());
    assert_eq!(read64(&b, at(1, 5)), 2f64.to_bits());
    assert_eq!(read64(&b, at(1, 4)), 2f64.to_bits());
}

#[test]
fn fpu_stores_and_compares_of_80_bit_values_round_once_on_both_cores() {
    // FIST, FST, FRNDINT, FCOM and FICOM of 80 bits a double hasn't,
    // under each rounding: from the 80 bits, not from their double
    // (rounded to nearest), on both cores.
    let mut values = EXTENDED.to_vec();
    values.extend([
        (0x4000, 0xBFFF_FFFF_FFFF_FFF0), // just under 3
        (0xC000, 0xBFFF_FFFF_FFFF_FFF0), // just over -3
        (0x3FFF, 0x8000_017F_FFFF_FFFF), // just under a single's tie
        (0x3FFE, 0x8000_0000_0000_0001), // just over 0.5
        (0x4000, 0xA000_0000_0000_0001), // just over 2.5
    ]);
    let (input, output, three) = (DATA, DATA + 0x8000, DATA + 0x7FF0);
    let n = values.len() as u32 * 4;
    let (mut a, mut b) = twins(|rig| {
        for (k, (se, man)) in values.iter().enumerate() {
            for rc in 0..4u32 {
                let at = input + 16 * (4 * k as u32 + rc);
                rig.write32(at, *man as u32);
                rig.write32(at + 4, (man >> 32) as u32);
                rig.write32(at + 8, *se as u32);
                rig.write32(at + 12, 0x037F | rc << 10);
            }
        }
        rig.write32(three, 0);
        rig.write32(three + 4, (3f64.to_bits() >> 32) as u32);
        // The dword 3 and the word -3.
        rig.write32(three + 8, 3);
        rig.write32(three + 12, 0xFFFD);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fldcw(word_ptr(esi + 12))?;
            a.fld(qword_ptr(three))?;
            a.fld(tword_ptr(esi))?;
            a.fist(dword_ptr(edi))?;
            a.fist(word_ptr(edi + 4))?;
            a.fst(dword_ptr(edi + 8))?;
            a.fst(qword_ptr(edi + 12))?;
            a.fcom(qword_ptr(three))?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 20), ax)?;
            a.fcom_2(st0, st1)?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 24), ax)?;
            a.ficom(dword_ptr(three + 8))?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 40), ax)?;
            a.ficom(word_ptr(three + 12))?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 44), ax)?;
            a.fld(st0)?;
            a.frndint()?;
            a.fstp(qword_ptr(edi + 28))?;
            a.fistp(dword_ptr(edi + 36))?;
            a.fstp(st0)?;
            a.add(esi, 16)?;
            a.add(edi, 64)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let k = |se_man: (u16, u64)| values.iter().position(|&v| v == se_man).unwrap() as u32;
    let at = |k: u32, rc: u32| output + 64 * (4 * k + rc);
    let read64 = |rig: &Rig, at: u32| rig.read32(at) as u64 | (rig.read32(at + 4) as u64) << 32;
    let under_3 = k((0x4000, 0xBFFF_FFFF_FFFF_FFF0));
    // Chopped: 2, which the double (3.0) would have made 3.
    assert_eq!(b.read32(at(under_3, 3)), 2);
    assert_eq!(b.read32(at(under_3, 3) + 36), 2);
    assert_eq!(read64(&b, at(under_3, 3) + 28), 2f64.to_bits());
    // Below 3 by the 80 bits, though its double is 3: C0 set, C3 clear.
    assert_eq!(b.read32(at(under_3, 0) + 20) & 0x4500, 0x0100);
    assert_eq!(b.read32(at(under_3, 0) + 24) & 0x4500, 0x0100);
    assert_eq!(b.read32(at(under_3, 0) + 40) & 0x4500, 0x0100);
    // Above -3 by the 80 bits, though its double is -3: all three clear.
    let over_minus_3 = k((0xC000, 0xBFFF_FFFF_FFFF_FFF0));
    assert_eq!(b.read32(at(over_minus_3, 0) + 44) & 0x4500, 0);
    // To nearest, the double 3.0 itself.
    assert_eq!(read64(&b, at(under_3, 0) + 12), 3f64.to_bits());
    // A single rounded once: 3F800001h (the double would tie and go even).
    assert_eq!(b.read32(at(k((0x3FFF, 0x8000_017F_FFFF_FFFF)), 0) + 8), 0x3F80_0001);
    // Just under 2, chopped to a double: 1.9999999999999998.
    assert_eq!(read64(&b, at(k((0x3FFF, 0xFFFF_FFFF_FFFF_FFFF)), 3) + 12), 0x3FFF_FFFF_FFFF_FFFF);
    // Above a double's range: infinity to nearest and up, chopped the
    // largest double.
    let largest = k((0x7FFE, 0xFFFF_FFFF_FFFF_FFFF));
    assert_eq!(read64(&b, at(largest, 0) + 12), f64::INFINITY.to_bits());
    assert_eq!(read64(&b, at(largest, 2) + 12), f64::INFINITY.to_bits());
    assert_eq!(read64(&b, at(largest, 3) + 12), f64::MAX.to_bits());
    // Just over 2.5 and 0.5, to nearest: 3 and 1, not ties going even.
    assert_eq!(b.read32(at(k((0x4000, 0xA000_0000_0000_0001)), 0)), 3);
    assert_eq!(b.read32(at(k((0x3FFE, 0x8000_0000_0000_0001)), 0)), 1);
}

/// Numbers a double doesn't hold as normal ones, as 80 bits: sign and
/// exponent, significand, and what FST m64 makes of them. The double is
/// the bits it has chopped, whether rounding to nearest gives the next
/// one, and whether it holds the number.
const TINY: [(u16, u64, u64, bool, bool); 13] = [
    (0x0001, 0x8000_0000_0000_0000, 0, false, false), // 2^-16382
    (0x8001, 0x8000_0000_0000_0001, 0, false, false),
    (0x8001, 0x8000_0000_0000_0000, 0, false, false),
    (0x0000, 0x0000_0000_0000_0800, 0, false, false), // denormals
    (0x8000, 0x0000_0000_0000_0001, 0, false, false),
    (0x0000, 0x8000_0000_0000_0000, 0, false, false), // pseudo-denormals
    (0x0000, 0xC000_0000_0000_0000, 0, false, false),
    (0x3BCC, 0x8000_0000_0000_0000, 0, false, false), // half the least double
    (0xBBCD, 0xC000_0000_0000_0000, 1, true, false),  // 1.5 of them
    (0x3BEF, 0xAAAA_AAAA_AAAA_A800, 0x5_5555_5555, false, false),
    (0x3C00, 0xFFFF_FFFF_FFFF_F800, 0x000F_FFFF_FFFF_FFFF, true, false),
    (0xBBCD, 0x8000_0000_0000_0000, 1, false, true), // the least double
    (0x3C01, 0x8000_0000_0000_0000, 0x0010_0000_0000_0000, false, true),
];

/// What an x87 stores of `TINY`'s number `k` and compares it as, under
/// rounding control `rc`: FISTP to a word, a dword and a qword, FSTP to a
/// single and a double, FRNDINT's result as a dword, C3, C2 and C0 of FTST,
/// FCOM with the double 0, FICOM with the word 0, and FCOM and FUCOM with
/// 2^-16382, what FIST and FST store, which don't pop (a word, a dword, a
/// single and a double), and ZF, PF and CF of FCOMI with 2^-16382.
fn tiny_results(k: usize, rc: u32) -> [u64; 16] {
    let (se, man, chopped, nearest_up, exact) = TINY[k];
    let negative = se >> 15 != 0;
    let up = rc == if negative { 1 } else { 2 };
    let int = |mask: u64| if !up { 0 } else if negative { mask } else { 1 };
    let sign = negative as u64;
    let double = chopped + (!exact && if rc == 0 { nearest_up } else { up }) as u64;
    let with_zero = if negative { 0x0100 } else { 0 };
    // (2^-16382 has the significand of a denormal's exponent too.)
    let with_least = match ((se & 0x7FFF).max(1), man).cmp(&(1, 1 << 63)) {
        _ if negative => 0x0100,
        std::cmp::Ordering::Less => 0x0100,
        std::cmp::Ordering::Equal => 0x4000,
        std::cmp::Ordering::Greater => 0,
    };
    let (word, dword, qword) = (int(0xFFFF), int(0xFFFF_FFFF), int(u64::MAX));
    let (single, double) = (sign << 31 | up as u64, sign << 63 | double);
    [
        word, dword, qword, single, double, dword, with_zero, with_zero, with_zero, with_least,
        with_least, word, dword, single, double, with_least >> 8,
    ]
}

#[test]
fn numbers_below_a_doubles_range_round_and_compare_as_on_an_x87_on_both_cores() {
    // Their doubles are 0 or denormals, so rounding up or down, a single
    // or a double from those lost the 1 (or the -1) and the compares with
    // 0 called them equal.
    let (input, output, zero) = (DATA, DATA + 0x8000, DATA + 0x7FF0);
    let n = TINY.len() as u32 * 4;
    let (mut a, mut b) = twins(|rig| {
        // (FCOMI is a P6's.)
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        for (k, (se, man, ..)) in TINY.iter().enumerate() {
            for rc in 0..4u32 {
                let at = input + 16 * (4 * k as u32 + rc);
                rig.write32(at, *man as u32);
                rig.write32(at + 4, (man >> 32) as u32);
                rig.write32(at + 8, *se as u32);
                rig.write32(at + 12, 0x037F | rc << 10);
            }
        }
        for at in 0..4 {
            rig.write32(zero + 4 * at, 0);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fldcw(word_ptr(esi + 12))?;
            a.fld(tword_ptr(input))?;
            a.fld(tword_ptr(esi))?;
            a.fld(st0)?;
            a.fistp(word_ptr(edi))?;
            a.fld(st0)?;
            a.fistp(dword_ptr(edi + 8))?;
            a.fld(st0)?;
            a.fistp(qword_ptr(edi + 16))?;
            a.fld(st0)?;
            a.fstp(dword_ptr(edi + 24))?;
            a.fld(st0)?;
            a.fstp(qword_ptr(edi + 32))?;
            a.fld(st0)?;
            a.frndint()?;
            a.fistp(dword_ptr(edi + 40))?;
            a.ftst()?;
            a.fnstsw(word_ptr(edi + 48))?;
            a.fcom(qword_ptr(zero))?;
            a.fnstsw(word_ptr(edi + 56))?;
            a.ficom(word_ptr(zero))?;
            a.fnstsw(word_ptr(edi + 64))?;
            a.fcom_2(st0, st1)?;
            a.fnstsw(word_ptr(edi + 72))?;
            a.fucom(st0, st1)?;
            a.fnstsw(word_ptr(edi + 80))?;
            a.fist(word_ptr(edi + 88))?;
            a.fist(dword_ptr(edi + 96))?;
            a.fst(dword_ptr(edi + 104))?;
            a.fst(qword_ptr(edi + 112))?;
            a.fcomi(st0, st1)?;
            a.lahf()?;
            a.mov(byte_ptr(edi + 120), ah)?;
            a.fcompp()?;
            a.add(esi, 16)?;
            a.add(edi, 128)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    for (core, rig) in [("interpreter", &a), ("recompiler", &b)] {
        for i in 0..n {
            let (k, rc) = (i as usize / 4, i % 4);
            let mut got = [0; 16];
            for (j, got) in got.iter_mut().enumerate() {
                let at = output + 128 * i + 8 * j as u32;
                *got = rig.read32(at) as u64 | (rig.read32(at + 4) as u64) << 32;
                if (6..11).contains(&j) {
                    *got &= 0x4500;
                } else if j == 15 {
                    *got &= 0x45;
                }
            }
            assert_eq!(got, tiny_results(k, rc), "{core}, {:X?}, RC {rc}", TINY[k]);
        }
    }
}

/// The host's own x87, on a 64-bit x86 host, gives `tiny_results`: they
/// are what a real FPU does (first run on an AMD Ryzen 7 7700X).
#[cfg(target_arch = "x86_64")]
#[test]
fn tiny_results_are_the_hosts_fpus() {
    let bytes = |se: u16, man: u64| {
        let mut b = [0u8; 10];
        b[..8].copy_from_slice(&man.to_le_bytes());
        b[8..].copy_from_slice(&se.to_le_bytes());
        b
    };
    let least = bytes(TINY[0].0, TINY[0].1);
    for (k, (se, man, ..)) in TINY.iter().enumerate() {
        for rc in 0..4u32 {
            let (value, control) = (bytes(*se, *man), 0x037F | (rc as u16) << 10);
            let (mut saved, mut got) = (0u16, [0u64; 16]);
            // SAFETY: the x87 stack is empty before it. The two numbers
            // are pushed and popped again, each store is within `got`,
            // and the control word is put back.
            unsafe {
                std::arch::asm!(
                    "fnstcw word ptr [{saved}]",
                    "fldcw word ptr [{control}]",
                    "fld tbyte ptr [{least}]",
                    "fld tbyte ptr [{value}]",
                    "fld st(0)",
                    "fistp word ptr [{got}]",
                    "fld st(0)",
                    "fistp dword ptr [{got} + 8]",
                    "fld st(0)",
                    "fistp qword ptr [{got} + 16]",
                    "fld st(0)",
                    "fstp dword ptr [{got} + 24]",
                    "fld st(0)",
                    "fstp qword ptr [{got} + 32]",
                    "fld st(0)",
                    "frndint",
                    "fistp dword ptr [{got} + 40]",
                    "ftst",
                    "fnstsw word ptr [{got} + 48]",
                    "fcom qword ptr [{zero}]",
                    "fnstsw word ptr [{got} + 56]",
                    "ficom word ptr [{zero}]",
                    "fnstsw word ptr [{got} + 64]",
                    "fcom st(1)",
                    "fnstsw word ptr [{got} + 72]",
                    "fucom st(1)",
                    "fnstsw word ptr [{got} + 80]",
                    "fist word ptr [{got} + 88]",
                    "fist dword ptr [{got} + 96]",
                    "fst dword ptr [{got} + 104]",
                    "fst qword ptr [{got} + 112]",
                    "fcomi st, st(1)",
                    "lahf",
                    "xchg al, ah",
                    "mov byte ptr [{got} + 120], al",
                    "fcompp",
                    "fnclex",
                    "fldcw word ptr [{saved}]",
                    saved = in(reg) &mut saved,
                    control = in(reg) &control,
                    least = in(reg) &least,
                    value = in(reg) &value,
                    zero = in(reg) &0u64,
                    got = in(reg) got.as_mut_ptr(),
                    out("ax") _,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                )
            }
            for flags in &mut got[6..11] {
                *flags &= 0x4500;
            }
            got[15] &= 0x45;
            assert_eq!(got, tiny_results(k, rc), "{:X?}, RC {rc}", TINY[k]);
        }
    }
}

#[test]
fn fpu_single_stores_of_80_bit_sums_stay_in_translated_code() {
    // Sums keep 80 bits a double hasn't, and a game that rounds down (Sub
    // Culture's control word is 143Fh) stores them as singles in its
    // inner loops. Under each rounding the single comes from the 80 bits
    // on both cores, and the recompiler's code rounds them through the
    // handlers' code without handing FST and FSTP to their handlers.
    let mut values = EXTENDED.to_vec();
    values.extend([
        (0x3FFF, 0x8000_017F_FFFF_FFFF), // just under a single's tie
        (0xBFFF, 0x8000_0100_0000_0001), // just past -(1 + 2^-23)
    ]);
    let (input, output) = (DATA, DATA + 0x8000);
    let n = values.len() as u32 * values.len() as u32 * 4;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..n {
            let at = input + 32 * k;
            let m = values.len();
            let (x, y) = (k as usize % m, k as usize / m % m);
            for (o, (se, man)) in [(0, values[x]), (16, values[y])] {
                rig.write32(at + o, man as u32);
                rig.write32(at + o + 4, (man >> 32) as u32);
                rig.write32(at + o + 8, se as u32);
            }
            let rc = k / (m * m) as u32;
            rig.write32(at + 12, 0x037F | rc << 10);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fldcw(word_ptr(esi + 12))?;
            a.fld(tword_ptr(esi + 16))?;
            a.fld(tword_ptr(esi))?;
            a.fadd_2(st0, st1)?;
            a.fst(dword_ptr(edi))?;
            a.fstp(dword_ptr(edi + 4))?;
            a.fld(tword_ptr(esi))?;
            a.fsubr_2(st0, st1)?;
            a.fstp(dword_ptr(edi + 8))?;
            a.fstp(dword_ptr(edi + 12))?;
            a.add(esi, 32)?;
            a.add(edi, 16)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fst), 0);
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fstp), 0);
    }
}

#[test]
fn fpu_single_stores_round_as_the_control_word_says_on_both_cores() {
    // A value stored as a single under each rounding (nearest, down, up,
    // toward zero), as an x87 rounds it: once, from the value, past a
    // single's range to its largest value or infinity, and below it to a
    // denormal or zero, as the rounding goes. Sub Culture stores singles
    // with control word 143Fh (rounding down). First registers whose 80
    // bits are their doubles (loaded from qwords), then four whose 80 bits
    // hold more (loaded from tbytes).
    let doubles: [(u64, [u32; 4]); 7] = [
        // 0.1 and -0.1.
        (
            0x3FB9_9999_9999_999A,
            [0x3DCC_CCCD, 0x3DCC_CCCC, 0x3DCC_CCCD, 0x3DCC_CCCC],
        ),
        (
            0xBFB9_9999_9999_999A,
            [0xBDCC_CCCD, 0xBDCC_CCCD, 0xBDCC_CCCC, 0xBDCC_CCCC],
        ),
        // 1.0, a single already.
        (0x3FF0_0000_0000_0000, [0x3F80_0000; 4]),
        // 4e38 and -4e38, past the largest single.
        (
            0x47F2_CED3_2A16_A1B1,
            [0x7F80_0000, 0x7F7F_FFFF, 0x7F80_0000, 0x7F7F_FFFF],
        ),
        (
            0xC7F2_CED3_2A16_A1B1,
            [0xFF80_0000, 0xFF80_0000, 0xFF7F_FFFF, 0xFF7F_FFFF],
        ),
        // 1e-46, under the least denormal (2^-149, about 1.4e-45).
        (
            0x3662_44CE_242C_5561,
            [0x0000_0000, 0x0000_0000, 0x0000_0001, 0x0000_0000],
        ),
        // -1e-40, between two denormals (71362.38 times the least).
        (
            0xB7A1_6C26_2777_579C,
            [0x8001_16C2, 0x8001_16C3, 0x8001_16C2, 0x8001_16C2],
        ),
    ];
    let extended: [((u16, u64), [u32; 4]); 4] = [
        // The largest single and a bit 2^-63 of it, and their negatives.
        (
            (0x407E, 0xFFFF_FF00_0000_0001),
            [0x7F7F_FFFF, 0x7F7F_FFFF, 0x7F80_0000, 0x7F7F_FFFF],
        ),
        (
            (0xC07E, 0xFFFF_FF00_0000_0001),
            [0xFF7F_FFFF, 0xFF80_0000, 0xFF7F_FFFF, 0xFF7F_FFFF],
        ),
        // 2^-140, a denormal single, and a bit 2^-59 of it.
        (
            (0x3F73, 0x8000_0000_0000_0010),
            [0x0000_0200, 0x0000_0200, 0x0000_0201, 0x0000_0200],
        ),
        // The least 80-bit denormal.
        (
            (0x0000, 0x0000_0000_0000_0001),
            [0x0000_0000, 0x0000_0000, 0x0000_0001, 0x0000_0000],
        ),
    ];
    let (input, output) = (DATA, DATA + 0x1000);
    let count = doubles.len() + extended.len();
    let (mut a, mut b) = twins(|rig| {
        for (k, (double, _)) in doubles.iter().enumerate() {
            rig.write32(input + 16 * k as u32, *double as u32);
            rig.write32(input + 16 * k as u32 + 4, (double >> 32) as u32);
        }
        for (k, ((se, man), _)) in extended.iter().enumerate() {
            let at = input + 16 * (doubles.len() + k) as u32;
            rig.write32(at, *man as u32);
            rig.write32(at + 4, (man >> 32) as u32);
            rig.write32(at + 8, *se as u32);
        }
        for rc in 0..4u32 {
            rig.write32(input + 0x200 + 4 * rc, 0x037F | rc << 10);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.fninit()?;
                a.mov(edi, output)?;
                for rc in 0..4u32 {
                    a.fldcw(word_ptr(input + 0x200 + 4 * rc))?;
                    for k in 0..count as u32 {
                        if (k as usize) < doubles.len() {
                            a.fld(qword_ptr(input + 16 * k))?;
                        } else {
                            a.fld(tword_ptr(input + 16 * k))?;
                        }
                        a.fst(dword_ptr(edi))?;
                        a.fstp(dword_ptr(edi + 4))?;
                        a.add(edi, 8)?;
                    }
                }
                a.hlt()
            }),
        );
    });
    run_both(&mut a, &mut b);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fst), 0);
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fstp), 0);
    }
    let wanted: Vec<[u32; 4]> = doubles
        .iter()
        .map(|c| c.1)
        .chain(extended.iter().map(|c| c.1))
        .collect();
    for (core, rig) in [("interpreter", &a), ("recompiler", &b)] {
        for rc in 0..4 {
            for (k, wanted) in wanted.iter().enumerate() {
                let at = output + 8 * (rc * count + k) as u32;
                let got = [rig.read32(at), rig.read32(at + 4)];
                assert_eq!(
                    got, [wanted[rc]; 2],
                    "{} value {} under rounding {}",
                    core, k, rc
                );
            }
        }
    }
}

/// Doubles whose sums round differently at 53 and at 24 bits, and those a
/// narrow sum leaves to the 80 bits: infinities, a NaN, a denormal, and
/// numbers whose sums leave a double's or a single's range.
const NARROW_DOUBLES: [u64; 18] = [
    0x3FF0_0000_0000_0000, // 1
    0x3E70_0000_0001_0000, // 2^-24 + 2^-60
    0x3E70_0000_0000_0000, // 2^-24
    0x3FF0_0000_2000_0000, // 1 + 2^-23
    0xBFF0_0000_0000_0000, // -1
    0x3FB9_9999_9999_999A, // 0.1
    0x4008_0000_0000_0001, // 3 and a bit
    0x0000_0000_0000_0000, // 0
    0x8000_0000_0000_0000, // -0
    0x7FEF_FFFF_FFFF_FFFF, // the largest double
    0x0010_0000_0000_0000, // the smallest normal double
    0x0000_0000_0000_0001, // a denormal
    0x47EF_FFFF_E000_0000, // the largest single
    0x3810_0000_0000_0000, // the smallest normal single, 2^-126
    0x7FF0_0000_0000_0000, // infinity
    0x7FF8_0000_0000_0001, // a NaN
    0xB690_0000_0000_0000, // -2^-150
    0x4660_0000_0100_0000, // 2^103 + 2^75
];
/// The control words the sums run with, four to a run: every precision
/// (53, 24 and 64 bits, and the precision field's unused value) with
/// every rounding (to nearest, down, up and toward 0).
const PRECISIONS: [[u32; 4]; 4] = [
    [0x027F, 0x007F, 0x037F, 0x017F],
    [0x067F, 0x047F, 0x077F, 0x057F],
    [0x0A7F, 0x087F, 0x0B7F, 0x097F],
    [0x0E7F, 0x0C7F, 0x0F7F, 0x0D7F],
];

/// Every pair of `NARROW_DOUBLES` added and subtracted with each of
/// `controls`, between registers, with memory operands and popping, on
/// both cores: 56 bytes of results a pair and control word (the sum as a
/// double and as 80 bits, the difference with a double in memory as 80
/// bits, the reversed one with a single as a double, FSUBRP's difference
/// plus a dword integer (FIADD) as 80 bits, and the first double less a
/// word integer (FISUB) as a double). The loop's block is translated
/// under control word `hint`, which chooses the sums the recompiler's
/// code has inline (`Env::fpu_control`), whatever the control words it
/// then runs with.
fn sums_at_precisions(hint: u32, controls: &[u32; 4]) -> Rig {
    let (input, output) = (DATA, DATA + 0x8000);
    let n = NARROW_DOUBLES.len() as u32;
    let count = n * n * controls.len() as u32;
    let hint_at = DATA + 0x7FF0;
    let (mut a, mut b) = twins(|rig| {
        rig.write16(hint_at, hint as u16);
        for k in 0..count {
            let at = input + 24 * k;
            let pair = [
                (0, NARROW_DOUBLES[(k % n) as usize]),
                (8, NARROW_DOUBLES[(k / n % n) as usize]),
            ];
            for (o, v) in pair {
                rig.write32(at + o, v as u32);
                rig.write32(at + o + 4, (v >> 32) as u32);
            }
            rig.write32(at + 16, controls[(k / (n * n)) as usize]);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.fldcw(word_ptr(hint_at))?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, count)?;
            // The jump ends the block: the loop is a block of its own,
            // translated as the jump enters it, under `hint`. Without it
            // the first block runs the first pass, and the loop's block is
            // translated after that pass's FLDCW, under `controls[0]`.
            a.jmp(again)?;
            a.set_label(&mut again)?;
            a.fldcw(word_ptr(esi + 16))?;
            a.fld(qword_ptr(esi + 8))?;
            a.fld(qword_ptr(esi))?;
            a.fadd_2(st0, st1)?;
            a.fst(qword_ptr(edi))?;
            a.fstp(tword_ptr(edi + 8))?;
            a.fld(qword_ptr(esi))?;
            a.fsub(qword_ptr(esi + 8))?;
            a.fstp(tword_ptr(edi + 18))?;
            a.fld(qword_ptr(esi))?;
            a.fsubr(dword_ptr(esi + 12))?;
            a.fstp(qword_ptr(edi + 28))?;
            a.fld(qword_ptr(esi))?;
            a.fsubrp(st1, st0)?;
            a.fiadd(dword_ptr(esi + 12))?;
            a.fstp(tword_ptr(edi + 36))?;
            a.fld(qword_ptr(esi))?;
            a.fisub(word_ptr(esi + 6))?;
            a.fstp(qword_ptr(edi + 46))?;
            a.add(esi, 24)?;
            a.add(edi, 56)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    b
}

#[test]
fn fpu_sums_round_to_the_control_words_precision_on_both_cores() {
    // The other roundings, which the cores compare and nothing more. The
    // loop is translated under each control word that has its sums
    // inline in the recompiler's code (to nearest and chopped at 53 and 24
    // bits) and under one that has none, and runs under all of them: the
    // code checks the control word on each sum.
    for hint in [0x027F, 0x007F, 0x0E7F, 0x0C7F, 0x037F] {
        for controls in &PRECISIONS[1..] {
            sums_at_precisions(hint, controls);
        }
        sums_at_precisions(hint, &PRECISIONS[0]);
    }
    let b = sums_at_precisions(0x007F, &PRECISIONS[0]);
    let n = NARROW_DOUBLES.len();
    // The sum of NARROW_DOUBLES[i] and NARROW_DOUBLES[j] as a double,
    // with PRECISIONS[0][p].
    let sum = |i: usize, j: usize, p: usize| {
        let at = DATA + 0x8000 + 56 * (p * n * n + j * n + i) as u32;
        f64::from_bits(b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32)
    };
    let (one, more, bit24, odd, tenth) = (0, 1, 2, 3, 5);
    // At 53 bits, a double's own sum.
    assert_eq!(sum(one, bit24, 0), 1.0 + 2f64.powi(-24));
    assert_eq!(sum(one, tenth, 0), 1.0 + 0.1);
    // At 24 bits: a tie goes to the even single, just over a tie goes
    // up (the double sum alone, 1 + 2^-24 after its own rounding, would
    // go down), and a tie above an odd single goes up.
    assert_eq!(sum(one, bit24, 1), 1.0);
    assert_eq!(sum(one, more, 1), 1.0 + 2f64.powi(-23));
    assert_eq!(sum(odd, bit24, 1), 1.0 + 2f64.powi(-22));
    assert_eq!(sum(one, tenth, 1), 1.100000023841858);
    // Below the smallest normal single a 387 keeps 24 bits with its 15
    // bits of exponent, where a single's denormals would round up.
    let (min_single, minus_tiny) = (13, 16);
    assert_eq!(sum(min_single, minus_tiny, 1), 2f64.powi(-126) - 2f64.powi(-150));
    // Sums whose doubles have 24 bits: beyond a single's range, and in its
    // denormals' range, both kept with the 80 bits' exponent (x86-64's code
    // stores them as they are, and ARM64's leaves them to the routine); and
    // zeros, with their signs.
    let (minus_one, zero, minus_zero, max_single) = (4, 7, 8, 12);
    assert_eq!(sum(max_single, max_single, 1), 2f64.powi(129) - 2f64.powi(105));
    assert_eq!(sum(minus_tiny, minus_tiny, 1), -2f64.powi(-149));
    assert_eq!(sum(one, minus_one, 1).to_bits(), 0);
    assert_eq!(sum(zero, minus_zero, 1).to_bits(), 0);
    assert_eq!(sum(minus_zero, minus_zero, 1).to_bits(), 0x8000_0000_0000_0000);
    // The largest single and just over half its last bit round up to
    // 2^128, which is past the singles: ARM64's code, which rounds through
    // a single, has to leave the sum to the routine.
    let over_half = 17;
    assert_eq!(sum(max_single, over_half, 1), 2f64.powi(128));
    // At 64 bits the sum keeps what a double hasn't, and stores as the
    // double it rounds to.
    assert_eq!(sum(one, more, 2), 1.0 + 2f64.powi(-24));
}

#[test]
fn fpu_sums_translated_inline_take_the_routine_where_they_must() {
    // A block translated under a control word whose sums the recompiler
    // has inline (at 53 or 24 bits): a sum of empty registers,
    // control words changed in the block to round down and to 64 bits,
    // a register with 80 bits that its double doesn't hold, and the
    // control word put back. Each result is stored as 80 bits (FST has no
    // 80-bit form: FLD ST(0) and FSTP store a copy).
    let (input, output) = (DATA, DATA + 0x100);
    for hint in [0x027Fu16, 0x007F, 0x0E7F, 0x0C7F] {
        let (mut a, mut b) = twins(|rig| {
            rig.write16(input, hint);
            rig.write16(input + 2, hint & 0x3FF | 0x400);
            rig.write16(input + 4, 0x037F);
            // 1 + 2^-52 and 0.1.
            rig.write32(input + 8, 1);
            rig.write32(input + 12, 0x3FF0_0000);
            rig.write32(input + 16, 0x9999_999A);
            rig.write32(input + 20, 0x3FB9_9999);
            let top = CODE + 0x40;
            rig.load(CODE, &asm32(CODE, |a| {
                a.fninit()?;
                a.fldcw(word_ptr(input))?;
                a.jmp(top as u64)
            }));
            rig.load(top, &asm32(top, |a| {
                a.fadd_2(st0, st1)?;
                a.fstp(tword_ptr(output))?;
                a.fninit()?;
                a.fldcw(word_ptr(input))?;
                a.fld(qword_ptr(input + 8))?;
                a.fld(qword_ptr(input + 16))?;
                a.fadd_2(st0, st1)?;
                a.fld(st0)?;
                a.fstp(tword_ptr(output + 0x10))?;
                a.fldcw(word_ptr(input + 2))?;
                a.fadd_2(st0, st1)?;
                a.fld(st0)?;
                a.fstp(tword_ptr(output + 0x20))?;
                // About 2.1 plus 1 + 2^-52: 54 bits, which the 80 bits keep
                // and the double doesn't. (A difference here would fit in
                // a double, which the routine stores alone.)
                a.fldcw(word_ptr(input + 4))?;
                a.fadd_2(st0, st1)?;
                a.fld(st0)?;
                a.fstp(tword_ptr(output + 0x30))?;
                a.fldcw(word_ptr(input))?;
                a.fadd_2(st0, st1)?;
                a.fsubr(qword_ptr(input + 8))?;
                a.faddp(st1, st0)?;
                a.fstp(tword_ptr(output + 0x40))?;
                a.fld(tword_ptr(output + 0x30))?;
                a.fadd(qword_ptr(input + 16))?;
                a.fstp(tword_ptr(output + 0x50))?;
                a.hlt()
            }));
        });
        // (The lockstep compares the results in memory.)
        run_both(&mut a, &mut b);
        // The sum at 64 bits has bits below a double's 53.
        assert_ne!(b.read32(output + 0x30) & 0x7FF, 0, "hint {hint:04X}");
    }
}

/// The sums the recompiler's code has inline (translated to nearest and
/// chopped at 24 and 53 bits, `Gen::fpu_sum`) against the interpreter's
/// exact handlers, on random operands and on operands built at the edges
/// of that code's tests. Each pair is added and subtracted in ten forms
/// (registers with ST(0) or ST(1) as the destination, FSUBP, and a double,
/// a single and a dword integer from memory), and each result is stored as
/// 80 bits, the first two as singles too, with the status word of the pair.
/// Each machine runs on its own, and then the stored bytes are compared.
/// `FPU_SUM_ROUNDS` sets the rounds of 32768 pairs for each control word:
/// 1 by default (131072 pairs, each kind of built operand hundreds of times
/// or more), and 32 (four million pairs) in the Linux jobs' "Run tests" step
/// of .github/workflows/rust.yml.
#[test]
fn fpu_sums_translated_inline_match_the_handlers_on_millions_of_operands() {
    let rounds: u64 = std::env::var("FPU_SUM_ROUNDS")
        .map_or(1, |r| r.parse().expect("FPU_SUM_ROUNDS is a number"));
    assert!(rounds > 0, "FPU_SUM_ROUNDS is 0");
    const PAIRS: u32 = 32768;
    const IN: u32 = 24;
    const OUT: u32 = 112;
    // Above the first megabyte, in plain RAM: below it the buffers would
    // reach the video memory and the ROMs.
    let (control, input, output) = (0x10_0000, 0x11_0000, 0x20_0000);
    for hint in [0x027Fu16, 0x007F, 0x0E7F, 0x0C7F] {
        for round in 0..rounds {
            let mut rng = SplitMix(0x4118_0000 ^ u64::from(hint) << 32 ^ round);
            let operands: Vec<(u64, u64, u32, u32)> = (0..PAIRS)
                .map(|k| {
                    if k % 16 == 0 {
                        single_end_operands(&mut rng)
                    } else {
                        sum_operands(&mut rng)
                    }
                })
                .collect();
            let (mut a, mut b) = twins(|rig| {
                rig.write16(control, hint);
                let bytes: Vec<u8> = operands
                    .iter()
                    .flat_map(|&(x, y, single, int)| {
                        [x.to_le_bytes(), y.to_le_bytes()]
                            .concat()
                            .into_iter()
                            .chain(single.to_le_bytes())
                            .chain(int.to_le_bytes())
                    })
                    .collect();
                rig.load(input, &bytes);
                rig.load(
                    CODE,
                    &asm32(CODE, |a| {
                        let mut again = a.create_label();
                        a.fninit()?;
                        a.fldcw(word_ptr(control))?;
                        a.mov(esi, input)?;
                        a.mov(edi, output)?;
                        a.mov(ecx, PAIRS)?;
                        // The jump ends the block: the loop's block is
                        // translated under `hint`.
                        a.jmp(again)?;
                        a.set_label(&mut again)?;
                        a.fld(qword_ptr(esi))?;
                        a.fld(qword_ptr(esi + 8))?;
                        a.fadd_2(st0, st1)?;
                        a.fst(dword_ptr(edi + 102))?;
                        a.fstp(tword_ptr(edi))?;
                        a.fld(qword_ptr(esi + 8))?;
                        a.fsub_2(st0, st1)?;
                        a.fst(dword_ptr(edi + 106))?;
                        a.fstp(tword_ptr(edi + 10))?;
                        a.fld(qword_ptr(esi + 8))?;
                        a.fsubr_2(st0, st1)?;
                        a.fstp(tword_ptr(edi + 20))?;
                        a.fld(qword_ptr(esi + 8))?;
                        a.fadd_2(st1, st0)?;
                        a.fstp(st0)?;
                        a.fstp(tword_ptr(edi + 30))?;
                        a.fld(qword_ptr(esi))?;
                        a.fld(qword_ptr(esi + 8))?;
                        a.fsubp(st1, st0)?;
                        a.fstp(tword_ptr(edi + 40))?;
                        a.fld(qword_ptr(esi))?;
                        a.fadd(qword_ptr(esi + 8))?;
                        a.fstp(tword_ptr(edi + 50))?;
                        a.fld(qword_ptr(esi))?;
                        a.fsub(qword_ptr(esi + 8))?;
                        a.fstp(tword_ptr(edi + 60))?;
                        a.fld(qword_ptr(esi))?;
                        a.fsubr(qword_ptr(esi + 8))?;
                        a.fstp(tword_ptr(edi + 70))?;
                        a.fld(qword_ptr(esi))?;
                        a.fadd(dword_ptr(esi + 16))?;
                        a.fstp(tword_ptr(edi + 80))?;
                        a.fld(qword_ptr(esi))?;
                        a.fisub(dword_ptr(esi + 20))?;
                        a.fstp(tword_ptr(edi + 90))?;
                        a.fnstsw(word_ptr(edi + 100))?;
                        a.fnclex()?;
                        a.add(esi, IN)?;
                        a.add(edi, OUT)?;
                        a.dec(ecx)?;
                        a.jnz(again)?;
                        a.hlt()
                    }),
                );
            });
            for rig in [&mut a, &mut b] {
                for _ in 0..1000 {
                    if halted(&rig.cpu) {
                        break;
                    }
                    dyndiff::batch(&mut rig.cpu, 1_000_000, true);
                }
                assert!(halted(&rig.cpu), "no HLT: EIP {:08X}", rig.cpu.eip());
            }
            // The loop ran as translated code. No count separates the
            // inline sums from the trampoline's routine (and the handlers'
            // count is mostly the 80-bit stores, three calls each), so
            // breaking the inline code is how to see that this test
            // reaches it.
            if AVAILABLE {
                let translated = b.cpu.dynrec.counts().executed;
                assert!(
                    translated > b.cpu.executed * 9 / 10,
                    "{} of {}",
                    translated,
                    b.cpu.executed
                );
            }
            let (p, q) = (a.cpu.bus.ram(), b.cpu.bus.ram());
            let mut wrong = Vec::new();
            for (k, &(x, y, single, int)) in operands.iter().enumerate() {
                let at = (output + OUT * k as u32) as usize;
                // The ten results, the status word, and the two singles.
                for (form, len) in [10; 10].into_iter().chain([2, 8]).enumerate() {
                    let from = at + if form == 11 { 102 } else { 10 * form };
                    if p[from..from + len] != q[from..from + len] && wrong.len() < 10 {
                        wrong.push(format!(
                            "control {hint:04X} round {round} pair {k} form {form}: {:016X} {:016X} \
                             single {:08X} int {:08X}: handlers {:02X?}, recompiler {:02X?}",
                            x, y, single, int, &p[from..from + len], &q[from..from + len]
                        ));
                    }
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        }
    }
}

/// Random sequences of FPU instructions on both cores: the recompiler keeps
/// the registers' doubles in host registers within a block
/// (`dynrec::values`), and has to take each instruction's operands from the
/// right one after pushes, pops, exchanges and copies, after the calls that
/// lose them (operands of 8 bytes in the video memory, a store beside the
/// block's code, an instruction its handler runs, sums the inline code
/// doesn't have), after a jump within the block and after a #GP whose handler
/// changes ST(0) in the middle of it. Among them the whole state is saved
/// and loaded again (FNSAVE and FXSAVE), MMX instructions take the
/// registers over, a register is emptied, more values are pushed than
/// there are registers, and the tag word is stored. In some sequences the
/// emulator's state is saved and loaded between instructions. Every pass of
/// a sequence's loop has other operands and saves the whole FPU state. In
/// two of three sequences, the code also checks its host registers itself
/// (`DynState::check_fpu_values`).
///
/// Every FPU instruction that the recompiler translates has to be among the
/// sequences: a new one goes into the match over `op` or into `others`.
///
/// `FPU_SEQUENCES` sets how many sequences run, 150 by default, and
/// `FPU_SEQUENCES_FROM` the first one's number: each number is another
/// sequence. After a change to `dynrec::values` or the FPU's operations, run
/// a long one ("Testing" in docs/dynrec.md).
///
/// Each of these mistakes, put into the recompiler on purpose, made it
/// fail, also without the code's own check. After a change to the test, try
/// them again:
/// - `Values::pop` doesn't move the registers.
/// - `Values::exchange` changes nothing.
/// - An operation changes a register in place that a copy shares
///   (`Gen::fpu_operands`).
/// - An operation's result keeps the mark of a single.
/// - The registers are kept past an instruction its handler runs: neither
///   `Values::forget` nor `values::live_after` drops them there.
/// - The registers aren't loaded again after a handler on a slow path
///   (`Values::reloads`).
/// - They are kept where a jump of the block comes in, in the same two
///   places.
#[test]
fn fpu_values_kept_through_random_sequences_are_the_handlers() {
    let sequences: u64 = std::env::var("FPU_SEQUENCES")
        .map_or(150, |n| n.parse().expect("FPU_SEQUENCES is a number"));
    let first: u64 = std::env::var("FPU_SEQUENCES_FROM")
        .map_or(0, |n| n.parse().expect("FPU_SEQUENCES_FROM is a number"));
    // The FPU instructions in the sequences, without the operands' places.
    // (FSTPNCE, an undocumented FSTP, isn't an instruction of its own.)
    let form = |i: &Instruction| {
        let mnemonic = match i.mnemonic() {
            Mnemonic::Fstpnce => Mnemonic::Fstp,
            m => m,
        };
        (mnemonic, i.op0_kind() == OpKind::Memory, i.memory_size())
    };
    let mut seen = std::collections::HashSet::new();
    /// Says which sequence a failure was in.
    struct Running(u64);
    impl Drop for Running {
        fn drop(&mut self) {
            if std::thread::panicking() {
                eprintln!("in sequence {} (FPU_SEQUENCES_FROM)", self.0);
            }
        }
    }
    const PASSES: u32 = 24;
    const IN: u32 = 48;
    const OUT: u32 = 256;
    const TEXT: u32 = 0xB_8000;
    let (input, output) = (0x11_0000u32, 0x20_0000u32);
    // A dword in the first chunk of the loop's code, written as data.
    let (body, beside) = (CODE + 0x210, CODE + 0x200);
    // (The last one has the exceptions unmasked.)
    let controls = [0x027Fu32, 0x007F, 0x0E7F, 0x0C7F, 0x037F, 0x077F, 0x0B7F, 0x0240];
    // Room for a saved state, 16 bytes aligned.
    let image = output + OUT * PASSES + 0x1000;
    for sequence in first..first + sequences {
        let _running = Running(sequence);
        let mut rng = SplitMix(0x5EC0_0000 ^ sequence);
        let control = controls[rng.below(8) as usize];
        let operands: Vec<u8> = (0..PASSES)
            .flat_map(|_| {
                let (x, y, single, int) = sum_operands(&mut rng);
                let wide = rng.next() | 1 << 63;
                let exponent = 0x3FF0 + rng.below(32) as u32;
                let mut bytes = [x.to_le_bytes(), y.to_le_bytes(), wide.to_le_bytes()].concat();
                bytes.extend(exponent.to_le_bytes());
                bytes.extend(single.to_le_bytes());
                bytes.extend(int.to_le_bytes());
                bytes.extend((rng.below(2000) as f32 / 8.0 - 100.0).to_le_bytes());
                bytes.extend(rng.next().to_le_bytes());
                bytes
            })
            .collect();
        let choices: Vec<[u64; 4]> = (0..60).map(|_| std::array::from_fn(|_| rng.next())).collect();
        let fault_at = rng.below(60) as usize;
        // Half of the sequences keep their registers for longer.
        let calm = sequence % 2 == 1;
        let fast = sequence % 8 >= 6;
        let code = std::cell::RefCell::new(Vec::new());
        let (mut a, mut b) = twins(|rig| {
            // (With MMX and FXSAVE.)
            rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
            rig.cpu.set_fpu_fast(fast);
            rig.set_gdt(FREE, seg_desc(input, 0xFF, DATA_R0, 0x4));
            rig.handler(GP, 0, |a| {
                a.add(esp, 4)?;
                a.push(eax)?;
                a.fchs()?;
                a.mov(ax, DATA32 as u32)?;
                a.mov(fs, ax)?;
                a.pop(eax)?;
                a.iretd()
            });
            rig.write32(DATA, control);
            rig.load(input, &operands);
            rig.load(CODE, &asm32(CODE, |a| {
                a.fninit()?;
                a.fldcw(word_ptr(DATA))?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.mov(ecx, PASSES)?;
                a.xor(ebx, ebx)?;
                a.jmp(body as u64)
            }));
            code.replace(asm32(body, |a| {
                let mut again = a.create_label();
                a.set_label(&mut again)?;
                a.mov(ax, FREE as u32)?;
                a.mov(fs, ax)?;
                a.fninit()?;
                a.fldcw(word_ptr(DATA))?;
                a.fld(qword_ptr(esi))?;
                a.fld(dword_ptr(esi + 28))?;
                // The registers that aren't empty.
                let mut depth = 2;
                for (k, &[op, of, m, more]) in choices.iter().enumerate() {
                    if k == fault_at && sequence % 4 < 2 {
                        a.mov(eax, dword_ptr(0x1000).fs())?;
                    } else if k == fault_at {
                        // The fault of an FPU instruction itself.
                        a.fcom(dword_ptr(0x1000).fs())?;
                    }
                    let i = (of % depth) as usize;
                    let sti = [st0, st1, st2, st3, st4, st5, st6, st7][i];
                    let single = dword_ptr(esi + if m & 1 == 0 { 28 } else { 36 });
                    // (Operands of 8 bytes in the video memory go through the
                    // instruction's handler, on a slow path.)
                    let double = if more >> 40 & 3 == 0 {
                        qword_ptr(TEXT + 0x100 + 8 * (m % 4) as u32)
                    } else {
                        qword_ptr(esi + 8 * (m % 2) as i32)
                    };
                    let int = dword_ptr(esi + 32);
                    let to = edi + 112 + 8 * (m % 16) as i32;
                    let text = dword_ptr(TEXT + 8 * (m % 16) as u32);
                    let stores = [dword_ptr(to), text, dword_ptr(beside)];
                    let store64 = if more >> 40 & 3 == 0 {
                        qword_ptr(TEXT + 0x100 + 8 * (m % 4) as u32)
                    } else {
                        qword_ptr(to)
                    };
                    let store = stores[if more % 4 == 0 { 1 + (more / 4 % 2) as usize } else { 0 }];
                    // Now and then, what changes or stores all registers.
                    match if calm { 63 } else { more >> 32 & 63 } {
                        0 | 1 => {
                            a.fnsave(ptr(image))?;
                            a.frstor(ptr(image))?;
                        }
                        2 | 3 => {
                            a.fxsave(ptr(image))?;
                            a.fmul_2(st0, sti)?;
                            a.fxrstor(ptr(image))?;
                        }
                        4 | 5 => {
                            a.fnsave(ptr(image))?;
                            a.movq(mm1, qword_ptr(esi))?;
                            a.paddd(mm1, qword_ptr(esi + 8))?;
                            a.movq(qword_ptr(to), mm1)?;
                            a.emms()?;
                            a.frstor(ptr(image))?;
                        }
                        6 => {
                            // The registers' low 64 bits are MMX's.
                            a.movq(mm0, qword_ptr(esi))?;
                            a.movq(qword_ptr(to), mm2)?;
                        }
                        7 => {
                            a.emms()?;
                            a.fld(single)?;
                            a.fld(double)?;
                            depth = 2;
                        }
                        8 | 9 => a.ffree(sti)?,
                        10 => {
                            // The last ones find no empty register, and
                            // the last pops no value.
                            for n in 0..9 {
                                a.fld(dword_ptr(esi + if n % 3 == 0 { 28 } else { 36 }))?;
                                a.fmul_2(st0, st0)?;
                            }
                            a.fmul_2(st0, sti)?;
                            for n in 0..9 {
                                a.fstp(dword_ptr(edi + 112 + 4 * n))?;
                            }
                            a.fld(single)?;
                            a.fld(double)?;
                            depth = 2;
                        }
                        11 | 12 => a.fnstenv(ptr(image + 0x400))?,
                        13 => a.fnclex()?,
                        _ => {}
                    }
                    let i = (of % depth) as usize;
                    let sti = [st0, st1, st2, st3, st4, st5, st6, st7][i];
                    // The other forms, in turn, where the registers in use
                    // allow it: how many they push, and how many they need.
                    if k % 4 == 2 {
                        let word = word_ptr(esi + 32);
                        let others = [(0, 2); 38].into_iter().chain([(1, 0); 10]);
                        let mut others = others.chain([(-1, 3); 11]).chain([(-2, 4); 2]);
                        // (Out of order: those that pop are together above,
                        // and would find the stack empty.)
                        let n = (sequence * 15 + k as u64 / 4) * 17 % 61;
                        let (pushes, needs) = others.nth(n as usize).unwrap();
                        if depth >= needs && depth as i64 + pushes <= 7 {
                            match n {
                                0 => a.fdiv(single)?,
                                1 => a.fdiv(double)?,
                                2 => a.fdivr(double)?,
                                3 => a.fadd(double)?,
                                4 => a.fsub(single)?,
                                5 => a.fsubr(double)?,
                                6 => a.fcom(double)?,
                                7 => a.fimul(word)?,
                                8 => a.fimul(int)?,
                                9 => a.fidiv(word)?,
                                10 => a.fidiv(int)?,
                                11 => a.fidivr(word)?,
                                12 => a.fidivr(int)?,
                                13 => a.fiadd(word)?,
                                14 => a.fisub(word)?,
                                15 => a.fisub(int)?,
                                16 => a.fisubr(word)?,
                                17 => a.fisubr(int)?,
                                18 => a.ficom(word)?,
                                19 => a.ficom(int)?,
                                20 => a.fist(word_ptr(to))?,
                                21 => a.fcos()?,
                                22 => a.f2xm1()?,
                                23 => a.fdiv_2(sti, st0)?,
                                24 => a.fdivr_2(st0, sti)?,
                                25 => a.fdivr_2(sti, st0)?,
                                26 => a.fsub_2(sti, st0)?,
                                27 => a.fsubr_2(st0, sti)?,
                                28 => a.fucom(st0, sti)?,
                                29 => a.fnstcw(word_ptr(to))?,
                                30 => a.wait()?,
                                31 => a.fsqrt()?,
                                32 => a.fsin()?,
                                33 => a.fscale()?,
                                34 => a.frndint()?,
                                35 => a.fnstsw(ax)?,
                                36 => a.fist(dword_ptr(to))?,
                                37 => a.fxch(st0, sti)?,
                                38 => a.fild(word)?,
                                39 => a.fld1()?,
                                40 => a.fldz()?,
                                41 => a.fldpi()?,
                                42 => a.fldl2e()?,
                                43 => a.fldl2t()?,
                                44 => a.fldlg2()?,
                                45 => a.fldln2()?,
                                46 => a.fptan()?,
                                47 => a.fsincos()?,
                                48 => a.fcomp(double)?,
                                49 => a.fcomp_2(st0, sti)?,
                                50 => a.fucomp(st0, sti)?,
                                51 => a.ficomp(word)?,
                                52 => a.ficomp(int)?,
                                53 => a.fistp(word_ptr(to))?,
                                54 => a.fsubrp(st1, st0)?,
                                55 => a.fdivp(st1, st0)?,
                                56 => a.fyl2x()?,
                                57 => a.fpatan()?,
                                58 => a.fstp(dword_ptr(to))?,
                                59 => a.fcompp()?,
                                _ => a.fucompp()?,
                            }
                            depth = (depth as i64 + pushes) as u64;
                            continue;
                        }
                    }
                    // Pushes while few registers are in use, pops while
                    // many are.
                    let op = match depth {
                        2 => op % 34,
                        7 => 8 + op % 38,
                        _ => op % 46,
                    };
                    match op {
                        0 | 1 => a.fld(single)?,
                        2 => a.fld(double)?,
                        3 => a.fild(int)?,
                        4 => a.fild(qword_ptr(esi + 40))?,
                        5 => a.fld(tword_ptr(esi + 16))?,
                        6 => a.fld(sti)?,
                        7 => match m % 4 {
                            0 => a.fldpi()?,
                            1 => a.fldz()?,
                            2 => a.fld(dword_ptr(TEXT + 8 * (more % 16) as u32))?,
                            _ => a.fld(dword_ptr(beside))?,
                        },
                        8 => a.fmul(single)?,
                        9 => a.fmul(double)?,
                        10 => a.fmul_2(st0, sti)?,
                        11 | 12 => a.fmul_2(sti, st0)?,
                        13 => a.fadd(single)?,
                        14 => a.fsub(double)?,
                        15 => a.fsubr(single)?,
                        16 => a.fiadd(int)?,
                        17 | 18 => a.fadd_2(st0, sti)?,
                        19 => a.fadd_2(sti, st0)?,
                        20 => a.fsub_2(st0, sti)?,
                        21 => a.fsubr_2(sti, st0)?,
                        22 => a.fdiv_2(st0, sti)?,
                        23 => a.fdivr(single)?,
                        24 | 25 => a.fxch(st0, sti)?,
                        26 => a.fst(sti)?,
                        27 => a.fst(store)?,
                        28 => a.fst(store64)?,
                        29 => {
                            a.fcom_2(st0, sti)?;
                            a.fnstsw(ax)?;
                            a.add(ebx, eax)?;
                        }
                        30 => match m % 8 {
                            0 => a.fsqrt()?,
                            1 => a.frndint()?,
                            2 | 3 => a.fabs()?,
                            4 | 5 => a.fchs()?,
                            6 => a.fsin()?,
                            _ => a.fscale()?,
                        },
                        31 => {
                            // Two ways to the next instruction.
                            let mut skip = a.create_label();
                            a.test(ecx, 1 << (m % 3) as i32)?;
                            a.jnz(skip)?;
                            a.fmul(single)?;
                            a.fxch(st0, st1)?;
                            a.set_label(&mut skip)?;
                            a.fadd_2(st0, st1)?;
                        }
                        32 => match m % 4 {
                            0 => a.fist(dword_ptr(to))?,
                            1 => a.fcom(single)?,
                            2 => a.fxam()?,
                            _ => {
                                a.fincstp()?;
                                a.fdecstp()?;
                            }
                        },
                        33 => {
                            a.fldcw(word_ptr(DATA))?;
                            a.mov(eax, dword_ptr(TEXT))?;
                        }
                        // Pops.
                        34 | 35 => a.fstp(store)?,
                        36 => a.fstp(store64)?,
                        37 => a.fstp(tword_ptr(to))?,
                        38 => a.fistp(dword_ptr(to))?,
                        39 => a.fistp(qword_ptr(to))?,
                        40 => a.faddp(st1, st0)?,
                        41 => a.fsubp(st2, st0)?,
                        42 => a.fmulp(st1, st0)?,
                        43 => a.fdivrp(st1, st0)?,
                        44 => a.fstp(sti)?,
                        _ => {
                            a.fcomp(single)?;
                            a.fnstsw(ax)?;
                            a.add(ebx, eax)?;
                        }
                    }
                    match op {
                        0..=7 => depth += 1,
                        34.. => depth -= 1,
                        _ => {}
                    }
                }
                a.mov(dword_ptr(edi + 108), ebx)?;
                a.fnsave(ptr(edi))?;
                a.add(esi, IN)?;
                a.add(edi, OUT)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }));
            rig.load(body, &code.borrow());
        });
        b.cpu.dynrec.check_fpu_values(sequence % 3 != 0);
        seen.extend(Decoder::with_ip(32, &code.borrow(), body as u64, 0).iter().map(|i| form(&i)));
        // Batches end anywhere in the loop, so a state saved after one has
        // the registers of a sequence that isn't done.
        let reload = |batch: usize, cpu: &mut Cpu| {
            if sequence % 5 == 0 && batch % 4 == 1 {
                let state = rust_dos::savestate::machine::save(cpu);
                rust_dos::savestate::machine::load(cpu, &state).unwrap();
            }
        };
        if let Err(e) = lockstep_with(&mut a.cpu, &mut b.cpu, 2000, 997, true, reload) {
            panic!("sequence {sequence}, control {control:04X}, fast {fast}: {e}");
        }
        assert!(halted(&a.cpu), "sequence {sequence}: no HLT");
        let stats = b.cpu.dynrec.stats();
        // (Sequences with many instructions that handlers run have a little
        // under half of theirs translated.)
        let native = stats.native * 4 > stats.instructions;
        assert!(!AVAILABLE || native, "handlers ran them: {stats:?}");
    }
    // Every form of the FPU's opcodes that is translated is in a loop.
    #[cfg(dynrec)]
    if sequences >= 150 {
        let bytes = (0xD8..=0xDFu8).flat_map(|op| (0..=0xFFu8).map(move |modrm| [op, modrm]));
        for [op, modrm] in bytes.chain([[0x9B, 0x90]]) {
            let code = [op, modrm, 0, 0, 0, 0, 0, 0];
            let i = Decoder::with_ip(32, &code, 0, 0).decode();
            let there = !rust_dos::dynrec::translates_fpu(&i) || seen.contains(&form(&i));
            assert!(there, "no sequence has a translated form: {i}");
        }
    }
}

#[test]
fn eight_fpu_values_in_use_and_operands_in_video_memory_are_the_handlers() {
    // Eight different values fill the FPU's registers, and the host's that
    // the recompiler keeps them in. A product and a quotient with an
    // operand in memory then need one or two more, so values go back to
    // being read from the `Cpu`. After it, products and exchanges use
    // several registers behind operands of 8 bytes in the video memory,
    // whose handlers run on a slow path that comes back into the block.
    // Its handler makes FNINIT's block forget the stack top; with a jump
    // after it, the code is a block that is translated for one.
    const TEXT: u32 = 0xB_8000;
    for (fast, own_block) in [(false, false), (false, true), (true, false), (true, true)] {
        let (_, b, stats) = fpu_loop_in(fast, |a| {
            a.fninit()?;
            if own_block {
                let mut next = a.create_label();
                a.jmp(next)?;
                a.set_label(&mut next)?;
            }
            a.fldcw(word_ptr(esi + 12))?;
            for k in 0..8i32 {
                a.fld(dword_ptr(esi + 16 * k))?;
            }
            a.fmul(dword_ptr(esi + 4))?;
            a.fxch(st0, st7)?;
            a.fdiv(dword_ptr(esi + 20))?;
            a.fxch(st0, st3)?;
            for k in 0..8i32 {
                a.fstp(dword_ptr(edi + 4 * k))?;
            }
            a.fld(dword_ptr(esi))?;
            a.fld(dword_ptr(esi + 16))?;
            a.fld(dword_ptr(esi + 4))?;
            a.fst(qword_ptr(TEXT + 8))?;
            a.fmul_2(st0, st1)?;
            a.fld(qword_ptr(TEXT + 8))?;
            a.fxch(st0, st2)?;
            a.fmul_2(st0, st1)?;
            a.fmul(qword_ptr(TEXT + 8))?;
            a.fmul_2(st1, st0)?;
            a.fdiv(qword_ptr(TEXT + 8))?;
            a.fxch(st0, st3)?;
            a.fild(qword_ptr(TEXT + 8))?;
            a.fmul_2(st1, st0)?;
            a.fstp(qword_ptr(TEXT + 16))?;
            a.fmul_2(st0, st2)?;
            for k in 0..4i32 {
                a.fstp(dword_ptr(edi + 32 + 4 * k))?;
            }
            a.fnstsw(ax)?;
            a.add(ebx, eax)
        });
        assert_ne!(b.cpu.ebx(), 0);
        if AVAILABLE {
            use iced_x86::Mnemonic::{Fild, Fxch};
            assert_eq!(handled(&b, Fxch), 0, "an exchange ran as its handler: {stats:?}");
            assert_ne!(handled(&b, Fild), 0, "no slow path ran: {stats:?}");
        }
    }
}

/// SplitMix64: a seeded generator, so a failure repeats.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Two doubles, a single and a dword integer for
/// `fpu_sums_translated_inline_match_the_handlers_on_millions_of_operands`:
/// random ones, and pairs whose sums sit where the inline code decides
/// (at a single's rounding halfway point and next to it, at a double's,
/// at the ends of the normal range, zeros, cancellation, and the values
/// that aren't normal doubles).
fn sum_operands(rng: &mut SplitMix) -> (u64, u64, u32, u32) {
    const SIGN: u64 = 1 << 63;
    const MAN: u64 = (1 << 52) - 1;
    let sign = |rng: &mut SplitMix| if rng.below(2) == 1 { SIGN } else { 0 };
    // A normal double with a random significand, its exponent within
    // `spread` of 2^0.
    let near = |rng: &mut SplitMix, spread: u64| {
        sign(rng) | (1023 + rng.below(2 * spread + 1) - spread) << 52 | rng.next() & MAN
    };
    let (x, y) = match rng.below(10) {
        // Random, of any size the sum can mix.
        0 => (near(rng, 64), near(rng, 64)),
        // Close in size: carries, and borrows that cancel bits.
        2 => {
            let x = near(rng, 8);
            let y = (x ^ SIGN ^ rng.below(2) << 63) ^ (rng.next() & ((1 << rng.below(53)) - 1));
            (x, y)
        }
        // A sum s whose low 29 significand bits sit at, or next to, the
        // halfway point between two 24-bit values, split into x + y with
        // no rounding; and with a piece below s's last bit added, so that
        // the double sum is s but the exact sum is not.
        1 | 3 | 4 => {
            const LOW: [u64; 10] = [
                0x1000_0000,
                0x0FFF_FFFF,
                0x1000_0001,
                0,
                0x1FFF_FFFF,
                1,
                0x0800_0000,
                0x1800_0000,
                0x0FFF_FFFE,
                0x1000_0002,
            ];
            let s = near(rng, 120) & !0x1FFF_FFFF | LOW[rng.below(10) as usize];
            let high = s & !((1 << 40) - 1);
            let mut low = f64::from_bits(s) - f64::from_bits(high);
            if rng.below(2) == 1 && low != 0.0 {
                // At most a quarter of s's last bit, and no smaller than
                // the last bit low can hold: low's top bit is `top` bits
                // above s's last, and a double holds 52 more below it.
                let top = 63 - (s & ((1 << 40) - 1)).leading_zeros() as i32;
                let ulp = f64::from_bits(s & !MAN & !SIGN) * 2f64.powi(-52);
                let piece = ulp
                    * 2f64.powi(-2 - rng.below(51 - top as u64) as i32)
                    * if rng.below(2) == 1 { -1.0 } else { 1.0 };
                assert_eq!((low + piece) - low, piece);
                low += piece;
            }
            if rng.below(2) == 1 {
                (high, low.to_bits())
            } else {
                (low.to_bits(), high)
            }
        }
        // A double's tie: x and half its last bit, or close to half.
        5 => {
            let x = near(rng, 120);
            let half = f64::from_bits(x & !MAN & !SIGN) * 2f64.powi(-53);
            let nudge =
                [1.0, 1.0 + 2f64.powi(-20), 1.0 - 2f64.powi(-20), 3.0][rng.below(4) as usize];
            (
                x,
                (half * nudge * if rng.below(2) == 1 { -1.0 } else { 1.0 }).to_bits(),
            )
        }
        // The ends of the normal range: sums that become subnormal, and
        // sums that overflow a double, or a 24-bit significand rounded up.
        6 => {
            let x = sign(rng) | (1 + rng.below(3)) << 52 | rng.next() & MAN;
            let y = (x ^ SIGN) + rng.below(1 << 30) - (1 << 29);
            let big = sign(rng) | 0x7FE << 52 | (MAN & !0x1FFF_FFFF) | rng.next() & 0x1FFF_FFFF;
            match rng.below(4) {
                0 => (x, y),
                1 => (x, near(rng, 1) & MAN | x & SIGN | 1 << 52),
                2 => (big, big),
                _ => (
                    big,
                    (big & SIGN) | (0x7FE - 30 - rng.below(4)) << 52 | rng.next() & MAN,
                ),
            }
        }
        // Zeros with both signs, and a value less itself.
        7 => {
            let x = near(rng, 20);
            let zeros = [0, SIGN];
            match rng.below(4) {
                0 => (zeros[rng.below(2) as usize], zeros[rng.below(2) as usize]),
                1 => (x, x ^ SIGN),
                2 => (x, x),
                _ => (zeros[rng.below(2) as usize], x),
            }
        }
        // Values that aren't normal doubles: subnormals, infinities and
        // NaNs, with each other and with normal ones.
        8 => {
            let odd = |rng: &mut SplitMix| match rng.below(4) {
                0 => sign(rng) | rng.next() & MAN,
                1 => sign(rng) | 0x7FF << 52,
                2 => sign(rng) | 0x7FF8 << 48 | rng.next() & ((1 << 51) - 1),
                _ => sign(rng) | 0x7FF << 52 | (1 + (rng.next() & ((1 << 51) - 1))),
            };
            let x = odd(rng);
            (
                x,
                if rng.below(2) == 1 {
                    odd(rng)
                } else {
                    near(rng, 4)
                },
            )
        }
        // Doubles that already have 24 bits.
        _ => (near(rng, 30) & !0x1FFF_FFFF, near(rng, 30) & !0x1FFF_FFFF),
    };
    let single = match rng.below(4) {
        0 => (f64::from_bits(y) as f32).to_bits(),
        1 => rng.next() as u32,
        2 => (f64::from_bits(x) as f32).to_bits() ^ 0x8000_0000,
        _ => (rng.next() as u32 & 0x807F_FFFF) | (127 + rng.below(30) as u32 - 15) << 23,
    };
    let int = match rng.below(3) {
        0 => rng.next() as u32,
        1 => f64::from_bits(x) as i32 as u32,
        _ => rng.below(64) as u32,
    };
    (x, y, single, int)
}

/// As `sum_operands`, at the ends of a single's normal range, which
/// ARM64's inline code to 24 bits to nearest checks for, as it rounds
/// through a single: x has 24 bits, at or next to a power of two in two
/// of three, and lies from 2^-127 to 2^-125 or from 2^126 to 2^128. y is
/// less than x's last bit, so x + y is exact before it is rounded, and
/// may round up past the end. (Not one of `sum_operands`' kinds: the
/// sequences of
/// `fpu_values_kept_through_random_sequences_are_the_handlers` come from
/// the same numbers, and would all be others.)
fn single_end_operands(rng: &mut SplitMix) -> (u64, u64, u32, u32) {
    // The significand bits of a double that a single has too.
    const MAN: u64 = ((1 << 23) - 1) << 29;
    let sign = rng.below(2) << 63;
    let exponent: u64 = [1023 - 127, 1023 - 126, 1023 + 126, 1023 + 127][rng.below(4) as usize];
    let man = match rng.below(3) {
        0 => 0,
        1 => MAN,
        _ => rng.next() & MAN,
    };
    let x = sign | exponent << 52 | man;
    // From next to nothing to nearly x's last bit, at and around half.
    let low: u64 = [1, 0x0FFF_FFFF, 0x1000_0000, 0x1000_0001, 0x1FFF_FFFF][rng.below(5) as usize];
    let y = f64::from_bits(x | low) - f64::from_bits(x);
    (x, y.to_bits(), (y as f32).to_bits(), rng.next() as u32)
}

#[test]
fn fpu_sums_leave_formats_a_387_does_not_take_to_the_80_bits_on_both_cores() {
    // A pseudo-zero, an unnormal and a pseudo-infinity (no integer bit),
    // whose doubles come out as if they had one, plus 1 at 53, 24 and 64
    // bits: the same sum, the 80 bits', at each.
    const ODD: [(u16, u64); 3] =
        [(0x3FFF, 0), (0x3FFF, 0x4000_0000_0000_0000), (0x7FFF, 0)];
    let (input, output) = (DATA, DATA + 0x100);
    let controls = [0x027F, 0x007F, 0x037F];
    let (mut a, mut b) = twins(|rig| {
        for (k, (exponent, significand)) in ODD.into_iter().enumerate() {
            let at = input + 16 * k as u32;
            rig.write32(at, significand as u32);
            rig.write32(at + 4, (significand >> 32) as u32);
            rig.write16(at + 8, exponent);
        }
        rig.write32(input + 0x40, 0);
        rig.write32(input + 0x44, 0x3FF0_0000);
        for (p, control) in controls.into_iter().enumerate() {
            rig.write16(input + 0x50 + 2 * p as u32, control);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            for p in 0..controls.len() as u32 {
                a.fldcw(word_ptr(input + 0x50 + 2 * p))?;
                for k in 0..ODD.len() as u32 {
                    a.fld(qword_ptr(input + 0x40))?;
                    a.fld(tword_ptr(input + 16 * k))?;
                    a.faddp(st1, st0)?;
                    a.fstp(tword_ptr(output + 0x10 * (p * ODD.len() as u32 + k)))?;
                }
            }
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    // The 80 bits FSTP stored at `at`.
    let tword = |at: u32| {
        let low = b.read32(at) as u128 | (b.read32(at + 4) as u128) << 32;
        low | (b.read32(at + 8) as u128 & 0xFFFF) << 64
    };
    let width = ODD.len() as u32;
    for k in 0..width {
        let wide = tword(output + 0x10 * (2 * width + k));
        for p in 0..2 {
            let at = output + 0x10 * (p * width + k);
            assert_eq!(tword(at), wide, "value {k}, control {:04X}", controls[p as usize]);
        }
    }
}

#[test]
fn fpu_sums_in_fast_mode_are_the_doubles_on_both_cores() {
    // The same sums come out otherwise (1 and a bit a double hasn't, ...),
    // and the cores agree on them.
    let exact = sums_of_80_bit_values(false, 0x037F);
    let fast = sums_of_80_bit_values(true, 0x037F);
    let n = EXTENDED.len() * EXTENDED.len() * 60;
    let out = |rig: &Rig| (0..n as u32).map(|i| rig.cpu.bus.read_8((DATA + 0x8000 + i) as usize)).collect::<Vec<_>>();
    assert_ne!(out(&exact), out(&fast));
}

#[test]
fn fpu_sums_in_fast_mode_run_without_the_handlers() {
    let (_, b, stats) = fpu_loop_in(true, |a| {
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fadd(dword_ptr(esi + 4))?;
        a.fsub(dword_ptr(esi))?;
        a.fsubr(dword_ptr(esi + 4))?;
        a.fiadd(dword_ptr(esi + 8))?;
        a.fisub(word_ptr(esi + 8))?;
        a.fisubr(dword_ptr(esi + 8))?;
        a.fadd_2(st0, st1)?;
        a.fadd_2(st1, st0)?;
        a.fsub_2(st0, st1)?;
        a.fsub_2(st1, st0)?;
        a.fsubr_2(st0, st1)?;
        a.fsubr_2(st1, st0)?;
        a.fxch(st0, st1)?;
        a.fst(dword_ptr(edi))?;
        a.fld(st0)?;
        a.faddp(st2, st0)?;
        a.fld(st1)?;
        a.fsubp(st2, st0)?;
        a.fld(st1)?;
        a.fsubrp(st1, st0)?;
        a.fxch(st0, st1)?;
        a.fstp(dword_ptr(edi + 4))?;
        a.fstp(dword_ptr(edi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)
    });
    if AVAILABLE {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
        assert_eq!(b.cpu.dynrec.calls().unwrap().fpu, 0, "the handlers' code ran: {:?}", stats);
    }
}

/// Every pair of `EXTENDED` added and subtracted both ways, in registers
/// and with a double, the results stored as they are; in fast mode with
/// `fast`, under FPU control word `control`. The recompiler's machine.
fn sums_of_80_bit_values(fast: bool, control: u16) -> Rig {
    let (input, output) = (DATA, DATA + 0x8000);
    let n = EXTENDED.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.set_fpu_fast(fast);
        rig.write16(DATA + 0x7F10, control);
        for k in 0..n * n {
            let at = input + 32 * k;
            for (o, (se, man)) in [(0, EXTENDED[(k % n) as usize]), (16, EXTENDED[(k / n) as usize])] {
                rig.write32(at + o, man as u32);
                rig.write32(at + o + 4, (man >> 32) as u32);
                rig.write32(at + o + 8, se as u32);
            }
        }
        rig.write32(DATA + 0x7F00, 0x0000_0001);
        rig.write32(DATA + 0x7F04, 0x3FF0_0000); // 1 + 2^-52
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.fldcw(word_ptr(DATA + 0x7F10))?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n * n)?;
            a.set_label(&mut again)?;
            a.fld(tword_ptr(esi + 16))?;
            a.fld(tword_ptr(esi))?;
            // (Which in fast mode keeps their doubles alone.)
            a.fxch(st0, st1)?;
            a.fxch(st0, st1)?;
            a.fld(st1)?;
            a.fstp(tword_ptr(edi + 50))?;
            a.fld(st0)?;
            a.fadd_2(st0, st2)?;
            a.fstp(tword_ptr(edi))?;
            a.fld(st0)?;
            a.fsub_2(st0, st2)?;
            a.fstp(tword_ptr(edi + 10))?;
            a.fld(st0)?;
            a.fsubr_2(st0, st2)?;
            a.fstp(tword_ptr(edi + 20))?;
            a.fld(st1)?;
            a.fsub_2(st1, st0)?;
            a.fstp(st0)?;
            a.fld(st0)?;
            a.fstp(tword_ptr(edi + 30))?;
            a.fadd(qword_ptr(DATA + 0x7F00))?;
            a.fsubr(qword_ptr(DATA + 0x7F00))?;
            a.faddp(st1, st0)?;
            a.fstp(tword_ptr(edi + 40))?;
            a.add(esi, 32)?;
            a.add(edi, 60)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    b
}

#[test]
fn fpu_stores_of_80_bits_run_as_their_handlers() {
    // Every one of `DOUBLES` stored as 80 bits from a register that holds
    // a double (stale 80 bits) and from one that holds 80 bits, then
    // stores across a page, into the video memory and into the code.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = DOUBLES.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        for (k, d) in DOUBLES.iter().enumerate() {
            rig.write32(input + 8 * k as u32, *d as u32);
            rig.write32(input + 8 * k as u32 + 4, (*d >> 32) as u32);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.mov(ecx, n)?;
            a.set_label(&mut again)?;
            a.fld(qword_ptr(esi))?;
            a.fld1()?;
            a.fmul_2(st0, st1)?;
            a.fstp(tword_ptr(edi))?;
            a.fstp(tword_ptr(edi + 10))?;
            a.fld(tword_ptr(edi))?;
            a.fstp(tword_ptr(edi + 20))?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 30), ax)?;
            a.add(esi, 8)?;
            a.add(edi, 32)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.fld(qword_ptr(input + 8))?;
            a.fstp(tword_ptr(DATA + 0x7FFA))?;
            a.fld(qword_ptr(input))?;
            a.fstp(tword_ptr(0xA0010u64))?;
            a.fld(tword_ptr(0xA0010u64))?;
            a.fstp(tword_ptr(DATA + 0x6000))?;
            // Over the bytes of the instructions that follow: ten NOPs,
            // made a store of EAX and NOPs.
            let to = DATA + 0x6040;
            a.mov(dword_ptr(DATA + 0x6020), (0xA3 | to << 8) as i32)?;
            a.mov(dword_ptr(DATA + 0x6024), (to >> 24 | 0x90_9090 << 8) as i32)?;
            a.mov(dword_ptr(DATA + 0x6028), 0x9090_9090u32 as i32)?;
            // (EBX the POP's address: POP 1 byte, MOV 5, FLD 6, FSTP 3.)
            let mut here = a.create_label();
            a.call(here)?;
            a.set_label(&mut here)?;
            a.pop(ebx)?;
            a.mov(eax, 0x1234_5678)?;
            a.fld(tword_ptr(DATA + 0x6020))?;
            a.fstp(tword_ptr(ebx + 15))?;
            for _ in 0..10 {
                a.nop()?;
            }
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
}

const DOUBLES: [u64; 12] = [
    0x3FF8_0000_0000_0000, // 1.5
    0xC002_0000_0000_0000, // -2.25
    0x0000_0000_0000_0000,
    0x8000_0000_0000_0000,
    0x0000_0000_0000_1234, // a denormal
    0x7FF0_0000_0000_0000,
    0xFFF0_0000_0000_0000,
    0x7FF8_0000_0000_0000,
    0x7FF0_0000_0000_0001, // a signalling NaN
    0x7FEF_FFFF_FFFF_FFFF,
    0x01A5_6E1F_C2F8_F359, // 1e-300
    0x3FB9_9999_9999_999A, // 0.1
];

/// 80 bits of every kind: numbers, zeros, a denormal, one that holds more
/// than its double, infinities, quiet and signalling NaNs with payloads of
/// their own, and formats a 387 doesn't take.
const KINDS_80: [(u16, u64); 15] = [
    (0x3FFF, 0xC000_0000_0000_0000), // 1.5
    (0xC000, 0x9000_0000_0000_0000), // -2.25
    (0x3FFF, 0xC000_0000_0000_0001), // just over 1.5
    (0x0000, 0),
    (0x8000, 0),
    (0x0000, 0x0000_0000_0000_1234), // a denormal
    (0x7FFF, 0x8000_0000_0000_0000), // the infinities
    (0xFFFF, 0x8000_0000_0000_0000),
    (0x7FFF, 0xC000_0000_00AA_0000), // quiet NaNs
    (0xFFFF, 0xC000_0000_0000_0000),
    (0x7FFF, 0x8000_0000_0055_0000), // signalling NaNs
    (0xFFFF, 0xA000_0000_0000_0800),
    (0x3FFF, 0x4000_0000_0000_0000), // an unnormal
    (0x7FFF, 0),                     // a pseudo-infinity
    (0x7FFF, 0x0000_0000_0033_0000), // a pseudo-NaN
];

/// Doubles of the same kinds.
const KINDS_64: [u64; 11] = [
    0x3FF8_0000_0000_0000, // 1.5
    0xC002_0000_0000_0000, // -2.25
    0x0000_0000_0000_0000,
    0x8000_0000_0000_0000,
    0x0000_0000_0000_1234, // a denormal
    0x7FF0_0000_0000_0000,
    0xFFF0_0000_0000_0000,
    0x7FF8_0000_0000_CC00, // a quiet NaN
    0x7FF0_0000_0000_DD00, // signalling NaNs
    0xFFF4_0000_0000_0001,
    0x7FEF_FFFF_FFFF_FFFF,
];

#[test]
fn fpu_nans_of_arithmetic_and_compares_are_the_handlers_on_both_cores() {
    // Every pair of kinds through the products, quotients, sums and
    // compares, with each result's 80 bits and its status word: which
    // operand's NaN it is, that it is quiet, and IE. Translated code
    // leaves a NaN as the host's arithmetic gives it.
    const RESULTS: u32 = 16;
    let (input, output) = (DATA, DATA + 0x10000);
    let pairs = (KINDS_80.len() * KINDS_64.len()) as u32;
    for fast in [false, true] {
        let (mut a, mut b) = twins(|rig| {
            rig.cpu.set_fpu_fast(fast);
            let mut at = input;
            for (exponent, significand) in KINDS_80 {
                for double in KINDS_64 {
                    rig.write32(at, significand as u32);
                    rig.write32(at + 4, (significand >> 32) as u32);
                    rig.write32(at + 8, exponent as u32);
                    rig.write32(at + 16, double as u32);
                    rig.write32(at + 20, (double >> 32) as u32);
                    at += 32;
                }
            }
            rig.load(CODE, &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.mov(ecx, pairs)?;
                a.set_label(&mut again)?;
                for op in 0..RESULTS {
                    a.fnclex()?;
                    a.fld(qword_ptr(esi + 16))?;
                    a.fld(tword_ptr(esi))?;
                    match op {
                        0 => a.fmul(qword_ptr(esi + 16))?,
                        1 => a.fmul(dword_ptr(esi + 20))?,
                        2 => a.fmul_2(st0, st1)?,
                        3 => a.fmul_2(st1, st0)?,
                        4 => a.fmul_2(st0, st0)?,
                        5 => a.fdiv(qword_ptr(esi + 16))?,
                        6 => a.fdivr(qword_ptr(esi + 16))?,
                        7 => a.fdiv_2(st0, st1)?,
                        8 => a.fdivr_2(st1, st0)?,
                        9 => a.fadd(qword_ptr(esi + 16))?,
                        10 => a.fsubr(dword_ptr(esi + 20))?,
                        11 => a.fsub_2(st1, st0)?,
                        12 => a.fcom(qword_ptr(esi + 16))?,
                        13 => a.fcom(dword_ptr(esi + 20))?,
                        14 => a.fcom_2(st0, st1)?,
                        _ => a.fucom(st0, st1)?,
                    }
                    a.fnstsw(ax)?;
                    if matches!(op, 3 | 8 | 11) {
                        a.fxch(st0, st1)?;
                    }
                    a.fstp(tword_ptr(edi))?;
                    a.mov(word_ptr(edi + 10), ax)?;
                    a.fstp(st0)?;
                    a.add(edi, 12)?;
                }
                a.add(esi, 32)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }));
        });
        run_both(&mut a, &mut b);
        // Pair (i, j)'s result `op`: its 80 bits and the status word.
        let result = |i: usize, j: usize, op: u32| {
            let at = output + 12 * (RESULTS * (i * KINDS_64.len() + j) as u32 + op);
            let man = b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
            let top = b.read32(at + 8);
            (top as u16, man, (top >> 16) as u16)
        };
        for i in 0..KINDS_80.len() {
            for j in 0..KINDS_64.len() {
                for op in 0..12 {
                    let (exponent, man, _) = result(i, j, op);
                    let nan = exponent & 0x7FFF == 0x7FFF && man << 1 != 0;
                    assert!(!nan || man >> 62 == 3, "{i} {j} {op}: {exponent:04X} {man:016X}");
                }
            }
        }
        // 1.5 times the signalling 7FF0_0000_0000_DD00: that NaN, quiet.
        assert_eq!(result(0, 8, 0).1, 0xC000_0000_06E8_0000);
        // Infinity times 0, a NaN of two operands that aren't.
        assert_eq!(result(6, 2, 0).1, 0xC000_0000_0000_0000);
        // 1.5 against 1.5, -2.25, the largest double and a NaN (IE).
        assert_eq!(result(0, 0, 12).2 & 0x4501, 0x4000);
        assert_eq!(result(0, 1, 12).2 & 0x4501, 0);
        assert_eq!(result(0, 10, 12).2 & 0x4501, 0x0100);
        assert_eq!(result(0, 7, 12).2 & 0x4501, 0x4501);
        // Just over 1.5 is above 1.5, though its double is equal.
        assert_eq!(result(2, 0, 14).2 & 0x4501, 0);
    }
}

#[test]
fn fpu_registers_known_as_doubles_are_forgotten_where_they_hold_more() {
    // A block knows that a product or a loaded single is a double and no
    // more, and leaves out what a register with 80 bits of its own needs.
    // Here each way to give such a register 80 bits comes after a product
    // in the same block, and then what rounds or compares it, under each
    // rounding: both cores have to use the 80 bits.
    const MAKERS: u32 = 22;
    let (input, output) = (DATA, DATA + 0x10000);
    let (mut a, mut b) = twins(|rig| {
        // (With MMX.)
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        // Just over 1.5 and its double, 2^53 + 1, 3.0 and 1e-3 as singles.
        for (at, v) in [
            (0, 1u32),
            (4, 0xC000_0000),
            (8, 0x3FFF),
            (16, 0),
            (20, 0x3FF8_0000),
            (24, 1),
            (28, 0x0020_0000),
            (32, 0x4040_0000),
            (36, 0x3A83_126F),
        ] {
            rig.write32(input + at, v);
        }
        for rc in 0..4 {
            rig.write32(input + 64 + 4 * rc, 0x037F | rc << 10);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(edi, output)?;
            a.xor(ecx, ecx)?;
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            for maker in 0..MAKERS {
                a.fninit()?;
                a.fldcw(word_ptr(ecx * 4 + (input + 64) as i32))?;
                // Three products: ST(0) to ST(2) known.
                for _ in 0..3 {
                    a.fld(dword_ptr(input + 32))?;
                    a.fmul(dword_ptr(input + 36))?;
                }
                match maker {
                    0 => a.fld(tword_ptr(input))?,
                    1 => a.fild(qword_ptr(input + 24))?,
                    2 => a.fldpi()?,
                    3 => a.fadd_2(st0, st1)?,
                    4 => a.fadd(dword_ptr(input + 32))?,
                    5 => {
                        a.fldz()?;
                        a.fdiv(dword_ptr(input + 16))?;
                    }
                    6 => {
                        a.fld(tword_ptr(input))?;
                        a.fxch(st0, st2)?;
                        a.fstp(st0)?;
                        a.fxch(st0, st1)?;
                    }
                    7 => {
                        a.fld(tword_ptr(input))?;
                        a.fst(st2)?;
                        a.fstp(st0)?;
                        a.fstp(st0)?;
                    }
                    8 => {
                        a.fld(tword_ptr(input))?;
                        a.fld(st0)?;
                    }
                    9 => {
                        a.fld(tword_ptr(input))?;
                        a.fchs()?;
                        a.fabs()?;
                    }
                    10 => {
                        a.fld1()?;
                        a.fscale()?;
                    }
                    11 => a.fsin()?,
                    12 => a.fyl2x()?,
                    13 => a.fptan()?,
                    14 => a.fpatan()?,
                    19 => {
                        // An MMX register is the significand of one, and
                        // the top is 0 after it.
                        a.movq(mm0, qword_ptr(input))?;
                        a.fld1()?;
                        a.fxch(st0, st1)?;
                    }
                    15 => {
                        a.fninit()?;
                        a.fldcw(word_ptr(ecx * 4 + (input + 64) as i32))?;
                        a.fld1()?;
                        a.fld(tword_ptr(input))?;
                    }
                    16 => {
                        // The environment holds the stack top.
                        a.fld(tword_ptr(input))?;
                        a.fxch(st0, st1)?;
                        a.fnstenv(ptr(input + 0x100))?;
                        a.fincstp()?;
                        a.fst(dword_ptr(edi + 44))?;
                        a.fstp(st0)?;
                        a.fldenv(ptr(input + 0x100))?;
                        a.fxch(st0, st1)?;
                    }
                    17 => {
                        a.fld(tword_ptr(input))?;
                        a.fnsave(ptr(input + 0x100))?;
                        a.fld(dword_ptr(input + 32))?;
                        a.fmul(dword_ptr(input + 36))?;
                        a.frstor(ptr(input + 0x100))?;
                    }
                    18 => {
                        // One way here ST(0) is a product, on the other it
                        // has 80 bits.
                        let mut skip = a.create_label();
                        a.test(ecx, 1)?;
                        a.jnz(skip)?;
                        a.fstp(st0)?;
                        a.fld(tword_ptr(input))?;
                        a.set_label(&mut skip)?;
                        a.fst(dword_ptr(edi + 44))?;
                    }
                    20 => {
                        // FISTP of a qword pops the product over it, into
                        // the text screen's memory.
                        a.fld(tword_ptr(input))?;
                        a.fxch(st0, st1)?;
                        a.fistp(qword_ptr(0xB_8000 + 8 * ecx))?;
                    }
                    _ => {
                        // The same with the 80 bits where the jump is taken.
                        let mut skip = a.create_label();
                        a.fxch(st0, st2)?;
                        a.fstp(st0)?;
                        a.fld(tword_ptr(input))?;
                        a.test(ecx, 1)?;
                        a.jz(skip)?;
                        a.fmul(dword_ptr(input + 36))?;
                        a.set_label(&mut skip)?;
                        a.fst(dword_ptr(edi + 44))?;
                    }
                }
                a.fst(dword_ptr(edi))?;
                a.fst(qword_ptr(edi + 4))?;
                a.fist(dword_ptr(edi + 12))?;
                a.fcom(qword_ptr(input + 16))?;
                a.fnstsw(ax)?;
                a.mov(word_ptr(edi + 16), ax)?;
                a.fcom_2(st0, st1)?;
                a.fnstsw(ax)?;
                a.mov(word_ptr(edi + 18), ax)?;
                a.fmul_2(st0, st1)?;
                a.fadd_2(st0, st1)?;
                a.fstp(tword_ptr(edi + 20))?;
                a.fstp(tword_ptr(edi + 32))?;
                a.add(edi, 48)?;
            }
            a.inc(ecx)?;
            a.cmp(ecx, 4)?;
            a.jne(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let at = |maker: u32, rc: u32| output + 48 * (MAKERS * rc + maker);
    // Just over 1.5, rounded up to a single and a double, and above 1.5.
    assert_eq!(b.read32(at(0, 2)), 0x3FC0_0001);
    assert_eq!(b.read32(at(0, 2) + 4), 1);
    assert_eq!(b.read32(at(0, 0) + 16) & 0x4500, 0);
    // The same through FXCH, FST ST(i) and FLD ST(i).
    for maker in [6, 7, 8, 9, 15, 16, 17, 18, 20] {
        assert_eq!(b.read32(at(maker, 2)), 0x3FC0_0001, "maker {maker}");
    }
    // 2^53 + 1 rounded up to a double.
    assert_eq!(b.read32(at(1, 2) + 4), 1);
}

#[test]
fn fpu_registers_known_as_doubles_are_forgotten_by_faults_tasks_and_entries() {
    // The code from `middle` runs after products in the same block, then
    // with other registers under it: after a handler gave the FPU another
    // state and went back to the instruction (a #GP in the middle of the
    // block, and #NM, by which systems switch tasks' states), and after a
    // jump to it with 80 bits in ST(0).
    const NM: u8 = 7;
    let (out, wide, image) = (DATA + 0x1000, DATA, DATA + 0x100);
    let (body, handler_count) = (CODE + 0x200, DATA + 0x20);
    let (mut a, mut b) = twins(|rig| {
        rig.set_gdt(FREE, seg_desc(out, 0xFF, DATA_R0, 0x4));
        for (at, v) in [(0, 1u32), (4, 0xC000_0000), (8, 0x3FFF), (12, 0x4040_0000), (16, 0x0B7F)] {
            rig.write32(wide + at, v);
        }
        rig.handler(GP, 0, |a| {
            a.add(esp, 4)?;
            a.push(eax)?;
            a.frstor(ptr(image))?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(fs, ax)?;
            a.inc(dword_ptr(handler_count))?;
            a.pop(eax)?;
            a.iretd()
        });
        rig.handler(NM, 0, |a| {
            a.clts()?;
            a.frstor(ptr(image))?;
            a.inc(dword_ptr(handler_count + 4))?;
            a.iretd()
        });
        rig.load(CODE, &asm32(CODE, |a| {
            // The other state: over 1.5 in ST(0), rounding up.
            a.fninit()?;
            a.fldcw(word_ptr(wide + 16))?;
            a.fld1()?;
            a.fld(tword_ptr(wide))?;
            a.fnsave(ptr(image))?;
            a.mov(ax, DATA32 as u32)?;
            a.mov(fs, ax)?;
            a.mov(edi, out)?;
            a.mov(ecx, 4u32)?;
            a.jmp(body as u64)
        }));
        rig.load(body, &asm32(body, |a| {
            let (mut top, mut middle, mut done) = (a.create_label(), a.create_label(), a.create_label());
            let mut enter = a.create_label();
            a.set_label(&mut top)?;
            a.fninit()?;
            a.fldcw(word_ptr(wide + 16))?;
            for _ in 0..2 {
                a.fld(dword_ptr(wide + 12))?;
                a.fmul(dword_ptr(wide + 12))?;
            }
            a.set_label(&mut middle)?;
            // Of FS's 256 bytes the second time (a #GP), of 4 GB before.
            a.fst(dword_ptr(edi).fs())?;
            a.fst(dword_ptr(edi + 4))?;
            a.fcom_2(st0, st1)?;
            a.fnstsw(ax)?;
            a.mov(dword_ptr(edi + 8), eax)?;
            a.fst(qword_ptr(edi + 16))?;
            a.fadd_2(st0, st1)?;
            a.fstp(tword_ptr(edi + 32))?;
            a.fstp(st0)?;
            a.add(edi, 64)?;
            a.dec(ecx)?;
            a.jz(done)?;
            a.cmp(ecx, 2)?;
            a.je(enter)?;
            a.jb(top)?;
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.jmp(top)?;
            // The third time in at the middle, with TS set: #NM.
            a.set_label(&mut enter)?;
            a.mov(eax, cr0)?;
            a.or(eax, 8)?;
            a.mov(cr0, eax)?;
            a.jmp(middle)?;
            a.set_label(&mut done)?;
            // And in at the middle again, with no fault.
            a.cmp(dword_ptr(handler_count + 8), 0)?;
            let mut end = a.create_label();
            a.jne(end)?;
            a.inc(dword_ptr(handler_count + 8))?;
            a.inc(ecx)?;
            a.fninit()?;
            a.fldcw(word_ptr(wide + 16))?;
            a.fld1()?;
            a.fld(tword_ptr(wide))?;
            a.jmp(middle)?;
            a.set_label(&mut end)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.read32(handler_count), b.read32(handler_count + 4)), (1, 1));
    // 9 for the products, and over 1.5 rounded up for the others.
    let singles: Vec<u32> = (0..5).map(|i| b.read32(out + 64 * i + 4)).collect();
    assert_eq!(singles, [0x4110_0000, 0x3FC0_0001, 0x3FC0_0001, 0x4110_0000, 0x3FC0_0001]);
}

#[test]
fn fpu_code_runs_under_every_stack_top() {
    // A function of x87 code for each stack top, always called with that
    // one: its translation for one top stays, and runs each way through it.
    // Another is called with all of them in turn, so it has to leave its
    // translation for the first. In each, two ways to one place leave
    // different stack tops, and one way goes through handlers that move the
    // top.
    let (input, output) = (DATA, DATA + 0x1000);
    let (mut a, mut b) = twins(|rig| {
        for (i, v) in [1.5f64, -2.25, 1e10, 0.1].into_iter().enumerate() {
            rig.write32(input + 8 * i as u32, v.to_bits() as u32);
            rig.write32(input + 8 * i as u32 + 4, (v.to_bits() >> 32) as u32);
        }
        let function = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let (mut back, mut one, mut handlers) =
                (a.create_label(), a.create_label(), a.create_label());
            a.fld(qword_ptr(input))?;
            a.fld(qword_ptr(input + 8))?;
            a.fld(st1)?;
            a.fmul(qword_ptr(input + 24))?;
            a.fxch(st0, st2)?;
            a.fadd_2(st0, st1)?;
            a.fstp(qword_ptr(edi))?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 8), ax)?;
            a.fcom_2(st0, st1)?;
            a.fnstsw(ax)?;
            a.mov(word_ptr(edi + 10), ax)?;
            // (Out of the block: past its RET.)
            a.test(ebx, 8)?;
            a.jnz(handlers)?;
            a.set_label(&mut back)?;
            // One way here pushes, the other doesn't.
            a.test(ebx, 4)?;
            a.jz(one)?;
            a.fld(qword_ptr(input + 16))?;
            a.set_label(&mut one)?;
            a.fst(qword_ptr(edi + 16))?;
            a.faddp(st1, st0)?;
            a.fst(qword_ptr(edi + 24))?;
            a.fild(qword_ptr(input))?;
            a.fsubrp(st1, st0)?;
            a.fstp(tword_ptr(edi + 32))?;
            a.fnstenv(ptr(input + 0x100))?;
            a.mov(eax, dword_ptr(input + 0x104))?;
            a.mov(dword_ptr(edi + 44), eax)?;
            a.mov(eax, dword_ptr(input + 0x108))?;
            a.mov(dword_ptr(edi + 48), eax)?;
            a.ret()?;

            // The top is known at the FXCH, and moved by a handler before
            // the store.
            a.set_label(&mut handlers)?;
            a.fxch(st0, st1)?;
            a.fincstp()?;
            a.fst(qword_ptr(edi + 56))?;
            a.fdecstp()?;
            a.fsincos()?;
            a.fxch(st0, st1)?;
            a.fsubp(st1, st0)?;
            a.jmp(back)
        };
        rig.load(CODE, &asm32(CODE, |a| {
            let mut own: Vec<_> = (0..8).map(|_| a.create_label()).collect();
            let (mut all, mut next) = (a.create_label(), a.create_label());
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.set_label(&mut next)?;
            for (k, &own) in own.iter().enumerate() {
                for f in [own, all] {
                    a.fninit()?;
                    for _ in 0..k {
                        a.fdecstp()?;
                    }
                    a.call(f)?;
                    a.add(edi, 64)?;
                }
            }
            a.add(ebx, 4)?;
            a.cmp(ebx, 16)?;
            a.jb(next)?;
            a.hlt()?;
            for f in own.iter_mut().chain([&mut all]) {
                a.set_label(f)?;
                function(a)?;
            }
            Ok(())
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 16);
    // The stack top at the first FNSTSW, in the first round's calls: two
    // registers below the one the function started with.
    let tops: Vec<u32> = (0..16).map(|i| b.read32(output + 64 * i + 8) >> 11 & 7).collect();
    let expected: Vec<u32> = (0..16).map(|i| (14 - i / 2) & 7).collect();
    assert_eq!(tops, expected);
    if AVAILABLE {
        // `EXIT_TOP`: the function called with all of them left the
        // translation for its first.
        assert!(stats.exits[16] > 0, "{:?}", stats);
    }
}

#[test]
fn fpu_code_runs_under_every_rounding() {
    // A function of x87 sums and stores for each control word, always
    // called with that one, so that it can stay translated for it. Another
    // is called with all of them in turn. In each, an FLDCW in the middle
    // chops, as compilers' conversions to integers do, and one way to the
    // last stores goes through it again.
    const CONTROLS: [u32; 8] =
        [0x027F, 0x007F, 0x037F, 0x0E7F, 0x0C7F, 0x067F, 0x0A7F, 0x0F7F];
    let (input, output) = (DATA, DATA + 0x1000);
    let (control, chop) = (input + 0x100, input + 0x104);
    let (mut a, mut b) = twins(|rig| {
        // Sums and products that no single and no double holds.
        for (i, v) in [1.0 / 3.0, -2.8, 1e-9, 1e5 + 0.1].into_iter().enumerate() {
            let bits = f64::to_bits(v);
            rig.write32(input + 8 * i as u32, bits as u32);
            rig.write32(input + 8 * i as u32 + 4, (bits >> 32) as u32);
        }
        rig.write32(chop, 0x0E7F);
        let function = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let mut one = a.create_label();
            a.fld(qword_ptr(input))?;
            a.fadd(qword_ptr(input + 8))?;
            a.fst(dword_ptr(edi))?;
            a.fld(qword_ptr(input + 24))?;
            a.fadd_2(st1, st0)?;
            a.fist(dword_ptr(edi + 4))?;
            a.fmul(qword_ptr(input + 16))?;
            a.fstp(dword_ptr(edi + 8))?;
            a.fst(qword_ptr(edi + 16))?;
            a.fldcw(word_ptr(chop))?;
            a.fist(dword_ptr(edi + 12))?;
            a.fadd(qword_ptr(input + 16))?;
            a.fst(dword_ptr(edi + 24))?;
            a.fldcw(word_ptr(control))?;
            a.fadd(qword_ptr(input + 16))?;
            a.fst(dword_ptr(edi + 28))?;
            a.test(ebx, 1)?;
            a.jz(one)?;
            a.fldcw(word_ptr(chop))?;
            a.set_label(&mut one)?;
            a.fsub(qword_ptr(input))?;
            a.fst(dword_ptr(edi + 32))?;
            a.fistp(dword_ptr(edi + 36))?;
            a.ret()
        };
        rig.load(CODE, &asm32(CODE, |a| {
            let mut own: Vec<_> = CONTROLS.iter().map(|_| a.create_label()).collect();
            let (mut all, mut next) = (a.create_label(), a.create_label());
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.set_label(&mut next)?;
            for (&own, &word) in own.iter().zip(&CONTROLS) {
                for f in [own, all] {
                    a.fninit()?;
                    a.mov(dword_ptr(control), word)?;
                    a.fldcw(word_ptr(control))?;
                    a.call(f)?;
                    a.add(edi, 64)?;
                }
            }
            a.inc(ebx)?;
            a.cmp(ebx, 4)?;
            a.jb(next)?;
            a.hlt()?;
            for f in own.iter_mut().chain([&mut all]) {
                a.set_label(f)?;
                function(a)?;
            }
            Ok(())
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.ebx(), 4);
    // 1/3 - 2.8 as a single, to nearest and chopped.
    let single = |i: u32| b.read32(output + 128 * i);
    assert_ne!(single(0), single(3));
    if AVAILABLE {
        // `EXIT_TOP`, for the function called with all of them.
        assert!(stats.exits[16] > 0, "{:?}", stats);
    }
}

#[test]
fn a_block_run_once_under_a_rare_rounding_keeps_its_inline_sums() {
    // A function of sums at 53 bits to nearest, called once under another
    // control word, which is only a value in memory: whether sums have
    // inline code for that one (24 bits) or not (rounding up), the
    // function's code is the same, with those for 53 bits.
    let (input, output, control) = (DATA, DATA + 0x1000, DATA + 0x100);
    let code_bytes = |other: u32| {
        let (mut a, mut b) = twins(|rig| {
            let bits = f64::to_bits(1.0 / 3.0);
            rig.write32(input, bits as u32);
            rig.write32(input + 4, (bits >> 32) as u32);
            for i in 0..16 {
                rig.write32(control + 4 * i, if i == 5 { other } else { 0x027F });
            }
            rig.load(CODE, &asm32(CODE, |a| {
                let (mut sums, mut next) = (a.create_label(), a.create_label());
                a.fninit()?;
                a.xor(ebx, ebx)?;
                a.set_label(&mut next)?;
                a.fldcw(word_ptr(control + ebx * 4))?;
                a.call(sums)?;
                a.inc(ebx)?;
                a.cmp(ebx, 16)?;
                a.jb(next)?;
                a.hlt()?;
                a.set_label(&mut sums)?;
                a.fld1()?;
                for _ in 0..4 {
                    a.fadd(qword_ptr(input))?;
                }
                a.fstp(dword_ptr(output + ebx * 4))?;
                a.ret()
            }));
        });
        let stats = run_both(&mut a, &mut b);
        if AVAILABLE {
            // `EXIT_TOP`: it was translated again.
            assert_eq!(stats.exits[16], 1, "{:?}", stats);
        }
        stats.code_bytes
    };
    assert_eq!(code_bytes(0x0A7F), code_bytes(0x007F));
}

#[test]
fn integers_are_stored_right_in_a_block_that_knows_its_rounding() {
    // A block translated for each way to round stores halves, a value that
    // fits only one of the sizes, one that fits neither and a NaN, as
    // integers of 16 and 32 bits, and as singles.
    let values = [2.5, -2.5, 3.7, -3.7, -0.4, 40000.6, 3e9, f64::NAN];
    for control in [0x027F, 0x067F, 0x0A7F, 0x0E7F] {
        let (mut a, mut b) = twins(|rig| {
            for (i, v) in values.into_iter().enumerate() {
                let (at, bits) = (DATA + 8 * i as u32, f64::to_bits(v));
                rig.write32(at, bits as u32);
                rig.write32(at + 4, (bits >> 32) as u32);
            }
            rig.write32(DATA + 0x100, control);
            rig.load(CODE, &asm32(CODE, |a| {
                let mut next = a.create_label();
                a.fninit()?;
                a.fldcw(word_ptr(DATA + 0x100))?;
                a.xor(ebx, ebx)?;
                a.set_label(&mut next)?;
                a.fld(qword_ptr(DATA + ebx * 8))?;
                a.fist(word_ptr(DATA + 0x200 + ebx * 4))?;
                a.fist(dword_ptr(DATA + 0x300 + ebx * 4))?;
                a.fstp(dword_ptr(DATA + 0x400 + ebx * 4))?;
                a.inc(ebx)?;
                a.cmp(ebx, values.len() as u32)?;
                a.jb(next)?;
                a.hlt()
            }));
        });
        run_both(&mut a, &mut b);
        let stored = |from: u32| -> Vec<u32> {
            (0..values.len() as u32 * 4).step_by(4).map(|o| b.read32(DATA + from + o)).collect()
        };
        let whole = stored(0x300);
        let want: [i32; 2] = match control {
            0x027F => [2, -2],
            0x067F => [2, -3],
            0x0A7F => [3, -2],
            _ => [2, -2],
        };
        assert_eq!([whole[0] as i32, whole[1] as i32], want, "{control:04X}");
        assert_eq!([whole[6], whole[7]], [0x8000_0000; 2], "{control:04X}");
    }
}

#[test]
fn a_handler_that_changes_the_rounding_in_a_block_is_seen_after_it() {
    // Blocks that know their control word, in which an FNINIT and an
    // FLDENV, which run in their handlers, change it: what comes after them
    // rounds as they say.
    let (input, output) = (DATA, DATA + 0x1000);
    let (control, image) = (input + 0x100, input + 0x200);
    let (mut a, mut b) = twins(|rig| {
        // Sums that no double holds, and one whose integer depends on it.
        for (i, v) in [1.0 / 3.0, -2.8, 1e5 + 0.4].into_iter().enumerate() {
            let bits = f64::to_bits(v);
            rig.write32(input + 8 * i as u32, bits as u32);
            rig.write32(input + 8 * i as u32 + 4, (bits >> 32) as u32);
        }
        rig.write32(control, 0x0E7F);
        rig.write32(control + 4, 0x027F);
        rig.load(CODE, &asm32(CODE, |a| {
            let (mut init, mut env, mut next) =
                (a.create_label(), a.create_label(), a.create_label());
            a.mov(edi, output)?;
            a.mov(ecx, 8u32)?;
            a.set_label(&mut next)?;
            // Chopped at 53 bits, then to nearest at 64.
            a.fninit()?;
            a.fldcw(word_ptr(control))?;
            a.fld(qword_ptr(input))?;
            a.call(init)?;
            // To nearest, then chopped, with the same registers in use.
            a.fninit()?;
            a.fldcw(word_ptr(control + 4))?;
            a.fld(qword_ptr(input + 16))?;
            a.fnstenv(ptr(image))?;
            a.mov(word_ptr(image), 0x0E7Fu32)?;
            a.call(env)?;
            a.add(edi, 64)?;
            a.dec(ecx)?;
            a.jnz(next)?;
            a.hlt()?;
            a.set_label(&mut init)?;
            a.fadd(qword_ptr(input + 8))?;
            a.fst(dword_ptr(edi))?;
            a.fstp(qword_ptr(edi + 8))?;
            a.fninit()?;
            a.fld(qword_ptr(input))?;
            a.fadd(qword_ptr(input + 8))?;
            a.fst(dword_ptr(edi + 4))?;
            a.fstp(tword_ptr(edi + 16))?;
            a.ret()?;
            a.set_label(&mut env)?;
            a.fadd(qword_ptr(input))?;
            a.fst(dword_ptr(edi + 32))?;
            a.fist(dword_ptr(edi + 36))?;
            a.fldenv(ptr(image))?;
            a.fst(dword_ptr(edi + 40))?;
            a.fist(dword_ptr(edi + 44))?;
            a.fadd(qword_ptr(input + 8))?;
            a.fstp(qword_ptr(edi + 48))?;
            a.ret()
        }));
    });
    run_both(&mut a, &mut b);
    // 1/3 - 2.8 as a single, and 100000.73 as a single and an integer, are
    // others chopped than to nearest.
    for (one, other) in [(0, 4), (32, 40), (36, 44)] {
        assert_ne!(b.read32(output + one), b.read32(output + other));
    }
}

#[test]
fn addresses_with_large_displacements_are_the_interpreters() {
    // A displacement that fits an ADD's immediate, its negative, and larger
    // ones either way, behind a base, a scaled index and both, with sums
    // that wrap, in 32-bit and 16-bit addresses.
    let (mut a, mut b) = twins(|rig| {
        for i in 0..0x4000 {
            rig.write32(DATA + 4 * i, 0x9E37_79B9u32.wrapping_mul(i + 1));
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut next = a.create_label();
            a.mov(ebx, DATA + 0x8000)?;
            a.mov(ecx, 40u32)?;
            a.xor(eax, eax)?;
            a.set_label(&mut next)?;
            for disp in [0, 0x7C, -0x80, 0xFFC, -0xFFC, 0x1000, -0x1000, 0x5678, -0x5678] {
                a.add(eax, dword_ptr(ebx + disp))?;
                a.xor(eax, dword_ptr(ebx + ecx * 4 + disp))?;
                a.lea(edx, dword_ptr(ecx * 8 + disp))?;
                a.add(eax, edx)?;
                a.lea(esi, dword_ptr(ebx + eax * 2 + disp))?;
                a.xor(eax, esi)?;
                a.lea(edx, word_ptr(bx + si + disp))?;
                a.add(eax, edx)?;
            }
            a.dec(ecx)?;
            a.jnz(next)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
}

#[test]
fn fpu_doubles_in_memory_run_as_their_handlers() {
    // Every pair of `DOUBLES` through the m64 forms, then operands the
    // handlers take: one across a page, one in the video memory.
    let (input, output) = (DATA, DATA + 0x8000);
    let n = DOUBLES.len() as u32;
    let (mut a, mut b) = twins(|rig| {
        for k in 0..n * n {
            let at = input + 16 * k;
            for (o, d) in [(0, DOUBLES[(k % n) as usize]), (8, DOUBLES[(k / n) as usize])] {
                rig.write32(at + o, d as u32);
                rig.write32(at + o + 4, (d >> 32) as u32);
            }
        }
        rig.write32(DATA + 0x7FFC, 0x1234_5678);
        rig.write32(DATA + 0x8000 - 0x10000 + 0x10000, 0x3FF0_0000);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut again = a.create_label();
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, n * n)?;
            a.set_label(&mut again)?;
            a.fld(qword_ptr(esi))?;
            a.fmul(qword_ptr(esi + 8))?;
            a.fstp(qword_ptr(edi))?;
            a.fld(qword_ptr(esi))?;
            a.fdiv(qword_ptr(esi + 8))?;
            a.fstp(qword_ptr(edi + 8))?;
            a.fld(qword_ptr(esi))?;
            a.fdivr(qword_ptr(esi + 8))?;
            a.fst(qword_ptr(edi + 16))?;
            a.fadd(qword_ptr(esi + 8))?;
            a.fsub(qword_ptr(esi))?;
            a.fsubr(qword_ptr(esi + 8))?;
            a.fstp(qword_ptr(edi + 24))?;
            a.fld(qword_ptr(esi))?;
            a.fcomp(qword_ptr(esi + 8))?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fld(qword_ptr(esi))?;
            a.fcom(qword_ptr(esi + 8))?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 32))?;
            // 80 bits out and in, and the sign changed.
            a.fld(qword_ptr(esi))?;
            a.fchs()?;
            a.fstp(tword_ptr(DATA + 0x7000))?;
            a.fld(tword_ptr(DATA + 0x7000))?;
            a.fchs()?;
            a.fnstsw(ax)?;
            a.add(ebx, eax)?;
            a.fstp(qword_ptr(edi + 32))?;
            a.add(esi, 16)?;
            a.add(edi, 40)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.fld(qword_ptr(DATA + 0x7FFC))?;
            a.fstp(qword_ptr(DATA + 0x6FFC))?;
            a.fld(qword_ptr(0xA0000u64))?;
            a.fstp(qword_ptr(0xA0010u64))?;
            a.fld(qword_ptr(0xA0010u64))?;
            a.fstp(qword_ptr(DATA + 0x6000))?;
            // 80 bits across a page, and FCHS of an empty register.
            a.fld(tword_ptr(DATA + 0x7FFA))?;
            a.fstp(tword_ptr(DATA + 0x6010))?;
            a.fninit()?;
            a.fchs()?;
            a.fnstsw(ax)?;
            a.mov(dword_ptr(DATA + 0x6020), eax)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    // 1.5 * 1.5 = 2.25.
    assert_eq!(b.read32(output + 4), 0x4002_0000);
    // (FSTP of 80 bits runs as its handler.)
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert!(stats.native + 20 > stats.instructions, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_qword_integer_stores_and_fwait_run_as_their_handlers() {
    // MSVC's _ftol: FWAITs around a chopped FISTP QWORD. The products
    // reach past 2^63 (1e10 * 1e10) and are NaN (infinity * 0), which the
    // handler stores.
    let (_, b, stats) = fpu_loop(|a| {
        a.wait()?;
        a.fld(dword_ptr(esi))?;
        a.fld(dword_ptr(esi + 4))?;
        a.fld(st1)?;
        a.fistp(qword_ptr(edi))?;
        a.wait()?;
        a.fmul_2(st0, st1)?;
        a.fld(st0)?;
        a.fistp(qword_ptr(edi + 8))?;
        a.fistp(qword_ptr(edi + 16))?;
        a.fild(dword_ptr(esi + 8))?;
        a.fmul(dword_ptr(esi))?;
        a.fistp(qword_ptr(edi + 24))?;
        a.fistp(qword_ptr(edi + 32))?;
        // An empty ST(0), for the handler.
        a.fistp(qword_ptr(edi + 40))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)
    });
    assert_ne!(b.read32(DATA + 0x10000), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        // (The FNINIT before the loop.)
        assert_eq!(untranslated(&stats), 1, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn fpu_qword_integer_stores_round_from_the_80_bits() {
    // Integers past a double's 53 bits load exactly and store back as they
    // were; 2^52 + 1/2 rounds as the control word says. Neither is the
    // register's double, so the handler stores them.
    const VALUES: [u64; 4] = [(1 << 60) + 1, ((1u64 << 62) + 3).wrapping_neg(), (1 << 53) + 1, (1 << 53) + 3];
    let (results, controls, half) = (DATA + 0x1000, DATA + 0x100, DATA + 0x120);
    let (mut a, mut b) = twins(|rig| {
        for (i, v) in VALUES.iter().enumerate() {
            rig.write32(DATA + 8 * i as u32, *v as u32);
            rig.write32(DATA + 8 * i as u32 + 4, (*v >> 32) as u32);
        }
        for rc in 0..4 {
            rig.write32(controls + 4 * rc, 0x037F | rc << 10);
        }
        // 2^52 + 1/2 as 80 bits.
        rig.write32(half, 1 << 10);
        rig.write32(half + 4, 1 << 31);
        rig.write32(half + 8, 16383 + 52);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.mov(ecx, 100u32)?;
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            for rc in 0..4u32 {
                a.fldcw(word_ptr(controls + 4 * rc))?;
                for i in 0..4u32 {
                    a.fild(qword_ptr(DATA + 8 * i))?;
                    a.fistp(qword_ptr(results + 0x40 * rc + 8 * i))?;
                }
                a.fld(tword_ptr(half))?;
                a.fistp(qword_ptr(results + 0x40 * rc + 0x20))?;
            }
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let qword = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    for rc in 0..4 {
        for (i, v) in VALUES.iter().enumerate() {
            assert_eq!(qword(results + 0x40 * rc + 8 * i as u32), *v, "RC {rc}, value {i}");
        }
        // Nearest (even), down, up, chop.
        let rounded = (1u64 << 52) + [0, 0, 1, 0][rc as usize];
        assert_eq!(qword(results + 0x40 * rc + 0x20), rounded, "RC {rc}");
    }
}

#[test]
fn an_fwait_with_mp_and_ts_set_faults_in_its_block() {
    const NM: u8 = 7;
    let (mut a, mut b) = twins(|rig| {
        rig.record(NM);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x0A)?; // MP and TS
            a.mov(cr0, eax)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.mov(ebx, 1u32)?;
            a.wait()?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], b.cpu.ebx()), (NM as u32, CODE + 0x105, 1));
}

#[test]
fn bswap_runs_as_its_handler() {
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, 0x1234_5678u32)?;
            a.mov(esi, 0x8000_00FFu32)?;
            a.mov(ecx, 100u32)?;
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            a.bswap(eax)?;
            a.add(eax, ecx)?;
            a.bswap(esi)?;
            a.xor(esi, eax)?;
            a.bswap(ecx)?;
            a.bswap(ecx)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_ne!(b.cpu.esi(), 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn bswap_of_a_word_register_runs_through_its_handler() {
    // A 486 clears the word; the dword around it stays.
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, 0x1234_5678u32)?;
            a.bswap(ax)?;
            a.bswap(eax)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax(), 0x0000_3412);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 1, "handlers ran them: {:?}", stats);
    }
}

#[test]
fn bswap_on_a_386_faults_in_its_block() {
    const UD: u8 = 6;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::I386;
        rig.record(UD);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(ebx, 1u32)?;
            a.bswap(eax)?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], b.cpu.ebx()), (UD as u32, CODE + 5, 1));
}

#[test]
fn fpu_instructions_on_empty_registers_run_as_their_handlers() {
    // Pops from an empty stack and pushes onto a full one: the registers
    // read as the real indefinite, which the handlers see to.
    let (_, _, _) = fpu_loop(|a| {
        a.fmul_2(st0, st1)?;
        a.fxch(st0, st3)?;
        a.fstp(dword_ptr(edi))?;
        a.fistp(dword_ptr(edi + 4))?;
        a.fcompp()?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        a.ficom(dword_ptr(esi + 8))?;
        a.ficomp(word_ptr(esi + 8))?;
        a.fnstsw(ax)?;
        a.add(ebx, eax)?;
        for _ in 0..5 {
            a.fld(dword_ptr(esi))?;
            a.fld(st0)?;
        }
        a.fdivp(st1, st0)?;
        a.fld(st7)?;
        a.fst(dword_ptr(edi + 8))?;
        a.fninit()?;
        a.fld(dword_ptr(esi + 4))
    });
}

#[test]
fn an_fpu_instruction_without_the_coprocessor_faults_in_its_block() {
    const NM: u8 = 7;
    let (mut a, mut b) = twins(|rig| {
        rig.record(NM);
        rig.write32(DATA, 0x3FC0_0000);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.fld(dword_ptr(DATA))?;
            a.mov(eax, cr0)?;
            a.or(eax, 8)?; // TS
            a.mov(cr0, eax)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.mov(ebx, 1u32)?;
            a.fmul(dword_ptr(DATA))?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let (vector, stack) = b.recorded();
    assert_eq!((vector, stack[0], b.cpu.ebx()), (NM as u32, CODE + 0x105, 1));
}

#[test]
fn an_fpu_store_past_its_segments_limit_changes_nothing() {
    let (mut a, mut b) = twins(|rig| {
        rig.record(GP);
        // A data segment of 256 bytes at 40000h.
        rig.set_gdt(FREE, seg_desc(0x40000, 0xFF, DATA_R0, 0x4));
        rig.write32(DATA + 0x80, 0x3FC0_0000);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.mov(ax, FREE as u32)?;
            a.mov(fs, ax)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            a.fld(dword_ptr(0x80).fs())?;
            a.fld1()?;
            a.mov(ebx, 1u32)?;
            a.fstp(dword_ptr(0xFD).fs())?;
            a.mov(ebx, 2u32)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert_eq!((b.recorded().0, b.cpu.ebx()), (GP as u32, 1));
    assert_eq!(b.cpu.fpu_top, 6, "the FSTP didn't pop");
}

#[test]
fn fpu_products_and_quotients_below_a_doubles_normals_are_kept() {
    // 2^-1000 times 2^-31 (FMUL with memory), divided by 2^31 (FDIV) and
    // times a register of 2^-31 (FMULP) is 2^-1031, under a double's
    // normals, which an x87 holds as a normal number in 80 bits and
    // stores as the denormal double exactly. Multiplied up by 2^31 again
    // it is 2^-1000.
    let (mut a, mut b) = twins(|rig| {
        rig.write32(DATA, 0);
        rig.write32(DATA + 4, (1023 - 1000) << 20); // 2^-1000
        rig.write32(DATA + 8, 0x3000_0000); // 2^-31
        rig.write32(DATA + 12, 0x4F00_0000); // 2^31
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.fld(qword_ptr(DATA))?;
            a.fld(st0)?;
            a.fld(st0)?;
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            // ST(0) by FMUL with memory, ST(1) by FDIV, ST(2) by FMULP.
            a.fmul(dword_ptr(DATA + 8))?;
            a.fxch(st0, st1)?;
            a.fdiv(dword_ptr(DATA + 12))?;
            a.fld(dword_ptr(DATA + 8))?;
            a.fmulp(st3, st0)?;
            for _ in 0..3 {
                a.fst(qword_ptr(edi))?;
                a.fmul(dword_ptr(DATA + 12))?;
                a.fstp(qword_ptr(edi + 8))?;
                a.add(edi, 16)?;
            }
            a.hlt()
        }));
    });
    a.cpu.set_edi(DATA + 0x100);
    b.cpu.set_edi(DATA + 0x100);
    run_both(&mut a, &mut b);
    let read64 = |at: u32| b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
    for i in 0..3 {
        let at = DATA + 0x100 + 16 * i;
        assert_eq!(read64(at), 1 << (1074 - 1031), "result {}", i);
        assert_eq!(read64(at + 8), ((1023 - 1000) as u64) << 52, "result {} times 2^31", i);
    }
}

/// Doubles of every kind, denormals among them, as programs copy memory
/// a qword at a time with FLD and FSTP. Beetle Crazy Cup copies its 4x4
/// float matrices so: a pair of singles 1.0 and 0.0 is the denormal
/// double 3F800000h.
const COPIED: [u64; 10] = [
    0x0000_0000_3F80_0000, // 1.0f, 0.0f
    0x8000_0000_3F80_0000, // the same with the sign
    0x0000_0000_0000_0001, // the least denormal
    0x000F_FFFF_FFFF_FFFF, // the largest denormal
    0x0008_0000_0000_0000, // 2^-1023
    0x0010_0000_0000_0000, // the least normal
    0x3F80_0000_0000_0000, // 0.0f, 1.0f
    0x3FF0_0000_0000_0000, // 1
    0x8000_0000_0000_0000, // -0
    0x7FF8_0000_0000_0000, // a quiet NaN
];

#[test]
fn fpu_qword_copies_keep_denormals() {
    // FLD and FSTP of each, and FLD, FST, FSTP through a second register
    // (FLD ST(0)); on the recompiler, in one block.
    let (input, output) = (DATA, DATA + 0x1000);
    let (mut a, mut b) = twins(|rig| {
        for (k, bits) in COPIED.iter().enumerate() {
            rig.write32(input + 8 * k as u32, *bits as u32);
            rig.write32(input + 8 * k as u32 + 4, (bits >> 32) as u32);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            for k in 0..COPIED.len() as u32 {
                let (from, to) = (input + 8 * k, output + 24 * k);
                a.fld(qword_ptr(from))?;
                a.fld(st0)?;
                a.fst(qword_ptr(to))?;
                a.fstp(qword_ptr(to + 8))?;
                a.fstp(qword_ptr(to + 16))?;
            }
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    for rig in [&a, &b] {
        for (k, bits) in COPIED.iter().enumerate() {
            for copy in 0..3 {
                let at = output + 24 * k as u32 + 8 * copy;
                let got = rig.read32(at) as u64 | (rig.read32(at + 4) as u64) << 32;
                assert_eq!(got, *bits, "{:016X}, copy {}", bits, copy);
            }
        }
    }
}

#[test]
fn fpu_sums_with_a_denormal_double_operand_use_all_of_it() {
    // #2103: ST(0) = 1, plus the least denormal double 2^-1074 at 64 bits
    // rounding up, is 1 + 2^-63: from FADD with memory, and from FADD of
    // a register loaded with it. Stored as 80 bits.
    let (mut a, mut b) = twins(|rig| {
        rig.write32(DATA, 1);
        rig.write32(DATA + 4, 0);
        rig.write32(DATA + 8, 0x0B7F);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.fldcw(word_ptr(DATA + 8))?;
            a.fld1()?;
            a.fadd(qword_ptr(DATA))?;
            a.fstp(tword_ptr(DATA + 0x10))?;
            a.fld(qword_ptr(DATA))?;
            a.fld1()?;
            a.fadd_2(st0, st1)?;
            a.fstp(tword_ptr(DATA + 0x20))?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    for at in [DATA + 0x10, DATA + 0x20] {
        let man = b.read32(at) as u64 | (b.read32(at + 4) as u64) << 32;
        let se = b.read32(at + 8) & 0xFFFF;
        assert_eq!((se, man), (0x3FFF, 0x8000_0000_0000_0001), "at {:X}", at);
    }
}

#[test]
fn fpu_sums_just_below_a_doubles_normals_use_all_80_bits() {
    // 2^-1022 - 2^-1075 (80 bits) rounds up to the double 2^-1022, but
    // isn't it: plus 2^-1022 at 64 bits it is 2^-1021 - 2^-1075, where
    // the doubles would make 2^-1021. And #2103's last case: at 53 bits,
    // 2^-1022 plus the least denormal double's negative from memory is
    // the largest denormal double.
    let (mut a, mut b) = twins(|rig| {
        rig.write32(DATA, 0);
        rig.write32(DATA + 4, 0x0010_0000); // 2^-1022
        rig.write32(DATA + 8, 1);
        rig.write32(DATA + 12, 0x8000_0000); // -2^-1074
        rig.write32(DATA + 0x10, 0xFFFF_F800);
        rig.write32(DATA + 0x14, 0xFFFF_FFFF);
        rig.write32(DATA + 0x18, 0x3C00); // 2^-1022 - 2^-1075
        rig.write32(DATA + 0x20, 0x027F);
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.fld(tword_ptr(DATA + 0x10))?;
            a.fld(qword_ptr(DATA))?;
            a.fadd_2(st0, st1)?;
            a.fstp(tword_ptr(DATA + 0x40))?;
            a.fstp(st0)?;
            a.fldcw(word_ptr(DATA + 0x20))?;
            a.fld(qword_ptr(DATA))?;
            a.fadd(qword_ptr(DATA + 8))?;
            a.fstp(qword_ptr(DATA + 0x50))?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let man = b.read32(DATA + 0x40) as u64 | (b.read32(DATA + 0x44) as u64) << 32;
    let se = b.read32(DATA + 0x48) & 0xFFFF;
    assert_eq!((se, man), (0x3C01, 0xFFFF_FFFF_FFFF_FC00));
    let sum = b.read32(DATA + 0x50) as u64 | (b.read32(DATA + 0x54) as u64) << 32;
    assert_eq!(sum, 0x000F_FFFF_FFFF_FFFF);
}

/// Writes and reads of video memory, the ROMs and addresses past the end
/// of RAM, which translated code hands to the bus by their physical
/// addresses: the VGA's planes through every map mask as mode X programs
/// write them (a byte at a time, plainly), words and dwords, operands that
/// reach into the next page, a write mode with a bit mask, and chain 4.
/// With `paging`, through page tables that map the first 4 MB as they are
/// but put the window at A0000h at linear 300000h too, its pages swapped
/// in pairs.
fn video_memory_program(paging: bool) -> (Rig, Rig) {
    let window = if paging { 0x30_0000u32 } else { 0xA_0000 };
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            // (Its pages in pairs the other way round, so that an operand
            // in two of them is in two places.)
            let page = if (0x300..0x310).contains(&i) { 0xA0 + ((i - 0x300) ^ 1) } else { i };
            rig.write32(table + 4 * i, (page << 12) | 3);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            if paging {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
            }
            a.jmp(CODE as u64 + 0x100)
        }));
        rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
            let port = |a: &mut CodeAssembler, port: u32, index: u32, value: u32| {
                a.mov(edx, port)?;
                a.mov(eax, index | value << 8)?;
                a.out(dx, ax)
            };
            // The planes one after the other, write mode 0, all bits.
            port(a, 0x3C4, 4, 0x06)?;
            for (index, value) in [(0, 0), (1, 0), (3, 0), (5, 0), (6, 0x05), (8, 0xFF)] {
                port(a, 0x3CE, index, value)?;
            }
            a.xor(ebx, ebx)?;
            for (round, mask) in [1u32, 2, 4, 8, 0x0F, 0x05, 0].into_iter().enumerate() {
                let mut pixels = a.create_label();
                port(a, 0x3C4, 2, mask)?;
                a.mov(esi, window + 0x10 * round as u32)?;
                a.mov(ecx, 0x1200u32)?;
                a.set_label(&mut pixels)?;
                a.mov(eax, ecx)?;
                a.imul_3(eax, eax, 0x0101_0301)?;
                a.mov(byte_ptr(esi), al)?;
                a.mov(byte_ptr(esi + 0x4000), ah)?;
                a.mov(word_ptr(esi + 0x8001), ax)?;
                a.mov(dword_ptr(esi + 0xC003), eax)?;
                // (0FFEh and on reach into the next page.)
                a.add(byte_ptr(esi + 0x100), cl)?;
                a.movzx(eax, byte_ptr(esi + 0x4000))?;
                a.add(ebx, eax)?;
                a.add(ebx, dword_ptr(esi + 0x7FFD))?;
                a.add(bx, word_ptr(esi + 0x2001))?;
                a.add(esi, 3)?;
                a.dec(ecx)?;
                a.jnz(pixels)?;
            }
            // Write mode 2 with a bit mask, then chain 4.
            port(a, 0x3C4, 2, 0x0F)?;
            port(a, 0x3CE, 5, 0x02)?;
            port(a, 0x3CE, 8, 0x3C)?;
            let mut masked = a.create_label();
            a.mov(ecx, 0x400u32)?;
            a.set_label(&mut masked)?;
            a.mov(al, byte_ptr(ecx + window))?;
            a.mov(byte_ptr(ecx + window), cl)?;
            a.mov(word_ptr(ecx + window + 0x2000), cx)?;
            a.dec(ecx)?;
            a.jnz(masked)?;
            port(a, 0x3CE, 5, 0x40)?;
            port(a, 0x3CE, 8, 0xFF)?;
            port(a, 0x3C4, 4, 0x0E)?;
            let mut chained = a.create_label();
            a.mov(ecx, 0x400u32)?;
            a.set_label(&mut chained)?;
            a.mov(byte_ptr(ecx + window + 0x3000), cl)?;
            a.mov(dword_ptr(ecx * 4 + window + 0x5000), ecx)?;
            a.add(bl, byte_ptr(ecx + window + 0x3000))?;
            a.dec(ecx)?;
            a.jnz(chained)?;
            // The ROMs, and nothing at all.
            a.mov(dword_ptr(0xC_8000), ebx)?;
            a.add(ebx, dword_ptr(0xC_8000))?;
            a.add(ebx, dword_ptr(0xF_FFF0))?;
            if !paging {
                a.mov(dword_ptr(0x7000_0000), ebx)?;
                a.add(ebx, dword_ptr(0x7000_0000))?;
                a.add(bl, byte_ptr(0xE000_0123u32))?;
            }
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    (a, b)
}

#[test]
fn plain_plane_writes_in_translated_code_are_the_interpreters() {
    // Mode X: the planes one after the other, in a graphics mode. The map
    // mask changes every time around, and where it is 5 write mode 1
    // copies the latches instead; every 64th the loop waits long enough
    // that the next write starts a burst of its own (`Activity`).
    let (mut a, mut b) = twins(|rig| {
        rig.load(CODE, &asm32(CODE, |a| {
            let port = |a: &mut CodeAssembler, port: u32, index: u32, value: u32| {
                a.mov(edx, port)?;
                a.mov(eax, index | value << 8)?;
                a.out(dx, ax)
            };
            port(a, 0x3C4, 4, 0x06)?;
            for (index, value) in [(0, 0), (1, 0), (3, 0), (5, 0), (6, 0x05), (8, 0xFF)] {
                port(a, 0x3CE, index, value)?;
            }
            // The attribute controller's mode: graphics.
            a.mov(edx, 0x3DAu32)?;
            a.in_(al, dx)?;
            a.mov(edx, 0x3C0u32)?;
            a.mov(al, 0x30)?;
            a.out(dx, al)?;
            a.mov(al, 0x41)?;
            a.out(dx, al)?;
            let mut top = a.create_label();
            let mut plain = a.create_label();
            let mut no_wait = a.create_label();
            let mut wait = a.create_label();
            a.mov(ecx, 3000u32)?;
            a.set_label(&mut top)?;
            a.mov(edx, 0x3C4u32)?;
            a.mov(al, 2)?;
            a.mov(ah, cl)?;
            a.and(ah, 0x0F)?;
            a.out(dx, ax)?;
            a.mov(edx, 0x3CEu32)?;
            a.mov(eax, 0x0005u32)?;
            a.mov(esi, ecx)?;
            a.and(esi, 0x0F)?;
            a.cmp(esi, 5)?;
            a.jne(plain)?;
            a.mov(ah, 1)?;
            a.set_label(&mut plain)?;
            a.out(dx, ax)?;
            a.mov(edi, ecx)?;
            a.imul_3(edi, edi, 37)?;
            a.and(edi, 0x3FFF)?;
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x0103_0507)?;
            a.mov(byte_ptr(edi + 0xA0000), al)?;
            a.mov(word_ptr(edi + 0xA4001), ax)?;
            a.mov(dword_ptr(edi + 0xA8003), eax)?;
            a.add(ebx, dword_ptr(edi + 0xAC000))?;
            a.test(cl, 0x3F)?;
            a.jnz(no_wait)?;
            a.mov(esi, 3000u32)?;
            a.set_label(&mut wait)?;
            a.dec(esi)?;
            a.jnz(wait)?;
            a.set_label(&mut no_wait)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.bus.vga.vram_graphics.iter().any(|&p| p != 0));
    assert_eq!(a.cpu.bus.vga.vram_graphics, b.cpu.bus.vga.vram_graphics);
    let video = |c: &rust_dos::cpu::Cpu| (c.bus.activity.video_bytes, c.bus.activity.bursts);
    assert_eq!(video(&a.cpu).0, video(&b.cpu).0);
    if AVAILABLE {
        // Near the end of a batch the stores have the code ask whether the
        // rest of the block still fits. Nothing was written beside the
        // code, so that leaves the sum in it alone (`BlockData::sum_at`).
        let calls = b.cpu.dynrec.calls().unwrap();
        assert!(calls.smc_check > 0 && calls.sum_patches == 0, "{calls:?}");
    }
}

#[test]
fn stores_into_the_linear_frame_buffer_are_the_interpreters() {
    // DirectDraw's own copy loop into a 640x480 16-bit VESA mode's frame
    // buffer at E0000000h, and stores of each size. The last ones reach
    // past the end of the video memory (4 MB), which ends on a page
    // boundary: they cross a page, so translated code takes them through
    // `jit_write` and the interpreter a byte at a time, and `write_lfb`
    // never sees them. The display start is in the middle of a row.
    const LFB: u32 = 0xE000_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.set_ax(0x4F02);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0x4111);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no VESA mode");
        rig.cpu.bus.vbe.latched_start = 0x1234;
        rig.cpu.bus.vga.dirty = false;
        rig.cpu.bus.vga.dirty_y_min = u32::MAX;
        rig.cpu.bus.vga.dirty_y_max = 0;
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507));
        }
        rig.load(CODE, &asm32(CODE, |a| {
            let mut dword = a.create_label();
            a.mov(edi, DATA)?;
            a.mov(esi, LFB + 0x1000)?;
            a.lea(edx, dword_ptr(esi + 0x4000))?;
            a.set_label(&mut dword)?;
            a.mov(eax, dword_ptr(edi))?;
            a.add(edi, 4)?;
            a.mov(dword_ptr(esi), eax)?;
            a.add(esi, 4)?;
            a.cmp(esi, edx)?;
            a.jne(dword)?;
            let mut each = a.create_label();
            a.mov(ecx, 0x300u32)?;
            a.set_label(&mut each)?;
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x0301_0507)?;
            a.mov(byte_ptr(ecx + LFB + 0x9000), al)?;
            a.mov(word_ptr(ecx * 2 + LFB + 0xA001), ax)?;
            a.mov(dword_ptr(ecx * 4 + LFB + 0xB003), eax)?;
            a.add(ebx, dword_ptr(ecx * 4 + LFB + 0xB003))?;
            a.dec(ecx)?;
            a.jnz(each)?;
            a.mov(eax, 0x1122_3344u32)?;
            a.mov(dword_ptr(LFB + 0x3F_FFFE), eax)?;
            a.mov(word_ptr(LFB + 0x3F_FFFF), ax)?;
            a.mov(dword_ptr(LFB + 0x3F_FFFC), eax)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert!(b.cpu.bus.vbe.vram[0x1000..0x1010].iter().any(|&x| x != 0));
    assert_eq!(b.cpu.bus.vbe.vram[0x3F_FFFC..], [0x44, 0x33, 0x22, 0x11]);
    let shown = |rig: &Rig| {
        let v = &rig.cpu.bus.vga;
        (v.dirty, v.dirty_y_min, v.dirty_y_max, rig.cpu.bus.activity.video_bytes)
    };
    assert_eq!(shown(&a), shown(&b));
    if AVAILABLE {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
    }
}

#[test]
fn a_software_renderers_back_page_counts_as_the_interpreters() {
    // A software renderer drawing a frame out of sight in a 640x480
    // 16-bit VESA mode's frame buffer (Quake's page flipping), with the
    // picture `cycles=auto` counts known: bytes, words and dwords into
    // pages it counts and doesn't show, which the code writes and counts
    // itself within a burst (`x64::lean_card_store`), and a pause longer
    // than a burst's gap after each half, after which the next store
    // starts a burst through the full path. Then dwords into the picture
    // shown, which go through the bus.
    const LFB: u32 = 0xE000_0000;
    const BACK: u32 = LFB + 0x10_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.set_ax(0x4F02);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0x4111);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no VESA mode");
        let picture = rust_dos::autospeed::picture(&rig.cpu.bus);
        assert_eq!(picture, Some((0, 640 * 480 * 2)));
        rig.cpu.bus.activity.set_picture(picture);
        rig.load(CODE, &asm32(CODE, |a| {
            let mut half = a.create_label();
            let mut each = a.create_label();
            let mut pause = a.create_label();
            let mut shown = a.create_label();
            a.mov(ebp, 2u32)?;
            a.mov(edi, BACK)?;
            a.set_label(&mut half)?;
            a.mov(ecx, 0x800u32)?;
            a.set_label(&mut each)?;
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x0301_0507)?;
            a.mov(byte_ptr(edi), al)?;
            a.mov(word_ptr(edi + 1), ax)?;
            a.mov(dword_ptr(edi + 3), eax)?;
            a.add(edi, 7)?;
            a.dec(ecx)?;
            a.jnz(each)?;
            a.mov(ecx, 8000u32)?;
            a.set_label(&mut pause)?;
            a.dec(ecx)?;
            a.jnz(pause)?;
            a.dec(ebp)?;
            a.jnz(half)?;
            a.mov(edi, LFB + 0x2_0000)?;
            a.mov(ecx, 0x400u32)?;
            a.set_label(&mut shown)?;
            a.mov(dword_ptr(edi), ecx)?;
            a.add(edi, 4)?;
            a.dec(ecx)?;
            a.jnz(shown)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    let back = |rig: &Rig| rig.cpu.bus.vbe.vram[0x10_0000..0x10_8000].to_vec();
    assert!(back(&b).iter().any(|&x| x != 0));
    assert!(back(&a) == back(&b), "the back page differs");
    let front = |rig: &Rig| rig.cpu.bus.vbe.vram[0x2_0000..0x2_1000].to_vec();
    assert!(front(&a) == front(&b), "the picture differs");
    // All of what `cycles=auto` counts: the bursts' bytes, the bursts
    // and the last write's time.
    let activity = |rig: &Rig| format!("{:?}", rig.cpu.bus.activity);
    assert_eq!(activity(&a), activity(&b));
    assert_ne!(a.cpu.bus.activity.video_bytes, 0);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        // The code wrote the back page itself: through the bus went the
        // picture's 400h dwords, and a handful of others at most.
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
        assert!(calls < 0x400 + 64, "{calls} calls");
    }
}

#[test]
fn mmx_and_sse_stores_into_the_linear_frame_buffer_are_translated() {
    // DirectDraw's MMX copy loop into a 640x480 16-bit VESA mode's frame
    // buffer, then the SSE stores of 16 and 8 bytes. The last two cross a
    // page, one of them at the end of the video memory: those go to the
    // handlers.
    const LFB: u32 = 0xE000_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        rig.cpu.cr4 |= 0x200;
        rig.cpu.set_ax(0x4F02);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0x4111);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no VESA mode");
        rig.cpu.bus.vga.dirty = false;
        rig.cpu.bus.vga.dirty_y_min = u32::MAX;
        rig.cpu.bus.vga.dirty_y_max = 0;
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507));
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut copy = a.create_label();
                a.mov(esi, DATA)?;
                a.mov(edi, LFB + 0x1000)?;
                a.mov(ecx, 0x200u32)?;
                a.set_label(&mut copy)?;
                a.movq(mm0, qword_ptr(esi))?;
                a.movq(mm1, qword_ptr(esi + 8))?;
                a.movq(qword_ptr(edi), mm0)?;
                a.movq(qword_ptr(edi + 8), mm1)?;
                a.add(esi, 16)?;
                a.add(edi, 16)?;
                a.dec(ecx)?;
                a.jnz(copy)?;
                a.movups(xmm0, xmmword_ptr(DATA + 0x40))?;
                a.movups(xmmword_ptr(LFB + 0x8004), xmm0)?;
                a.movaps(xmmword_ptr(LFB + 0x8010), xmm0)?;
                a.movlps(qword_ptr(LFB + 0x8020), xmm0)?;
                a.movhps(qword_ptr(LFB + 0x8028), xmm0)?;
                a.movq(qword_ptr(LFB + 0x8FFC), mm1)?;
                a.movups(xmmword_ptr(LFB + 0x3F_FFF8), xmm0)?;
                a.emms()?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.bus.vbe.vram[0x1000..0x1004], [0, 0, 0, 0]);
    assert_eq!(
        b.cpu.bus.vbe.vram[0x1004..0x1008],
        0x0103_0507u32.to_le_bytes()
    );
    assert_eq!(
        b.cpu.bus.vbe.vram[0x8010..0x8014],
        0x0103_0507u32.wrapping_mul(16).to_le_bytes()
    );
    assert!(
        a.cpu.bus.vbe.vram == b.cpu.bus.vbe.vram,
        "the frame buffers differ"
    );
    let shown = |rig: &Rig| {
        let v = &rig.cpu.bus.vga;
        (
            v.dirty,
            v.dirty_y_min,
            v.dirty_y_max,
            rig.cpu.bus.activity.video_bytes,
        )
    };
    assert_eq!(shown(&a), shown(&b));
    // (ARM64's code generator doesn't translate them.)
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
        // The loop's 1024 stores of 8 bytes take a call each, where a
        // dword at a time would take two.
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev);
        assert!(calls < 1100, "{calls} calls");
    }
    assert_handled_only(
        &b,
        &[
            (iced_x86::Mnemonic::Movq, 1),
            (iced_x86::Mnemonic::Movups, 1),
        ],
    );
}

/// MechCommander's MMX copy of its picture into a DirectDraw surface in a
/// Voodoo3's memory through BAR1, `rows` times 256 bytes, then dword and
/// SSE stores there. Above the tile base BAR1 is tiled, and an unaligned
/// dword is two dwords' bytes: those go a dword at a time. The card's
/// memory as each rig left it, which must be the same, and the recompiler's
/// calls of its device helpers.
fn voodoo3_stores(rows: u32) -> (Vec<u32>, Vec<u32>, u64) {
    const BAR0: usize = 0xD000_0000;
    const BAR1: u32 = 0xD200_0000;
    const TILED: u32 = BAR1 + 0x40_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        rig.cpu.cr4 |= 0x200;
        rig.cpu.bus.configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
        // lfbMemoryConfig: the tile base at 4 MB.
        rig.cpu.bus.write_32(BAR0 + 0x0C, 0x400);
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507));
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let (mut mmx, mut dword) = (a.create_label(), a.create_label());
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x1000)?;
                a.mov(ecx, 16 * rows)?;
                a.set_label(&mut mmx)?;
                a.movq(mm0, qword_ptr(esi))?;
                a.movq(mm1, qword_ptr(esi + 8))?;
                a.movq(qword_ptr(edi), mm0)?;
                a.movq(qword_ptr(edi + 8), mm1)?;
                a.add(esi, 16)?;
                a.add(edi, 16)?;
                a.dec(ecx)?;
                a.jnz(mmx)?;
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x3000)?;
                a.mov(ecx, 0x400u32)?;
                a.set_label(&mut dword)?;
                a.mov(eax, dword_ptr(esi))?;
                a.mov(dword_ptr(edi), eax)?;
                a.add(esi, 4)?;
                a.add(edi, 4)?;
                a.dec(ecx)?;
                a.jnz(dword)?;
                a.movups(xmm0, xmmword_ptr(DATA + 0x40))?;
                a.movups(xmmword_ptr(BAR1 + 0x5004), xmm0)?;
                a.movaps(xmmword_ptr(BAR1 + 0x5010), xmm0)?;
                a.movlps(qword_ptr(BAR1 + 0x5020), xmm0)?;
                a.movq(qword_ptr(TILED + 0x10), mm1)?;
                a.mov(dword_ptr(TILED + 0x100), eax)?;
                a.mov(dword_ptr(BAR1 + 0x6001), eax)?;
                a.emms()?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
    }
    let memory = |rig: &Rig| -> Vec<u32> {
        let bus = &rig.cpu.bus;
        let below = (0..0x7000).step_by(4).map(|i| bus.read_32(BAR1 as usize + i));
        below.chain((0..0x2000).step_by(4).map(|i| bus.read_32(TILED as usize + i))).collect()
    };
    let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev);
    (memory(&a), memory(&b), calls)
}

#[test]
fn stores_into_a_voodoo3s_memory_are_the_interpreters() {
    let (a, b, _) = voodoo3_stores(16);
    assert!(a == b, "the card's memory differs");
    assert_eq!(b[0x1004 / 4], 0x0103_0507);
    assert_eq!(b[0x3008 / 4], 0x0103_0507 * 2);
    assert_eq!(b[0x5010 / 4], 0x0103_0507u32.wrapping_mul(16));
    assert_ne!(b[0x6000 / 4], 0);
    assert_ne!(b[(0x7000 + 0x10) / 4], 0);
}

#[test]
fn an_mmx_store_into_a_voodoo3s_memory_calls_nothing() {
    // (ARM64's code generator doesn't translate MMX.)
    if !(AVAILABLE && cfg!(target_arch = "x86_64")) {
        return;
    }
    // 16 more rows are 512 more stores of 8 bytes, which the code puts
    // into the card's memory itself (`Thunk::StoreRun8`): no more calls
    // of the device helpers.
    let (_, _, fewer) = voodoo3_stores(16);
    let (_, _, more) = voodoo3_stores(32);
    assert_eq!(more, fewer);
}

/// MageSlayer's copy of its frame into the desktop shown in a Voodoo3's
/// memory: 32 bytes a turn with FILD and FISTP of qwords, from the last
/// ones down. Then FISTP of doubles that round differently, don't fit or
/// are NaNs, under each rounding mode, there and in the text screen's
/// memory, and one across a page's end, the only one its handler runs.
#[test]
fn fistp_of_qwords_into_a_cards_memory_runs_in_translated_code() {
    use rust_dos::voodoo::banshee::{
        LFB_MEMORY_CONFIG, VGA_INIT0, VID_DESKTOP_OVERLAY_STRIDE, VID_DESKTOP_START_ADDR,
        VID_PROC_CFG,
    };
    const BAR0: usize = 0xD000_0000;
    const BAR1: u32 = 0xD200_0000;
    const DOUBLES: u32 = DATA + 0x4000;
    const CONTROLS: u32 = DATA + 0x4100;
    const TEXT: u32 = 0xB_8000;
    let doubles = [
        2.5,
        -2.5,
        0.75,
        -1e15 - 0.5,
        1e19,
        f64::NAN,
        -9_223_372_036_854_775_808.0,
    ];
    let (mut a, mut b) = twins(|rig| {
        rig.cpu
            .bus
            .configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
        let bus = &mut rig.cpu.bus;
        bus.write_32(BAR0 + LFB_MEMORY_CONFIG as usize, 0x400);
        bus.write_32(BAR0 + VGA_INIT0 as usize, 0x0000_1140);
        bus.write_32(BAR0 + VID_PROC_CFG as usize, 0x0004_0081);
        bus.write_32(BAR0 + VID_DESKTOP_OVERLAY_STRIDE as usize, 0x400);
        bus.write_32(BAR0 + VID_DESKTOP_START_ADDR as usize, 0x1800);
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507) ^ 0x8000_0000);
        }
        for (i, v) in (0u32..).zip(doubles) {
            rig.write32(DOUBLES + 8 * i, v.to_bits() as u32);
            rig.write32(DOUBLES + 8 * i + 4, (v.to_bits() >> 32) as u32);
        }
        for i in 0..4u32 {
            rig.write32(CONTROLS + 4 * i, 0x023F | i << 10);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let (mut copy, mut mode) = (a.create_label(), a.create_label());
                a.fninit()?;
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x1800)?;
                a.mov(ecx, 0x3FE0u32)?;
                a.set_label(&mut copy)?;
                a.fild(qword_ptr(esi + ecx))?;
                a.fild(qword_ptr(esi + ecx + 8))?;
                a.fild(qword_ptr(esi + ecx + 16))?;
                a.fxch(st0, st2)?;
                a.fild(qword_ptr(esi + ecx + 24))?;
                a.fxch(st0, st2)?;
                a.fistp(qword_ptr(edi + ecx + 8))?;
                a.fistp(qword_ptr(edi + ecx))?;
                a.fistp(qword_ptr(edi + ecx + 24))?;
                a.fistp(qword_ptr(edi + ecx + 16))?;
                a.sub(ecx, 32)?;
                a.jge(copy)?;
                a.xor(ebx, ebx)?;
                a.xor(ecx, ecx)?;
                a.mov(edi, BAR1 + 0x8000)?;
                a.mov(esi, TEXT)?;
                a.set_label(&mut mode)?;
                a.fldcw(word_ptr(CONTROLS + ecx * 4))?;
                for i in 0..doubles.len() as u32 {
                    a.fnclex()?;
                    a.fld(qword_ptr(DOUBLES + 8 * i))?;
                    a.fistp(qword_ptr(edi + 8 * i))?;
                    a.fnstsw(ax)?;
                    a.rol(ebx, 3)?;
                    a.add(ebx, eax)?;
                    a.fld(qword_ptr(DOUBLES + 8 * i))?;
                    a.fistp(qword_ptr(esi + 8 * i))?;
                }
                a.add(edi, 0x40)?;
                a.add(esi, 0x40)?;
                a.inc(ecx)?;
                a.cmp(ecx, 4)?;
                a.jne(mode)?;
                a.fild(qword_ptr(DATA + 8))?;
                a.fistp(qword_ptr(BAR1 + 0x9FFC))?;
                a.hlt()
            }),
        );
    });
    run_both(&mut a, &mut b);
    let memory = |rig: &Rig, at: u32, len: usize| -> Vec<u32> {
        let at = at as usize;
        (at..at + len)
            .step_by(4)
            .map(|i| rig.cpu.bus.read_32(i))
            .collect()
    };
    let card = memory(&b, BAR1 + 0x1800, 0x8800);
    assert!(
        memory(&a, BAR1 + 0x1800, 0x8800) == card,
        "the card's memory differs"
    );
    assert_eq!(card[..0x1000], memory(&b, DATA, 0x4000));
    // To nearest: 2.5 is 2, and 1e19 the integer indefinite.
    let rounded = &card[(0x8000 - 0x1800) / 4..];
    assert_eq!(rounded[..2], [2, 0]);
    assert_eq!(rounded[8..10], [0, 0x8000_0000]);
    assert_eq!(memory(&a, TEXT, 0x100), memory(&b, TEXT, 0x100));
    assert_eq!(memory(&b, TEXT, 0x38), rounded[..14]);
    assert_eq!(a.cpu.ebx(), b.cpu.ebx());
    assert_same_activity(&a, &b);
    if AVAILABLE {
        assert_eq!(handled(&b, iced_x86::Mnemonic::Fistp), 1);
    }
}

/// A software renderer's loops on a locked surface in a Voodoo3's memory
/// through BAR1 (Enemy Infestation's sprites, Biosys's distortion): bytes,
/// words and dwords stored and read back at every alignment, out of
/// sight, into the desktop shown (from 8000h, its rows 16 bytes apart,
/// whose writes count for `cycles=auto`), across a page's end, and above
/// the tile base, where BAR1 is tiled. Both rigs as they halted, and the
/// recompiler's counts.
fn voodoo3_software_renderer() -> (Rig, Rig, DynStats) {
    use rust_dos::voodoo::banshee::{
        LFB_MEMORY_CONFIG, VGA_INIT0, VID_DESKTOP_OVERLAY_STRIDE, VID_DESKTOP_START_ADDR,
        VID_PROC_CFG,
    };
    const BAR0: usize = 0xD000_0000;
    const BAR1: u32 = 0xD200_0000;
    const TILED: u32 = BAR1 + 0x40_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.bus.configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
        let bus = &mut rig.cpu.bus;
        bus.write_32(BAR0 + LFB_MEMORY_CONFIG as usize, 0x400);
        bus.write_32(BAR0 + VGA_INIT0 as usize, 0x0000_1140);
        bus.write_32(BAR0 + VID_PROC_CFG as usize, 0x0004_0081);
        bus.write_32(BAR0 + VID_DESKTOP_OVERLAY_STRIDE as usize, 0x10);
        bus.write_32(BAR0 + VID_DESKTOP_START_ADDR as usize, 0x8000);
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507) | 0x0100_0001);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut bytes = a.create_label();
                let mut words = a.create_label();
                let mut dwords = a.create_label();
                let mut sums = a.create_label();
                // Bytes from 7E00h to A200h: the desktop is in the middle.
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x7E00)?;
                a.mov(ecx, 0x2400u32)?;
                a.set_label(&mut bytes)?;
                a.mov(al, byte_ptr(esi))?;
                a.mov(byte_ptr(edi), al)?;
                a.inc(esi)?;
                a.inc(edi)?;
                a.dec(ecx)?;
                a.jnz(bytes)?;
                // Words three bytes apart, so at every alignment.
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x1_0001)?;
                a.mov(ecx, 0x800u32)?;
                a.set_label(&mut words)?;
                a.mov(ax, word_ptr(esi))?;
                a.mov(word_ptr(edi), ax)?;
                a.xor(byte_ptr(edi + 1), 0x5A)?;
                a.add(esi, 2)?;
                a.add(edi, 3)?;
                a.dec(ecx)?;
                a.jnz(words)?;
                // Dwords five bytes apart, the last ones across pages.
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x2_0001)?;
                a.mov(ecx, 0x800u32)?;
                a.set_label(&mut dwords)?;
                a.mov(eax, dword_ptr(esi))?;
                a.mov(dword_ptr(edi), eax)?;
                a.add(dword_ptr(edi), ecx)?;
                a.add(esi, 4)?;
                a.add(edi, 5)?;
                a.dec(ecx)?;
                a.jnz(dwords)?;
                // All of it read back, a byte, a word and a dword at each
                // address, into EBX and EDX.
                a.xor(ebx, ebx)?;
                a.xor(edx, edx)?;
                a.mov(edi, BAR1 + 0x7E00)?;
                a.mov(ecx, 0x2400u32)?;
                a.set_label(&mut sums)?;
                a.movzx(eax, byte_ptr(edi))?;
                a.add(ebx, eax)?;
                a.movzx(eax, word_ptr(edi + 0x8201))?;
                a.add(edx, eax)?;
                a.add(ebx, dword_ptr(edi + 0x1_8201))?;
                a.rol(ebx, 1)?;
                a.inc(edi)?;
                a.dec(ecx)?;
                a.jnz(sums)?;
                // The tiles, and the last byte below them.
                a.mov(byte_ptr(TILED + 0x11), bl)?;
                a.mov(word_ptr(TILED + 0x21), dx)?;
                a.mov(dword_ptr(TILED - 4), ebx)?;
                a.mov(byte_ptr(TILED - 1), dl)?;
                a.add(ebx, dword_ptr(TILED - 3))?;
                a.add(dx, word_ptr(TILED + 0x11))?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    (a, b, stats)
}

#[test]
fn a_software_renderers_loops_on_a_voodoo3s_memory_are_the_interpreters() {
    const BAR1: usize = 0xD200_0000;
    let (mut a, mut b, stats) = voodoo3_software_renderer();
    let memory = |rig: &Rig| -> Vec<u32> {
        let bus = &rig.cpu.bus;
        let below = (0..0x2_4000).step_by(4).map(|i| bus.read_32(BAR1 + i));
        let top = (0x3F_F000..0x40_1000).step_by(4).map(|i| bus.read_32(BAR1 + i));
        below.chain(top).collect()
    };
    assert!(memory(&a) == memory(&b), "the card's memory differs");
    assert_eq!((a.cpu.ebx(), a.cpu.edx()), (b.cpu.ebx(), b.cpu.edx()));
    assert_ne!(b.cpu.ebx(), 0);
    assert_eq!(b.cpu.bus.read_8(BAR1 + 0x7E00), 0x01);
    assert_eq!(b.cpu.bus.read_32(BAR1 + 0x8004) & 0xFFFF, 0x8887);
    // The desktop, which ends in the page after its first.
    let card = b.cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap();
    let (start, span) = card.desktop_memory();
    assert_eq!(start, 0x8000);
    assert!((0x1010..0x2000).contains(&span), "{span:#x} bytes");
    // The bytes written into it count the same, with all the rest of
    // what `cycles=auto` counts (the bursts, their span, the last
    // write's time), and the picture changed for both.
    assert_eq!(a.cpu.bus.activity.video_bytes, span);
    assert_eq!(b.cpu.bus.activity.video_bytes, span);
    assert_same_activity(&a, &b);
    for rig in [&mut a, &mut b] {
        assert!(rig.cpu.bus.voodoo.as_mut().unwrap().prepare_display());
    }
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
        // The code makes the stores and loads itself, counting those
        // into the desktop's whole page: of some 36,000, those left to
        // the bus are the 1000h bytes stored into the page the desktop
        // has in part, the store that starts the burst, the tiles and
        // the words and dwords across two pages.
        // (A few run in the interpreter where the lockstep's batches
        // stop in a loop.)
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
        assert!(
            (0x1000 - 128..0x1000 + 64).contains(&calls),
            "{calls} calls"
        );
    }
}

/// What `cycles=auto` counts (`Activity`) is the same in both rigs, but
/// for the last write's instruction count, which translated code takes
/// from its block's count and may have a block's instructions off
/// (`Activity::video_write`).
fn assert_same_activity(a: &Rig, b: &Rig) {
    let split = |rig: &Rig| -> (String, u64) {
        let text = format!("{:?}", rig.cpu.bus.activity);
        let at = text.find("last_write: ").expect("a last write") + "last_write: ".len();
        let end = at + text[at..].find(',').expect("more after it");
        let count = text[at..end].parse().expect("a count");
        (format!("{}{}", &text[..at], &text[end..]), count)
    };
    let ((a, a_at), (b, b_at)) = (split(a), split(b));
    assert_eq!(a, b);
    assert!(a_at.abs_diff(b_at) < 64, "last writes at {a_at} and {b_at}");
}

/// A game's MMX copy of its frame into the desktop shown in a Voodoo3's
/// memory (Rage of Mages's, 64 bytes a turn), 4000h bytes from the
/// desktop's first, at 1800h: its first page is the desktop's in part.
/// Then a pause longer than a burst's gap, and a second copy. Then a
/// flip: the code moves the desktop's start to 9800h, and copies the
/// frame there. `cycles=auto` counts the same, and the code makes the
/// stores into the desktop's whole pages itself.
#[test]
fn an_mmx_copy_into_a_voodoo3s_desktop_counts_as_the_interpreters() {
    use rust_dos::voodoo::banshee::{
        LFB_MEMORY_CONFIG, VGA_INIT0, VID_DESKTOP_OVERLAY_STRIDE, VID_DESKTOP_START_ADDR,
        VID_PROC_CFG,
    };
    const BAR0: usize = 0xD000_0000;
    const BAR1: u32 = 0xD200_0000;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        rig.cpu
            .bus
            .configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
        let bus = &mut rig.cpu.bus;
        bus.write_32(BAR0 + LFB_MEMORY_CONFIG as usize, 0x400);
        bus.write_32(BAR0 + VGA_INIT0 as usize, 0x0000_1140);
        bus.write_32(BAR0 + VID_PROC_CFG as usize, 0x0004_0081);
        bus.write_32(BAR0 + VID_DESKTOP_OVERLAY_STRIDE as usize, 0x400);
        bus.write_32(BAR0 + VID_DESKTOP_START_ADDR as usize, 0x1800);
        for i in 0..0x1000u32 {
            rig.write32(DATA + 4 * i, i.wrapping_mul(0x0103_0507));
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let (mut copy, mut turn, mut pause) =
                    (a.create_label(), a.create_label(), a.create_label());
                a.mov(ebp, 2u32)?;
                a.set_label(&mut copy)?;
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x1800)?;
                a.mov(ecx, 0x100u32)?;
                a.set_label(&mut turn)?;
                for at in (0..64).step_by(8) {
                    a.movq(mm0, qword_ptr(esi + at))?;
                    a.movq(qword_ptr(edi + at), mm0)?;
                }
                a.add(esi, 64)?;
                a.and(esi, DATA + 0x3FFF)?;
                a.add(edi, 64)?;
                a.dec(ecx)?;
                a.jnz(turn)?;
                a.mov(ecx, 8000u32)?;
                a.set_label(&mut pause)?;
                a.dec(ecx)?;
                a.jnz(pause)?;
                a.dec(ebp)?;
                a.jnz(copy)?;
                let flip = BAR0 as u32 + VID_DESKTOP_START_ADDR;
                a.mov(dword_ptr(flip), 0x9800u32)?;
                let mut flipped = a.create_label();
                a.mov(esi, DATA)?;
                a.mov(edi, BAR1 + 0x9800)?;
                a.mov(ecx, 0x100u32)?;
                a.set_label(&mut flipped)?;
                for at in (0..64).step_by(8) {
                    a.movq(mm0, qword_ptr(esi + at))?;
                    a.movq(qword_ptr(edi + at), mm0)?;
                }
                a.add(esi, 64)?;
                a.and(esi, DATA + 0x3FFF)?;
                a.add(edi, 64)?;
                a.dec(ecx)?;
                a.jnz(flipped)?;
                a.emms()?;
                a.hlt()
            }),
        );
    });
    let stats = run_both(&mut a, &mut b);
    let card = b.cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap();
    assert_eq!(card.desktop_memory().0, 0x9800);
    let memory = |rig: &Rig| -> Vec<u32> {
        (0x1800..0xD800)
            .step_by(4)
            .map(|i| rig.cpu.bus.read_32(BAR1 as usize + i))
            .collect()
    };
    assert!(memory(&a) == memory(&b), "the card's memory differs");
    assert_eq!(b.cpu.bus.read_32(BAR1 as usize + 0x1804), 0x0103_0507);
    // Every copy is 4000h bytes from the desktop's first, the last one
    // after the flip from the new start.
    assert_same_activity(&a, &b);
    assert_eq!(b.cpu.bus.activity.video_bytes, 0xC000);
    assert_eq!(b.cpu.bus.read_32(BAR1 as usize + 0x9804), 0x0103_0507);
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(untranslated(&stats), 0, "{:?}", stats);
        // Of each copy's 800h stores, those through the bus are the
        // 100h into the page the desktop has in part (1800h to 2000h,
        // and 9800h to A000h after the flip), the first of which starts
        // the burst.
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
        assert!((0x300 - 16..0x300 + 64).contains(&calls), "{calls} calls");
    }
}

/// Stores the code makes itself still mark the picture changed.
#[test]
fn stores_the_code_makes_into_a_voodoo3s_memory_change_the_picture() {
    if !(AVAILABLE && cfg!(target_arch = "x86_64")) {
        return;
    }
    const BAR0: usize = 0xD000_0000;
    const BAR1: u32 = 0xD200_0000;
    let mut rig = Rig::new();
    rig.cpu.core = CoreMode::Dynamic;
    rig.cpu.bus.configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
    rig.cpu.bus.write_32(BAR0 + 0x0C, 0x400);
    rig.cpu.bus.write_32(BAR0 + 0x28, 0x0000_1140);
    rig.cpu.bus.write_32(BAR0 + 0x5C, 0x0004_0081);
    let code = asm32(CODE, |a| {
        let mut fill = a.create_label();
        a.mov(edi, BAR1 + 0x10_0000)?;
        a.mov(ecx, 0x4000u32)?;
        a.mov(eax, 0x55u32)?;
        a.set_label(&mut fill)?;
        a.mov(byte_ptr(edi), al)?;
        a.inc(edi)?;
        a.dec(ecx)?;
        a.jnz(fill)?;
        a.hlt()
    });
    rig.load(CODE, &code);
    rig.enter_pm();
    // Nothing is left to show from setting the card up.
    assert!(rig.cpu.bus.voodoo.as_mut().unwrap().prepare_display());
    assert!(!rig.cpu.bus.voodoo.as_mut().unwrap().prepare_display());
    rig.run_batched_to_halt();
    assert_eq!(rig.cpu.bus.read_32(BAR1 as usize + 0x10_3FFC), 0x5555_5555);
    let calls = rig.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
    assert_eq!(calls, 0, "the bus made some of the stores");
    assert!(rig.cpu.dynrec.stats().runs > 0);
    assert!(rig.cpu.bus.voodoo.as_mut().unwrap().prepare_display());
}

#[test]
fn video_memory_is_written_and_read_by_its_physical_address() {
    let (_, b) = video_memory_program(false);
    assert!(b.cpu.bus.vga.vram_graphics.iter().any(|&p| p != 0));
    assert_ne!(b.cpu.ebx(), 0);
}

#[test]
fn video_memory_is_written_and_read_through_the_tlb() {
    let (_, b) = video_memory_program(true);
    assert!(b.cpu.bus.vga.vram_graphics.iter().any(|&p| p != 0));
    assert_ne!(b.cpu.ebx(), 0);
}

/// Paged operands of every size at random places around the ends of eight
/// pages, on both cores, at ring 0 and ring 3: two pages of RAM that aren't
/// neighbours, the first one again, one that may not be written until the
/// page fault's handler lets it, the video memory, the upper memory between
/// the ROMs, a ROM and an address nothing answers at. Each has its own TLB
/// entry, which the code checks inline (`TlbEntry::jit_read`), and an
/// operand in two pages has to take both.
#[test]
fn paged_operands_around_the_ends_of_all_kinds_of_pages_are_the_interpreters() {
    const LINEAR: u32 = 0x30_0000;
    const PLACES: u32 = 512;
    let (dir, table) = (0x80000u32, 0x81000u32);
    let pages = [0x90u32, 0x92, 0x90, 0x94, 0xB8, 0xD0, 0xF0, 0xC_0000];
    const READ_ONLY: u32 = 3;
    let mut rng = SplitMix(0x7AB1E);
    let places: Vec<u8> = (0..PLACES)
        .flat_map(|_| {
            let end = LINEAR + 0x1000 * rng.below(8) as u32;
            let at = if rng.below(4) == 0 {
                rng.below(0x1000) as u32
            } else {
                rng.below(16) as u32
            };
            // (The page before the first and after the last are RAM.)
            (end + at).wrapping_sub(8).to_le_bytes()
        })
        .collect();
    for ring in [0, 3] {
        let program = |a: &mut CodeAssembler| {
            let mut again = a.create_label();
            a.mov(ax, if ring == 3 { DATA32_R3 } else { DATA32 } as u32)?;
            a.mov(ds, ax)?;
            a.mov(es, ax)?;
            a.mov(esi, DATA)?;
            a.xor(ebx, ebx)?;
            a.mov(ebp, 0x1234_5678u32)?;
            a.set_label(&mut again)?;
            a.mov(edi, dword_ptr(esi))?;
            a.add(ebx, dword_ptr(edi))?;
            a.mov(eax, dword_ptr(esi + 4))?;
            a.movzx(ecx, word_ptr(eax))?;
            a.add(ebx, ecx)?;
            a.movzx(ecx, byte_ptr(eax + 1))?;
            a.rol(ebx, 5)?;
            a.add(ebx, ecx)?;
            a.mov(dword_ptr(eax), ebx)?;
            a.mov(word_ptr(edi + 2), bx)?;
            a.mov(byte_ptr(edi), bl)?;
            a.add(dword_ptr(edi + 1), ebp)?;
            a.fld(qword_ptr(eax))?;
            a.fstp(qword_ptr(edi))?;
            a.imul_3(ebp, ebp, 69069)?;
            a.inc(ebp)?;
            a.add(esi, 4)?;
            a.cmp(esi, DATA + 4 * (PLACES - 1))?;
            a.jb(again)?;
            a.hlt()
        };
        let (mut a, mut b) = twins(|rig| {
            rig.write32(dir, table | 7);
            for i in 0..1024u32 {
                let page = match i.checked_sub(LINEAR >> 12) {
                    Some(k) if k < 8 => pages[k as usize],
                    _ => i,
                };
                let writable = if i == (LINEAR >> 12) + READ_ONLY {
                    0
                } else {
                    2
                };
                rig.write32(table + 4 * i, (page << 12) | 5 | writable);
            }
            rig.handler(PF, 0, |a| {
                let entry = table + 4 * ((LINEAR >> 12) + READ_ONLY);
                a.add(esp, 4)?;
                a.or(dword_ptr(entry), 2)?;
                a.invlpg(byte_ptr(LINEAR + 0x1000 * READ_ONLY))?;
                a.iretd()
            });
            rig.load(DATA, &places);
            rig.load(
                CODE,
                &asm32(CODE, |a| {
                    a.mov(eax, dir)?;
                    a.mov(cr3, eax)?;
                    a.mov(eax, cr0)?;
                    // PG and WP: ring 0 can't write a read-only page either.
                    a.or(eax, 0x8001_0000u32)?;
                    a.mov(cr0, eax)?;
                    if ring == 3 {
                        to_ring3(a)
                    } else {
                        a.jmp(RING3 as u64)
                    }
                }),
            );
            rig.ring3(program);
        });
        let stats = run_both(&mut a, &mut b);
        assert_eq!(
            b.cpu.esi(),
            DATA + 4 * (PLACES - 1),
            "ring {ring}: it ran to its end"
        );
        for page in [0x90usize, 0x92, 0x94, 0xD0] {
            let at = page << 12..(page + 1) << 12;
            assert_eq!(
                a.cpu.bus.ram()[at.clone()],
                b.cpu.bus.ram()[at],
                "ring {ring}, page {page:X}"
            );
        }
        assert_eq!(
            b.read32(table + 4 * ((LINEAR >> 12) + READ_ONLY)) & 2,
            2,
            "ring {ring}: the page fault came"
        );
        assert!(
            !AVAILABLE || stats.native * 4 > stats.instructions * 3,
            "handlers ran them: {stats:?}"
        );
    }
}

/// Several accesses through one register, which ARM64's code checks as one
/// range (`dynrec/ranges.rs`), at random places around the ends of pages,
/// on both cores: into the next page where that is elsewhere in RAM, may
/// not be written, is absent, or is the video memory; wider than the first
/// one; past a jump that skips some; and from the last page round to
/// address 0. Each time round, the page fault handler makes the read-only
/// and the absent page writable, and the loop takes that back with INVLPG.
/// It logs CR2, EIP and the registers of each fault.
#[test]
fn runs_of_accesses_around_the_ends_of_pages_are_the_interpreters() {
    const LINEAR: u32 = 0x30_0000;
    const PLACES: u32 = 256;
    const READ_ONLY: u32 = 2;
    const ABSENT: u32 = 4;
    const LOG: u32 = 0x8_4000;
    let (dir, table, high) = (0x80000u32, 0x81000u32, 0x82000u32);
    let pages = [0x90u32, 0x92, 0x94, 0x90, 0x95, 0x92, 0xB8, 0xD0];
    let entry = |page: u32| table + 4 * ((LINEAR >> 12) + page);
    let mut rng = SplitMix(0x5EA1);
    let places: Vec<u8> = (0..PLACES + 4)
        .flat_map(|_| {
            let end = LINEAR + 0x1000 * rng.below(8) as u32;
            let at = if rng.below(4) == 0 { rng.below(0x1000) } else { rng.below(32) } as u32;
            (end + at).wrapping_sub(24).to_le_bytes()
        })
        .collect();
    let program = |a: &mut CodeAssembler| {
        let mut again = a.create_label();
        a.mov(ax, DATA32 as u32)?;
        a.mov(ds, ax)?;
        a.mov(es, ax)?;
        a.mov(dword_ptr(RESULT), LOG)?;
        a.mov(esi, DATA)?;
        a.mov(ebx, 0x1234_5678u32)?;
        a.set_label(&mut again)?;
        a.mov(dword_ptr(entry(READ_ONLY)), pages[READ_ONLY as usize] << 12 | 1)?;
        a.mov(dword_ptr(entry(ABSENT)), pages[ABSENT as usize] << 12)?;
        a.invlpg(byte_ptr(LINEAR + 0x1000 * READ_ONLY))?;
        a.invlpg(byte_ptr(LINEAR + 0x1000 * ABSENT))?;
        // Reads, the later ones wider and below the first.
        a.mov(eax, dword_ptr(esi))?;
        a.movzx(ecx, byte_ptr(eax + 5))?;
        a.add(ebx, ecx)?;
        a.movzx(ecx, word_ptr(eax + 9))?;
        a.rol(ebx, 3)?;
        a.add(ebx, ecx)?;
        a.add(ebx, dword_ptr(eax))?;
        a.add(ebx, dword_ptr(eax + 16))?;
        // Writes, with a jump past one, and the register moved on.
        a.mov(edi, dword_ptr(esi + 4))?;
        a.mov(byte_ptr(edi), bl)?;
        a.mov(word_ptr(edi + 6), bx)?;
        a.test(bl, 4)?;
        let mut past = a.create_label();
        a.jz(past)?;
        a.mov(dword_ptr(edi + 8), ebx)?;
        a.rol(ebx, 7)?;
        a.set_label(&mut past)?;
        a.add(dword_ptr(edi + 8), ebx)?;
        a.add(edi, 16)?;
        a.xor(ebx, dword_ptr(edi - 4))?;
        a.xor(dword_ptr(edi), ebx)?;
        // A jump past the first access of a run.
        a.mov(ecx, dword_ptr(esi + 8))?;
        a.test(bl, 2)?;
        let mut into = a.create_label();
        a.jz(into)?;
        a.add(ebx, dword_ptr(ecx))?;
        a.set_label(&mut into)?;
        a.add(ebx, dword_ptr(ecx + 4))?;
        a.xor(ebx, dword_ptr(ecx + 8))?;
        a.add(ebx, dword_ptr(ecx + 1))?;
        a.fld(dword_ptr(ecx))?;
        a.fstp(dword_ptr(ecx + 12))?;
        // From the last page round to address 0.
        a.mov(eax, 0xFFFF_FFF8u32)?;
        a.and(eax, dword_ptr(DATA - 4))?;
        a.add(ebx, dword_ptr(eax))?;
        a.add(ebx, dword_ptr(eax + 4))?;
        a.add(ebx, dword_ptr(eax + 8))?;
        // The stack from one page to one elsewhere in RAM, with ESP moved
        // by LEAVE, POP and XCHG.
        a.mov(edx, esp)?;
        a.mov(eax, ebx)?;
        a.and(eax, 0x1C)?;
        a.lea(esp, dword_ptr(eax + (LINEAR + 0x1000 - 8)))?;
        a.push(ebx)?;
        a.push(ecx)?;
        a.push(edi)?;
        a.mov(dword_ptr(esp + 4), eax)?;
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.sub(esp, 12)?;
        a.mov(dword_ptr(ebp - 4), ebx)?;
        a.mov(dword_ptr(ebp - 8), ecx)?;
        a.mov(dword_ptr(esp), edi)?;
        a.add(ebx, dword_ptr(esp + 4))?;
        a.leave()?;
        a.push(esp)?;
        a.pop(eax)?;
        a.pop(ecx)?;
        a.xchg(esp, eax)?;
        a.push(ebx)?;
        a.xor(ebx, dword_ptr(esp + 4))?;
        a.pop(ecx)?;
        a.push(esp)?;
        a.pop(esp)?;
        a.push(ecx)?;
        a.add(ebx, dword_ptr(esp + 8))?;
        a.pop(ecx)?;
        a.mov(esp, edx)?;
        a.add(esi, 4)?;
        a.cmp(esi, DATA + 4 * PLACES)?;
        a.jb(again)?;
        a.hlt()
    };
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        rig.write32(dir + 4 * 1023, high | 3);
        rig.write32(high + 4 * 1023, 0x93 << 12 | 3);
        for i in 0..1024u32 {
            let page = match i.checked_sub(LINEAR >> 12) {
                Some(k) if k < 8 => pages[k as usize],
                _ => i,
            };
            rig.write32(table + 4 * i, page << 12 | 3);
        }
        rig.handler(PF, 0, |a| {
            a.push(eax)?;
            a.push(edx)?;
            a.mov(eax, dword_ptr(RESULT))?;
            a.mov(edx, cr2)?;
            a.mov(dword_ptr(eax), edx)?;
            a.mov(edx, dword_ptr(esp + 12))?;
            a.mov(dword_ptr(eax + 4), edx)?;
            a.mov(dword_ptr(eax + 8), ebx)?;
            a.mov(dword_ptr(eax + 12), ecx)?;
            a.add(dword_ptr(RESULT), 16)?;
            a.mov(eax, cr2)?;
            a.mov(edx, eax)?;
            a.shr(edx, 12)?;
            a.or(dword_ptr(edx * 4 + table), 3)?;
            a.invlpg(byte_ptr(eax))?;
            a.pop(edx)?;
            a.pop(eax)?;
            a.add(esp, 4)?;
            a.iretd()
        });
        rig.write32(DATA - 4, !0);
        rig.load(DATA, &places);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                // PG and WP: ring 0 can't write a read-only page either.
                a.or(eax, 0x8001_0000u32)?;
                a.mov(cr0, eax)?;
                a.jmp(RING3 as u64)
            }),
        );
        rig.ring3(program);
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esi(), DATA + 4 * PLACES, "it ran to its end");
    let faults = (b.read32(RESULT) - LOG) / 16;
    assert!((100..0xC00).contains(&faults), "{faults} page faults, or the log ran into the pages");
    for at in (LOG as usize..0x9_6000).chain(0xD_0000..0xD_1000) {
        assert_eq!(a.cpu.bus.ram()[at], b.cpu.bus.ram()[at], "the byte at {at:X}");
    }
    assert!(!AVAILABLE || stats.native * 2 > stats.instructions, "handlers ran them: {stats:?}");
}

/// A store of a run of accesses that changes an instruction further on in
/// its block: the block leaves there, and the accesses after the store are
/// the changed code's.
#[test]
fn a_store_of_a_run_into_its_own_block_is_seen() {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let at = CODE + 0x100;
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, i << 12 | 3);
        }
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
                a.xor(eax, eax)?;
                a.mov(ecx, 200u32)?;
                a.mov(edi, at + 12)?;
                a.jmp(at as u64)
            }),
        );
        let code = asm32(at, |a| {
            a.add(eax, dword_ptr(edi + 16))?;
            a.mov(byte_ptr(edi + 1), cl)?;
            a.mov(dword_ptr(edi + 20), eax)?;
            a.add(eax, dword_ptr(edi + 12))?;
            // At EDI: the store above changes its immediate.
            a.mov(bl, 0)?;
            a.movzx(edx, bl)?;
            a.add(eax, edx)?;
            a.dec(ecx)?;
            a.jnz(at as u64)?;
            a.hlt()
        });
        assert_eq!(code[12], 0xB3, "MOV BL, imm8 is where EDI points");
        rig.load(at, &code);
    });
    run_both(&mut a, &mut b);
    assert_eq!(a.cpu.bus.ram()[at as usize..][..0x40], b.cpu.bus.ram()[at as usize..][..0x40]);
}

/// XLAT between accesses through EBX, with a constant above FFh in EAX: it
/// adds AL alone to EBX, so its address isn't in their range.
#[test]
fn xlat_among_a_run_of_accesses_adds_al_alone() {
    let (dir, table) = (0x80000u32, 0x81000u32);
    let at = CODE + 0x100;
    let (mut a, mut b) = twins(|rig| {
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, i << 12 | 3);
        }
        let bytes: Vec<u8> = (0..0x200u32).map(|i| (i / 3) as u8).collect();
        rig.load(DATA, &bytes);
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                a.mov(eax, dir)?;
                a.mov(cr3, eax)?;
                a.mov(eax, cr0)?;
                a.or(eax, 0x8000_0000u32)?;
                a.mov(cr0, eax)?;
                a.xor(edx, edx)?;
                a.mov(ecx, 100u32)?;
                a.mov(ebx, DATA)?;
                a.jmp(at as u64)
            }),
        );
        rig.load(
            at,
            &asm32(at, |a| {
                a.add(edx, dword_ptr(ebx + 0x100))?;
                a.mov(eax, 0x104u32)?;
                a.xlatb()?;
                a.add(edx, eax)?;
                a.add(edx, dword_ptr(ebx + 0x108))?;
                a.xor(edx, dword_ptr(ebx + 0x10C))?;
                a.dec(ecx)?;
                a.jnz(at as u64)?;
                a.hlt()
            }),
        );
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.eax(), 0x101, "XLAT read the byte at EBX + 4");
}

/// The host code bytes one copy of `instr` adds to a block: eight copies
/// in a loop against the empty loop, with paging on or off.
fn host_bytes(paging: bool, instr: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy) -> u64 {
    let run = |copies: usize| {
        let (mut a, mut b) = twins(|rig| {
            rig.cpu.model = rust_dos::cpu::CpuModel::PentiumMmx;
            let (dir, table) = (0x80000u32, 0x81000u32);
            rig.write32(dir, table | 3);
            for i in 0..1024u32 {
                rig.write32(table + 4 * i, (i << 12) | 3);
            }
            rig.load(CODE, &asm32(CODE, |a| {
                if paging {
                    a.mov(eax, dir)?;
                    a.mov(cr3, eax)?;
                    a.mov(eax, cr0)?;
                    a.or(eax, 0x8000_0000u32)?;
                    a.mov(cr0, eax)?;
                }
                a.mov(esi, DATA)?;
                a.mov(edi, DATA + 0x100)?;
                a.xor(edx, edx)?;
                a.mov(ecx, 4u32)?;
                a.jmp(CODE as u64 + 0x100)
            }));
            rig.load(CODE + 0x100, &asm32(CODE + 0x100, |a| {
                let mut again = a.create_label();
                a.set_label(&mut again)?;
                for _ in 0..copies {
                    instr(a)?;
                }
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }));
        });
        // (Not with the checks `twins` turns on, which are code too.)
        b.cpu.dynrec.check_fpu_values(false);
        run_both(&mut a, &mut b).code_bytes
    };
    (run(8) - run(0)) / 8
}

#[test]
fn memory_operands_take_little_host_code() {
    // Each memory operand's slow paths call the trampoline's routines
    // (`x64::Thunk`) instead of carrying their own copies. One part is
    // inline where `Thunk::Dev` is the slow path (paging off, or the A20
    // gate closed): the handle of an operand at 1 MB or above that isn't
    // RAM, 36 bytes for a dword, which spares a software renderer's
    // stores into the VESA frame buffer a call each. With paging on, an
    // operand that shares another's page lookup has one of its own out of
    // line too, for where the TLB may have lost the page.
    if !AVAILABLE || !cfg!(target_arch = "x86_64") {
        return;
    }
    for paging in [false, true] {
        let load = host_bytes(paging, |a| a.mov(eax, dword_ptr(esi + 4)));
        let store = host_bytes(paging, |a| a.mov(dword_ptr(edi + 4), eax));
        let both = host_bytes(paging, |a| a.add(dword_ptr(edi + 8), eax));
        assert!(
            load < 230 && store < 310 && both < 480,
            "paging {paging}: {load}, {store}, {both} bytes"
        );
    }
}

#[test]
fn video_memory_is_written_and_read_from_ring_3_through_the_tlb() {
    // Ring 3 code, as a Windows game drawing into a frame buffer: the
    // window at A0000h mapped at linear 300000h on user pages, in chain 4,
    // with operands that reach into the next page.
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 7);
        for i in 0..1024u32 {
            let page = if (0x300..0x310).contains(&i) { 0xA0 + (i - 0x300) } else { i };
            rig.write32(table + 4 * i, (page << 12) | 7);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            for (port, index, value) in [(0x3C4u32, 4u32, 0x0Eu32), (0x3C4, 2, 0x0F), (0x3CE, 5, 0x40), (0x3CE, 6, 0x05)] {
                a.mov(edx, port)?;
                a.mov(eax, index | value << 8)?;
                a.out(dx, ax)?;
            }
            to_ring3(a)
        }));
        rig.ring3(|a| {
            let mut pixels = a.create_label();
            a.mov(ax, DATA32_R3 as u32)?;
            a.mov(ds, ax)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, 0x900u32)?;
            a.set_label(&mut pixels)?;
            a.mov(eax, ecx)?;
            a.imul_3(eax, eax, 0x0103_0507)?;
            a.mov(byte_ptr(ecx + 0x30_0000), al)?;
            a.mov(word_ptr(ecx * 2 + 0x30_4001), ax)?;
            a.mov(dword_ptr(ecx * 4 + 0x30_6FFE), eax)?;
            a.add(ebx, dword_ptr(ecx * 4 + 0x30_6FFE))?;
            a.add(bx, word_ptr(ecx + 0x30_0FFF))?;
            a.add(byte_ptr(ecx + 0x30_8000), bl)?;
            a.dec(ecx)?;
            a.jnz(pixels)?;
            a.hlt()
        });
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.bus.vga.vram_graphics.iter().any(|&p| p != 0));
    assert_eq!(a.cpu.bus.vga.vram_graphics, b.cpu.bus.vga.vram_graphics);
    assert_ne!(b.cpu.ebx(), 0);
}

/// Reads and writes of 1 to 8 bytes in RAM whose linear pages 300h to 303h
/// are four pages elsewhere, no two of them neighbours, at ring 0 or 3:
/// through a flat segment (DS) and one with a base (ES), within a page and
/// across two.
fn remapped_ram_program(ring3: bool) {
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 7);
        for i in 0..1024u32 {
            let page = match i {
                0x300 => 0x50,
                0x301 => 0x58,
                0x302 => 0x54,
                0x303 => 0x5C,
                _ => i,
            };
            rig.write32(table + 4 * i, (page << 12) | 7);
        }
        for i in 0..0x400u32 {
            for page in [0x50000, 0x54000, 0x58000, 0x5C000] {
                rig.write32(page + 4 * i, (page + i).wrapping_mul(0x9E37_79B1));
            }
        }
        rig.set_gdt(FREE, seg_desc(0x1000, 0xFFFFF, DATA_R3, G32));
        let body = |a: &mut CodeAssembler| {
            a.mov(ax, (FREE | 3) as u32)?;
            a.mov(es, ax)?;
            a.xor(ebx, ebx)?;
            a.mov(esi, 0x30_0000u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.add(ebx, dword_ptr(esi))?;
            a.mov(word_ptr(esi + 5), bx)?;
            a.add(bl, byte_ptr(esi + 0x7FF))?;
            a.add(dword_ptr(esi + 0x7FD), ebx)?;
            a.xor(byte_ptr(esi + 3), bl)?;
            a.fild(qword_ptr(esi + 0x10))?;
            a.fistp(qword_ptr(esi + 0x803))?;
            // (ES starts at 1000h.)
            a.add(ebx, dword_ptr(esi - 0x1000 + 9).es())?;
            a.mov(dword_ptr(esi - 0x1000 + 0x401).es(), ebx)?;
            a.add(esi, 7)?;
            a.cmp(esi, 0x30_3000u32)?;
            a.jb(top)?;
            a.mov(dword_ptr(0x30_1010), 0x1234_5678u32)?;
            a.hlt()
        };
        let enter = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            if ring3 { to_ring3(a) } else { a.jmp(CODE as u64 + 0x100) }
        });
        rig.load(CODE, &enter);
        if ring3 {
            rig.ring3(|a| {
                a.mov(ax, DATA32_R3 as u32)?;
                a.mov(ds, ax)?;
                body(a)
            });
        } else {
            rig.load(CODE + 0x100, &asm32(CODE + 0x100, body));
        }
    });
    run_both(&mut a, &mut b);
    assert_eq!(b.cpu.esi(), 0x30_3004, "the loop ran to the end");
    assert_eq!(b.cpu.bus.read_32(0x5_8010), 0x1234_5678, "linear 301010h is RAM at 58010h");
}

#[test]
fn ram_whose_pages_are_elsewhere_is_read_and_written_through_the_tlb() {
    remapped_ram_program(false);
    remapped_ram_program(true);
}

/// Operands off one register share a page lookup in translated code: runs
/// of them, in one page and across two, with what ends or changes a run
/// among them, at ring 0 or 3.
fn operands_off_one_register(ring3: bool) {
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 7);
        for i in 0..1024u32 {
            // Linear 300000h is RAM at 50000h, its page 1 at 58000h.
            let page = match i {
                0x300 => 0x50,
                0x301 => 0x58,
                0x302 => 0x54,
                _ => i,
            };
            rig.write32(table + 4 * i, (page << 12) | 7);
        }
        for i in 0..0x400u32 {
            for page in [0x50000, 0x54000, 0x58000] {
                rig.write32(page + 4 * i, (page + i).wrapping_mul(0x9E37_79B1));
            }
        }
        rig.set_gdt(FREE, seg_desc(0x1000, 0xFFFFF, DATA_R3, G32));
        rig.set_gdt(FREE + 8, seg_desc(0x800, 0xFFFFF, DATA_R3, G32));
        let body = |a: &mut CodeAssembler| {
            a.mov(ax, (FREE | 3) as u32)?;
            a.mov(es, ax)?;
            a.xor(ebx, ebx)?;
            a.mov(esi, 0x30_0040u32)?;
            let (mut top, mut inside) = (a.create_label(), a.create_label());
            a.set_label(&mut top)?;
            // A read first, then writes (a group of their own) and reads.
            a.add(ebx, dword_ptr(esi + 8))?;
            a.mov(dword_ptr(esi - 0x40), ebx)?;
            a.add(dword_ptr(esi + 0x24), ebx)?;
            a.xor(ebx, dword_ptr(esi - 4))?;
            a.mov(byte_ptr(esi + 1), bl)?;
            a.add(bx, word_ptr(esi + 0x7F))?;
            // The register changes: by an instruction, and by a handler.
            a.mov(edi, esi)?;
            a.mov(edi, dword_ptr(edi + 4))?;
            a.and(edi, 0x1FFC)?;
            a.add(ebx, dword_ptr(edi + 0x30_0000))?;
            a.add(ebx, dword_ptr(edi + 0x30_0004))?;
            a.push(esi)?;
            a.add(ebx, dword_ptr(esi + 0x10))?;
            a.lodsd()?;
            a.add(ebx, dword_ptr(esi + 0x10))?;
            a.add(esi, 0x600)?;
            a.add(ebx, dword_ptr(esi + 0x14))?;
            a.pop(esi)?;
            // A jump passes the first operand of a run by.
            a.mov(ecx, esi)?;
            a.test(ebx, 4)?;
            a.jz(inside)?;
            a.add(ebx, dword_ptr(ecx + 0x20))?;
            a.set_label(&mut inside)?;
            a.add(ebx, dword_ptr(ecx + 0x24))?;
            a.add(dword_ptr(ecx + 0x28), ebx)?;
            // Bits by a register, some in the next page.
            a.mov(edx, ebx)?;
            a.and(edx, 0x7FFF)?;
            a.bts(dword_ptr(esi + 0x30), edx)?;
            a.fld(qword_ptr(esi + 0x38))?;
            a.fstp(qword_ptr(esi + 0x48))?;
            // A segment with a base, and another one.
            a.add(ebx, dword_ptr(esi - 0x1000 + 9).es())?;
            a.mov(dword_ptr(esi - 0x1000 + 0x31).es(), ebx)?;
            a.mov(ax, ((FREE + 8) | 3) as u32)?;
            a.mov(es, ax)?;
            a.add(ebx, dword_ptr(esi - 0x1000 + 0x11).es())?;
            a.mov(dword_ptr(esi - 0x1000 + 0x35).es(), ebx)?;
            a.mov(ax, (FREE | 3) as u32)?;
            a.mov(es, ax)?;
            a.add(esi, 0x1D)?;
            a.cmp(esi, 0x30_1F00u32)?;
            a.jb(top)?;
            a.hlt()
        };
        let enter = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            if ring3 { to_ring3(a) } else { a.jmp(CODE as u64 + 0x100) }
        });
        rig.load(CODE, &enter);
        if ring3 {
            rig.ring3(|a| {
                a.mov(ax, DATA32_R3 as u32)?;
                a.mov(ds, ax)?;
                body(a)
            });
        } else {
            rig.load(CODE + 0x100, &asm32(CODE + 0x100, body));
        }
    });
    run_both(&mut a, &mut b);
    assert!(b.cpu.esi() >= 0x30_1F00, "the loop ran to the end");
}

#[test]
fn operands_off_one_register_are_each_their_own() {
    operands_off_one_register(false);
    operands_off_one_register(true);
}

#[test]
fn a_shared_page_lookup_ends_where_a_walk_pushes_the_page_out() {
    // Two reads off one register, and between them its page's entry in the
    // table changes without a flush. The second read is the old page's as
    // long as the TLB holds that, and the new one's where an operand in a
    // page with the same place in the TLB came before it: a 386's TLB may
    // do either, and both cores have to do the same.
    // (The TLB's 1024 entries go by the page's number, and the second 4 MB
    // have the first's page table.)
    let (mut a, mut b) = twins(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 7);
        rig.write32(dir + 4, table | 7);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 7);
        }
        for (page, v) in [(0x50000, 0x5050_5050), (0x58000, 0x5858_5858)] {
            rig.write32(page + 0x10, v);
            rig.write32(page + 0x20, v);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.mov(edi, DATA)?;
            a.mov(ecx, 16u32)?;
            a.mov(ebp, 0x70_0000u32)?;
            a.mov(esi, 0x30_0000u32)?;
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            // The page as it was, fresh in the TLB.
            a.mov(dword_ptr(table + 4 * 0x300), 0x50007u32)?;
            a.mov(eax, cr3)?;
            a.mov(cr3, eax)?;
            // (By its address, so that the TLB holds the page for the
            // first read off ESI, whose lookup the others share.)
            a.mov(eax, dword_ptr(0x30_0010))?;
            a.mov(eax, dword_ptr(esi + 0x10))?;
            a.mov(dword_ptr(table + 4 * 0x300), 0x58007u32)?;
            a.mov(ebx, dword_ptr(esi + 0x20))?;
            a.add(eax, dword_ptr(ebp))?;
            a.mov(edx, dword_ptr(esi + 0x20))?;
            a.mov(dword_ptr(edi), ebx)?;
            a.mov(dword_ptr(edi + 4), edx)?;
            a.add(edi, 8)?;
            a.dec(ecx)?;
            a.jnz(top)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    for i in 0..16 {
        let at = DATA + 8 * i;
        assert_eq!((b.read32(at), b.read32(at + 4)), (0x5050_5050, 0x5858_5858), "round {i}");
    }
}

/// A loop storing to DATA's block 100 times: the run on each of `a` and
/// `b`, and how often DATA's block's generation changed on each.
fn data_stores(watched: bool) -> (u32, u32) {
    let (mut a, mut b) = twins(|rig| {
        let code = asm32(CODE, |a| {
            a.mov(ecx, 100u32)?;
            a.mov(dword_ptr(DATA as u64), ecx)?;
            a.dec(ecx)?;
            a.jnz(CODE as u64 + 5)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    let block = DATA as usize >> rust_dos::bus::GEN_SHIFT;
    for rig in [&mut a, &mut b] {
        rig.cpu.bus.set_write_tracking(watched);
    }
    let before = (a.cpu.bus.page_gen[block], b.cpu.bus.page_gen[block]);
    run_both(&mut a, &mut b);
    (a.cpu.bus.page_gen[block].wrapping_sub(before.0), b.cpu.bus.page_gen[block].wrapping_sub(before.1))
}

#[test]
fn watched_writes_bump_every_blocks_generation_on_the_recompiler_too() {
    // The interpreter bumps every block it writes; the recompiler only
    // those with code, unless the writes are watched (the debugger's
    // heatmap).
    let (interpreted, translated) = data_stores(true);
    assert!(interpreted >= 100, "{}", interpreted);
    assert_eq!(translated, interpreted);
    if AVAILABLE {
        let (_, translated) = data_stores(false);
        assert!(translated < interpreted, "the recompiler bumped {} times without watching", translated);
    }
}

/// Check that the recompiler's machine ran no instruction through its
/// handler but those that set the rig up, LDMXCSR and STMXCSR, and those
/// of `expected` up to the times given.
fn assert_handled_only(rig: &Rig, expected: &[(iced_x86::Mnemonic, u64)]) {
    use iced_x86::Mnemonic::*;
    // (ARM64's code generator doesn't translate them.)
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let Some(calls) = rig.cpu.dynrec.calls() else { return };
    let names: Vec<_> = iced_x86::Mnemonic::values().collect();
    let ran = calls.fallback.iter().enumerate().filter(|&(_, &n)| n != 0);
    let unexpected: Vec<_> = ran
        .map(|(m, &n)| (names[m], n))
        .filter(|&(m, n)| {
            let setup = matches!(m, Fninit | Jmp | Lgdt | Lidt | Ltr | Mov | Ldmxcsr | Stmxcsr);
            !setup && !expected.iter().any(|&(e, most)| e == m && n <= most)
        })
        .collect();
    assert!(unexpected.is_empty(), "the handlers ran {:?}", unexpected);
}

/// MXCSR values for the SSE tests: rounding to nearest, down, up and
/// toward zero, and flush to zero, every exception masked.
const MXCSRS: [u32; 5] = [0x1F80, 0x3F80, 0x5F80, 0x7F80, 0x9F80];
/// The iterations of `sse_loop`.
const SSE_COUNT: u32 = (SINGLES.len() * SINGLES.len() * MXCSRS.len()) as u32;

/// Run `body` on a Pentium III with SSE enabled once for every pair of
/// `SINGLES` and value of `MXCSRS`: ESI points at four singles (16 bytes
/// aligned), MXCSR's value, two dwords of `INTS`, and at ESI + 32 four
/// more singles; EDI at 64 bytes for results (16 bytes aligned); EBX is
/// the body's to sum into. The registers hold what the iteration before
/// left.
fn sse_loop(
    body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy,
) -> (Rig, Rig, DynStats) {
    let (input, output) = (DATA, DATA + 0x20000);
    let n = SINGLES.len() as u32;
    let count = SSE_COUNT;
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        // OSFXSR.
        rig.cpu.cr4 |= 0x200;
        for k in 0..count {
            let (i, j, m) = (k % n, k / n % n, k / (n * n));
            let at = input + 48 * k;
            let picks = [i, j, (i + j) % n, (7 * i + 3 * j) % n];
            for (o, p) in picks.into_iter().enumerate() {
                rig.write32(at + 4 * o as u32, SINGLES[p as usize]);
                rig.write32(at + 32 + 4 * o as u32, SINGLES[((p + 5) % n) as usize]);
            }
            rig.write32(at + 16, MXCSRS[m as usize]);
            rig.write32(at + 20, INTS[(k % 8) as usize]);
            rig.write32(at + 24, INTS[((k + 3) % 8) as usize]);
        }
        rig.load(CODE, &asm32(CODE, |a| {
            a.fninit()?;
            a.mov(esi, input)?;
            a.mov(edi, output)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, count)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            a.ldmxcsr(dword_ptr(esi + 16))?;
            body(a)?;
            a.add(esi, 48)?;
            a.add(edi, 64)?;
            a.and(edi, (output | 0xFFFF) as i32)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    (a, b, stats)
}

#[test]
fn sse_arithmetic_runs_as_its_handlers() {
    let (_, b, _) = sse_loop(|a| {
        a.movups(xmm0, xmmword_ptr(esi))?;
        a.movaps(xmm1, xmmword_ptr(esi + 32))?;
        a.movaps(xmm2, xmm0)?;
        a.addps(xmm2, xmm1)?;
        a.mulps(xmm0, xmmword_ptr(esi + 32))?;
        a.subps(xmm2, xmm0)?;
        a.divps(xmm1, xmm2)?;
        a.minps(xmm1, xmmword_ptr(esi))?;
        a.maxps(xmm2, xmm1)?;
        a.sqrtps(xmm3, xmm0)?;
        a.movaps(xmm4, xmm0)?;
        a.cmpps(xmm4, xmm1, 1)?;
        a.movmskps(eax, xmm4)?;
        a.add(ebx, eax)?;
        a.cmpps(xmm3, xmmword_ptr(esi), 3)?;
        a.movmskps(eax, xmm3)?;
        a.add(ebx, eax)?;
        a.movss(xmm5, dword_ptr(esi + 4))?;
        a.addss(xmm5, dword_ptr(esi + 8))?;
        a.mulss(xmm5, xmm0)?;
        a.subss(xmm5, xmm1)?;
        a.divss(xmm5, dword_ptr(esi + 12))?;
        a.minss(xmm5, xmm2)?;
        a.maxss(xmm5, dword_ptr(esi + 32))?;
        a.sqrtss(xmm6, xmm5)?;
        a.cmpss(xmm6, xmm0, 6)?;
        a.movss(xmm7, xmm5)?;
        a.movss(dword_ptr(edi + 48), xmm6)?;
        a.movups(xmmword_ptr(edi), xmm2)?;
        a.movaps(xmmword_ptr(edi + 16), xmm5)?;
        a.cvtps2pi(mm0, xmm2)?;
        a.cvttps2pi(mm1, qword_ptr(esi + 32))?;
        a.cvtpi2ps(xmm7, mm0)?;
        a.cvtpi2ps(xmm6, qword_ptr(esi + 20))?;
        a.movq(qword_ptr(edi + 32), mm1)?;
        a.movups(xmmword_ptr(edi + 32), xmm7)?;
        a.movups(xmm0, xmm6)?;
        a.emms()?;
        a.stmxcsr(dword_ptr(edi + 52))?;
        a.add(ebx, dword_ptr(edi + 52))
    });
    assert_ne!(b.read32(DATA + 0x20000), 0);
    assert_handled_only(&b, &[]);
}

#[test]
fn sse_prefetches_approximations_compares_and_conversions_run_as_their_handlers() {
    let (_, b, _) = sse_loop(|a| {
        a.prefetchnta(byte_ptr(esi + 0x100))?;
        a.prefetcht0(byte_ptr(edi))?;
        a.movups(xmm0, xmmword_ptr(esi))?;
        a.movaps(xmm1, xmmword_ptr(esi + 32))?;
        a.rcpps(xmm2, xmm0)?;
        a.rcpps(xmm3, xmmword_ptr(esi + 32))?;
        a.rsqrtps(xmm4, xmm1)?;
        a.rsqrtps(xmm5, xmmword_ptr(esi))?;
        a.movaps(xmm6, xmm1)?;
        a.rcpss(xmm6, xmm0)?;
        a.rsqrtss(xmm6, dword_ptr(esi + 4))?;
        a.movaps(xmm7, xmm0)?;
        a.rsqrtss(xmm7, xmm1)?;
        a.rcpss(xmm7, dword_ptr(esi + 8))?;
        a.movups(xmmword_ptr(edi), xmm2)?;
        a.movups(xmmword_ptr(edi + 16), xmm4)?;
        a.movups(xmmword_ptr(edi + 32), xmm6)?;
        a.movups(xmmword_ptr(edi + 48), xmm7)?;
        a.xorps(xmm3, xmm5)?;
        a.movmskps(eax, xmm3)?;
        a.add(ebx, eax)?;
        // The compares' flags, each read by SETcc and as a whole by
        // PUSHFD after a reload that clears OF, SF and AF.
        a.comiss(xmm0, xmm1)?;
        a.setb(al)?;
        a.add(bl, al)?;
        a.ucomiss(xmm1, dword_ptr(esi + 4))?;
        a.setp(al)?;
        a.add(bl, al)?;
        a.cmp(ecx, 0x7FFF_FFFF)?;
        a.comiss(xmm1, dword_ptr(esi))?;
        a.pushfd()?;
        a.pop(eax)?;
        a.add(ebx, eax)?;
        a.ucomiss(xmm0, xmm0)?;
        a.sete(al)?;
        a.add(bl, al)?;
        a.cvtss2si(eax, xmm0)?;
        a.add(ebx, eax)?;
        a.cvttss2si(edx, dword_ptr(esi + 36))?;
        a.add(ebx, edx)?;
        a.cvtsi2ss(xmm0, dword_ptr(esi + 20))?;
        a.cvtsi2ss(xmm1, ebx)?;
        a.movups(xmmword_ptr(edi), xmm0)?;
        a.movss(dword_ptr(edi + 16), xmm1)?;
        a.stmxcsr(dword_ptr(edi + 52))?;
        a.add(ebx, dword_ptr(edi + 52))
    });
    assert_ne!(b.cpu.ebx(), 0);
    assert_handled_only(&b, &[]);
}

#[test]
fn sse_exception_flags_are_the_handlers_after_every_operation() {
    // A run of operations without LDMXCSR between them, the flags read
    // after each: each must add exactly the flags it raises, whether the
    // flags before it were set by the guest or not.
    let (_, b, _) = sse_loop(|a| {
        a.movups(xmm0, xmmword_ptr(esi))?;
        a.movups(xmm1, xmmword_ptr(esi + 32))?;
        type Op = fn(&mut CodeAssembler) -> Result<(), IcedError>;
        let ops: [Op; 12] = [
            |a| a.addps(xmm0, xmm1),
            |a| a.mulss(xmm1, xmm0),
            |a| a.rcpps(xmm2, xmm0),
            |a| a.comiss(xmm1, xmm0),
            |a| a.divps(xmm1, xmm0),
            |a| a.cvtss2si(eax, xmm1),
            |a| a.subss(xmm0, xmm1),
            |a| a.sqrtps(xmm2, xmm1),
            |a| a.divss(xmm0, xmm2),
            |a| a.cvtps2pi(mm0, xmm0),
            |a| a.rsqrtss(xmm2, xmm1),
            |a| a.maxps(xmm1, xmm0),
        ];
        for (k, op) in ops.iter().enumerate() {
            op(a)?;
            a.stmxcsr(dword_ptr(edi + 4 * k as i32))?;
            a.add(ebx, dword_ptr(edi + 4 * k as i32))?;
            a.rol(ebx, 3)?;
        }
        a.emms()
    });
    assert_ne!(b.cpu.ebx(), 0);
    assert_handled_only(&b, &[]);
}

#[test]
fn sse_moves_logic_and_shuffles_run_as_their_handlers() {
    let (_, b, _) = sse_loop(|a| {
        a.movaps(xmm0, xmmword_ptr(esi))?;
        a.movups(xmm1, xmmword_ptr(esi + 32))?;
        a.xorps(xmm2, xmm2)?;
        a.orps(xmm2, xmm0)?;
        a.andps(xmm2, xmmword_ptr(esi + 32))?;
        a.andnps(xmm1, xmm0)?;
        a.xorps(xmm1, xmmword_ptr(esi))?;
        a.shufps(xmm0, xmm1, 0x1B)?;
        a.shufps(xmm1, xmmword_ptr(esi + 32), 0xC6)?;
        a.unpcklps(xmm2, xmm0)?;
        a.unpckhps(xmm3, xmmword_ptr(esi))?;
        a.movhlps(xmm4, xmm0)?;
        a.movlhps(xmm4, xmm1)?;
        a.movlps(xmm5, qword_ptr(esi + 8))?;
        a.movhps(xmm5, qword_ptr(esi + 36))?;
        a.movlps(qword_ptr(edi), xmm4)?;
        a.movhps(qword_ptr(edi + 8), xmm5)?;
        a.movss(xmm6, xmm0)?;
        a.movss(dword_ptr(edi + 16), xmm1)?;
        a.movaps(xmmword_ptr(edi + 32), xmm2)?;
        a.movntps(xmmword_ptr(edi + 48), xmm3)?;
        a.movmskps(eax, xmm6)?;
        a.add(ebx, eax)
    });
    assert_ne!(b.read32(DATA + 0x20000), 0);
    assert_handled_only(&b, &[]);
}

#[test]
fn mmx_instructions_run_as_their_handlers() {
    let (_, b, _) = sse_loop(|a| {
        a.movq(mm0, qword_ptr(esi))?;
        a.movq(mm1, qword_ptr(esi + 8))?;
        a.movd(mm2, dword_ptr(esi + 20))?;
        a.movd(mm3, ebx)?;
        a.paddb(mm0, mm1)?;
        a.paddsw(mm1, qword_ptr(esi + 32))?;
        a.paddusb(mm3, mm0)?;
        a.psubd(mm3, mm2)?;
        a.psubsb(mm1, mm0)?;
        a.psubusw(mm2, qword_ptr(esi))?;
        a.pmullw(mm1, mm0)?;
        a.pmulhw(mm2, mm1)?;
        a.pmaddwd(mm3, qword_ptr(esi + 32))?;
        a.pcmpeqb(mm3, mm1)?;
        a.pcmpgtw(mm2, mm0)?;
        a.pcmpgtd(mm2, qword_ptr(esi + 8))?;
        a.pand(mm0, mm1)?;
        a.pandn(mm1, mm2)?;
        a.por(mm2, mm3)?;
        a.pxor(mm3, qword_ptr(esi))?;
        a.packssdw(mm0, mm1)?;
        a.packsswb(mm1, qword_ptr(esi + 32))?;
        a.packuswb(mm2, mm3)?;
        a.punpcklbw(mm3, mm0)?;
        a.punpcklwd(mm0, dword_ptr(esi + 20))?;
        a.punpckhdq(mm1, mm2)?;
        a.punpckhbw(mm2, qword_ptr(esi + 8))?;
        a.psllw(mm0, 3)?;
        a.psrad(mm1, 31)?;
        a.psrlq(mm2, mm3)?;
        a.pslld(mm3, qword_ptr(esi + 20))?;
        a.psraw(mm0, mm2)?;
        a.pshufw(mm4, mm0, 0x1B)?;
        a.pshufw(mm5, qword_ptr(esi + 32), 0x93)?;
        a.pavgb(mm4, mm1)?;
        a.pavgw(mm5, qword_ptr(esi))?;
        a.pminub(mm4, mm5)?;
        a.pmaxsw(mm5, mm2)?;
        a.pmulhuw(mm4, mm3)?;
        a.psadbw(mm5, mm4)?;
        a.pmovmskb(eax, mm4)?;
        a.add(ebx, eax)?;
        a.pextrw(eax, mm1, 2)?;
        a.add(ebx, eax)?;
        a.movd(eax, mm2)?;
        a.add(ebx, eax)?;
        a.movq(qword_ptr(edi), mm0)?;
        a.movd(dword_ptr(edi + 8), mm1)?;
        a.movntq(qword_ptr(edi + 16), mm4)?;
        a.movq(mm6, mm5)?;
        a.movq(qword_ptr(edi + 24), mm6)?;
        a.emms()?;
        // A register the FPU gave a double, read as MM7: the handler makes
        // its 80 bits.
        a.fld(dword_ptr(esi))?;
        a.fstp(dword_ptr(edi + 32))?;
        a.fld(dword_ptr(esi + 4))?;
        a.movq(qword_ptr(edi + 40), mm7)?;
        a.movd(dword_ptr(edi + 48), mm7)?;
        a.emms()
    });
    assert_ne!(b.read32(DATA + 0x20000), 0);
    // The two reads of MM7.
    let reads = SSE_COUNT as u64;
    let expected = [(iced_x86::Mnemonic::Movq, reads), (iced_x86::Mnemonic::Movd, reads)];
    assert_handled_only(&b, &expected);
}

/// Random sequences of MMX instructions on both cores, among everything
/// that ends what the recompiler knows of the MMX state in a block
/// (`x64::MmxKnown`): EMMS, x87 instructions that change the stack top,
/// the tags, or a register's exponent or leave it stale, instructions that
/// handlers run (FINCSTP, FFREE, FXSAVE), jumps over any of these to an MMX
/// instruction, and a #GP whose handler changes the FPU in the middle.
/// Operands in the video memory send an MMX instruction to its handler
/// too. Each pass ends with an FXSAVE into its own place, which keeps the
/// stack top, the tags and the registers' 80 bits as the pass left them:
/// the next pass's MMX instructions cover up most of what was wrong with
/// them, and the machines are only compared every 997 instructions. In two
/// of three sequences the code checks what it knows itself
/// (`DynState::check_fpu_values`).
///
/// The recompiler leaves out the doubles of the registers MMX instructions
/// write (`Cpu::fpu_late`). So x87 instructions read them without an EMMS
/// before, FLDENV and FRSTOR make registers valid again, and between
/// batches, which end anywhere in a block, some sequences save and load
/// the machine's state, or give the FPU to another thread and back, as
/// Win32's scheduler does. `dyndiff::State` checks that no double is
/// missing where `fpu_late` doesn't say so.
///
/// Each of these mistakes, put into the recompiler on purpose, made it
/// fail. After a change to the test, try them again:
/// - What is known isn't forgotten at an x87 instruction (`fpu_guard`), at
///   EMMS, or at an instruction that a handler runs.
/// - A jump's target keeps what is known on the way that doesn't jump
///   (`Gen::merge_here`).
/// - A register that is known not to be stale also counts as one whose
///   exponent is all ones.
/// - An MMX instruction doesn't say that it left a double out, or the code
///   doesn't after its handler ran it on a slow path (`Slow::Bail`).
/// - `fpu_guard` doesn't test for it, doesn't test again after an MMX
///   instruction, doesn't make the doubles, or makes them with CR0.TS set
///   and goes on.
#[test]
fn random_mmx_sequences_among_x87_instructions_are_the_handlers() {
    const PASSES: u32 = 24;
    const IN: u32 = 32;
    // The stores, and from byte 128 the FXSAVE.
    const OUT: u32 = 128 + 512;
    const TEXT: u32 = 0xB_8000;
    let (input, output) = (0x11_0000u32, 0x20_0000u32);
    let image = output + OUT * PASSES + 0x1000;
    // An FNSAVE's image, and an FLDENV's with all registers valid.
    let (saved, env) = (image + 0x400, image + 0x800);
    let body = CODE + 0x200;
    let mms = [mm0, mm1, mm2, mm3, mm4, mm5, mm6, mm7];
    let sts = [st0, st1, st2, st3, st4, st5, st6, st7];
    for sequence in 0..200u64 {
        let mut rng = SplitMix(0x33A8_0000 ^ sequence);
        // Two quadwords (half of the first ones 0 but for the integer bit,
        // whose double is an infinity), and two singles.
        let operands: Vec<u8> = (0..PASSES)
            .flat_map(|_| {
                let x = if rng.below(2) == 0 { rng.next() } else { rng.below(2) << 63 };
                let singles = [rng.below(2000) as f32 / 8.0 - 100.0, rng.below(9) as f32];
                let mut bytes = [x.to_le_bytes(), rng.next().to_le_bytes()].concat();
                bytes.extend(singles.iter().flat_map(|s| s.to_le_bytes()));
                bytes.extend(rng.next().to_le_bytes());
                bytes
            })
            .collect();
        let choices: Vec<[u64; 4]> = (0..70)
            .map(|_| [rng.below(64), rng.next(), rng.next(), rng.next()])
            .collect();
        let fault_at = rng.below(70) as usize;
        let (mut a, mut b) = twins(|rig| {
            // (With FXSAVE, and SSE enabled by CR4's OSFXSR.)
            rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
            rig.cpu.cr4 |= 0x200;
            rig.set_gdt(FREE, seg_desc(input, 0xFF, DATA_R0, 0x4));
            rig.handler(GP, 0, |a| {
                a.add(esp, 4)?;
                a.push(eax)?;
                a.fincstp()?;
                a.fld(dword_ptr(input + 16))?;
                a.mov(ax, DATA32 as u32)?;
                a.mov(fs, ax)?;
                a.pop(eax)?;
                a.iretd()
            });
            rig.handler(NM, 0, |a| {
                a.clts()?;
                a.iretd()
            });
            rig.load(input, &operands);
            rig.write32(env, 0xFFFF_037F);
            rig.load(CODE, &asm32(CODE, |a| {
                a.fninit()?;
                a.mov(esi, input)?;
                a.mov(edi, output)?;
                a.mov(ecx, PASSES)?;
                a.xor(ebx, ebx)?;
                a.jmp(body as u64)
            }));
            rig.load(body, &asm32(body, |a| {
                let mut again = a.create_label();
                a.set_label(&mut again)?;
                a.mov(ax, FREE as u32)?;
                a.mov(fs, ax)?;
                // What changes the FPU's state or reads it, one of 23.
                let changes = |a: &mut CodeAssembler, n: u64, m: u64| match n % 23 {
                    0 => a.emms(),
                    1 => a.fld(dword_ptr(esi + 16)),
                    2 => a.fstp(dword_ptr(edi + 64)),
                    3 => a.fincstp(),
                    4 => a.ffree(sts[(m % 8) as usize]),
                    5 => a.fchs(),
                    6 => a.fld(tword_ptr(esi + 8)),
                    7 => a.fxsave(ptr(image)),
                    8 => a.fxch(st0, sts[(m % 8) as usize]),
                    9 => a.fabs(),
                    10 => a.fadd_2(st0, sts[(m % 8) as usize]),
                    11 => a.fmul_2(sts[(m % 8) as usize], st0),
                    12 => a.fld(sts[(m % 8) as usize]),
                    13 => a.fst(sts[(m % 8) as usize]),
                    14 => a.fstp(qword_ptr(edi + 72)),
                    15 => a.fst(qword_ptr(edi + 80)),
                    16 => a.fdiv(dword_ptr(esi + 20)),
                    17 => {
                        a.fnsave(ptr(saved))?;
                        a.frstor(ptr(saved))
                    }
                    18 => {
                        a.emms()?;
                        a.fldenv(ptr(env))
                    }
                    19 => {
                        a.fcom_2(st0, sts[(m % 8) as usize])?;
                        a.fnstsw(ax)?;
                        a.add(ebx, eax)
                    }
                    // CR0.TS: the next FPU or MMX instruction raises #NM.
                    20 => {
                        a.mov(eax, cr0)?;
                        a.or(eax, 8)?;
                        a.mov(cr0, eax)
                    }
                    21 => {
                        a.fxsave(ptr(saved))?;
                        a.fxrstor(ptr(saved))
                    }
                    _ => {
                        a.emms()?;
                        a.fld(dword_ptr(esi + 16))?;
                        a.fld(dword_ptr(esi + 20))
                    }
                };
                for (k, &[op, x, y, more]) in choices.iter().enumerate() {
                    if k == fault_at {
                        a.mov(eax, dword_ptr(0x1000).fs())?;
                    }
                    let (d, s) = (mms[(x % 8) as usize], mms[(x / 8 % 8) as usize]);
                    let load = if more % 8 == 0 {
                        qword_ptr(TEXT + 8 * (y % 16) as u32)
                    } else {
                        qword_ptr(esi + 8 * (y % 2) as i32)
                    };
                    let store = if more / 8 % 8 == 0 {
                        qword_ptr(TEXT + 8 * (y % 16) as u32)
                    } else {
                        qword_ptr(edi + 8 * (y % 8) as i32)
                    };
                    match op {
                        0..=3 => a.paddb(d, s)?,
                        4..=6 => a.movq(d, s)?,
                        7..=9 => a.pxor(d, s)?,
                        10..=12 => a.punpcklbw(d, s)?,
                        13..=15 => a.pmullw(d, s)?,
                        16..=18 => a.psrlq(d, (y % 70) as u32)?,
                        19..=21 => a.movd(d, ebx)?,
                        22..=27 => a.movq(d, load)?,
                        28..=31 => a.paddw(d, load)?,
                        32..=36 => a.movq(store, s)?,
                        37 | 38 => {
                            a.movd(eax, s)?;
                            a.add(ebx, eax)?;
                        }
                        39 => {
                            a.pmovmskb(eax, s)?;
                            a.add(ebx, eax)?;
                        }
                        40 => a.add(ebx, 0x1234_5679)?,
                        // (Its handler runs it.)
                        41 => a.pinsrw(d, ebx, (y % 4) as u32)?,
                        // SSE's conversions: MMX instructions to the FPU
                        // but for the last, which has no MMX register.
                        42 => a.cvttps2pi(d, qword_ptr(esi + 16))?,
                        43 if y % 2 == 0 => a.cvtpi2ps(xmm0, s)?,
                        43 => a.cvtpi2ps(xmm0, qword_ptr(esi + 16))?,
                        44..=51 => {
                            // Two ways to an MMX instruction, one of which
                            // changes the state or writes another register.
                            let mut skip = a.create_label();
                            a.test(ecx, 1 << (y % 3) as i32)?;
                            a.jnz(skip)?;
                            if op < 48 {
                                changes(a, more / 64, y / 8)?;
                            } else {
                                a.movq(d, load)?;
                            }
                            a.set_label(&mut skip)?;
                            a.paddb(s, d)?;
                        }
                        52..=57 => changes(a, y / 16, more / 64)?,
                        _ => {
                            a.movq(d, s)?;
                            a.paddd(d, load)?;
                        }
                    }
                }
                a.fxsave(ptr(edi + 128))?;
                a.mov(dword_ptr(edi + 100), ebx)?;
                a.add(esi, IN)?;
                a.add(edi, OUT)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }));
        });
        b.cpu.dynrec.check_fpu_values(sequence % 3 != 0);
        let between = |batch: usize, cpu: &mut Cpu| {
            if sequence % 8 == 1 && batch % 16 == 5 {
                let state = rust_dos::savestate::machine::save(cpu);
                rust_dos::savestate::machine::load(cpu, &state).unwrap();
            }
            if sequence % 8 == 3 && batch % 3 == 1 {
                use rust_dos::instructions::fpu::control::{load_image, save_image};
                let own = save_image(cpu);
                let mut other = own;
                other[28..].reverse();
                load_image(cpu, &other);
                load_image(cpu, &own);
            }
        };
        // (The short batches also have the interpreter run the end of a
        // block.)
        let len = if sequence % 2 == 0 { 997 } else { 89 };
        if let Err(e) = lockstep_with(&mut a.cpu, &mut b.cpu, 20_000, len, true, between) {
            panic!("sequence {sequence}: {e}");
        }
        assert!(halted(&a.cpu), "sequence {sequence}: no HLT");
        // (Without its MMX instructions, which ARM64 leaves to their
        // handlers, about a third of a sequence is translated.)
        let stats = b.cpu.dynrec.stats();
        let native = stats.native * 4 > stats.instructions * 3;
        let translated = AVAILABLE && cfg!(target_arch = "x86_64");
        assert!(!translated || native, "handlers ran them: {stats:?}");
    }
}

#[test]
fn later_mmx_instructions_of_a_block_store_only_what_they_change() {
    // The significand and the double: the stack top, the tags, the stale
    // byte and the exponent are as the first instruction left them.
    if !AVAILABLE || !cfg!(target_arch = "x86_64") {
        return;
    }
    let bytes = host_bytes(false, |a| a.paddb(mm0, mm1));
    assert!(bytes < 70, "{bytes} bytes");
}

#[test]
fn only_x86_64_code_leaves_doubles_out_after_mmx() {
    // MM0 written, then read by FST without EMMS: the double is the one
    // the interpreter stores. A last MMX instruction leaves `fpu_late` set
    // on x86-64 hosts only (ARM64's x87 code doesn't look at it), and a
    // last FPU instruction clears it. The interpreter's handlers make each
    // double and never set it.
    for last_is_mmx in [true, false] {
        let machines = || twins(|rig| {
            rig.cpu.model = rust_dos::cpu::CpuModel::PentiumMmx;
            rig.write32(DATA, 0x89AB_C800);
            rig.write32(DATA + 4, 0xC123_4567);
            rig.load(CODE, &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.mov(ecx, 100)?;
                a.set_label(&mut again)?;
                a.fninit()?;
                a.fld1()?;
                a.movq(mm0, qword_ptr(DATA))?;
                a.fst(qword_ptr(DATA + 8))?;
                a.movq(mm1, mm0)?;
                if !last_is_mmx {
                    a.fst(qword_ptr(DATA + 16))?;
                }
                a.dec(ecx)?;
                a.jnz(again)?;
                a.hlt()
            }));
        });
        let (mut a, mut b) = machines();
        run_both(&mut a, &mut b);
        for rig in [&a, &b] {
            assert_eq!((rig.read32(DATA + 8), rig.read32(DATA + 12)), (0xACF1_3579, 0xFFF8_2468));
        }
        let x64 = AVAILABLE && cfg!(target_arch = "x86_64");
        assert_eq!(b.cpu.fpu_lacks_doubles(), x64 && last_is_mmx);
        assert!(!a.cpu.fpu_lacks_doubles());
        // Its state in a machine that never ran MMX.
        let state = rust_dos::savestate::machine::save(&b.cpu);
        let (mut fresh, _) = machines();
        rust_dos::savestate::machine::load(&mut fresh.cpu, &state).unwrap();
        assert!(!fresh.cpu.fpu_lacks_doubles() && fresh.cpu.fpu_doubles_hold());
        for i in 0..8 {
            let double = |rig: &Rig| rig.cpu.fpu_reg_f64(i).to_bits();
            assert_eq!(double(&fresh), double(&b), "register {i}");
        }
    }
}

/// A loop of 100 iterations on a Pentium III with SSE enabled, recording
/// `vector`: ESI steps through 16 bytes an iteration from DATA, EBX counts
/// the iterations done, and `body` runs in each.
fn sse_fault_loop(
    vector: u8,
    data: impl Fn(&mut Rig),
    body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError> + Copy,
) -> Rig {
    let top = CODE + 0x40;
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        rig.cpu.cr4 |= 0x200;
        rig.record(vector);
        data(rig);
        rig.load(CODE, &asm32(CODE, |a| {
            a.mov(esi, DATA)?;
            a.xor(ebx, ebx)?;
            a.mov(ecx, 100u32)?;
            a.jmp(top as u64)
        }));
        rig.load(top, &asm32(top, |a| {
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            body(a)?;
            a.inc(ebx)?;
            a.add(esi, 16)?;
            a.dec(ecx)?;
            a.jnz(again)?;
            a.hlt()
        }));
    });
    run_both(&mut a, &mut b);
    b
}

#[test]
fn sse_exceptions_mxcsr_unmasks_go_through_the_handlers() {
    // Division by 0 with ZE unmasked: #UD (CR4's OSXMMEXCPT is clear),
    // XMM0 as it was and ZE set, on the 100th iteration.
    let b = sse_fault_loop(
        UD,
        |rig| {
            for k in 0..100 {
                let divisor = if k == 99 { 0 } else { 0x4000_0000 };
                for o in 0..4 {
                    rig.write32(DATA + 16 * k + 4 * o, divisor);
                }
            }
            rig.write32(DATA + 0x1000, 0x1D80);
            for o in 0..4 {
                rig.write32(DATA + 0x1010 + 4 * o, 0x3F80_0000);
            }
        },
        |a| {
            a.ldmxcsr(dword_ptr(DATA + 0x1000))?;
            a.movaps(xmm0, xmmword_ptr(DATA + 0x1010))?;
            a.divps(xmm0, xmmword_ptr(esi))
        },
    );
    assert_eq!((b.recorded().0, b.cpu.ebx()), (UD as u32, 99));
    assert_eq!(b.cpu.sse.xmm[0], 0x3F80_0000_3F80_0000_3F80_0000_3F80_0000);
    assert_eq!(b.cpu.sse.mxcsr, 0x1D84);
}

#[test]
fn comiss_of_a_nan_with_ie_unmasked_goes_through_the_handler() {
    // COMISS of a QNaN with IE unmasked: #UD on the 100th iteration, with
    // IE set. UCOMISS of the same QNaN, before it, raises nothing.
    let b = sse_fault_loop(
        UD,
        |rig| {
            for k in 0..100 {
                let x = if k == 99 { 0x7FC0_0000 } else { 0x3F80_0000 };
                rig.write32(DATA + 16 * k, x);
            }
            rig.write32(DATA + 0x1000, 0x1F00);
        },
        |a| {
            a.ldmxcsr(dword_ptr(DATA + 0x1000))?;
            a.movss(xmm0, dword_ptr(esi))?;
            a.ucomiss(xmm0, xmm0)?;
            a.cmp(ebx, 0x7FFF_FFFF)?;
            a.comiss(xmm0, dword_ptr(esi))
        },
    );
    assert_eq!((b.recorded().0, b.cpu.ebx()), (UD as u32, 99));
    assert_eq!(b.cpu.sse.mxcsr, 0x1F01);
}

#[test]
fn sse_exact_underflow_with_ue_unmasked_goes_through_the_handler() {
    // 2^-63 * 2^-64 is an exact denormal, which underflows only with UE
    // unmasked: #UD on the 100th iteration, XMM0 as it was and UE set.
    let b = sse_fault_loop(
        UD,
        |rig| {
            for k in 0..100 {
                let factor = if k == 99 { 0x1F80_0000 } else { 0x3F80_0000 };
                for o in 0..4 {
                    rig.write32(DATA + 16 * k + 4 * o, factor);
                }
            }
            rig.write32(DATA + 0x1000, 0x1780);
            for o in 0..4 {
                rig.write32(DATA + 0x1010 + 4 * o, 0x2000_0000);
            }
        },
        |a| {
            a.ldmxcsr(dword_ptr(DATA + 0x1000))?;
            a.movaps(xmm0, xmmword_ptr(DATA + 0x1010))?;
            a.mulps(xmm0, xmmword_ptr(esi))
        },
    );
    assert_eq!((b.recorded().0, b.cpu.ebx()), (UD as u32, 99));
    assert_eq!(b.cpu.sse.xmm[0], 0x2000_0000_2000_0000_2000_0000_2000_0000);
    assert_eq!(b.cpu.sse.mxcsr, 0x1790);
}

#[test]
fn sse_misaligned_operands_fault_as_the_handlers_fault() {
    // The 100th MOVAPS reads 8 bytes off alignment: #GP(0).
    let b = sse_fault_loop(
        GP,
        |_| {},
        |a| {
            a.lea(edx, dword_ptr(esi + 8))?;
            a.cmp(ebx, 99)?;
            a.cmove(esi, edx)?;
            a.movaps(xmm1, xmmword_ptr(esi))
        },
    );
    assert_eq!((b.recorded().0, b.cpu.ebx()), (GP as u32, 99));
}

#[test]
fn sse_stores_to_video_memory_and_code_pages_are_translated() {
    // Video memory through `jit_dev_write`, the code's block of RAM a dword
    // at a time as `Uop::Store` writes there.
    let b = sse_fault_loop(
        UD,
        |rig| {
            for k in 0..400 {
                rig.write32(DATA + 4 * k, 0x0101_0101u32.wrapping_mul(k));
            }
        },
        |a| {
            a.movups(xmm0, xmmword_ptr(esi))?;
            a.movq(mm0, qword_ptr(esi + 4))?;
            a.mov(edi, ebx)?;
            a.shl(edi, 4)?;
            a.movups(xmmword_ptr(edi + 0xA0000), xmm0)?;
            a.movq(qword_ptr(edi + 0xA0800), mm0)?;
            // Into the block of RAM with the code that started the loop.
            a.movups(xmmword_ptr(CODE + 0x20), xmm0)?;
            a.movq(qword_ptr(CODE + 0x30), mm0)
        },
    );
    assert_eq!(b.cpu.ebx(), 100);
    assert_eq!(b.read32(CODE + 0x20), 0x0101_0101u32.wrapping_mul(396));
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(handled(&b, Mnemonic::Movups), 0);
        assert_eq!(handled(&b, Mnemonic::Movq), 0);
    }
}

#[test]
fn an_sse_store_into_the_rest_of_its_block_is_seen() {
    // MOVAPS and MOVQ write the 16 and 8 bytes after them in their own
    // block, with the count as the immediate of an ADD there: EAX and EDX
    // sum 100..1.
    let (lp, copy) = (CODE + 0x100, DATA);
    let adds = |a: &mut CodeAssembler| {
        a.db(&[0x05, 0, 0, 0, 0])?; // ADD EAX, 0
        a.db(&[0x90; 11])
    };
    let last = |a: &mut CodeAssembler| {
        a.db(&[0x81, 0xC2, 0, 0, 0, 0])?; // ADD EDX, 0
        a.db(&[0x90; 2])
    };
    let (mut a, mut b) = twins(|rig| {
        rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
        rig.cpu.cr4 |= 0x200;
        rig.load(copy, &asm32(copy, adds));
        rig.load(copy + 16, &asm32(copy, last));
        rig.load(CODE, &asm32(CODE, |a| {
            a.xor(eax, eax)?;
            a.xor(edx, edx)?;
            a.mov(ecx, 100u32)?;
            a.jmp(lp as u64)
        }));
        let start = |a: &mut CodeAssembler| {
            a.mov(byte_ptr(copy + 1), cl)?;
            a.mov(byte_ptr(copy + 18), cl)?;
            a.movaps(xmm0, xmmword_ptr(copy))?;
            a.movq(mm0, qword_ptr(copy + 16))?;
            a.movaps(xmmword_ptr(lp + 0x30), xmm0)?;
            a.movq(qword_ptr(lp + 0x40), mm0)
        };
        let len = asm32(lp, start).len();
        rig.load(lp, &asm32(lp, |a| {
            start(a)?;
            for _ in len..0x30 {
                a.nop()?;
            }
            adds(a)?;
            last(a)?;
            a.dec(ecx)?;
            a.jnz(lp as u64)?;
            a.hlt()
        }));
    });
    let stats = run_both(&mut a, &mut b);
    assert_eq!((b.cpu.eax(), b.cpu.edx()), (5050, 5050));
    if AVAILABLE {
        assert!(stats.smc > 0, "{stats:?}");
    }
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        assert_eq!(handled(&b, Mnemonic::Movaps), 0);
        assert_eq!(handled(&b, Mnemonic::Movq), 0);
    }
}

#[test]
fn upper_memory_between_the_roms_is_ram_to_translated_code() {
    // A DOS extender's ring 0 stack and counters in an upper memory block
    // at D0000h, as SMACKPLY's has them: translated code reads and writes
    // them as RAM, without the device helpers, and a store into the BIOS
    // ROM next to them is still dropped.
    const UMB: u32 = 0xD0000;
    let (mut a, mut b) = twins(|rig| {
        rig.load(
            CODE,
            &asm32(CODE, |a| {
                let mut again = a.create_label();
                a.mov(ecx, 1000u32)?;
                a.mov(edx, esp)?;
                a.mov(esp, UMB + 0x1000)?;
                a.set_label(&mut again)?;
                a.push(ecx)?;
                a.add(dword_ptr(UMB), ecx)?;
                a.pop(eax)?;
                a.add(dword_ptr(UMB + 4), eax)?;
                a.mov(dword_ptr(0xF0000u32), eax)?;
                a.dec(ecx)?;
                a.jnz(again)?;
                a.mov(esp, edx)?;
                a.hlt()
            }),
        );
    });
    let before = a.cpu.bus.read_32(0xF0000);
    run_both(&mut a, &mut b);
    let sum = (1..=1000u32).sum::<u32>();
    for rig in [&a, &b] {
        assert_eq!(rig.cpu.bus.read_32(UMB as usize), sum);
        assert_eq!(rig.cpu.bus.read_32(UMB as usize + 4), sum);
        assert_eq!(rig.cpu.bus.read_32(0xF0000), before, "the ROM as it was");
    }
    if AVAILABLE {
        // The ROM's 1000 stores go to the helpers, the RAM's none.
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev);
        assert!(calls <= 1100, "{calls} calls");
    }
}

/// Notes the machine at each instruction at one of `offsets` in its page,
/// and stops before a HLT. `every` has it see every instruction.
struct Visits {
    offsets: PageOffsets,
    every: bool,
    seen: Vec<(u64, usize, [u32; 8], u32)>,
}

impl Visits {
    fn new(offsets: impl IntoIterator<Item = usize>, every: bool) -> Visits {
        let mut set = PageOffsets::NONE;
        offsets.into_iter().for_each(|at| set.insert(at));
        Visits {
            offsets: set,
            every,
            seen: Vec::new(),
        }
    }

    /// Run until the HLT, in batches of `len`.
    fn run(&mut self, cpu: &mut Cpu, len: u64) {
        for _ in 0..100_000 {
            let end = cpu.bus.clock.icount + len;
            cpu.bus.start_batch(end);
            if run_batch(cpu, self, true) == StopReason::Paused {
                return;
            }
        }
        panic!("no HLT");
    }
}

impl ExecHook for Visits {
    fn before_exec(&mut self, cpu: &Cpu, phys_ip: usize, ram: &[u8]) -> bool {
        if self.offsets.has(phys_ip) {
            let regs = [
                cpu.eax(),
                cpu.ecx(),
                cpu.edx(),
                cpu.ebx(),
                cpu.esp(),
                cpu.ebp(),
                cpu.esi(),
                cpu.edi(),
            ];
            let flags = cpu.get_cpu_flags().bits();
            self.seen.push((cpu.bus.clock.icount, phys_ip, regs, flags));
        }
        ram.get(phys_ip) == Some(&0xF4)
    }

    fn per_instruction(&self) -> bool {
        self.every
    }

    fn stop_offsets(&self) -> PageOffsets {
        self.offsets
    }
}

/// A loop with IRQ 0 firing often, a jump forward within its block, a
/// jump out of it, a call and a shadow: stops at any instruction of it cut
/// its blocks at another place.
fn busy_code(rig: &mut Rig) {
    with_timer(rig, |a| {
        let (mut within, mut odd) = (a.create_label(), a.create_label());
        a.add(eax, ecx)?;
        a.test(eax, 1)?;
        a.jz(within)?;
        a.inc(ebx)?;
        a.xor(edx, eax)?;
        a.set_label(&mut within)?;
        a.adc(edx, 3)?;
        a.push(edx)?;
        a.call(CODE as u64 + 0x1200)?;
        a.pop(edx)?;
        a.test(ecx, 0x40)?;
        a.jnz(odd)?;
        a.cli()?;
        a.inc(esi)?;
        a.sti()?;
        a.inc(esi)?;
        a.set_label(&mut odd)?;
        a.rol(ebx, 1)
    });
    let sub = asm32(CODE + 0x1200, |a| {
        a.inc(ebp)?;
        a.xor(ebp, eax)?;
        a.ret()
    });
    rig.load(CODE + 0x1200, &sub);
}

#[test]
fn a_hook_sees_every_instruction_at_its_offsets_between_the_blocks() {
    // Every place an instruction of the program is at.
    let (mut a, _) = twins(busy_code);
    let mut all = Visits::new(0..0x1000, true);
    all.run(&mut a.cpu, 997);
    assert!(a.cpu.edi() > 10, "IRQ 0 came {} times", a.cpu.edi());
    let mut places: Vec<usize> = all.seen.iter().map(|v| v.1).collect();
    places.sort();
    places.dedup();
    assert!(places.len() > 35, "{} instructions", places.len());
    let end = State::of(&a.cpu);

    // A stop at each of them alone, and at every third.
    let mut sets: Vec<Vec<usize>> = places.iter().map(|&at| vec![at]).collect();
    sets.push(places.iter().copied().step_by(3).collect());
    for set in sets {
        let wanted = Visits::new(set.iter().copied(), true).offsets;
        let seen: Vec<_> = all
            .seen
            .iter()
            .filter(|v| wanted.has(v.1))
            .copied()
            .collect();
        for warm in [false, true] {
            let (_, mut b) = twins(busy_code);
            let mut hook = Visits::new(set.iter().copied(), false);
            let mut before = 0;
            if warm {
                // Set once the loop's blocks are translated and linked.
                let mut none = Visits::new([], false);
                for _ in 0..20 {
                    let end = b.cpu.bus.clock.icount + 997;
                    b.cpu.bus.start_batch(end);
                    assert_eq!(run_batch(&mut b.cpu, &mut none, true), StopReason::BatchEnd);
                }
                before = b.cpu.bus.clock.icount;
            }
            hook.run(&mut b.cpu, 997);
            let seen: Vec<_> = seen.iter().filter(|v| v.0 >= before).copied().collect();
            assert!(
                hook.seen == seen,
                "at {:X?}, warm {}: {} of {}",
                set,
                warm,
                hook.seen.len(),
                seen.len()
            );
            assert_eq!(State::of(&b.cpu), end, "at {:X?}, warm {}", set, warm);
            if AVAILABLE && set.len() == 1 {
                let translated = b.cpu.dynrec.counts().executed;
                assert!(
                    translated * 2 > b.cpu.executed,
                    "{} of {}",
                    translated,
                    b.cpu.executed
                );
            }
        }
    }
}

#[test]
fn a_stop_that_goes_leaves_its_instruction_to_the_blocks_again() {
    let (_, mut b) = twins(busy_code);
    let batches = |b: &mut Rig, hook: &mut Visits, n: usize| {
        let before = (b.cpu.dynrec.counts().executed, b.cpu.executed);
        for _ in 0..n {
            let end = b.cpu.bus.clock.icount + 997;
            b.cpu.bus.start_batch(end);
            assert_eq!(run_batch(&mut b.cpu, hook, true), StopReason::BatchEnd);
        }
        (
            b.cpu.dynrec.counts().executed - before.0,
            b.cpu.executed - before.1,
        )
    };
    // Every offset: the interpreter runs everything.
    let mut everywhere = Visits::new(0..0x1000, false);
    let (translated, executed) = batches(&mut b, &mut everywhere, 10);
    assert_eq!((translated, everywhere.seen.len() as u64), (0, executed));
    let mut none = Visits::new([], false);
    let (translated, executed) = batches(&mut b, &mut none, 10);
    assert!(
        !AVAILABLE || translated * 2 > executed,
        "{} of {}",
        translated,
        executed
    );
}
