use iced_x86::Register;
use rust_dos::cpu::{Cpu, CpuFlags, CpuState};
use rust_dos::interrupts::{int21, int2f, int33};
use rust_dos::mcb::{self, MCB_M, MCB_Z, walk};

/// The first MCB of a fresh machine: DOS's tables packed below it.
const FIRST_MCB_SEG: u16 = rust_dos::dos_data::HIGH.first_mcb;
use std::fs;
use std::path::PathBuf;

/// Fresh directory with the given files under target/.
fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_tsr").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

fn int21(cpu: &mut Cpu, ah: u8) {
    cpu.set_reg8(Register::AH, ah);
    int21::handle(cpu);
}

fn ivt(cpu: &Cpu, vector: usize) -> (u16, u16) {
    (cpu.bus.read_16(vector * 4 + 2), cpu.bus.read_16(vector * 4))
}

fn set_ivt(cpu: &mut Cpu, vector: usize, seg: u16, off: u16) {
    cpu.bus.write_16(vector * 4, off);
    cpu.bus.write_16(vector * 4 + 2, seg);
}

#[test]
fn list_of_lists_points_at_first_mcb_and_dpb() {
    let base = scratch("lol", &[]);
    let mut cpu = Cpu::new(base);
    int21(&mut cpu, 0x52);
    let lol = cpu.get_physical_addr(cpu.es(), cpu.bx());
    assert_eq!(cpu.bus.read_16(lol - 2), FIRST_MCB_SEG);

    // The first DPB is C:, the only drive mounted.
    let dpb = cpu.get_physical_addr(cpu.bus.read_16(lol + 2), cpu.bus.read_16(lol));
    assert_eq!(cpu.bus.read_8(dpb), 2);
    assert_eq!(cpu.bus.read_8(lol + 0x21), 26); // LASTDRIVE
    // In the first 64 KB, where Windows' DOSMGR requires DOS's data.
    assert!(lol < 0x10000);
    // Windows for Workgroups' VSHARE.386 puts its entry points in the 15
    // SHARE hooks after the List of Lists and sets the byte at 0303h of the
    // DOS data segment, where MS-DOS 5 and 6 have them. The rest stays.
    for i in 0..15 * 4 {
        cpu.bus.write_8(lol + 0x6A + i, 0xEE);
    }
    cpu.bus.write_8(cpu.es() as usize * 16 + 0x0303, 0xFF);

    // The driver chain from NUL: DOS's own devices, the disk driver among
    // them, to the end.
    let far = |cpu: &Cpu, at: usize| cpu.get_physical_addr(cpu.bus.read_16(at + 2), cpu.bus.read_16(at));
    let name = |cpu: &Cpu, at: usize| String::from_utf8((0..8).map(|i| cpu.bus.read_8(at + 0x0A + i)).collect()).unwrap();
    let mut names = Vec::new();
    let mut at = lol + 0x22;
    loop {
        if cpu.bus.read_16(at + 4) & 0x8000 == 0 {
            // A block device: the number of drives it serves.
            assert_eq!(cpu.bus.read_8(at + 0x0A), cpu.bus.read_8(lol + 0x20));
            names.push("(disks)".to_string());
        } else {
            names.push(name(&cpu, at).trim_end().to_string());
        }
        if cpu.bus.read_16(at) == 0xFFFF {
            break;
        }
        at = far(&cpu, at);
    }
    assert_eq!(names, ["NUL", "CON", "AUX", "PRN", "CLOCK$", "(disks)", "COM1", "LPT1"]);
    // The CLOCK$ and CON devices, the FCB table (one block), and C:'s
    // current directory structure.
    assert_eq!(name(&cpu, far(&cpu, lol + 0x08)), "CLOCK$  ");
    assert_eq!(name(&cpu, far(&cpu, lol + 0x0C)), "CON     ");
    let fcbs = far(&cpu, lol + 0x1A);
    assert_eq!((cpu.bus.read_16(fcbs), cpu.bus.read_16(fcbs + 4)), (0xFFFF, 4));
    let cds = far(&cpu, lol + 0x16) + 2 * 0x58;
    let path: Vec<u8> = (0..4).map(|i| cpu.bus.read_8(cds + i)).collect();
    assert_eq!(&path, b"C:\\\0");
    assert_eq!(cpu.bus.read_16(cds + 0x43), 0x4000);
    assert_eq!(far(&cpu, cds + 0x45), dpb);
    // DOSMGR's patch table, for DOS 5.
    cpu.set_ax(0x1607);
    cpu.set_bx(0x0015);
    cpu.set_cx(0x0000);
    int2f::handle(&mut cpu);
    let patches = cpu.get_physical_addr(cpu.es(), cpu.bx());
    assert_eq!(cpu.bus.read_16(patches), 0x0005);
    assert_eq!(cpu.bus.read_16(patches + 0x0C), (lol + 0x66 - cpu.es() as usize * 16) as u16, "UMB_HEAD");
}

