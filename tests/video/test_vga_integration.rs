use rust_dos::cpu::{Cpu, CpuState};
use rust_dos::memfs::MemFs;
use rust_dos::video::{self, Frame, VideoMode};
use std::path::PathBuf;

#[test]
fn a_dos_executable_enters_mode_13h_and_writes_the_last_pixel() {
    // A one-page MZ executable with a two-paragraph header, no
    // relocations and a stack at offset 100h in the code segment.
    let code = [
        0xB8, 0x13, 0x00, // MOV AX,0013h
        0xCD, 0x10, // INT 10h
        0xB8, 0x00, 0xA0, // MOV AX,A000h
        0x8E, 0xC0, // MOV ES,AX
        0x26, 0xC6, 0x06, 0xFF, 0xF9, 0x2A, // MOV BYTE PTR ES:[F9FFh],2Ah
        0xEB, 0xFE, // JMP $
    ];
    let mut exe = vec![0; 32];
    exe[..2].copy_from_slice(b"MZ");
    exe[2..4].copy_from_slice(&(32 + code.len() as u16).to_le_bytes());
    exe[4] = 1;
    exe[8] = 2;
    exe[10] = 0x10;
    exe[12..14].copy_from_slice(&u16::MAX.to_le_bytes());
    exe[16..18].copy_from_slice(&0x100u16.to_le_bytes());
    exe.extend_from_slice(&code);

    let mut cpu = Cpu::new(PathBuf::from("."));
    let mut files = MemFs::new();
    files.insert("TEST13.EXE", exe);
    cpu.bus.disk.mount_memory(24, files, "VIDEO").unwrap();
    assert!(cpu.load_executable("Y:\\TEST13.EXE", None));
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25);

    // Allow the interrupt to pass through the BIOS and return to the
    // guest. The budget counts CPU steps, independent of host speed.
    let last = 0xA0000 + 320 * 200 - 1;
    for step in 1..=1000 {
        cpu.step();
        assert_eq!(cpu.state, CpuState::Running, "guest stopped at step {step}");
        if cpu.bus.video_mode == VideoMode::Graphics320x200 && cpu.bus.read_8(last) == 0x2A {
            assert_eq!(cpu.bus.read_8(last - 1), 0);
            let mut frame = Frame::new(640, 400);
            video::render_screen(&mut frame, &cpu.bus);
            // DAC entry 2Ah is (63, 31, 0) in six-bit channels.
            let (r, g, b) = (252, 124, 0);
            for y in [398, 399] {
                let at = (y * 640 + 637) * 4;
                assert_eq!(&frame.rgba[at..at + 4], &[0, 0, 0, 255], "row {y}");
                assert_eq!(
                    &frame.rgba[at + 4..at + 12],
                    &[r, g, b, 255, r, g, b, 255],
                    "row {y}"
                );
            }
            return;
        }
    }
    panic!(
        "guest at {:04X}:{:04X}, mode {:?}, last pixel {:02X}",
        cpu.cs(),
        cpu.ip(),
        cpu.bus.video_mode,
        cpu.bus.read_8(last)
    );
}
