use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic, OpKind};
use rust_dos::cpu::{Cpu, SHELL_SEGMENT, SHELL_STACK};
use rust_dos::disk::MountOptions;
use rust_dos::interrupts::handle_hle;
use rust_dos::shell::{SHELL_COMMAND_BOP, get_shell_code};
use std::fs;
use std::path::PathBuf;

const SHELL_BASE: u64 = 0x100;

fn scratch(name: &str, dirs: &[&str]) -> PathBuf {
    let base = PathBuf::from("target/test_shell").join(name);
    let _ = fs::remove_dir_all(&base);
    for d in dirs {
        fs::create_dir_all(base.join(d)).unwrap();
    }
    base
}

/// Decode the shell code at 0000:0100, treating each `FE 38 xx` trap and
/// `FE 39 xx` service as a 3-byte instruction. Returns (offset,
/// instruction) pairs; traps are None.
fn decode_shell() -> Vec<(u64, Option<Instruction>)> {
    let code = get_shell_code();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < code.len() {
        let ip = SHELL_BASE + pos as u64;
        if code[pos] == 0xFE && matches!(code.get(pos + 1), Some(&0x38) | Some(&0x39)) {
            out.push((ip, None));
            pos += 3;
            continue;
        }
        let mut decoder = Decoder::with_ip(16, &code[pos..], ip, DecoderOptions::NONE);
        let instr = decoder.decode();
        assert!(!instr.is_invalid(), "invalid instruction at {:04X}", ip);
        pos += instr.len();
        out.push((ip, Some(instr)));
    }
    out
}

#[test]
fn shell_code_branches_land_on_instructions() {
    let decoded = decode_shell();
    let starts: Vec<u64> = decoded.iter().map(|(ip, _)| *ip).collect();

    for (ip, instr) in &decoded {
        let Some(instr) = instr else { continue };
        if matches!(
            instr.flow_control(),
            FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
        ) {
            let target = instr.near_branch_target();
            assert!(
                starts.contains(&target),
                "branch at {:04X} targets {:04X}, not an instruction start",
                ip,
                target
            );
        }
    }

    // The command trap returns to a JMP PROMPT_START.
    let labels = rust_dos::shell::labels();
    let at = |ip: u16| decoded.iter().position(|(i, _)| *i == ip as u64).expect("an instruction starts there");
    let (_, jmp) = &decoded[at(labels.after_trap)];
    let jmp = jmp.as_ref().unwrap();
    assert_eq!(jmp.mnemonic(), Mnemonic::Jmp);
    assert_eq!(jmp.near_branch_target(), labels.prompt_start as u64);
    let (trap_ip, trap) = &decoded[at(labels.after_trap) - 1];
    assert!(trap.is_none());
    assert_eq!(get_shell_code()[(*trap_ip - SHELL_BASE) as usize + 2], SHELL_COMMAND_BOP);
    assert!(decoded[at(labels.prompt_start)].1.is_none(), "the prompt is the emulator's");
    assert!(decoded[at(labels.key_ready)].1.is_none(), "the key goes to the emulator");
    at(labels.shell_wait);
    at(labels.key_read);

    // The return address pushed for the trap is that JMP.
    let mov_ax = decoded
        .iter()
        .filter_map(|(_, i)| i.as_ref())
        .find(|i| {
            i.mnemonic() == Mnemonic::Mov
                && i.op0_register() == iced_x86::Register::AX
                && i.op1_kind() == OpKind::Immediate16
        })
        .expect("MOV AX, imm16");
    assert_eq!(mov_ax.immediate16(), labels.after_trap);

    // Code must stay clear of the input buffer at 0x200.
    assert!(SHELL_BASE + (get_shell_code().len() as u64) <= 0x200);
}

fn screen_text(cpu: &Cpu) -> String {
    cpu.bus
        .vga
        .vram_text
        .iter()
        .step_by(2)
        .take(80 * 25)
        .map(|&b| if b == 0 { ' ' } else { b as char })
        .collect()
}

fn type_keys(cpu: &mut Cpu, text: &str) {
    for b in text.bytes() {
        cpu.bus.keyboard_buffer.push_back(b as u16);
    }
}

/// Step the shell until it hands over a command (or give up).
fn run_until_command(cpu: &mut Cpu) -> Option<String> {
    for _ in 0..200_000 {
        cpu.step();
        if cpu.pending_command.is_some() {
            return cpu.pending_command.take();
        }
    }
    None
}

