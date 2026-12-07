use rust_dos::bus::Bus;
use rust_dos::mcb::{self, END_OF_CONVENTIONAL, MCB_Z, walk};

/// The first MCB of a fresh machine: DOS's tables packed below it.
const FIRST_MCB_SEG: u16 = rust_dos::dos_data::HIGH.first_mcb;
use std::path::PathBuf;

fn fresh_bus() -> Bus {
    Bus::new(PathBuf::from("."))
}

#[test]
fn init_empty_single_free_block() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let chain = walk(&mut bus);
    assert_eq!(chain.len(), 1);
    let (seg, m) = chain[0];
    assert_eq!(seg, FIRST_MCB_SEG);
    assert_eq!(m.signature, MCB_Z);
    assert!(m.is_free());
    // All of conventional memory minus the header paragraph.
    assert_eq!(m.size, END_OF_CONVENTIONAL - FIRST_MCB_SEG - 1);
}

#[test]
fn alloc_split_updates_chain() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let seg = mcb::alloc(&mut bus, 0x1234, 0x100).expect("alloc should succeed");
    assert_eq!(seg, FIRST_MCB_SEG + 1); // First usable paragraph

    let chain = walk(&mut bus);
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].1.owner, 0x1234);
    assert_eq!(chain[0].1.size, 0x100);
    assert!(chain[1].1.is_free());
    assert_eq!(chain[1].1.signature, MCB_Z);
}

#[test]
fn alloc_too_large_returns_max_free() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let avail = END_OF_CONVENTIONAL - FIRST_MCB_SEG - 1;
    let err = mcb::alloc(&mut bus, 0x1234, avail + 10).expect_err("should fail");
    // The reported max is the largest free block currently available.
    assert_eq!(err, avail);
}

#[test]
fn free_then_coalesce() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let a = mcb::alloc(&mut bus, 0x1000, 0x100).unwrap();
    let b = mcb::alloc(&mut bus, 0x1000, 0x100).unwrap();
    let c = mcb::alloc(&mut bus, 0x1000, 0x100).unwrap();

    // Free middle and then outer blocks; coalescing should produce a single
    // free trailing block again.
    mcb::free(&mut bus, b).unwrap();
    mcb::free(&mut bus, a).unwrap();
    mcb::free(&mut bus, c).unwrap();

    let chain = walk(&mut bus);
    assert_eq!(chain.len(), 1, "chain should collapse back to single free block, got {:?}", chain);
    assert!(chain[0].1.is_free());
    assert_eq!(chain[0].1.signature, MCB_Z);
}

#[test]
fn resize_shrink_creates_free_block() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let seg = mcb::alloc(&mut bus, 0x1000, 0x400).unwrap();
    let chain_before = walk(&mut bus);
    assert_eq!(chain_before.len(), 2);

    mcb::resize(&mut bus, seg, 0x100).unwrap();
    let chain = walk(&mut bus);
    // We split a free block out of the shrink, which then coalesces with the
    // tail free block => still 2 blocks.
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].1.size, 0x100);
    assert!(chain[1].1.is_free());
}

#[test]
fn resize_grow_into_adjacent_free() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let seg = mcb::alloc(&mut bus, 0x1000, 0x10).unwrap();

    // Growing beyond the block should succeed while the tail is free.
    mcb::resize(&mut bus, seg, 0x200).unwrap();
    let chain = walk(&mut bus);
    assert_eq!(chain[0].1.size, 0x200);
}

#[test]
fn resize_grow_bounded_by_tail() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let full = END_OF_CONVENTIONAL - FIRST_MCB_SEG - 1;
    let seg = mcb::alloc(&mut bus, 0x1000, 0x10).unwrap();
    // The block can grow to its current size + 1 (absorbed free header) +
    // the entire remaining free block.
    let err = mcb::resize(&mut bus, seg, full + 1).expect_err("too big");
    assert_eq!(err, mcb::ResizeError::Insufficient(full));
}

/// Growing into a header with no 'M' or 'Z' is the arena trashed (07h),
/// as MS-DOS's `Coalesce` has it, and leaves the block as it was.
#[test]
fn resize_grow_into_trashed_header() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let seg = mcb::alloc(&mut bus, 0x1000, 0x10).unwrap();
    let next = seg + 0x10;
    bus.write_8(next as usize * 16, 0);
    let err = mcb::resize(&mut bus, seg, 0x20).expect_err("trashed");
    assert_eq!(err, mcb::ResizeError::McbDestroyed);
    assert_eq!(mcb::read_mcb(&mut bus, seg - 1).size, 0x10);
}

/// A segment that is not right after an arena header, like the 1248h the
/// DOS/4GW programs on the Alien Legacy CD free: MS-DOS's `$DEALLOC` says
/// invalid block (09h), and its `$SETBLOCK` says arena trashed (07h).
#[test]
fn free_and_resize_without_arena_header() {
    use iced_x86::Register;
    use rust_dos::cpu::{Cpu, CpuFlags};
    use rust_dos::interrupts::int21;

    let mut cpu = Cpu::new(PathBuf::from("."));
    let seg = mcb::alloc(&mut cpu.bus, 0x1234, 0x100).unwrap();
    let inside = seg + 0x10;
    cpu.bus.write_8(inside as usize * 16 - 16, 0);
    let chain = |cpu: &mut Cpu| {
        let chain = walk(&mut cpu.bus);
        chain
            .iter()
            .map(|(s, m)| (*s, m.owner, m.size))
            .collect::<Vec<_>>()
    };
    let before = chain(&mut cpu);

    cpu.set_es(inside);
    cpu.set_ax(0x4900);
    int21::handle(&mut cpu);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.get_reg16(Register::AX), mcb::ERR_INVALID_BLOCK as u16);

    cpu.set_bx(0x20);
    cpu.set_ax(0x4A00);
    int21::handle(&mut cpu);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.get_reg16(Register::AX), mcb::ERR_MCB_DESTROYED as u16);
    assert_eq!(cpu.get_reg16(Register::BX), 0x20);

    assert_eq!(chain(&mut cpu), before);
}