#[test]
fn psp_functions_get_and_set_current_psp() {
    let base = scratch("psp", &[]);
    let mut cpu = Cpu::new(base);
    cpu.current_psp = 0x1234;
    for ah in [0x51, 0x62] {
        cpu.set_bx(0);
        int21(&mut cpu, ah);
        assert_eq!(cpu.bx(), 0x1234, "AH={:02X}", ah);
    }
    cpu.set_bx(0x2000);
    int21(&mut cpu, 0x50);
    assert_eq!(cpu.current_psp, 0x2000);
}

#[test]
fn release_from_keeps_resident_blocks_below() {
    let mut cpu = Cpu::new(scratch("release", &[]));
    let bus = &mut cpu.bus;
    mcb::init_empty(bus);
    let tsr = mcb::alloc(bus, 0x1000, 0x40).unwrap();
    let app = mcb::alloc(bus, 0x2000, 0x100).unwrap();
    let _data = mcb::alloc(bus, 0x2000, 0x10).unwrap();

    // Everything from the app's MCB up is freed; the TSR stays.
    let end = mcb::release_from(bus, app - 1).unwrap();
    assert_eq!(end, app - 1);
    let chain = walk(bus);
    assert_eq!(chain.len(), 2);
    assert_eq!(
        (chain[0].0, chain[0].1.owner, chain[0].1.signature),
        (tsr - 1, 0x1000, MCB_M)
    );
    assert!(chain[1].1.is_free() && chain[1].1.signature == MCB_Z);

    // Once the TSR freed itself the free memory starts at the first MCB.
    mcb::free(bus, tsr).unwrap();
    assert_eq!(mcb::release_from(bus, end), Some(FIRST_MCB_SEG));
    assert_eq!(walk(bus).len(), 1);
}