#[test]
fn shell_trap_returns_to_the_prompt_loop() {
    let base = scratch("trap", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "ver\r");

    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    // The trap popped the frame the shell pushed: back at the JMP with the
    // stack balanced, not sliding through the IVT from 0000:0000.
    // Right after the trap.
    let code = get_shell_code();
    let trap = code.windows(3).position(|w| w == [0xFE, 0x38, SHELL_COMMAND_BOP]).unwrap();
    let jmp_ip = (SHELL_BASE as usize + trap + 3) as u16;
    assert_eq!((cpu.cs(), cpu.ip(), cpu.sp()), (SHELL_SEGMENT, jmp_ip, SHELL_STACK));

    // Next command comes through the same loop, prompt reprinted.
    type_keys(&mut cpu, "dir\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir"));
    assert_eq!(screen_text(&cpu).matches("C:\\>").count(), 2);
}

#[test]
fn prompt_shows_the_current_drive() {
    let base = scratch("prompt", &["c", "d/GAMES"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    cpu.bus.disk.set_current_drive(3);
    assert!(cpu.bus.disk.set_current_directory("GAMES"));
    cpu.load_shell();
    type_keys(&mut cpu, "x\r");
    run_until_command(&mut cpu);
    assert!(
        screen_text(&cpu).starts_with("D:\\GAMES>x"),
        "screen: {:?}",
        &screen_text(&cpu)[..20]
    );
    assert_eq!(rust_dos::shell::prompt_string(&cpu.bus.disk), "D:\\GAMES>");
}

#[test]
fn only_the_private_trap_queues_commands() {
    let base = scratch("vectors", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    let text = b"hello\0";
    for (i, &b) in text.iter().enumerate() {
        cpu.bus.write_8(0x20000 + i, b);
    }
    cpu.set_ds(0x2000);
    cpu.set_dx(0);

    // A program's INT 2Fh (here Windows' install check) must not run as a
    // command or eat typed keys.
    cpu.bus.keyboard_buffer.push_back(b'k' as u16);
    cpu.set_ax(0x1600);
    handle_hle(&mut cpu, 0x2F);
    assert!(cpu.pending_command.is_none());
    assert_eq!(cpu.ax(), 0x1600);
    assert_eq!(cpu.bus.keyboard_buffer.len(), 1);

    handle_hle(&mut cpu, SHELL_COMMAND_BOP);
    assert_eq!(cpu.pending_command.as_deref(), Some("hello"));
}

#[test]
fn a_mode_set_at_the_prompt_leaves_the_shell_alone() {
    // The BIOS points INT 43h at the graphics font on every mode set, as a
    // change of video card at the prompt makes one. The shell's code is
    // clear of the vector table, so the prompt carries on below.
    let base = scratch("mode_set", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    rust_dos::interrupts::int10::set_mode(&mut cpu, 0x83);
    let code = get_shell_code();
    let at = SHELL_SEGMENT as usize * 16 + 0x100;
    assert_eq!((0..code.len()).map(|i| cpu.bus.read_8(at + i)).collect::<Vec<_>>(), code);

    type_keys(&mut cpu, "ver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    type_keys(&mut cpu, "dir\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir"));
    let text = screen_text(&cpu);
    assert_eq!(text.matches("C:\\>").count(), 2, "{}", text);
    // The second prompt is on the next row, not over the first.
    assert_eq!(&text[..7], "C:\\>ver");
    assert_eq!(&text[80..87], "C:\\>dir");
}

#[test]
fn a_program_ending_mid_batch_leaves_its_mode_to_the_next_command() {
    // 688 Attack Sub: TITLE.EXE sets the chosen mode (13h for VGA) and
    // exits with it as its exit code; 688.BAT runs GAME next, which
    // never sets a mode and draws to A000h as it finds it. DOS keeps
    // the mode a program ended in, so the shell's return must leave it
    // while batch lines remain, and only the prompt resets it.
    let base = scratch("mode_inherit", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    cpu.batch.append_lines(["GAME 4", "EXIT"]);
    rust_dos::interrupts::int10::set_mode(&mut cpu, 0x13);
    assert_eq!(cpu.bus.video_mode, rust_dos::video::VideoMode::Graphics320x200);
    assert_eq!(cpu.bus.read_8(0x0449), 0x13);

    cpu.load_shell();
    assert_eq!(
        cpu.bus.video_mode,
        rust_dos::video::VideoMode::Graphics320x200,
        "the batch file's next command inherits the mode"
    );
    assert_eq!(cpu.bus.read_8(0x0449), 0x13);

    // With the batch file over, the prompt is shown in text mode again.
    cpu.batch.clear();
    rust_dos::shell::prompt(&mut cpu);
    assert_eq!(cpu.bus.video_mode, rust_dos::video::VideoMode::Text80x25Color);
    assert_eq!(cpu.bus.read_8(0x0449), 0x03);
}

#[test]
fn another_video_card_keeps_the_prompt_where_it_was() {
    use rust_dos::video::adapter::{Adapter, VideoSetup};
    let base = scratch("switch", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "ver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    let before = (cpu.bus.read_8(0x0450), cpu.bus.read_8(0x0451));
    assert_eq!(before.1, 1);
    for adapter in [Adapter::Ega, Adapter::Cga, Adapter::Hercules, Adapter::Svga] {
        rust_dos::video::bios::switch(&mut cpu, VideoSetup { adapter, ..Default::default() });
        assert_eq!((cpu.bus.read_8(0x0450), cpu.bus.read_8(0x0451)), before, "{:?}", adapter);
        assert_eq!(&screen_text(&cpu)[..7], "C:\\>ver", "{:?}: the screen stays", adapter);
    }
}

/// An extended key: AL 0, AH its scan code (48h Up, 50h Down, 4Bh Left).
fn extended_key(cpu: &mut Cpu, scan: u8) {
    cpu.bus.keyboard_buffer.push_back((scan as u16) << 8);
}

const UP: u8 = 0x48;
const DOWN: u8 = 0x50;

#[test]
fn up_and_down_step_through_the_command_history() {
    let base = scratch("history", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Nothing yet: Up does nothing.
    extended_key(&mut cpu, UP);
    type_keys(&mut cpu, "echo one\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo one"));
    type_keys(&mut cpu, "echo two\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo two"));

    // Up: the last line, on the screen and entered.
    extended_key(&mut cpu, UP);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo two"));
    assert!(screen_text(&cpu).contains("C:\\>echo two"), "{}", screen_text(&cpu));
    // The same line again isn't kept twice: Up, Up is the first line, and
    // Down from there the second.
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, DOWN);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo two"));
    assert_eq!(cpu.shell_history.entries(), ["echo one", "echo two"]);

    // Down past the newest line: an empty one to type in.
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, DOWN);
    type_keys(&mut cpu, "ver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));

    // A recalled line can be changed before it is entered.
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, UP);
    type_keys(&mut cpu, "\x08\x08\x08six\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo six"));
    // What was there is gone from the screen: "echo six", then the shorter
    // "ver" over it.
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, UP);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    let text = screen_text(&cpu);
    let last = text
        .as_bytes()
        .chunks(80)
        .map(|r| String::from_utf8_lossy(r).trim_end().to_string())
        .rfind(|r| r.starts_with("C:\\>ver"));
    assert_eq!(last.as_deref(), Some("C:\\>ver"), "{}", text);
}

#[test]
fn other_extended_keys_leave_the_line_alone() {
    let base = scratch("extended", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Left and F1 used to end the line at a NUL.
    type_keys(&mut cpu, "ab");
    extended_key(&mut cpu, 0x4B);
    extended_key(&mut cpu, 0x3B);
    // A grey arrow's E0h.
    cpu.bus.keyboard_buffer.push_back(0x4DE0);
    type_keys(&mut cpu, "c\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("abc"));
}

#[test]
fn esc_blanks_the_line() {
    let base = scratch("esc", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Esc used to be typed as a left arrow.
    type_keys(&mut cpu, "dir\x1bver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    let text = screen_text(&cpu);
    assert_eq!(text.trim_end(), "C:\\>ver", "{}", text);
}

#[test]
fn control_keys_are_not_typed() {
    let base = scratch("control", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Tab and Ctrl+A used to show as a circle and a face.
    type_keys(&mut cpu, "q\tb\x01c\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("qbc"));
    let text = screen_text(&cpu);
    assert_eq!(text.trim_end(), "C:\\>qbc", "{}", text);
}

const SHIFT_TAB: u8 = 0x0F;

/// The last row of the screen that begins with `prefix`, without the
/// blanks after it.
fn last_row_with(cpu: &Cpu, prefix: &str) -> Option<String> {
    let text = screen_text(cpu);
    text.as_bytes()
        .chunks(80)
        .map(|r| String::from_utf8_lossy(r).trim_end().to_string())
        .rfind(|r| r.starts_with(prefix))
}

#[test]
fn tab_completes_file_and_directory_names() {
    let base = scratch("tab", &["c/GAMES", "c/GRAPHICS"]);
    fs::write(base.join("c/GO.EXE"), b"").unwrap();
    fs::write(base.join("c/GAMES/DOOM.EXE"), b"").unwrap();
    fs::write(base.join("c/GAMES/DOOM.WAD"), b"").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();

    // The programs here, the built-ins, then the others by name, and
    // round again.
    for (tabs, line) in [
        (1, "GO.EXE"),
        (2, "GOTO"),
        (3, "GAMES"),
        (4, "GRAPHICS"),
        (5, "GO.EXE"),
    ] {
        type_keys(&mut cpu, "g");
        type_keys(&mut cpu, &"\t".repeat(tabs));
        type_keys(&mut cpu, "\r");
        assert_eq!(run_until_command(&mut cpu).as_deref(), Some(line), "{} tabs", tabs);
    }
    // A shorter name leaves nothing of the longer one on the screen.
    assert_eq!(last_row_with(&cpu, "C:\\>GA").as_deref(), Some("C:\\>GAMES"));

    // Shift+Tab goes backwards, from the last.
    type_keys(&mut cpu, "g");
    extended_key(&mut cpu, SHIFT_TAB);
    extended_key(&mut cpu, SHIFT_TAB);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("GAMES"));
    // The word before the cursor, the rest of the line staying.
    type_keys(&mut cpu, "type g\\x");
    extended_key(&mut cpu, LEFT);
    extended_key(&mut cpu, LEFT);
    type_keys(&mut cpu, "\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("type GO.EXE\\x"));

    // The last word, in the directory it names; typing more starts over.
    type_keys(&mut cpu, "type ga\t\\d\t\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("type GAMES\\DOOM.WAD"));
    assert_eq!(last_row_with(&cpu, "C:\\>type").as_deref(), Some("C:\\>type GAMES\\DOOM.WAD"));

    // CD goes only through the directories.
    type_keys(&mut cpu, "cd \t\t\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("cd GAMES"));

    // Nothing fits: Tab does nothing.
    type_keys(&mut cpu, "x\ty\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("xy"));
    assert_eq!(last_row_with(&cpu, "C:\\>x").as_deref(), Some("C:\\>xy"));
}

#[test]
fn a_line_takes_at_most_127_characters() {
    let base = scratch("long_line", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, &"x".repeat(200));
    type_keys(&mut cpu, "\r");
    let line = run_until_command(&mut cpu).unwrap();
    assert_eq!(line.len(), rust_dos::shell::MAX_LINE);
    // The directory buffer after it is untouched: the prompt still shows.
    type_keys(&mut cpu, "ver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
}

#[test]
fn a_recalled_line_that_wrapped_is_erased_whole() {
    let base = scratch("history_wrap", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, &"y".repeat(100));
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).map(|l| l.len()), Some(100));
    type_keys(&mut cpu, "ab\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ab"));
    // The long line onto two rows, then the short one over it.
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, DOWN);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ab"));
    let text = screen_text(&cpu);
    let rows: Vec<String> = text.as_bytes().chunks(80).map(|r| String::from_utf8_lossy(r).trim_end().to_string()).collect();
    // The recalled line, with the long one's second row blank under it (the
    // next prompt comes after the command runs).
    let at = rows.iter().rposition(|r| r == "C:\\>ab").expect("the recalled line");
    assert_eq!(rows[at + 1], "", "{:?}", &rows[..at + 2]);
}

#[test]
fn code_page_437_characters_reach_the_command_line() {
    let base = scratch("cp437", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // "echo ä" with the umlaut as its code page 437 byte, 84h.
    for key in [b'e', b'c', b'h', b'o', b' ', 0x84, b'\r'] {
        cpu.bus.keyboard_buffer.push_back(key as u16);
    }
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo \u{84}"));
}

/// Step the shell until it has taken every key typed.
fn run_keys(cpu: &mut Cpu) {
    for _ in 0..200_000 {
        cpu.step();
        if cpu.bus.keyboard_buffer.is_empty() {
            // And the last one edited.
            for _ in 0..100 {
                cpu.step();
            }
            return;
        }
    }
    panic!("the keys weren't taken");
}

const LEFT: u8 = 0x4B;
const RIGHT: u8 = 0x4D;
const HOME: u8 = 0x47;
const END: u8 = 0x4F;
const DEL: u8 = 0x53;
const INS: u8 = 0x52;
const CTRL_LEFT: u8 = 0x73;
const CTRL_RIGHT: u8 = 0x74;

/// The cursor of page 0: (column, row).
fn cursor_at(cpu: &Cpu) -> (u8, u8) {
    (cpu.bus.read_8(0x0450), cpu.bus.read_8(0x0451))
}

#[test]
fn the_line_is_edited_anywhere_in_it() {
    let base = scratch("mid_line", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    let shape = cpu.bus.read_16(0x0460);
    // Typed in the middle, and Del and Backspace there.
    type_keys(&mut cpu, "ech hello");
    for _ in 0..6 {
        extended_key(&mut cpu, LEFT);
    }
    type_keys(&mut cpu, "o");
    run_keys(&mut cpu);
    assert_eq!(last_row_with(&cpu, "C:\\>").as_deref(), Some("C:\\>echo hello"));
    assert_eq!(cursor_at(&cpu), (8, 0));
    extended_key(&mut cpu, END);
    extended_key(&mut cpu, LEFT);
    extended_key(&mut cpu, DEL);
    type_keys(&mut cpu, "\x08p!\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo help!"));

    // Home, words and overwriting.
    type_keys(&mut cpu, "copy a.txt b.txt");
    extended_key(&mut cpu, CTRL_LEFT);
    extended_key(&mut cpu, CTRL_LEFT);
    extended_key(&mut cpu, INS);
    type_keys(&mut cpu, "x");
    extended_key(&mut cpu, INS);
    extended_key(&mut cpu, CTRL_RIGHT);
    type_keys(&mut cpu, "c");
    extended_key(&mut cpu, HOME);
    extended_key(&mut cpu, DEL);
    type_keys(&mut cpu, "C\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("Copy x.txt cb.txt"));
    // The cursor shape is as it was.
    assert_eq!(cpu.bus.read_16(0x0460), shape);
}

#[test]
fn deleting_by_word_and_undo() {
    let base = scratch("words", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Ctrl+Backspace stops at a path's separator, Ctrl+W at a blank.
    type_keys(&mut cpu, "dir c:\\games\\doom");
    cpu.bus.keyboard_buffer.push_back(0x0E7F);
    type_keys(&mut cpu, "\x17x\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir x"));
    // Ctrl+Z takes the edits back.
    type_keys(&mut cpu, "echo one two\x17\x1a\x1a\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo one"));
    // Ctrl+Del and Ctrl+End (and Ctrl+K) delete after the cursor.
    type_keys(&mut cpu, "type a b c");
    extended_key(&mut cpu, HOME);
    cpu.bus.keyboard_buffer.push_back(0x9300);
    extended_key(&mut cpu, CTRL_RIGHT);
    type_keys(&mut cpu, "\x0b\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("a "));
}

#[test]
fn f1_and_f3_copy_from_the_last_command() {
    let base = scratch("f3", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "echo abc\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo abc"));
    extended_key(&mut cpu, 0x3B);
    extended_key(&mut cpu, 0x3B);
    type_keys(&mut cpu, "x");
    extended_key(&mut cpu, 0x3D);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ecxo abc"));
}

#[test]
fn up_keeps_the_line_being_typed_for_down() {
    let base = scratch("draft", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "ver\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    type_keys(&mut cpu, "half");
    extended_key(&mut cpu, UP);
    extended_key(&mut cpu, DOWN);
    type_keys(&mut cpu, "way\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("halfway"));
}

#[test]
fn a_long_line_on_the_last_row_scrolls_the_screen() {
    let base = scratch("bottom", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    // Empty lines down to the last row (an entered line takes the keys
    // typed after it away).
    for _ in 0..24 {
        type_keys(&mut cpu, "\r");
        run_keys(&mut cpu);
    }
    assert_eq!(cursor_at(&cpu), (4, 24));
    type_keys(&mut cpu, &"z".repeat(90));
    run_keys(&mut cpu);
    let rows: Vec<String> = screen_text(&cpu).as_bytes().chunks(80).map(|r| String::from_utf8_lossy(r).to_string()).collect();
    assert_eq!(rows[23], format!("C:\\>{}", "z".repeat(76)));
    assert_eq!(rows[24].trim_end(), "z".repeat(14));
    assert_eq!(cursor_at(&cpu), (14, 24));
    // Back over the end of the row.
    for _ in 0..20 {
        extended_key(&mut cpu, LEFT);
    }
    run_keys(&mut cpu);
    assert_eq!(cursor_at(&cpu), (74, 23));
    extended_key(&mut cpu, RIGHT);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).map(|l| l.len()), Some(90));
}

#[test]
fn a_state_saved_while_typing_keeps_the_line() {
    let base = scratch("state_line", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "dir");
    extended_key(&mut cpu, LEFT);
    run_keys(&mut cpu);
    let state = rust_dos::savestate::machine::save(&cpu);

    let mut cpu = Cpu::new(base.join("c"));
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(cpu.line_editor.is_none());
    type_keys(&mut cpu, "x\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dixr"));
    assert_eq!(last_row_with(&cpu, "C:\\>").as_deref(), Some("C:\\>dixr"));
}

const PGUP: u8 = 0x49;
const PGDN: u8 = 0x51;

#[test]
fn pgup_and_pgdn_find_the_lines_beginning_as_this_one() {
    let base = scratch("prefix_search", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    for line in ["dir a", "ver", "dir b", "echo"] {
        type_keys(&mut cpu, &format!("{}\r", line));
        assert_eq!(run_until_command(&mut cpu).as_deref(), Some(line));
    }
    // From the newest back, the cursor staying after "di".
    type_keys(&mut cpu, "di");
    extended_key(&mut cpu, PGUP);
    extended_key(&mut cpu, PGUP);
    run_keys(&mut cpu);
    assert_eq!(cursor_at(&cpu).0, 6);
    extended_key(&mut cpu, PGDN);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir b"));
    // F8 as PgUp; a line entered again goes last, once.
    type_keys(&mut cpu, "v");
    extended_key(&mut cpu, 0x42);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    assert_eq!(cpu.shell_history.entries(), ["dir a", "echo", "dir b", "ver"]);
}

#[test]
fn ctrl_r_searches_the_history_as_text_is_typed() {
    let base = scratch("isearch", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    for line in ["type readme.txt", "ver", "copy a.txt b.bak", "dir"] {
        type_keys(&mut cpu, &format!("{}\r", line));
        assert_eq!(run_until_command(&mut cpu).as_deref(), Some(line));
    }
    type_keys(&mut cpu, "\x12txt");
    run_keys(&mut cpu);
    assert_eq!(last_row_with(&cpu, "C:\\>").as_deref(), Some("C:\\>(reverse-i-search)`txt': copy a.txt b.bak"));
    // On the text found.
    assert_eq!(cursor_at(&cpu).0 as usize, "C:\\>(reverse-i-search)`txt': copy a.".len());
    // Ctrl+R again: the one before.
    type_keys(&mut cpu, "\x12");
    run_keys(&mut cpu);
    assert_eq!(last_row_with(&cpu, "C:\\>").as_deref(), Some("C:\\>(reverse-i-search)`txt': type readme.txt"));
    type_keys(&mut cpu, "\x12");
    run_keys(&mut cpu);
    assert_eq!(last_row_with(&cpu, "C:\\>").as_deref(), Some("C:\\>(failed reverse-i-search)`txt': type readme.txt"));
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("type readme.txt"));
    assert_eq!(last_row_with(&cpu, "C:\\>t").as_deref(), Some("C:\\>type readme.txt"));

    // Esc puts the line back; another key edits the line found.
    type_keys(&mut cpu, "x\x12ver\x1b\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("x"));
    type_keys(&mut cpu, "\x12bak");
    extended_key(&mut cpu, END);
    type_keys(&mut cpu, "2\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("copy a.txt b.bak2"));
}

#[test]
fn tab_on_an_empty_line_starts_at_the_first_program() {
    // C: with two directories and AUTOEXEC.BAT, as in the Duke Nukem 3D
    // shareware folder.
    let base = scratch("tab_empty", &["c/DUKE3D", "c/GOODIES"]);
    fs::write(base.join("c/AUTOEXEC.BAT"), b"").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();

    // As in DOSBox, the programs here come first, not the built-ins.
    type_keys(&mut cpu, "\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("AUTOEXEC.BAT"));
    // The directories and other files stay last.
    extended_key(&mut cpu, SHIFT_TAB);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("GOODIES"));
}

#[test]
fn first_word_candidates_come_in_dosbox_order() {
    let base = scratch("tab_order", &["c/BIN", "c/GAMES"]);
    for file in ["c/GO.EXE", "c/GAME.BAT", "c/GRAPH.TXT", "c/BIN/GAMMA.COM"] {
        fs::write(base.join(file), b"").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    cpu.environment.retain(|(n, _)| n != "PATH");
    cpu.environment.push(("PATH".into(), "C:\\;C:\\BIN".into()));
    cpu.load_shell();

    // The programs here by name, the built-ins, the programs on the PATH
    // (GO and GAME, here as well, only once), then the directories and
    // other files here by name.
    let (start, names) = rust_dos::cmdline::complete::candidates(&cpu, b"g");
    assert_eq!(start, 0);
    assert_eq!(
        names,
        ["GAME.BAT", "GO.EXE", "GOTO", "GAMMA", "GAMES", "GRAPH.TXT"]
    );
}

#[test]
fn a_built_in_typed_in_full_stays_first() {
    let base = scratch("tab_built_in", &["c"]);
    for file in ["c/CDPLAYER.EXE", "c/DIRT.EXE"] {
        fs::write(base.join(file), b"").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();

    // Tab on a built-in's whole name keeps it; the program comes next.
    type_keys(&mut cpu, "cd\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("CD"));
    type_keys(&mut cpu, "cd\t\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("CDPLAYER.EXE"));

    // No grey rest of a program after it, so Right leaves the line as is.
    type_keys(&mut cpu, "dir");
    run_keys(&mut cpu);
    assert_eq!(last_row_with(&cpu, "C:\\>dir").as_deref(), Some("C:\\>dir"));
    extended_key(&mut cpu, RIGHT);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir"));
}

#[test]
fn tab_completes_commands_programs_on_the_path_and_variables() {
    let base = scratch("tab_commands", &["c/BIN", "c/MEDIA"]);
    fs::write(base.join("c/BIN/MEDIAPLR.EXE"), b"").unwrap();
    fs::write(base.join("c/BIN/README.TXT"), b"").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.environment.retain(|(n, _)| n != "PATH");
    cpu.environment.push(("PATH".into(), "C:\\BIN".into()));
    cpu.environment.push(("BLASTER".into(), "A220".into()));
    cpu.load_shell();
    type_keys(&mut cpu, "di\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("DIR"));
    // A program on the PATH, without its extension, before a directory.
    type_keys(&mut cpu, "me\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("MEM"));
    type_keys(&mut cpu, "me\t\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("MEDIAPLR"));
    type_keys(&mut cpu, "me\t\t\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("MEDIA"));
    // After SET the variables, and after a '%' anywhere.
    type_keys(&mut cpu, "set b\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("set BLASTER"));
    type_keys(&mut cpu, "echo %bl\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo %BLASTER%"));
    // After a pipe, a command again.
    type_keys(&mut cpu, "dir | so\t\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("dir | SORT"));
}

#[test]
fn ctrl_space_lists_the_names_that_fit() {
    let base = scratch("tab_list", &["c/GAMES"]);
    fs::write(base.join("c/GO.EXE"), b"").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "g");
    run_keys(&mut cpu);
    // Ctrl held: the BIOS's shift flags.
    let flags = cpu.bus.read_8(0x0417);
    cpu.bus.write_8(0x0417, flags | 0x04);
    cpu.bus.keyboard_buffer.push_back(0x3920);
    run_keys(&mut cpu);
    cpu.bus.write_8(0x0417, flags);
    let text = screen_text(&cpu);
    let rows: Vec<&str> = text.as_bytes().chunks(80).map(|r| std::str::from_utf8(r).unwrap().trim_end()).collect();
    // The line again, with the suggestion.
    assert_eq!(
        &rows[..3],
        ["C:\\>g", "GO.EXE  GOTO    GAMES", "C:\\>go.exe"],
        "{}",
        text
    );
    assert_eq!(cursor_at(&cpu), (5, 2));
    // Alt+= as well; the line goes on.
    cpu.bus.keyboard_buffer.push_back(0x8300);
    type_keys(&mut cpu, "o\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("go"));
}

/// The attribute of the cell at (column, row).
fn attr_at(cpu: &Cpu, col: usize, row: usize) -> u8 {
    cpu.bus.vga.vram_text[(row * 80 + col) * 2 + 1]
}

#[test]
fn the_rest_of_a_line_from_the_history_is_suggested() {
    let base = scratch("suggest", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    for line in ["echo first", "echo second"] {
        type_keys(&mut cpu, &format!("{}\r", line));
        assert_eq!(run_until_command(&mut cpu).as_deref(), Some(line));
    }
    type_keys(&mut cpu, "echo f");
    run_keys(&mut cpu);
    let row = cursor_at(&cpu).1 as usize;
    assert_eq!(last_row_with(&cpu, "C:\\>echo").as_deref(), Some("C:\\>echo first"));
    // In dark grey, after the cursor; Enter runs what was typed.
    assert_eq!(cursor_at(&cpu).0, 10);
    assert_eq!((attr_at(&cpu, 9, row), attr_at(&cpu, 10, row)), (0x07, 0x08));
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo f"));
    assert_eq!(last_row_with(&cpu, "C:\\>echo f").as_deref(), Some("C:\\>echo f"));

    // Right takes it, Ctrl+Right a word of it.
    type_keys(&mut cpu, "echo s");
    extended_key(&mut cpu, RIGHT);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo second"));
    type_keys(&mut cpu, "ec");
    extended_key(&mut cpu, CTRL_RIGHT);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo"));

    // Turned off, none.
    cpu.shell_settings.autosuggest = false;
    type_keys(&mut cpu, "echo s");
    extended_key(&mut cpu, RIGHT);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo s"));
}

#[test]
fn the_prompt_and_the_line_are_coloured() {
    let base = scratch("colors", &["c"]);
    fs::write(base.join("c/GAME.EXE"), b"").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    type_keys(&mut cpu, "dir /w x | game | nope");
    run_keys(&mut cpu);
    let attrs: Vec<u8> = (0..26).map(|col| attr_at(&cpu, col, 0)).collect();
    // C:\> light grey; DIR white, /W yellow, x and the pipes as the
    // screen is, GAME light cyan, NOPE light red.
    let expected = [
        [0x07; 4].as_slice(),
        &[0x0F; 3],
        &[0x07],
        &[0x0E; 2],
        &[0x07; 5],
        &[0x0B; 4],
        &[0x07; 3],
        &[0x0C; 4],
    ]
    .concat();
    assert_eq!(attrs, expected);
    type_keys(&mut cpu, "\r");
    run_until_command(&mut cpu);

    // PROMPT's ANSI sequences; turned off, none of it.
    cpu.environment.push(("PROMPT".into(), "$E[1;33m$P$E[0m$G".into()));
    type_keys(&mut cpu, "x\r");
    run_until_command(&mut cpu);
    // The row before the one Enter went on to.
    let row = cursor_at(&cpu).1 as usize - 1;
    assert_eq!(last_row_with(&cpu, "C:\\").as_deref(), Some("C:\\>x"));
    assert_eq!((0..5).map(|col| attr_at(&cpu, col, row)).collect::<Vec<_>>(), [0x0E, 0x0E, 0x0E, 0x07, 0x0C]);
    cpu.shell_settings.colors = false;
    type_keys(&mut cpu, "dir\r");
    run_until_command(&mut cpu);
    let row = cursor_at(&cpu).1 as usize - 1;
    assert_eq!((0..7).map(|col| attr_at(&cpu, col, row)).collect::<Vec<_>>(), [0x07; 7]);
}

const F7: u8 = 0x41;

#[test]
fn f7_lists_the_history_in_a_window() {
    let base = scratch("popup", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    for line in ["echo alpha", "ver", "echo beta"] {
        type_keys(&mut cpu, &format!("{}\r", line));
        assert_eq!(run_until_command(&mut cpu).as_deref(), Some(line));
    }
    let before = screen_text(&cpu);
    extended_key(&mut cpu, F7);
    run_keys(&mut cpu);
    let text = screen_text(&cpu);
    assert!(text.contains(" History "), "{}", text);
    assert!(text.contains("echo alpha") && text.contains("ver"), "{}", text);
    // The newest is selected: Up, Enter runs the one before.
    extended_key(&mut cpu, UP);
    type_keys(&mut cpu, "\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("ver"));
    // The screen as it was, with the line run on it.
    let after = screen_text(&cpu);
    assert!(!after.contains(" History "), "{}", after);
    assert_eq!(&after[..before.trim_end().len()], before.trim_end());

    // Typing narrows the lines; Tab puts it on the line to edit; Esc
    // leaves the line as it was.
    extended_key(&mut cpu, F7);
    type_keys(&mut cpu, "alp\t!\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("echo alpha!"));
    type_keys(&mut cpu, "x");
    extended_key(&mut cpu, F7);
    type_keys(&mut cpu, "\x1b\r");
    assert_eq!(run_until_command(&mut cpu).as_deref(), Some("x"));

    // Del forgets a line.
    extended_key(&mut cpu, F7);
    extended_key(&mut cpu, HOME);
    extended_key(&mut cpu, DEL);
    type_keys(&mut cpu, "\x1b\r");
    run_until_command(&mut cpu);
    assert!(!cpu.shell_history.entries().iter().any(|e| e == "echo alpha"));
}