/// AH=4Ah answers with the resized block's segment in AX, which a program
/// may read as the call's plain result. 15x15 (Nikita) does: its loader
/// calls the resize with its segment already in AX, and jumps to what it
/// gets back. A kept AX of 4Axx holds no module, and the program goes
/// silent on the zeroed memory there.
#[test]
fn resize_answers_with_the_block_segment() {
    use iced_x86::Register;
    use rust_dos::cpu::{Cpu, CpuFlags};
    use rust_dos::interrupts::int21;

    let mut cpu = Cpu::new(PathBuf::from("."));
    let seg = mcb::alloc(&mut cpu.bus, 0x1234, 0x100).unwrap();

    cpu.set_es(seg);
    cpu.set_ax(0x4A00 | (seg & 0xFF));
    cpu.set_bx(0x50);
    cpu.set_cpu_flag(CpuFlags::CF, true);
    int21::handle(&mut cpu);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "the shrink should succeed");
    assert_eq!(cpu.get_reg16(Register::AX), seg);
}

/// MS-DOS's `$DEALLOC` checks only the arena signature, so freeing a
/// block that is already free succeeds and leaves the chain as it was.
/// A-10 Tank Killer's PS.EXE does it each time it starts.
#[test]
fn free_of_a_free_block_succeeds() {
    use iced_x86::Register;
    use rust_dos::cpu::{Cpu, CpuFlags};
    use rust_dos::interrupts::int21;

    let mut cpu = Cpu::new(PathBuf::from("."));
    let a = mcb::alloc(&mut cpu.bus, 0x1234, 0x100).unwrap();
    let b = mcb::alloc(&mut cpu.bus, 0x1234, 0x100).unwrap();
    mcb::free(&mut cpu.bus, a).unwrap();
    let chain = |cpu: &mut Cpu| {
        let chain = walk(&mut cpu.bus);
        chain
            .iter()
            .map(|(s, m)| (*s, m.owner, m.size))
            .collect::<Vec<_>>()
    };
    let before = chain(&mut cpu);

    // A free block before an allocated one, twice, then the last block
    // ('Z'), which is free.
    let tail = b + 0x100 + 1;
    assert!(mcb::read_mcb(&mut cpu.bus, tail - 1).is_free());
    for seg in [a, a, tail] {
        cpu.set_es(seg);
        cpu.set_ax(0x4900);
        cpu.set_cpu_flag(CpuFlags::CF, true);
        int21::handle(&mut cpu);
        assert!(!cpu.get_cpu_flag(CpuFlags::CF), "freeing free {seg:04X}");
        assert_eq!(cpu.get_reg16(Register::AX), 0);
        assert_eq!(chain(&mut cpu), before);
    }
}

#[test]
fn free_owned_by_releases_chain_blocks() {
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    let _a = mcb::alloc(&mut bus, 0x1234, 0x100).unwrap();
    let _b = mcb::alloc(&mut bus, 0x5678, 0x100).unwrap();
    let _c = mcb::alloc(&mut bus, 0x1234, 0x100).unwrap();

    mcb::free_owned_by(&mut bus, 0x1234);
    let chain = walk(&mut bus);
    // Owner 0x5678 still has its block; everything else coalesced into frees.
    let owned_by_1234 = chain.iter().filter(|(_, m)| m.owner == 0x1234).count();
    assert_eq!(owned_by_1234, 0);
    let owned_by_5678 = chain.iter().filter(|(_, m)| m.owner == 0x5678).count();
    assert_eq!(owned_by_5678, 1);
}

#[test]
fn allocation_strategies_pick_first_best_or_last_block() {
    use rust_dos::mcb::Fit;
    let mut bus = fresh_bus();
    mcb::init_empty(&mut bus);
    // Free holes of 0x80 and 0x20 paragraphs, then the rest of memory.
    let a = mcb::alloc(&mut bus, 0x1234, 0x80).unwrap();
    let _b = mcb::alloc(&mut bus, 0x1234, 0x10).unwrap();
    let c = mcb::alloc(&mut bus, 0x1234, 0x20).unwrap();
    let _d = mcb::alloc(&mut bus, 0x1234, 0x10).unwrap();
    mcb::free(&mut bus, a).unwrap();
    mcb::free(&mut bus, c).unwrap();

    assert_eq!(mcb::alloc_fit(&mut bus, 0x1234, 0x10, Fit::Best).unwrap(), c);
    assert_eq!(mcb::alloc_fit(&mut bus, 0x1234, 0x10, Fit::First).unwrap(), a);

    // A last fit comes from the top of conventional memory.
    let top = mcb::alloc_fit(&mut bus, 0x1234, 0x21D, Fit::Last).unwrap();
    assert_eq!(top + 0x21D, END_OF_CONVENTIONAL);
    let chain = walk(&mut bus);
    let (last_seg, last) = chain[chain.len() - 1];
    assert_eq!((last_seg + 1, last.signature, last.owner), (top, MCB_Z, 0x1234));
    let (_, below) = chain[chain.len() - 2];
    assert!(below.is_free());
    assert_eq!(Fit::from_strategy(2), Fit::Last);
    assert_eq!(Fit::from_strategy(0x80), Fit::First);
}