#[test]
fn tsr_started_from_shell_stays_resident() {
    // TSR.COM and APP.COM just loop; the test drives the DOS calls.
    let base = scratch(
        "resident",
        &[("TSR.COM", &[0xEB, 0xFE]), ("APP.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(base);
    cpu.load_shell();

    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    assert_eq!(tsr, FIRST_MCB_SEG + 1);
    cpu.bus.write_8(cpu.get_physical_addr(tsr, 0x1F0), 0x5A); // resident data
    set_ivt(&mut cpu, 0x08, tsr, 0x0180); // hooked into the TSR
    set_ivt(&mut cpu, 0x16, 0x8000, 0x0000); // hooked outside it
    // DOS leaves its own memory as it is (fixtures/probe-dos-load-memory).
    cpu.bus.write_8(0x600, 0x5A);

    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    assert_eq!(cpu.state, CpuState::RebootShell);
    assert_eq!(cpu.resident_end, tsr + 0x20);
    cpu.load_shell();
    assert_eq!(cpu.bus.read_8(0x600), 0x5A);

    assert_eq!(ivt(&cpu, 0x08), (tsr, 0x0180));
    assert_eq!(ivt(&cpu, 0x16).0, 0xF000);
    let chain = walk(&mut cpu.bus);
    assert_eq!((chain[0].1.owner, chain[0].1.size), (tsr, 0x20));
    assert!(chain[1].1.is_free() && chain[1].1.is_last());

    // The next program loads above the TSR and leaves it intact.
    assert!(cpu.load_executable("APP.COM", None));
    assert_eq!(cpu.current_psp, tsr + 0x21);
    assert_eq!(cpu.cs(), tsr + 0x21);
    assert_eq!(cpu.bus.read_8(cpu.get_physical_addr(tsr, 0x1F0)), 0x5A);
    assert_eq!(ivt(&cpu, 0x08), (tsr, 0x0180));

    // It exits: memory above the TSR is free again.
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x4C);
    cpu.load_shell();
    assert_eq!(cpu.transient_segment(), tsr + 0x21);
    assert_eq!(walk(&mut cpu.bus).len(), 2);
}

#[test]
fn a_vector_a_tsr_points_at_a_service_entry_survives_the_shell() {
    // Rob Northen's CDPATCH hooks INT 21h and moves DOS's entry to INT 6Fh
    // to chain to it. That entry is in the BIOS ROM, outside the TSR, and
    // must stay through the shell and the next program.
    let base = scratch(
        "chained",
        &[("TSR.COM", &[0xEB, 0xFE]), ("APP.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    let dos = ivt(&cpu, 0x21);
    let iret = ivt(&cpu, 0x6F);
    assert_ne!(dos, iret);

    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    set_ivt(&mut cpu, 0x6F, dos.0, dos.1);
    set_ivt(&mut cpu, 0x21, tsr, 0x0180);
    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    cpu.load_shell();
    assert_eq!(ivt(&cpu, 0x21), (tsr, 0x0180));
    assert_eq!(ivt(&cpu, 0x6F), dos);

    // A program that ends with a vector into its own memory has it put
    // back, since the shell takes that memory back. One pointed at the
    // BIOS's ROM stays as the program left it, as in DOS: here INT 05h
    // pointed at the video BIOS's entry.
    assert!(cpu.load_executable("APP.COM", None));
    assert_eq!(ivt(&cpu, 0x6F), dos);
    let app = cpu.current_psp;
    let timer = ivt(&cpu, 0x1C);
    let video = ivt(&cpu, 0x10);
    assert_ne!(ivt(&cpu, 0x05), video);
    set_ivt(&mut cpu, 0x05, video.0, video.1);
    set_ivt(&mut cpu, 0x1C, app, 0x0100);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x4C);
    cpu.load_shell();
    assert_eq!((ivt(&cpu, 0x05), ivt(&cpu, 0x1C)), (video, timer));
    assert_eq!(ivt(&cpu, 0x6F), dos);
}

#[test]
fn a_vector_a_tsr_points_at_doss_low_handlers_survives_the_shell() {
    // DOS's INT 00h handler, its IRET for INT 01h and the mouse driver's
    // INT 33h handler are in low memory that the shell never takes back. A
    // resident program that moves one to another vector, to chain to it
    // from its own hook, still finds it there, as CDPATCH does DOS's
    // INT 21h entry.
    let base = scratch(
        "chained_low",
        &[("TSR.COM", &[0xEB, 0xFE]), ("APP.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    let handlers = [0x00, 0x01, 0x33].map(|vector| ivt(&cpu, vector));
    let moved = [0x60, 0x61, 0x62];

    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    for (vector, (segment, offset)) in moved.into_iter().zip(handlers) {
        assert_eq!(ivt(&cpu, vector), (0, 0));
        set_ivt(&mut cpu, vector, segment, offset);
    }
    set_ivt(&mut cpu, 0x00, tsr, 0x0180);
    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    cpu.load_shell();
    assert_eq!(ivt(&cpu, 0x00), (tsr, 0x0180));
    assert_eq!(moved.map(|vector| ivt(&cpu, vector)), handlers);

    // The next program's start leaves them too.
    assert!(cpu.load_executable("APP.COM", None));
    assert_eq!(moved.map(|vector| ivt(&cpu, vector)), handlers);
}

#[test]
fn tsr_started_from_shell_gives_up_its_ctrl_break_and_critical_error_handlers() {
    // DOS sets INT 22h, 23h and 24h from the PSP for a process that stays
    // resident too, so handlers it pointed into its own memory go: a TSR
    // hooks them through its PSP (0Ah, 0Eh, 12h), not the vectors.
    let base = scratch("resident_vectors", &[("TSR.COM", &[0xEB, 0xFE])]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    let before = [ivt(&cpu, 0x23), ivt(&cpu, 0x24)];
    set_ivt(&mut cpu, 0x23, tsr, 0x0180);
    set_ivt(&mut cpu, 0x24, tsr, 0x0190);

    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    cpu.load_shell();
    assert_eq!([ivt(&cpu, 0x23), ivt(&cpu, 0x24)], before);
}

#[test]
fn int_27h_keeps_dx_bytes_resident() {
    // MOV DX,0201h ; INT 27h ; MOV AH,4Ch ; INT 21h, as Microsoft's
    // MOUSE.COM 6.24 stays resident: the bytes up to DX, in paragraphs.
    let base = scratch("int27", &[("TSR.COM", &[0xBA, 0x01, 0x02, 0xCD, 0x27, 0xB4, 0x4C, 0xCD, 0x21])]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    for _ in 0..10 {
        if cpu.state == CpuState::RebootShell {
            break;
        }
        cpu.step();
    }
    assert_eq!(cpu.state, CpuState::RebootShell);
    assert_eq!(cpu.resident_end, tsr + 0x21);
    assert_eq!(cpu.errorlevel, 0);
    cpu.load_shell();
    let chain = walk(&mut cpu.bus);
    assert_eq!((chain[0].1.owner, chain[0].1.size), (tsr, 0x21));
}

#[test]
fn mouse_handler_is_far_called_and_registers_survive() {
    let mut cpu = Cpu::new(scratch("mouse", &[]));
    // Handler at 2000:0000 stores AX, CX, DX, clobbers AX and returns with RETF.
    let handler = [
        0x2E, 0xA3, 0x00, 0x01, // mov cs:[0100],ax
        0x2E, 0x89, 0x0E, 0x02, 0x01, // mov cs:[0102],cx
        0x2E, 0x89, 0x16, 0x04, 0x01, // mov cs:[0104],dx
        0xB8, 0x34, 0x12, // mov ax,1234h
        0xCB, // retf
    ];
    for (i, b) in handler.iter().enumerate() {
        cpu.bus.write_8(0x20000 + i, *b);
    }
    cpu.set_ax(0x000C);
    cpu.set_cx(0x0001); // motion
    cpu.set_es(0x2000);
    cpu.set_dx(0x0000);
    int33::handle(&mut cpu);

    // Interrupted code at 3000:0010 with its own registers.
    cpu.set_cs(0x3000);
    cpu.set_ip(0x0010);
    cpu.set_ss(0x4000);
    cpu.set_sp(0x0100);
    cpu.set_ax(0xAAAA);
    cpu.set_cx(0xCCCC);
    cpu.set_dx(0xDDDD);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    cpu.set_cpu_flag(CpuFlags::CF, true);
    cpu.bus.mouse.set_position(100, 50);

    assert!(rust_dos::mouse::deliver_callback(&mut cpu));
    // Not re-entered while the handler runs.
    cpu.bus.mouse.set_position(120, 60);
    assert!(!rust_dos::mouse::deliver_callback(&mut cpu));

    for _ in 0..100 {
        if cpu.cs() == 0x3000 {
            break;
        }
        cpu.step();
    }
    assert_eq!(
        (cpu.cs(), cpu.ip(), cpu.ss(), cpu.sp()),
        (0x3000, 0x0010, 0x4000, 0x0100)
    );
    assert_eq!((cpu.ax(), cpu.cx(), cpu.dx()), (0xAAAA, 0xCCCC, 0xDDDD));
    assert!(cpu.get_cpu_flag(CpuFlags::IF) && cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.bus.read_16(0x20100), 0x0001);
    assert_eq!(
        (cpu.bus.read_16(0x20102), cpu.bus.read_16(0x20104)),
        (100, 50)
    );

    // Done, so the pending motion is delivered now.
    assert!(rust_dos::mouse::deliver_callback(&mut cpu));
}

#[test]
fn tsr_loaded_by_a_program_gives_back_the_rest_of_its_memory() {
    // A game loading its sound driver: PARENT shrinks itself and EXECs
    // DRIVER, which stays resident with 20h paragraphs.
    let base = scratch(
        "child_tsr",
        &[("PARENT.COM", &[0xEB, 0xFE]), ("DRIVER.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("PARENT.COM", None));
    let parent = cpu.current_psp;
    let parent_base = parent as usize * 16;
    cpu.set_es(parent);
    cpu.set_bx(0x1000);
    int21(&mut cpu, 0x4A);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));

    cpu.bus.load_bytes(parent_base + 0x200, b"DRIVER.COM\0");
    cpu.bus.load_bytes(parent_base + 0x210, &[0x00, 0x0D]);
    cpu.bus.load_bytes(parent_base + 0x220, &[0; 14]);
    cpu.bus.write_16(parent_base + 0x222, 0x210);
    cpu.bus.write_16(parent_base + 0x224, parent);
    cpu.set_ds(parent);
    cpu.set_dx(0x200);
    cpu.set_es(parent);
    cpu.set_bx(0x220);
    // As the INT 21h leaves it, with its frame on the stack: DOS goes back
    // to the parent through that, and it is inside the parent's block.
    cpu.set_sp(cpu.sp() - 6);
    cpu.set_ax(0x4B00);
    int21::handle(&mut cpu);
    let driver = cpu.current_psp;
    assert_ne!(driver, parent);

    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    assert_eq!(cpu.current_psp, parent);
    let block = walk(&mut cpu.bus).into_iter().find(|(seg, _)| seg + 1 == driver).unwrap().1;
    assert_eq!(block.size, 0x20);

    // The parent can allocate what the driver didn't keep.
    cpu.set_bx(0x1000);
    int21(&mut cpu, 0x48);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "allocation failed, max free {:04X}", cpu.bx());

    // The parent ends, and the driver stays: its memory isn't given to the
    // next program, and what it hooked is still its own. What the parent
    // hooked itself is put back, rust-dos's own choice
    // (`bios::restore_ivt`).
    let unhooked = ivt(&cpu, 0x81);
    set_ivt(&mut cpu, 0x80, driver, 0x0180);
    set_ivt(&mut cpu, 0x81, parent, 0x0180);
    int21(&mut cpu, 0x4C);
    cpu.load_shell();
    assert_eq!(ivt(&cpu, 0x80), (driver, 0x0180));
    assert_eq!(ivt(&cpu, 0x81), unhooked);
    let chain = walk(&mut cpu.bus);
    assert!(chain[0].1.is_free(), "the parent's memory is free");
    let environment = cpu.bus.read_16(driver as usize * 16 + 0x2C);
    let kept: Vec<u16> = chain
        .iter()
        .filter(|(_, m)| m.owner == driver)
        .map(|(seg, _)| seg + 1)
        .collect();
    assert_eq!(kept, [environment, driver], "it didn't free its environment");
    assert_eq!(cpu.transient_segment(), driver + 0x21);

    // What the next program allocates goes into the free memory below the
    // driver. When the program is stopped, it is free again, and no vector
    // leads there.
    assert!(cpu.load_executable("PARENT.COM", None));
    cpu.set_bx(0x10);
    int21(&mut cpu, 0x48);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    let block = cpu.ax();
    assert!(block < driver, "below the driver");
    set_ivt(&mut cpu, 0x81, block, 0);
    cpu.close_program();
    cpu.load_shell();
    assert_eq!(walk(&mut cpu.bus), chain);
    assert_eq!(ivt(&cpu, 0x81), unhooked);
}

#[test]
fn a_program_that_ends_as_a_psp_it_made_leaves_its_memory_in_use() {
    // A program that moves itself: a PSP elsewhere (AH=26h), made current
    // (AH=50h), that ends with AH=4Ch. Its terminate address is the
    // shell's, so the program ends with it. The program's own
    // memory stays in use (fixtures/probe-dos-resident-child, "made PSP").
    let mut cpu = Cpu::new(scratch("made_psp_ends", &[("APP.COM", &[0xEB, 0xFE])]));
    cpu.load_shell();
    assert!(cpu.load_executable("APP.COM", None));
    let app = cpu.current_psp;
    cpu.set_es(app);
    cpu.set_bx(0x1000);
    int21(&mut cpu, 0x4A);
    cpu.set_bx(0x100);
    int21(&mut cpu, 0x48);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    let made = cpu.ax();
    cpu.set_dx(made);
    int21(&mut cpu, 0x26);
    cpu.set_bx(made);
    int21(&mut cpu, 0x50);
    assert_eq!(cpu.current_psp, made);

    int21(&mut cpu, 0x4C);
    assert_eq!(cpu.state, CpuState::RebootShell);
    cpu.load_shell();
    let kept: Vec<(u16, u16)> = walk(&mut cpu.bus)
        .iter()
        .filter(|(_, m)| m.owner == app)
        .map(|(seg, m)| (seg + 1, m.size))
        .collect();
    assert_eq!(kept, [(app, 0x1000), (made, 0x100)]);
    assert_eq!(cpu.transient_segment(), made + 0x101);
}

#[test]
fn a_program_started_from_the_shell_frees_its_environment() {
    // A TSR frees its environment (ES = PSP:[2Ch]) before it stays
    // resident, as Rob Northen's CDPATCH does; DOS lets it.
    let base = scratch(
        "free_environment",
        &[("TSR.COM", &[0xEB, 0xFE]), ("APP.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("TSR.COM", None));
    let tsr = cpu.current_psp;
    let environment = cpu.bus.read_16(cpu.get_physical_addr(tsr, 0x2C));
    let block = |cpu: &mut Cpu| {
        (0..0x40)
            .map(|i| cpu.bus.read_8(environment as usize * 16 + i))
            .collect::<Vec<u8>>()
    };
    let before = block(&mut cpu);
    cpu.set_reg16(Register::ES, environment);
    int21(&mut cpu, 0x49);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    // Its MCB is free, as DOS leaves a freed block.
    assert!(mcb::read_mcb(&mut cpu.bus, environment - 1).is_free());

    // A segment that is no block of its fails as before.
    cpu.set_reg16(Register::ES, environment + 1);
    int21(&mut cpu, 0x49);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.ax(), 9);

    cpu.set_dx(0x20);
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x31);
    cpu.load_shell();
    assert_eq!(walk(&mut cpu.bus)[0].1.owner, tsr);
    // The next program gets the environment area again.
    assert!(cpu.load_executable("APP.COM", None));
    let app = cpu.current_psp;
    assert_eq!(
        cpu.bus.read_16(cpu.get_physical_addr(app, 0x2C)),
        environment
    );
    assert_eq!(block(&mut cpu)[..8], before[..8]);
}

#[test]
fn a_program_started_from_the_shell_owns_its_environment_block() {
    // The paragraph before PSP:[2Ch] is the environment's MCB, owned by
    // the program and as large as the block, as MS-DOS's EXEC allocates
    // it, and the chain goes on from it to the program's own block. The
    // BASIC runtime of Z's installer checks the owner before it reads
    // COMSPEC, and finds no variable without it.
    let base = scratch(
        "environment_mcb",
        &[("ONE.COM", &[0xEB, 0xFE]), ("TWO.COM", &[0xEB, 0xFE])],
    );
    for high in [true, false] {
        let mut cpu = Cpu::new(base.clone());
        cpu.load_shell();
        cpu.set_dos_high(high).unwrap();
        for program in ["ONE.COM", "TWO.COM"] {
            assert!(cpu.load_executable(program, None));
            let psp = cpu.current_psp;
            let environment = cpu.bus.read_16(cpu.get_physical_addr(psp, 0x2C));
            let header = mcb::read_mcb(&mut cpu.bus, environment - 1);
            assert_eq!(header.signature, MCB_M, "{program}, dos_high={high}");
            assert_eq!(header.owner, psp, "{program}, dos_high={high}");
            let bytes = environment_bytes(&mut cpu, environment);
            assert_eq!(
                header.size as usize,
                bytes.div_ceil(16),
                "{program}, dos_high={high}"
            );
            assert!(
                reaches(&mut cpu, environment - 1, psp - 1),
                "{program}, dos_high={high}"
            );
            assert!(mcb::read_name(&mut cpu.bus, environment - 1).is_empty());
            cpu.load_shell();
        }
    }
}

#[test]
fn resizing_the_shell_environment_keeps_the_chain() {
    // Loaded high, the program leaves the first block of conventional
    // memory free, and the environment area ends at it. The area is not
    // in the chain, so AH=4Ah on the environment must neither take that
    // block (growing) nor merge a freed tail into it (shrinking).
    let base = scratch("resize_environment", &[("ONE.COM", &[0xEB, 0xFE])]);
    let mut cpu = Cpu::new(base);
    cpu.set_upper_memory(false, true).unwrap();
    cpu.load_shell();
    assert!(cpu.load_executable_high("ONE.COM"));
    let psp = cpu.current_psp;
    assert!(psp >= mcb::UMB_START);
    let environment = cpu.bus.read_16(cpu.get_physical_addr(psp, 0x2C));
    let before = walk(&mut cpu.bus);
    assert!(before[0].1.is_free());
    let size = mcb::read_mcb(&mut cpu.bus, environment - 1).size;

    cpu.set_reg16(Register::ES, environment);
    cpu.set_bx(size + 0x100);
    int21(&mut cpu, 0x4A);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!((cpu.ax(), cpu.bx()), (8, size));
    assert_eq!(walk(&mut cpu.bus), before);

    cpu.set_reg16(Register::ES, environment);
    cpu.set_bx(1);
    int21(&mut cpu, 0x4A);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(walk(&mut cpu.bus), before);
    let header = mcb::read_mcb(&mut cpu.bus, environment - 1);
    assert_eq!((header.owner, header.size), (psp, 1));
    // The freed tail is a free block that the chain from the environment
    // goes through to the first MCB.
    assert!(mcb::read_mcb(&mut cpu.bus, environment + 1).is_free());
    assert!(reaches(&mut cpu, environment - 1, FIRST_MCB_SEG));
}

/// The bytes of the environment block at `segment`: the variables, the
/// word count and the program's path with its NUL.
fn environment_bytes(cpu: &mut Cpu, segment: u16) -> usize {
    let at = |cpu: &mut Cpu, i: usize| cpu.bus.read_8(segment as usize * 16 + i);
    let mut i = 0;
    while at(cpu, i) != 0 || at(cpu, i + 1) != 0 {
        i += 1;
    }
    i += 4;
    while at(cpu, i) != 0 {
        i += 1;
    }
    i + 1
}

/// Whether the MCBs from `from` on, read by their sizes, come to `to`.
fn reaches(cpu: &mut Cpu, from: u16, to: u16) -> bool {
    let mut seg = from;
    for _ in 0..8 {
        if seg == to {
            return true;
        }
        let header = mcb::read_mcb(&mut cpu.bus, seg);
        if header.signature != MCB_M || seg > to {
            return false;
        }
        seg += header.size + 1;
    }
    false
}
