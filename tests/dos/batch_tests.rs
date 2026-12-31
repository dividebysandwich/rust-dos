//! Batch files on a running machine: their lines run at the prompt one
//! after the other, with their parameters and the environment's
//! variables put in, programs they start run before the next line, and
//! chaining, CALL, labels and Ctrl+C behave as in DOS.

use crate::fatimage;

use rust_dos::cpu::Cpu;
use rust_dos::disk::MountOptions;
use rust_dos::exec::{self, NoHook, StopReason};
use rust_dos::shell::{self, ShellWait};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_batch").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// A .COM program that runs for a little while and exits with `code`.
fn exits_with(code: u8) -> Vec<u8> {
    #[rustfmt::skip]
    let program = vec![
        0xB9, 0x00, 0x40,       // MOV CX, 4000h
        0xE2, 0xFE,             // LOOP $
        0xB8, code, 0x4C,       // MOV AX, 4Cxxh
        0xCD, 0x21,             // INT 21h
    ];
    program
}

fn machine(dir: &Path) -> Box<Cpu> {
    let mut cpu = Cpu::new(dir.to_path_buf());
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    cpu
}

/// Run the machine for up to `ms` ms of emulated time, until `stop`.
fn run_until(cpu: &mut Cpu, ms: u64, stop: impl Fn(&Cpu) -> bool) -> bool {
    for _ in 0..ms {
        if stop(cpu) {
            return true;
        }
        let end = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(end);
        exec::run_batch(cpu, &mut NoHook, false);
    }
    stop(cpu)
}

/// Run until the batch files have ended and the prompt is back.
#[track_caller]
fn run_batch_files(cpu: &mut Cpu) {
    assert!(
        run_until(cpu, 10_000, |cpu| !cpu.batch.is_active() && cpu.pending_command.is_none() && cpu.shell_idle()),
        "the batch files end"
    );
}

/// The text screen's rows, without their trailing blanks.
fn rows(cpu: &Cpu) -> Vec<String> {
    cpu.bus
        .vga
        .vram_text
        .chunks(160)
        .take(25)
        .map(|row| row.iter().step_by(2).map(|&b| if b == 0 { ' ' } else { b as char }).collect::<String>().trim_end().to_string())
        .collect()
}

fn screen(cpu: &Cpu) -> String {
    rows(cpu).join("\n").trim_end().to_string()
}

#[test]
fn parameters_and_variables_are_put_in() {
    let dir = scratch("params", &[("GO.BAT", b"@echo off\r\necho %0 [%1] [%2] [%3]\r\necho %GAME%!\r\n")]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@SET GAME=keen", "@GO one two"]);
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("GO [one] [two] []\nkeen!"), "{}", screen);
    assert!(cpu.batch.echo, "ECHO is on again after the batch file");
}

#[test]
fn a_batch_file_named_in_quotes_has_them_in_its_name() {
    // Windows 98's COMMAND.COM: `"C:\Program Files\T.BAT" e f` gives
    // %0 its quotes, `"C:\Program Files\T.BAT"`.
    let dir = scratch("quoted_name", &[("GO.BAT", b"@echo off\r\necho %0 [%1]\r\n")]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@\"GO\" one"]);
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("\"GO\" [one]"), "{}", screen);
}

#[test]
fn lines_are_echoed_at_the_prompt_unless_echo_is_off() {
    let dir = scratch("echo", &[("X.BAT", b"echo one\r\n@echo two\r\necho off\r\necho three\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("X".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    // COMMAND.COM prints CR LF before each line it echoes, and none
    // before the prompt when the file's last line, the empty one after its
    // CR LF, is unechoed.
    assert!(
        screen.contains("C:\\>echo one\none\ntwo\n\nC:\\>echo off\nthree\nC:\\>"),
        "{}",
        screen
    );
}

#[test]
fn echo_comes_back_after_a_batch_file_with_echo_off_chains_to_another() {
    // Maelstrom's MAEL.BAT turns ECHO off and chains to MAEL1.BAT (#1839).
    let dir = scratch(
        "chain_echo",
        &[
            ("T2.BAT", b"echo off\r\necho chain\r\nT3\r\n"),
            ("T3.BAT", b"echo three\r\n"),
        ],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T2".into());
    run_batch_files(&mut cpu);
    assert!(cpu.batch.echo, "ECHO is on again after the batch files");
    let screen = screen(&cpu);
    assert!(screen.ends_with("chain\nthree\nC:\\>"), "{}", screen);
}

#[test]
fn a_program_runs_before_the_next_line() {
    let dir = scratch("program", &[("RUN.BAT", b"@echo off\r\nEXIT3\r\necho after\r\n"), ("EXIT3.COM", &exits_with(3))]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["RUN"]);
    assert!(run_until(&mut cpu, 1000, |cpu| !cpu.shell_idle()), "the program starts");
    assert!(cpu.batch.is_active(), "the rest of the batch file waits for it");
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("after"), "{}", screen(&cpu));
}

#[test]
fn autoexec_bat_runs_after_autoexec_lines_that_chain_to_a_batch_file() {
    let dir = scratch(
        "chain",
        &[("X.BAT", b"@echo in x\r\n"), ("AUTOEXEC.BAT", b"@echo in autoexec\r\n")],
    );
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@X", "@echo never"]);
    assert!(cpu.queue_batch_file("C:\\AUTOEXEC.BAT"));
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    // X.BAT's last line is the empty one after its CR LF, echoed.
    assert!(screen.contains("in x\n\nC:\\>\nin autoexec"), "{}", screen);
    assert!(!screen.contains("never"), "chaining never comes back: {}", screen);
}

#[test]
fn code_page_437_characters_are_echoed_as_they_are() {
    let dir = scratch("cp437", &[("MENU.BAT", b"@echo \xC9\xCD\xBB \x84\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("MENU".into());
    run_batch_files(&mut cpu);
    let text: Vec<u8> = cpu.bus.vga.vram_text.iter().step_by(2).copied().collect();
    assert!(text.windows(5).any(|w| w == b"\xC9\xCD\xBB \x84"));
}

#[test]
fn a_batch_file_that_never_ends_gives_the_machine_back_and_ctrl_c_ends_it() {
    // It starts itself again and again, and never runs a program.
    let dir = scratch("forever", &[("LOOP.BAT", b"@LOOP\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("LOOP".into());
    let end = cpu.bus.clock.icount + 100_000;
    cpu.bus.start_batch(end);
    assert_eq!(exec::run_batch(&mut cpu, &mut NoHook, false), StopReason::BatchEnd);
    assert!(cpu.batch.is_active());

    cpu.bus.keyboard_buffer.push_back(0x2E03); // Ctrl+C
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("^C"));
}

#[test]
fn a_typed_batch_file_gets_its_arguments() {
    let dir = scratch("typed", &[("GO.BAT", b"@echo [%1]\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("go.bat hello".into());
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("[hello]"), "{}", screen(&cpu));
}

/// `win game` in a batch file finds what WIN.COM of Windows for Workgroups
/// 3.11 does (fixtures/probe-win-program): a GAME.COM, one of the PATH's
/// too, before a GAME.EXE and then a GAME.BAT. The batch file goes on after
/// it. A GAME.BAT that runs already isn't started again, which is rust-dos's
/// own rule, as it would go on for ever. The message for that stays on the
/// screen when the output is redirected. One that has ended can be started
/// again.
#[test]
fn win_in_a_batch_file_finds_a_program_as_win_com_does() {
    let calls: &[u8] = b"@echo off\r\nwin game\r\nif errorlevel 4 echo four\r\necho after\r\n";
    let (three, four) = (exits_with(3), exits_with(4));
    let bat: &[u8] = b"@echo inside\r\n";
    let last: &[u8] = b"@win game";
    let redirected: &[u8] = b"@win game >out.txt\r\n";
    type Files<'a> = &'a [(&'a str, &'a [u8])];
    // The files, whether P in the PATH has a GAME.COM, the batch file to
    // start and what shows up on the screen.
    let edit: &[u8] = b"@win edit.exe\r\n@echo after\r\n";
    // The GAME.BAT in SUB isn't the one that runs.
    let inner: &[u8] = b"@cd sub\r\n@win game\r\n@echo after\r\n";
    let twice: &[u8] = b"@call game\r\n@win game\r\n@echo after\r\n";
    let folder: &[u8] = b"@win sub\\game\r\n@echo after\r\n";
    let cases: [(Files, bool, &str, &[&str]); 12] = [
        (&[("GO.BAT", edit), ("EDIT.EXE", &four)], false, "GO.BAT", &["after"]),
        (&[("GAME.BAT", inner)], false, "GAME.BAT", &["inside", "after"]),
        (&[("GAME.BAT", folder)], false, "GAME.BAT", &["inside", "after"]),
        (&[("GAME.BAT", calls), ("GAME.EXE", &four)], false, "GAME.BAT", &["four", "after"]),
        (&[("GAME.BAT", calls), ("GAME.EXE", &four)], true, "GAME.BAT", &["after"]),
        (&[("GO.BAT", calls), ("GAME.EXE", &four), ("GAME.BAT", bat)], false, "GO.BAT", &[
            "four", "after",
        ]),
        (&[("GO.BAT", calls), ("GAME.BAT", bat)], false, "GO.BAT", &["inside", "after"]),
        (&[("GO.BAT", twice), ("GAME.BAT", bat)], false, "GO.BAT", &["inside", "inside", "after"]),
        (&[("GAME.BAT", calls)], false, "GAME.BAT", &["Bad command", "after"]),
        (&[("GAME.BAT", calls)], false, "C:\\game", &["Bad command", "after"]),
        (&[("GAME.BAT", last)], false, "GAME.BAT", &["Bad command"]),
        (&[("GAME.BAT", redirected)], false, "GAME.BAT", &["Bad command"]),
    ];
    for (i, (files, in_path, start, expected)) in cases.into_iter().enumerate() {
        let dir = scratch(&format!("win_game_{i}"), files);
        std::fs::create_dir_all(dir.join("P")).unwrap();
        std::fs::create_dir_all(dir.join("SUB")).unwrap();
        std::fs::write(dir.join("SUB").join("GAME.BAT"), bat).unwrap();
        if in_path {
            std::fs::write(dir.join("P").join("GAME.COM"), &three).unwrap();
        }
        let mut cpu = machine(&dir);
        cpu.set_env("PATH", "C:\\P");
        cpu.bus.win32.enabled = true;
        cpu.pending_command = Some(start.into());
        run_batch_files(&mut cpu);
        let screen = screen(&cpu);
        for text in ["four", "after", "inside", "Bad command"] {
            let times = expected.iter().filter(|&&t| t == text).count();
            assert_eq!(screen.matches(text).count(), times, "case {i}, {text}: {screen}");
        }
    }
}

#[test]
fn if_errorlevel_tests_the_last_program_s_exit_code() {
    let dir = scratch(
        "errorlevel",
        &[
            ("TEST.BAT", b"@echo off\r\nEXIT3\r\nif errorlevel 4 echo four\r\nif errorlevel 3 echo three\r\nif not errorlevel 3 echo below\r\nEXIT0\r\nif not errorlevel 1 echo zero\r\n"),
            ("EXIT3.COM", &exits_with(3)),
            ("EXIT0.COM", &exits_with(0)),
        ],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("TEST".into());
    run_batch_files(&mut cpu);
    // Each program clears the screen as it ends, so only what came after the last shows.
    assert!(screen(&cpu).contains("zero"), "{}", screen(&cpu));
    assert_eq!(cpu.errorlevel, 0);

    let dir = scratch("errorlevel3", &[("T.BAT", b"@echo off\r\nEXIT3\r\nif errorlevel 4 echo four\r\nif errorlevel 3 echo three\r\nif not errorlevel 3 echo below\r\n"), ("EXIT3.COM", &exits_with(3))]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("three") && !screen.contains("four") && !screen.contains("below"), "{}", screen);
    assert_eq!(cpu.errorlevel, 3);
}

#[test]
fn if_errorlevel_takes_equals_signs_as_separators() {
    let dir = scratch(
        "errorlevel-eq",
        &[("T.BAT", b"@echo off\r\nEXIT3\r\nIF ERRORLEVEL == 1 GOTO END\r\necho below\r\n:END\r\nif errorlevel=4 echo four\r\nif errorlevel,3 echo three\r\n"), ("EXIT3.COM", &exits_with(3))],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("three") && !screen.contains("four") && !screen.contains("below"), "{}", screen);
    assert!(!screen.contains("Syntax error"), "{}", screen);
}

#[test]
fn if_compares_strings_and_finds_files() {
    let dir = scratch(
        "if",
        &[
            ("T.BAT", b"@echo off\r\nif \"%1\"==\"\" echo no parameter\r\nif %1==x echo x given\r\nif not %1==y echo not y\r\nif exist T.BAT echo found\r\nif exist *.XYZ echo wild\r\nif not exist NONE.TXT echo missing\r\nif exist SUB\\NUL echo dir\r\n"),
            ("A.XYZ", b""),
        ],
    );
    fs::create_dir_all(dir.join("SUB")).unwrap();
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T x".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("x given\nnot y\nfound\nwild\nmissing\ndir"), "{}", screen);
    assert!(!screen.contains("no parameter"));
}

#[test]
fn if_exist_takes_a_quoted_path_with_spaces() {
    // As COMMAND.COM in Windows 95 and 98 does: the quotes keep the path
    // one word, and the command after it runs.
    let dir = scratch(
        "if-quoted",
        &[(
            "T.BAT",
            b"@echo off\r\nif exist \"Program Files\\Game\\GAME.EXE\" echo found\r\nif not exist \"Program Files\\Game\\NONE.EXE\" echo missing\r\nif exist \"Program Files\\Game\\NUL\" echo dir\r\nif exist \"Program Files\"\\Game\\GAME.EXE echo part\r\n",
        )],
    );
    fs::create_dir_all(dir.join("Program Files").join("Game")).unwrap();
    fs::write(dir.join("Program Files").join("Game").join("GAME.EXE"), b"").unwrap();
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("found\nmissing\ndir\npart"), "{}", screen);
}

#[test]
fn goto_jumps_to_labels_and_a_missing_label_ends_the_file() {
    let dir = scratch(
        "goto",
        &[("T.BAT", b"@echo off\r\nset N=\r\n:again\r\nif \"%N%\"==\"xxx\" goto done\r\nset N=%N%x\r\necho %N%\r\ngoto again\r\n:done\r\necho done\r\ngoto nowhere\r\necho never\r\n")],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("x\nxx\nxxx\ndone\nLabel not found"), "{}", screen);
    assert!(!screen.contains("never"));
}

#[test]
fn call_comes_back_and_shift_moves_the_parameters() {
    let dir = scratch(
        "call",
        &[
            ("MAIN.BAT", b"@echo off\r\ncall sub one two\r\necho back in main\r\n"),
            ("SUB.BAT", b"echo sub %1\r\nshift\r\necho sub %1\r\n"),
        ],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("MAIN".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("sub one\nsub two\nback in main"), "{}", screen);
}

/// The screen after typing `line` at the prompt of a new machine whose C:
/// holds `files`, and whether ECHO is on after it.
fn screen_of(name: &str, files: &[(&str, &[u8])], line: &str) -> (String, bool) {
    let dir = scratch(name, files);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, format!("{}\r", line).as_bytes());
    let idle = run_until(&mut cpu, 2000, |cpu| {
        !cpu.batch.is_active() && cpu.shell_idle()
    });
    assert!(idle, "{}", line);
    (screen(&cpu), cpu.batch.echo)
}

// COMMAND.COM keeps the ECHO a batch file began with in its batch
// segment and puts it back when the file ends (BatCom and BatchOff in
// MS-DOS 4.0's TBATCH.ASM), so ECHO OFF in a CALLed file lasts until it
// ends (#1940).

#[test]
fn echo_comes_back_when_a_called_batch_file_with_echo_off_ends() {
    let (screen, echo) = screen_of(
        "call_echo",
        &[
            ("T1.BAT", b"call t2\r\necho back in t1\r\n"),
            ("T2.BAT", b"@echo off\r\necho in t2\r\n"),
        ],
        "t1",
    );
    assert_eq!(
        screen,
        "C:\\>t1\n\nC:\\>call t2\nin t2\nC:\\>echo back in t1\nback in t1\n\nC:\\>\nC:\\>"
    );
    assert!(echo);
}

#[test]
fn nested_called_batch_files_each_give_back_their_caller_s_echo() {
    let (screen, echo) = screen_of(
        "call_echo_nested",
        &[
            ("T1.BAT", b"call t2\r\necho back in t1\r\n"),
            ("T2.BAT", b"@echo off\r\ncall t3\r\necho back in t2\r\n"),
            ("T3.BAT", b"echo on\r\necho in t3\r\n"),
        ],
        "t1",
    );
    // T3's last line, the empty one, is unechoed: ECHO is off in T2.
    assert_eq!(
        screen,
        "C:\\>t1\n\nC:\\>call t2\n\nC:\\>echo in t3\nin t3\nback in t2\n\
         C:\\>echo back in t1\nback in t1\n\nC:\\>\nC:\\>"
    );
    assert!(echo);
}

#[test]
fn a_batch_file_chained_from_a_called_one_gives_back_the_caller_s_echo() {
    let (screen, echo) = screen_of(
        "call_echo_chain",
        &[
            ("T1.BAT", b"call t2\r\necho back in t1\r\n"),
            ("T2.BAT", b"@echo off\r\nt3\r\n"),
            ("T3.BAT", b"echo in t3\r\n"),
        ],
        "t1",
    );
    assert_eq!(
        screen,
        "C:\\>t1\n\nC:\\>call t2\nin t3\nC:\\>echo back in t1\nback in t1\n\nC:\\>\nC:\\>"
    );
    assert!(echo);
}

#[test]
fn for_runs_a_command_for_every_member_and_every_matching_file() {
    let dir = scratch(
        "for",
        &[("T.BAT", b"@echo off\r\nfor %%v in (a b,c) do echo [%%v]\r\nfor %%f in (*.TXT) do type %%f\r\n"), ("ONE.TXT", b"first"), ("TWO.TXT", b"second")],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(screen.contains("[a]\n[b]\n[c]\nfirst\nsecond"), "{}", screen);
}

#[test]
fn pause_waits_for_a_key_with_the_clock_running() {
    let dir = scratch("pause", &[("T.BAT", b"@echo off\r\npause\r\necho after\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_until(&mut cpu, 300, |_| false);
    let ticks = cpu.bus.read_16(0x046C);
    run_until(&mut cpu, 300, |_| false);
    assert_ne!(cpu.bus.read_16(0x046C), ticks, "the timer ticks while PAUSE waits");
    let text = screen(&cpu);
    assert!(text.contains("Press any key to continue . . .") && !text.contains("after"), "{}", text);

    cpu.bus.keyboard_buffer.push_back(0x1E61);
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("continue . . .\nafter"), "{}", screen(&cpu));
}

#[test]
fn choice_sets_the_errorlevel_to_the_key_s_position() {
    let dir = scratch(
        "choice",
        &[("T.BAT", b"@echo off\r\nchoice /c:ynq Go on\r\nif errorlevel 3 goto q\r\nif errorlevel 2 goto n\r\necho yes\r\ngoto end\r\n:n\r\necho no\r\ngoto end\r\n:q\r\necho quit\r\n:end\r\n")],
    );
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_until(&mut cpu, 100, |_| false);
    assert!(screen(&cpu).contains("Go on[Y,N,Q]?"), "{}", screen(&cpu));
    // A key it doesn't take is ignored.
    cpu.bus.keyboard_buffer.push_back(0x2D78); // x
    run_until(&mut cpu, 100, |_| false);
    assert!(cpu.shell_wait.is_some());
    cpu.bus.keyboard_buffer.push_back(0x316E); // n
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("Go on[Y,N,Q]?N\nno"), "{}", screen(&cpu));
    assert_eq!(cpu.errorlevel, 2);
}

#[test]
fn choice_takes_its_default_when_the_time_is_up() {
    let dir = scratch("choice_timeout", &[("T.BAT", b"@echo off\r\nchoice /N /T:n,2\r\necho done %1\r\n")]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_until(&mut cpu, 1500, |_| false);
    assert!(cpu.shell_wait.is_some(), "still waiting after 1.5 s");
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("N\ndone"), "{}", screen(&cpu));
    assert_eq!(cpu.errorlevel, 2);
}

/// What CHOICE prints for `line`, answered with `key` if it waits, and the
/// ERRORLEVEL it leaves.
fn choice_screen(name: &str, line: &str, key: Option<u16>) -> (String, u8) {
    let dir = scratch(name, &[]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines([line]);
    run_until(&mut cpu, 100, |_| false);
    if let Some(key) = key {
        assert!(cpu.shell_wait.is_some(), "{}: {}", line, screen(&cpu));
        cpu.bus.keyboard_buffer.push_back(key);
    }
    run_until(&mut cpu, 100, |cpu| cpu.shell_wait.is_none());
    let text = screen(&cpu);
    let shown = text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with("C:\\>"))
        .collect::<Vec<_>>()
        .join("\n");
    (shown, cpu.errorlevel)
}

#[test]
fn choice_reads_switches_after_the_text_as_choice_com_does() {
    // What Windows 98's CHOICE.COM printed for these lines, ERRORLEVEL
    // too. GOG's Warlords II launcher ends its text with /N.
    let line = "@choice /c123 /s Which program do you want to run? [1-3]: /n";
    assert_eq!(
        choice_screen("choice_n", line, Some(0x0332)),
        ("Which program do you want to run? [1-3]: 2".into(), 2)
    );
    // The text runs to the next switch, its spaces too.
    assert_eq!(
        choice_screen("choice_spaces", "@choice Two   spaces /c:ab", Some(0x1E61)),
        ("Two   spaces [A,B]?A".into(), 1)
    );
    assert_eq!(
        choice_screen("choice_end", "@choice /c:ab Hello", Some(0x3062)),
        ("Hello[A,B]?B".into(), 2)
    );
    // A / in the text starts a switch, unless the text is in quotes.
    assert_eq!(
        choice_screen("choice_slash", "@choice Hi/n", Some(0x316E)),
        ("HiN".into(), 2)
    );
    assert_eq!(
        choice_screen("choice_quoted", "@choice \"Quoted /n\" /c:ab", Some(0x1E61)),
        ("Quoted /n[A,B]?A".into(), 1)
    );
    assert_eq!(
        choice_screen("choice_joined", "@choice /nHi /c:ab", Some(0x1E61)),
        ("Hi A".into(), 1)
    );
    assert_eq!(
        choice_screen("choice_abut", "@choice /c:ab/n Hi", Some(0x1E61)),
        ("HiA".into(), 1)
    );
    let form = "    CHOICE [/C[:]choices] [/N] [/S] [/T[:]c,nn] [text]";
    let one = format!(
        "CHOICE: only one prompt string allowed. Expected Form:\n{}",
        form
    );
    assert_eq!(
        choice_screen("choice_two", "@choice Hello /n world /c:ab", None),
        (one.clone(), 255)
    );
    // /T's seconds are one or two digits; a third is text.
    assert_eq!(
        choice_screen("choice_100", "@choice Hi /t:y,100", None),
        (one, 255)
    );
    let invalid = format!("Invalid switch on command line. Expected form:\n{}", form);
    assert_eq!(
        choice_screen("choice_x", "@choice Pick a/b /c:ab", None),
        (invalid, 255)
    );
    let timeout = "CHOICE: Incorrect timeout syntax.  Expected form Tc,nn or T:c,nn";
    assert_eq!(
        choice_screen("choice_t", "@choice Hi /t:y", None),
        (timeout.into(), 255)
    );
    let keys = "CHOICE: invalid choice switch syntax. Expected form: /C[:]choices";
    assert_eq!(
        choice_screen("choice_c", "@choice Hi /c:", None),
        (keys.into(), 255)
    );
}

#[test]
fn prompt_codes_make_the_prompt() {
    let dir = scratch("prompt", &[]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@prompt $n$g", "@echo x", "@prompt [$p]$_$$"]);
    run_batch_files(&mut cpu);
    let text = screen(&cpu);
    assert!(text.ends_with("x\n\n[C:\\]\n$"), "{}", text);
}

#[test]
fn echo_off_at_the_prompt_hides_the_prompt() {
    let dir = scratch("echo_off", &[]);
    let mut cpu = machine(&dir);
    for line in [b"echo off\r".as_slice(), b"echo hi\r"] {
        for b in line {
            cpu.bus.keyboard_buffer.push_back(*b as u16);
        }
        run_until(&mut cpu, 100, |_| false);
    }
    assert_eq!(screen(&cpu), "C:\\>echo off\necho hi\nhi");
}

#[test]
fn batch_lines_run_while_the_prompt_waits_for_a_key() {
    let dir = scratch("abandon", &[]);
    let mut cpu = machine(&dir);
    // The prompt is up and waiting for a key, something typed already.
    for key in [0x1E61u16, 0x3062] {
        cpu.bus.keyboard_buffer.push_back(key);
    }
    run_until(&mut cpu, 100, |_| false);
    assert_eq!(screen(&cpu), "C:\\>ab");
    cpu.queue_batch_lines(["echo one"]);
    run_batch_files(&mut cpu);
    // The line echoed in the prompt's place, and the prompt after a CR LF.
    assert_eq!(screen(&cpu), "C:\\>echo one\none\n\nC:\\>");
}

fn type_line(cpu: &mut Cpu, line: &[u8]) {
    for &b in line {
        cpu.bus.keyboard_buffer.push_back(b as u16);
    }
    run_until(cpu, 100, |_| false);
}

#[test]
fn date_and_time_set_the_machine_s_clock() {
    use chrono::NaiveDate;
    rust_dos::hosttime::fix(NaiveDate::from_ymd_opt(2026, 9, 25).unwrap().and_hms_opt(14, 3, 5));
    let dir = scratch("date", &[]);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, b"date\r");
    assert!(screen(&cpu).contains("Current date is Fri 09-25-2026\nEnter new date (mm-dd-yy):"), "{}", screen(&cpu));
    type_line(&mut cpu, b"13-01-93\r");
    assert!(screen(&cpu).contains("Invalid date\nEnter new date (mm-dd-yy):"), "{}", screen(&cpu));
    type_line(&mut cpu, b"12-24-93\r");
    type_line(&mut cpu, b"time 23:59\r");

    // DOS and the BIOS both see the new date and time.
    cpu.set_ax(0x2A00);
    rust_dos::interrupts::int21::handle(&mut cpu);
    assert_eq!((cpu.cx(), cpu.dx()), (1993, 0x0C18));
    cpu.set_ax(0x0400);
    rust_dos::interrupts::int1a::handle(&mut cpu);
    assert_eq!((cpu.cx(), cpu.dx()), (0x1993, 0x1224));
    cpu.set_ax(0x0200);
    rust_dos::interrupts::int1a::handle(&mut cpu);
    assert_eq!(cpu.cx(), 0x2359, "{}", screen(&cpu));
    // INT 21h AH=2Bh refuses a date that isn't one.
    cpu.set_ax(0x2B00);
    cpu.set_cx(1999);
    cpu.set_dx(0x021E); // February 30th
    rust_dos::interrupts::int21::handle(&mut cpu);
    assert_eq!(cpu.get_al(), 0xFF);
    rust_dos::hosttime::fix(None);
}

#[test]
fn ctrl_c_gives_up_the_line_at_the_prompt() {
    let dir = scratch("ctrl_c", &[]);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, b"dir\x03");
    type_line(&mut cpu, b"ver\r");
    assert!(screen(&cpu).starts_with("C:\\>dir^C\nC:\\>ver\nRust-DOS"), "{}", screen(&cpu));
}

#[test]
fn programs_are_found_in_the_current_directory_then_on_the_path() {
    let dir = scratch("path", &[("HELLO.COM", &exits_with(1))]);
    fs::create_dir_all(dir.join("BIN")).unwrap();
    fs::write(dir.join("BIN/HELLO.COM"), exits_with(7)).unwrap();
    fs::write(dir.join("BIN/TOOL.EXE.TXT"), b"").unwrap();
    fs::write(dir.join("BIN/GO.BAT"), b"@echo went %1\r\n").unwrap();
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@SET PATH=C:\\BIN", "@HELLO"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 1, "the current directory comes first");

    fs::remove_file(dir.join("HELLO.COM")).unwrap();
    cpu.queue_batch_lines(["@HELLO"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 7, "then PATH");

    // (GO takes the place of the lines it is run from.)
    cpu.queue_batch_lines(["@GO there"]);
    cpu.queue_batch_lines(["@TOOL.EXE.TXT"]);
    run_batch_files(&mut cpu);
    let screen = screen(&cpu);
    assert!(
        screen.contains("went there\n\nC:\\>\nBad command or file name."),
        "{}",
        screen
    );
}

#[test]
fn a_program_reads_a_line_with_int_21h_0ah() {
    #[rustfmt::skip]
    let read = [
        0xC6, 0x06, 0x00, 0x02, 0x0A,   // MOV BYTE [0200h], 10
        0xB4, 0x0A,                     // MOV AH, 0Ah
        0xBA, 0x00, 0x02,               // MOV DX, 0200h
        0xCD, 0x21,                     // INT 21h
        0xA0, 0x01, 0x02,               // MOV AL, [0201h]: the count
        0xB4, 0x4C,                     // MOV AH, 4Ch
        0xCD, 0x21,                     // INT 21h
    ];
    let dir = scratch("read_line", &[("READ.COM", &read)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("READ".into());
    run_until(&mut cpu, 200, |_| false);
    assert!(!cpu.shell_idle(), "it waits for the line");
    for key in b"abc\r" {
        cpu.bus.keyboard_buffer.push_back(*key as u16);
    }
    assert!(run_until(&mut cpu, 1000, |cpu| cpu.shell_idle()));
    assert_eq!(cpu.errorlevel, 3);
}

#[test]
fn a_program_finds_its_parameters_in_its_fcbs_and_its_dta_at_psp_80h() {
    #[rustfmt::skip]
    let fcb = [
        0xB4, 0x2F, 0xCD, 0x21,         // INT 21h AH=2Fh: ES:BX = the DTA
        0x80, 0xFB, 0x80,               // CMP BL, 80h
        0x75, 0x07,                     // JNE fail
        0xA0, 0x5E, 0x00,               // MOV AL, [5Eh]: the first FCB's second letter
        0xB4, 0x4C, 0xCD, 0x21,         // exit with it
        0x00, 0x00,
        0xB8, 0x01, 0x4C, 0xCD, 0x21,   // fail: exit with 1
    ];
    let dir = scratch("fcbs", &[("FCB.COM", &fcb)]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@FCB c:game.dat other"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, b'A', "GAME from C:GAME.DAT, upper case");
}

/// A program that runs C:\COMMAND.COM with the command tail `tail` and
/// exits with the exit code it got back (INT 21h AH=4Dh).
fn shell_out(tail: &str) -> Vec<u8> {
    use rust_dos::asm16::Asm;
    let mut a = Asm::new(0x100);
    a.op(&[0xB4, 0x4A, 0xBB, 0x00, 0x10, 0xCD, 0x21]); // shrink to 64 KB
    for field in ["TAIL_SEG", "FCB1_SEG", "FCB2_SEG"] {
        a.address(&[0x8C, 0x0E], field); // MOV [field], CS
    }
    a.address(&[0xBB], "PARAMS"); // MOV BX, PARAMS
    a.address(&[0xBA], "NAME"); // MOV DX, NAME
    a.op(&[0xB8, 0x00, 0x4B, 0xCD, 0x21]); // EXEC
    a.op(&[0xB4, 0x4D, 0xCD, 0x21]); // AH=4Dh: AL = its exit code
    a.op(&[0xB4, 0x4C, 0xCD, 0x21]); // exit with it
    a.label("NAME");
    a.op(b"C:\\COMMAND.COM\0");
    a.label("TAIL");
    a.op(&[tail.len() as u8]);
    a.op(tail.as_bytes());
    a.op(&[0x0D]);
    a.label("FCB");
    a.op(&[0; 16]);
    a.label("PARAMS");
    a.op(&[0, 0]);
    a.address(&[], "TAIL");
    a.label("TAIL_SEG");
    a.op(&[0, 0]);
    a.address(&[], "FCB");
    a.label("FCB1_SEG");
    a.op(&[0, 0]);
    a.address(&[], "FCB");
    a.label("FCB2_SEG");
    a.op(&[0, 0]);
    a.finish()
}

#[test]
fn a_program_runs_commands_through_command_com() {
    let dir = scratch(
        "command_com",
        &[
            ("SHCOPY.COM", &shell_out(" /C COPY A.TXT B.TXT")),
            ("BAT.COM", &shell_out(" /C X.BAT")),
            ("FINDIT.COM", &shell_out(" /C HELLO one")),
            ("X.BAT", b"@echo off\r\nEXIT5\r\n"),
            ("EXIT5.COM", &exits_with(5)),
            ("A.TXT", b"text"),
        ],
    );
    fs::create_dir_all(dir.join("BIN")).unwrap();
    fs::write(dir.join("BIN/HELLO.BAT"), b"@echo %1>FOUND.TXT\r\n").unwrap();
    let mut cpu = machine(&dir);

    cpu.pending_command = Some("SHCOPY".into());
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("B.TXT")).unwrap(), b"text", "a built-in command");
    assert_eq!(cpu.errorlevel, 0);

    cpu.pending_command = Some("BAT".into());
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 0, "COMMAND.COM's exit code, whatever the last program's");

    cpu.queue_batch_lines(["@SET PATH=C:\\BIN", "@FINDIT"]);
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("FOUND.TXT")).unwrap(), b"one\r\n", "found on the PATH");
    assert!(cpu.secondary_shells.is_empty());
}

#[test]
fn command_com_without_c_is_a_prompt_until_exit() {
    let dir = scratch("command_prompt", &[]);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, b"z:\\command\r");
    assert!(screen(&cpu).contains("Type EXIT to go back."), "{}", screen(&cpu));
    type_line(&mut cpu, b"echo inside\r");
    assert!(!cpu.shell_idle(), "still in COMMAND.COM");
    type_line(&mut cpu, b"exit\r");
    run_until(&mut cpu, 200, |cpu| cpu.shell_idle());
    assert!(cpu.shell_idle());
    assert!(cpu.secondary_shells.is_empty());
}

#[test]
fn what_a_program_printed_stays_on_the_screen_after_it() {
    #[rustfmt::skip]
    let hello = [
        0xB4, 0x09, 0xBA, 0x09, 0x01,   // MOV AH, 09h; MOV DX, 0109h
        0xCD, 0x21,                     // INT 21h
        0xCD, 0x20,                     // INT 20h
        b'h', b'i', b'$',
    ];
    let dir = scratch("keep_screen", &[("HELLO.COM", &hello)]);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, b"hello\r");
    run_until(&mut cpu, 200, |cpu| cpu.shell_idle());
    assert_eq!(screen(&cpu), "C:\\>hello\nhi\nC:\\>");
}

/// A .COM program that prints `text`, which ends in `$`, and exits.
fn prints(text: &[u8]) -> Vec<u8> {
    #[rustfmt::skip]
    let mut program = vec![
        0xB4, 0x09, 0xBA, 0x0C, 0x01,   // MOV AH, 09h; MOV DX, 010Ch
        0xCD, 0x21,                     // INT 21h
        0xB8, 0x00, 0x4C, 0xCD, 0x21,   // MOV AX, 4C00h; INT 21h
    ];
    program.extend_from_slice(text);
    program
}

/// The screen after typing `lines` at the prompt of a new machine whose C:
/// holds the batch files T1.BAT to T9.BAT and the programs HICR.COM (which
/// prints "hi" and CR) and HICRLF.COM ("hi", CR and LF).
fn screen_after(name: &str, lines: &[&str]) -> String {
    let hicr = prints(b"hi\r$");
    let hicrlf = prints(b"hi\r\n$");
    let dir = scratch(
        name,
        &[
            ("HICR.COM", &hicr),
            ("HICRLF.COM", &hicrlf),
            (
                "T1.BAT",
                b"echo a\r\necho hi\r\n\r\nrem x\r\n@echo y\r\nhicr\r\n",
            ),
            ("T2.BAT", b"echo a\r\n:lbl\r\necho b"),
            ("T3.BAT", b"@echo off\r\necho a\r\n"),
            ("T4.BAT", b"@echo off\r\necho a"),
            ("T5.BAT", b"@echo off\r\nhicrlf\r\n"),
            (
                "T6.BAT",
                b"echo a\r\nfor %%a in (1 2) do echo %%a\r\necho b",
            ),
            ("T7.BAT", b"echo a\r\n\r\n\r\necho b\r\n"),
            ("T8.BAT", b"cls\r\necho a\r\n"),
            ("T9.BAT", b"@echo off\r\ncls\r\necho on\r\necho a\r\n"),
        ],
    );
    screen_after_typing(&dir, lines)
}

/// The screen after typing `lines` at the prompt of a new machine whose C:
/// is `dir`.
fn screen_after_typing(dir: &Path, lines: &[&str]) -> String {
    let mut cpu = machine(dir);
    for line in lines {
        type_line(&mut cpu, format!("{}\r", line).as_bytes());
        let idle = run_until(&mut cpu, 2000, |cpu| {
            !cpu.batch.is_active() && cpu.shell_idle()
        });
        assert!(idle, "{}", line);
    }
    screen(&cpu)
}

// The screens below are MS-DOS 6.22's COMMAND.COM's, booted from its
// floppy, with the same programs and batch files.

#[test]
fn the_prompt_comes_after_a_cr_lf_once_a_command_has_run() {
    // A program whose output ends with a CR alone keeps its last line
    // (Ultima VII's goodbye); one that ends with CR LF gets an empty line
    // before the prompt, as a built-in command does. An empty line gets
    // none, and neither does CLS.
    assert_eq!(
        screen_after("crlf_program", &["hicr", "hicrlf", "", "echo hi"]),
        "C:\\>hicr\nhi\nC:\\>hicrlf\nhi\n\nC:\\>\nC:\\>echo hi\nhi\n\nC:\\>"
    );
    assert_eq!(screen_after("crlf_cls", &["echo hi", "cls"]), "C:\\>");
    assert_eq!(
        screen_after("crlf_missing", &["nothere"]),
        "C:\\>nothere\nBad command or file name.\n\nC:\\>"
    );
    // With ECHO off there is no prompt, and no CR LF before it.
    assert_eq!(
        screen_after("crlf_echo_off", &["echo off", "echo x", "echo on"]),
        "C:\\>echo off\necho x\nx\necho on\n\nC:\\>"
    );
    // A FOR at the prompt shows each command it runs.
    assert_eq!(
        screen_after("crlf_for", &["for %a in (1 2) do echo %a"]),
        "C:\\>for %a in (1 2) do echo %a\n\nC:\\>echo 1\n1\n\nC:\\>echo 2\n2\n\nC:\\>"
    );
}

#[test]
fn batch_lines_are_echoed_between_cr_lfs_as_command_com_does() {
    // An empty line is echoed as a prompt alone, and the line after it
    // comes without the CR LF before it. The end of a file whose last
    // line ends with CR LF is one more empty line.
    assert_eq!(
        screen_after("crlf_t1", &["t1"]),
        "C:\\>t1\n\nC:\\>echo a\na\n\nC:\\>echo hi\nhi\n\nC:\\>\nC:\\>rem x\ny\n\nC:\\>hicr\nhi\nC:\\>\nC:\\>"
    );
    // A label is never echoed; a file without CR LF after its last line
    // ends with it, and the prompt comes after a CR LF.
    assert_eq!(
        screen_after("crlf_t2", &["t2"]),
        "C:\\>t2\n\nC:\\>echo a\na\n\nC:\\>echo b\nb\n\nC:\\>"
    );
    assert_eq!(
        screen_after("crlf_t3", &["t3", "t4", "t5"]),
        "C:\\>t3\na\nC:\\>t4\na\n\nC:\\>t5\nhi\nC:\\>"
    );
    // A FOR that ends in a batch file prints CR LF.
    assert_eq!(
        screen_after("crlf_t6", &["t6"]),
        "C:\\>t6\n\nC:\\>echo a\na\n\nC:\\>for %a in (1 2) do echo %a\n\nC:\\>echo 1\n1\n\n\
         C:\\>echo 2\n2\n\n\nC:\\>echo b\nb\n\nC:\\>"
    );
    assert_eq!(
        screen_after("crlf_t7", &["t7"]),
        "C:\\>t7\n\nC:\\>echo a\na\n\nC:\\>\nC:\\>\nC:\\>echo b\nb\n\nC:\\>\nC:\\>"
    );
    // After CLS the next line echoed comes on the top line, even with
    // lines run unechoed between.
    assert_eq!(
        screen_after("crlf_t8", &["t8"]),
        "C:\\>echo a\na\n\nC:\\>\nC:\\>"
    );
    assert_eq!(
        screen_after("crlf_t9", &["t9"]),
        "C:\\>echo a\na\n\nC:\\>\nC:\\>"
    );
}

/// A .COM program that writes a byte 16 paragraphs below the end of its
/// memory, where COMMAND.COM's transient part is, and exits.
fn writes_at_the_top() -> Vec<u8> {
    #[rustfmt::skip]
    let program = vec![
        0xA1, 0x02, 0x00,                   // MOV AX, [0002h]: its end
        0x2D, 0x10, 0x00,                   // SUB AX, 16
        0x8E, 0xC0,                         // MOV ES, AX
        0x26, 0xC6, 0x06, 0x00, 0x00, 0x00, // MOV BYTE PTR ES:[0], 0
        0xB8, 0x00, 0x4C, 0xCD, 0x21,       // MOV AX, 4C00h; INT 21h
    ];
    program
}

/// An .EXE program that asks for all the memory there is and exits, as the
/// probe's NOP.EXE does.
fn exe_that_exits() -> Vec<u8> {
    let code = [0xB8, 0x00, 0x4C, 0xCD, 0x21]; // MOV AX, 4C00h; INT 21h
    let mut exe = vec![0u8; 0x20];
    exe[0..2].copy_from_slice(b"MZ");
    exe[2..4].copy_from_slice(&(0x20 + code.len() as u16).to_le_bytes()); // last page
    exe[4..6].copy_from_slice(&1u16.to_le_bytes()); // pages
    exe[8..10].copy_from_slice(&2u16.to_le_bytes()); // header paragraphs
    exe[10..12].copy_from_slice(&0x10u16.to_le_bytes()); // minimum allocation
    exe[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes()); // maximum
    exe[16..18].copy_from_slice(&0x100u16.to_le_bytes()); // SP
    exe.extend_from_slice(&code);
    exe
}

/// The screen after typing `lines` at the prompt of a new machine whose C:
/// holds the programs TOP.COM (`writes_at_the_top`), SUBCMD.COM (which runs
/// COMMAND /C REM), NOP.COM and NOPX.EXE (which write nothing there) and
/// batch files that run them.
fn screen_after_reload(name: &str, lines: &[&str]) -> String {
    let dir = scratch(
        name,
        &[
            ("TOP.COM", &writes_at_the_top()),
            ("SUBCMD.COM", &shell_out(" /C REM")),
            ("NOP.COM", &exits_with(0)),
            ("NOPX.EXE", &exe_that_exits()),
            ("X.BAT", b"nopx\r\n"),
            ("E.BAT", b"subcmd\r\n"),
            ("M.BAT", b"top\r\n"),
            ("N.BAT", b"nop\r\n"),
            ("C.BAT", b"command /c rem\r\n"),
            ("F.BAT", b"subcmd\r\nnop\r\n"),
            ("G.BAT", b"top\r\nrem\r\n"),
            ("H.BAT", b"top\r\n\r\n"),
            ("I.BAT", b"top\r\n:end\r\n"),
            ("J.BAT", b"@echo off\r\ntop\r\n"),
            ("K.BAT", b"top"),
            ("L.BAT", b"call m\r\n"),
        ],
    );
    screen_after_typing(&dir, lines)
}

// MS-DOS 6.22's screens, from the same programs and batch files: its
// COMMAND.COM reloads its transient part after a program that wrote over
// it or ran another COMMAND.COM, and then echoes the empty line at the end
// of a batch file with one more CR LF after it, until it reads a line.

#[test]
fn the_end_of_a_batch_file_after_a_reload_gets_one_more_cr_lf() {
    // A program that leaves the transient part alone: no CR LF more.
    assert_eq!(
        screen_after_reload("reload_none", &["n"]),
        "C:\\>n\n\nC:\\>nop\n\nC:\\>\nC:\\>"
    );
    // Nor does an .EXE program's.
    assert_eq!(
        screen_after_reload("reload_exe", &["x"]),
        "C:\\>x\n\nC:\\>nopx\n\nC:\\>\nC:\\>"
    );
    // One that wrote over it, one that ran COMMAND /C (Bilingual
    // Adventure's interpreter), and COMMAND /C run from the batch file.
    assert_eq!(
        screen_after_reload("reload_top", &["m"]),
        "C:\\>m\n\nC:\\>top\n\nC:\\>\n\nC:\\>"
    );
    assert_eq!(
        screen_after_reload("reload_subcmd", &["e", "nop"]),
        "C:\\>e\n\nC:\\>subcmd\n\nC:\\>\n\nC:\\>nop\n\nC:\\>"
    );
    assert_eq!(
        screen_after_reload("reload_command", &["c"]),
        "C:\\>c\n\nC:\\>command /c rem\n\nC:\\>\n\nC:\\>"
    );
    // At the prompt, a line typed after the program.
    assert_eq!(screen_after_reload("reload_typed", &["subcmd"]), "C:\\>subcmd\n\nC:\\>");
    // A line read after the program: another program, a built-in, an
    // empty line, a label.
    assert_eq!(
        screen_after_reload("reload_then_nop", &["f"]),
        "C:\\>f\n\nC:\\>subcmd\n\nC:\\>nop\n\nC:\\>\nC:\\>"
    );
    assert_eq!(
        screen_after_reload("reload_then_rem", &["g"]),
        "C:\\>g\n\nC:\\>top\n\nC:\\>rem\n\nC:\\>\nC:\\>"
    );
    assert_eq!(
        screen_after_reload("reload_then_empty", &["h"]),
        "C:\\>h\n\nC:\\>top\n\nC:\\>\nC:\\>\nC:\\>"
    );
    assert_eq!(
        screen_after_reload("reload_then_label", &["i"]),
        "C:\\>i\n\nC:\\>top\n\nC:\\>\nC:\\>"
    );
    // With ECHO off the end isn't echoed, and gets none.
    assert_eq!(screen_after_reload("reload_echo_off", &["j"]), "C:\\>j\nC:\\>");
    // A file without CR LF after its last line has no empty line to end.
    assert_eq!(
        screen_after_reload("reload_no_end", &["k"]),
        "C:\\>k\n\nC:\\>top\n\nC:\\>"
    );
    // A CALLed file's end and its caller's, with no line read between.
    assert_eq!(
        screen_after_reload("reload_call", &["l"]),
        "C:\\>l\n\nC:\\>call m\n\nC:\\>top\n\nC:\\>\n\nC:\\>\n\nC:\\>"
    );
}

#[test]
fn output_and_input_can_be_redirected() {
    #[rustfmt::skip]
    let hello = [
        0xB4, 0x09, 0xBA, 0x09, 0x01,   // MOV AH, 09h; MOV DX, 0109h
        0xCD, 0x21,                     // INT 21h
        0xCD, 0x20,                     // INT 20h
        b'h', b'i', b'\r', b'\n', b'$',
    ];
    #[rustfmt::skip]
    let echo = [
        // Read up to 20 bytes of standard input to 0200h and write them out.
        0xB4, 0x3F, 0x31, 0xDB, 0xB9, 0x14, 0x00, 0xBA, 0x00, 0x02, 0xCD, 0x21,
        0x89, 0xC1, 0xB4, 0x40, 0xBB, 0x01, 0x00, 0xCD, 0x21,
        0xCD, 0x20,
    ];
    let dir = scratch("redirect", &[("HELLO.COM", &hello), ("ECHOIN.COM", &echo), ("IN.TXT", b"from a file")]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines([
        "@echo first > OUT.TXT",
        "@echo second>>OUT.TXT",
        "@dir > NUL",
        "@md SUB > NUL",
        "@dir >nul:",
        "@HELLO > nul:",
        "@HELLO > PROG.TXT",
        "@HELLO >> PROG.TXT",
        "@ECHOIN < IN.TXT > COPY.TXT",
        "@echo shown",
    ]);
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("OUT.TXT")).unwrap(), b"first\r\nsecond\r\n");
    assert!(dir.join("SUB").is_dir(), "> NUL isn't the directory's name");
    assert_eq!(fs::read(dir.join("PROG.TXT")).unwrap(), b"hi\r\nhi\r\n");
    assert_eq!(fs::read(dir.join("COPY.TXT")).unwrap(), b"from a file");
    let screen = screen(&cpu);
    assert!(!screen.contains("hi") && !screen.contains("Volume"), "{}", screen);
    assert!(!screen.contains("File creation error"), "NUL: is NUL: {}", screen);
    assert!(screen.contains("shown"), "{}", screen);
}

#[test]
fn a_command_that_is_not_found_still_makes_its_output_file() {
    // DOSBox's shell, as COMMAND.COM, opens the file before it looks for
    // the program: Wolf runs `POWER.EXE > C:POWERFL` through COMMAND.COM
    // and opens the file whether POWER.EXE is there or not.
    let dir = scratch("redirect_not_found", &[("KEPT.TXT", b"kept")]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines([
        "@NOSUCH > C:MADE.TXT",
        "@NOSUCH >> KEPT.TXT",
        "@NOSUCH >> ADDED.TXT",
        "@NOSUCH > NUL",
    ]);
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("MADE.TXT")).unwrap(), b"");
    assert_eq!(fs::read(dir.join("KEPT.TXT")).unwrap(), b"kept");
    assert_eq!(fs::read(dir.join("ADDED.TXT")).unwrap(), b"");
    assert!(!dir.join("NUL").exists());
    let screen = screen(&cpu);
    assert_eq!(screen.matches("Bad command or file name.").count(), 4, "{}", screen);
}

#[test]
fn a_batch_file_started_with_a_redirection_makes_its_output_file() {
    // COMMAND.COM makes the file before it looks for the command, and a
    // batch file's own output still goes to the screen.
    let dir = scratch(
        "redirect_batch",
        &[("SUB.BAT", b"@echo from the batch\r\n")],
    );
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@SUB > BATOUT.TXT"]);
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("BATOUT.TXT")).unwrap(), b"");
    let screen = screen(&cpu);
    assert!(screen.contains("from the batch"), "{}", screen);
}

/// A secondary COMMAND.COM starts a program from a disk image's folder with
/// a letter beyond ASCII in its name, and one with such a name of its own.
/// Windows 98 SE's finds programs by both, shown with Win32 ones
/// (fixtures/probe-dos-command-line).
#[test]
fn command_c_starts_programs_with_a_letter_beyond_ascii_in_their_path() {
    let dir = scratch("command_c_beyond_ascii", &[]);
    let hi = prints(b"hi$");
    let files: [(&str, &[u8]); 2] = [("CAF_.COM", &hi), ("_T\\CHILD.COM", &hi)];
    let mut bytes = fatimage::image(fatimage::FLOPPY_1440, None, &[], &files);
    for (name, letter) in [(b"CAF_    COM", 3), (b"_T         ", 0)] {
        let at = bytes.windows(11).position(|entry| entry == name).unwrap();
        bytes[at + letter] = 0x90;
    }
    let image = fatimage::write(&fatimage::scratch("command_c_beyond_ascii"), "a.img", &bytes);
    let mut cpu = machine(&dir);
    cpu.bus.mount_drive(0, &image, MountOptions::default(), true).unwrap();
    cpu.queue_batch_lines([
        "@A:",
        "@COMMAND /C CAF\u{90} >C:\\NAME.TXT",
        "@CD \u{90}T",
        "@COMMAND /C CHILD >C:\\FOLDER.TXT",
    ]);
    run_batch_files(&mut cpu);
    for out in ["NAME.TXT", "FOLDER.TXT"] {
        assert_eq!(fs::read(dir.join(out)).unwrap(), b"hi", "{out}: {}", screen(&cpu));
    }
}

/// A .COM program that copies up to 20 bytes of standard input to standard
/// output.
const ECHO_IN: [u8; 23] = [
    0xB4, 0x3F, 0x31, 0xDB, 0xB9, 0x14, 0x00, 0xBA, 0x00, 0x02, 0xCD, 0x21,
    0x89, 0xC1, 0xB4, 0x40, 0xBB, 0x01, 0x00, 0xCD, 0x21,
    0xCD, 0x20,
];

/// The names in `dir` that pipes left behind.
fn pipe_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.to_ascii_uppercase().ends_with(".$$$"))
        .collect()
}

#[test]
fn pipes_hand_output_to_the_next_command_through_files() {
    let dir = scratch(
        "pipes",
        &[
            ("ECHOIN.COM", &ECHO_IN),
            ("IN.TXT", b"from a file"),
            ("LIST.TXT", b"pear\r\napple\r\nBanana\r\ncherry\r\n"),
            ("T.BAT", b"@echo off\r\ntype %1 | find \"an\"\r\necho after\r\n"),
            ("PIPED.COM", &shell_out(" /C TYPE IN.TXT | ECHOIN > SHELL.TXT")),
        ],
    );
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines([
        "@TYPE IN.TXT | ECHOIN > P1.TXT",
        "@TYPE IN.TXT | ECHOIN | ECHOIN>P2.TXT",
        "@TYPE LIST.TXT | SORT | FIND /V \"e\" > P3.TXT",
        "@SORT /R < LIST.TXT > P4.TXT",
        "@FIND /C /I \"A\" LIST.TXT > P5.TXT",
        "@ECHO \"a|b\" > P6.TXT",
        "@REM nothing | here",
        "@CALL T LIST.TXT",
        "@PIPED",
    ]);
    run_batch_files(&mut cpu);
    assert_eq!(fs::read(dir.join("P1.TXT")).unwrap(), b"from a file");
    assert_eq!(fs::read(dir.join("P2.TXT")).unwrap(), b"from a file");
    assert_eq!(fs::read(dir.join("P3.TXT")).unwrap(), b"Banana\r\n");
    assert_eq!(fs::read(dir.join("P4.TXT")).unwrap(), b"pear\r\ncherry\r\nBanana\r\napple\r\n");
    assert_eq!(fs::read(dir.join("P5.TXT")).unwrap(), b"\r\n---------- LIST.TXT: 3\r\n");
    assert_eq!(fs::read(dir.join("P6.TXT")).unwrap(), b"\"a|b\"\r\n");
    assert_eq!(fs::read(dir.join("SHELL.TXT")).ok(), Some(b"from a file".to_vec()), "a pipe in COMMAND /C: {}", screen(&cpu));
    assert!(screen(&cpu).contains("Banana\nafter"), "{}", screen(&cpu));
    assert!(pipe_files(&dir).is_empty(), "the pipes' files are deleted: {:?}", pipe_files(&dir));
}

/// A pipe's files go to the folder TEMP names, also where a redirection's
/// name would end in the middle of it: at a '/' or a blank.
#[test]
fn a_pipe_takes_a_temp_with_a_slash_and_a_blank() {
    let dir = scratch("pipe_temp", &[("IN.TXT", b"from a file")]);
    fs::create_dir(dir.join("My Temp")).unwrap();
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines([
        "@SET TEMP=C:/My Temp",
        "@TYPE IN.TXT | FIND \"from\" > OUT.TXT",
        "@ECHO done",
    ]);
    run_batch_files(&mut cpu);
    let out = fs::read(dir.join("OUT.TXT")).unwrap();
    assert!(out.starts_with(b"from a file"), "{}", screen(&cpu));
    assert!(pipe_files(&dir.join("My Temp")).is_empty());
}

#[test]
fn find_sets_the_errorlevel_and_input_answers_choice() {
    let dir = scratch("find_errorlevel", &[("A.TXT", b"one\r\ntwo\r\n")]);
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@FIND \"three\" A.TXT > NUL"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 1);
    cpu.queue_batch_lines(["@FIND \"two\" < A.TXT > NUL"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 0);
    cpu.queue_batch_lines(["@FIND \"two\" MISSING.TXT"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 2);
    assert!(screen(&cpu).contains("File not found - MISSING.TXT"), "{}", screen(&cpu));

    cpu.queue_batch_lines(["@ECHO n| CHOICE /C:yn Go on", "@ECHO done"]);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 2);
    assert!(screen(&cpu).contains("Go on[Y,N]?N\ndone"), "{}", screen(&cpu));
    assert!(pipe_files(&dir).is_empty());
}

#[test]
fn more_shows_a_screenful_at_a_time() {
    let text: String = (1..=30).map(|n| format!("line {}\r\n", n)).collect();
    let dir = scratch("more", &[("LONG.TXT", text.as_bytes())]);
    let mut cpu = machine(&dir);
    type_line(&mut cpu, b"type long.txt | more\r");
    run_until(&mut cpu, 200, |_| false);
    let rows = rows(&cpu);
    assert_eq!(rows[23], "line 24", "{:?}", rows);
    assert_eq!(rows[24], "-- More --");
    assert!(cpu.shell_wait.is_some());

    rust_dos::keyboard::queue_typed_keystroke(&mut cpu, 0x3920);
    run_batch_files(&mut cpu);
    let text = screen(&cpu);
    assert!(
        text.contains("line 24\nline 25") && text.ends_with("line 30\n\nC:\\>"),
        "{}",
        text
    );
    assert!(!text.contains("More"), "{}", text);
    assert!(pipe_files(&dir).is_empty());
}

/// What a CONFIG -SET waiting in the batch file asks the frontend for.
fn requested(cpu: &Cpu) -> Vec<(&str, &str, &str)> {
    match &cpu.shell_wait {
        Some(ShellWait::Settings { requests, .. }) => {
            requests.iter().map(|(s, k, v)| (s.as_str(), k.as_str(), v.as_str())).collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn config_set_waits_for_the_frontend_to_take_its_settings() {
    let bat = b"@echo off\r\nCONFIG -set \"composite=on\"\r\n\
        config -set cpu cycles 9000\r\necho after\r\n";
    let dir = scratch("config_set", &[("T.BAT", bat)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_until(&mut cpu, 100, |_| false);
    assert_eq!(requested(&cpu), [("emulator", "composite", "on")]);
    assert!(!screen(&cpu).contains("after"), "{}", screen(&cpu));
    // The frontend takes them, and the next line runs.
    assert_eq!(shell::take_settings(&mut cpu).len(), 1);
    run_until(&mut cpu, 200, |cpu| !requested(cpu).is_empty());
    assert_eq!(requested(&cpu), [("emulator", "cycles", "9000")]);
    assert!(!screen(&cpu).contains("after"), "{}", screen(&cpu));
    shell::take_settings(&mut cpu);
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("after"), "{}", screen(&cpu));
}

/// A state saved while the batch file waits has the settings asked for,
/// and the frontend of the machine it is loaded into takes them.
#[test]
fn config_set_waiting_is_saved_in_states() {
    let bat = b"@echo off\r\nconfig -set composite=on\r\necho after\r\n";
    let dir = scratch("config_set_state", &[("T.BAT", bat)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_until(&mut cpu, 100, |cpu| !requested(cpu).is_empty());
    let state = rust_dos::savestate::machine::save(&cpu);

    let mut cpu = Cpu::new(dir.clone());
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(requested(&cpu), [("emulator", "composite", "on")]);
    run_until(&mut cpu, 100, |_| false);
    assert!(!screen(&cpu).contains("after"), "{}", screen(&cpu));
    shell::take_settings(&mut cpu);
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("after"), "{}", screen(&cpu));
}

#[test]
fn config_set_goes_on_without_a_frontend_to_take_its_settings() {
    let bat = b"@echo off\r\nconfig -set composite=on\r\necho after\r\n";
    let dir = scratch("config_set_alone", &[("T.BAT", bat)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    assert!(screen(&cpu).contains("after"), "{}", screen(&cpu));
    assert!(cpu.shell_wait.is_none(), "nothing takes them later");
}

#[test]
fn config_says_what_it_can_t_set() {
    let bat = b"@echo off\r\nconfig -set \"nosuch=1\"\r\nconfig -get cpu\r\n\
        config -set dosbox memsize 32\r\necho after\r\n";
    let dir = scratch("config_unknown", &[("T.BAT", bat)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let text = screen(&cpu);
    assert!(text.contains("CONFIG: rust-dos has no setting like nosuch=1"), "{}", text);
    assert!(text.contains("CONFIG: only CONFIG -SET"), "{}", text);
    // DOSBox can't change the memory at run time either.
    assert!(text.contains("CONFIG: memsize can't be changed while the machine runs"), "{}", text);
    assert!(text.contains("after"), "{}", text);
}

/// DOSBox's CONFIG is a program on Z:, which a game's own CONFIG (its
/// setup) in the current directory comes before.
#[test]
fn a_program_called_config_runs_instead_of_the_command() {
    let bat = b"@echo off\r\nconfig -set cycles=9000\r\n";
    let files: &[(&str, &[u8])] = &[("CONFIG.COM", &exits_with(7)), ("T.BAT", bat)];
    let dir = scratch("config_program", files);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 7);
}

/// Z: comes first on DOSBox's PATH, so its CONFIG runs before one in a
/// directory of the PATH.
#[test]
fn config_comes_before_a_program_of_its_name_on_the_path() {
    let bat = b"@echo off\r\nset PATH=C:\\BIN\r\nconfig -set cycles=9000\r\necho after\r\n";
    let dir = scratch("config_on_path", &[("T.BAT", bat)]);
    fs::create_dir_all(dir.join("BIN")).unwrap();
    fs::write(dir.join("BIN").join("CONFIG.COM"), exits_with(7)).unwrap();
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    assert!(run_until(&mut cpu, 200, |cpu| !requested(cpu).is_empty()));
    shell::take_settings(&mut cpu);
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 0);
    assert!(screen(&cpu).contains("after"), "{}", screen(&cpu));
}

/// MODE stands for MS-DOS's MODE.COM: Ultimate Domain's ULTIMATE.BAT runs
/// `mode co80` after the game, which prints nothing (#1825).
#[test]
fn mode_co80_in_a_batch_file_prints_nothing() {
    let bat = b"@echo off\r\nmode co80\r\necho after\r\n";
    let dir = scratch("mode_co80", &[("ULTIMATE.BAT", bat)]);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("ULTIMATE".into());
    run_batch_files(&mut cpu);
    let text = screen(&cpu);
    assert!(!text.contains("Bad command"), "{}", text);
    assert!(
        text.starts_with("after"),
        "MODE CO80 clears the screen: {}",
        text
    );
}

/// MS-DOS has MODE in C:\DOS, so a MODE.COM on the PATH runs instead of
/// the command, as one in the current directory does.
#[test]
fn a_program_called_mode_on_the_path_runs_instead_of_the_command() {
    let bat = b"@echo off\r\nset PATH=C:\\BIN\r\nmode co80\r\n";
    let dir = scratch("mode_on_path", &[("T.BAT", bat)]);
    fs::create_dir_all(dir.join("BIN")).unwrap();
    fs::write(dir.join("BIN").join("MODE.COM"), exits_with(7)).unwrap();
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 7);

    let files: &[(&str, &[u8])] = &[
        ("T.BAT", b"@echo off\r\nmode co80\r\n"),
        ("MODE.COM", &exits_with(5)),
    ];
    let dir = scratch("mode_here", files);
    let mut cpu = machine(&dir);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    assert_eq!(cpu.errorlevel, 5);
}

/// With `almanac_auto_lookup`, `win game` at the prompt asks the almanac
/// about the game before it starts, as `game` does.
#[test]
fn win_asks_the_almanac_about_the_program_first() {
    let dir = scratch("win_almanac", &[("GAME.EXE", &exits_with(4))]);
    let mut cpu = machine(&dir);
    cpu.bus.win32.enabled = true;
    cpu.almanac.auto = true;
    rust_dos::exec::run_command_line(&mut cpu, "win game");
    let asked = rust_dos::almanac::waiting(&cpu).map(str::to_ascii_uppercase);
    assert!(asked.is_some_and(|p| p.ends_with("GAME.EXE")), "{}", screen(&cpu));
}

/// A program that starts with the almanac's settings, while nothing else is
/// looked up, waits again at its next start. It used to start at once then,
/// with the player's own settings.
#[test]
fn a_program_waits_for_the_almanac_at_each_start() {
    let dir = scratch("almanac_again", &[("GAME.COM", &exits_with(4))]);
    let mut cpu = machine(&dir);
    for start in 1..=2 {
        cpu.errorlevel = 0;
        cpu.almanac.auto = true;
        rust_dos::exec::run_command_line(&mut cpu, "game");
        assert!(rust_dos::almanac::waiting(&cpu).is_some(), "start {start}");
        cpu.almanac.answer = Some("with its settings".into());
        cpu.almanac.auto = false;
        assert!(!rust_dos::almanac::tick(&mut cpu));
        run_batch_files(&mut cpu);
        assert_eq!(cpu.errorlevel, 4, "start {start}");
    }
}

/// A '/' after `>` and `<` separates folders, as rust-dos has always had
/// it. Windows 98 SE ends the name there.
#[test]
fn a_redirection_takes_a_path_with_slashes() {
    let root = scratch("slash_output", &[("LIST.TXT", b"b\r\na\r\n")]);
    let game = root.join("GAME");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("A.TXT"), "a").unwrap();
    let mut cpu = Cpu::new(root.clone());
    for line in [
        "ECHO y>GAME/FOO",
        "ECHO z>>GAME/A.TXT",
        "CD GAME",
        "ECHO x>C:/FOO",
        "FIND \"a\" <A.TXT >/B",
        // The list is read before it is written over.
        "SORT </LIST.TXT >/LIST.TXT",
    ] {
        exec::run_command_line(&mut cpu, line);
    }
    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap_or_default();
    assert_eq!([read("FOO"), read("GAME/FOO"), read("GAME/A.TXT")], ["x\r\n", "y\r\n", "az\r\n"]);
    assert!(read("B").contains("az"), "{}", screen(&cpu));
    assert_eq!(read("LIST.TXT"), "a\r\nb\r\n");
    let _ = fs::remove_dir_all(&root);
}

/// Each command of a FOR makes its own output file
/// (fixtures/probe-quoted-names, [382], [383]). An IF's is made when the
/// command runs, unlike Windows 98 SE's ([377] to [380]): a false condition
/// leaves the file as it is.
#[test]
fn for_and_if_leave_the_output_file_to_their_command() {
    let batch = b"@ECHO OFF\r\n\
        FOR %%A IN (1 2) DO ECHO %%A>L.TXT\r\n\
        IF NOT EXIST M.TXT ECHO y>M.TXT\r\n\
        IF NOT EXIST M.TXT ECHO z>M.TXT\r\n\
        IF EXIST NONE.TXT ECHO z>N.TXT\r\n\
        IF EXIST M.TXT ECHO more>>M.TXT\r\n\
        FOR %%A IN (L.TXT) DO DEL %%A >NONE\\X.TXT\r\n";
    let root = scratch("for_if_output", &[("T.BAT", batch)]);
    let mut cpu = machine(&root);
    cpu.pending_command = Some("T".into());
    run_batch_files(&mut cpu);
    let read = |name: &str| fs::read_to_string(root.join(name)).ok();
    assert_eq!(read("L.TXT").as_deref(), Some("2\r\n"), "{}", screen(&cpu));
    assert_eq!(read("M.TXT").as_deref(), Some("y\r\nmore\r\n"));
    assert_eq!(read("N.TXT"), None);
    let _ = fs::remove_dir_all(&root);
}

/// COMMAND /C gives 0, whatever its command or batch file ended with, as on
/// Windows 98 SE and in its DOS (cases o1 to o3 of
/// fixtures/probe-dos-starts-windows).
#[test]
fn command_c_gives_0() {
    let inner = b"@NINE\r\n";
    let files: &[(&str, &[u8])] = &[("INNER.BAT", inner), ("NINE.COM", &exits_with(9))];
    let dir = scratch("command_exit_code", files);
    let mut cpu = machine(&dir);
    let level = "@IF ERRORLEVEL 9 ECHO nine>>OUT.TXT";
    let mut lines = Vec::new();
    for line in ["@NINE", "@COMMAND /C NINE", "@COMMAND /C INNER"] {
        lines.extend(["@NINE", line, level, "@ECHO next>>OUT.TXT"]);
    }
    cpu.queue_batch_lines(lines);
    run_batch_files(&mut cpu);
    let out = fs::read_to_string(dir.join("OUT.TXT")).unwrap();
    assert_eq!(out, "nine\r\nnext\r\nnext\r\nnext\r\n");
}

/// A secondary COMMAND.COM has its own environment, a copy of the one it
/// was started with. SET changes it for the programs it runs, which didn't
/// get such a variable, and not for the shell or the program that started
/// it (case g1 of fixtures/probe-dos-starts-windows, on Windows 98 SE).
#[test]
fn a_secondary_command_com_has_an_environment_of_its_own() {
    // Ends with 1 if its environment has "V=2" at the start of a string,
    // else 0.
    let looks = {
        use rust_dos::asm16::Asm;
        let mut a = Asm::new(0x100);
        a.op(&[0x8E, 0x06, 0x2C, 0x00]); // MOV ES, [2Ch]
        a.op(&[0x31, 0xFF]); // XOR DI, DI
        a.label("NEXT");
        a.op(&[0x26, 0x80, 0x3D, 0x00]); // CMP BYTE ES:[DI], 0
        a.jump(0x74, "NO");
        a.op(&[0x26, 0x81, 0x3D, b'V', b'=']); // CMP WORD ES:[DI], 'V='
        a.jump(0x75, "SKIP");
        a.op(&[0x26, 0x80, 0x7D, 0x02, b'2']); // CMP BYTE ES:[DI+2], '2'
        a.jump(0x74, "YES");
        a.label("SKIP");
        a.op(&[0x47, 0x26, 0x80, 0x7D, 0xFF, 0x00]); // INC DI; CMP BYTE ES:[DI-1], 0
        a.jump(0x75, "SKIP");
        a.jump(0xEB, "NEXT");
        a.label("NO");
        a.op(&[0xB8, 0x00, 0x4C, 0xCD, 0x21]);
        a.label("YES");
        a.op(&[0xB8, 0x01, 0x4C, 0xCD, 0x21]);
        a.finish()
    };
    let inner = b"@echo off\r\nLOOKS\r\nif errorlevel 1 echo early>OUT.TXT\r\n\
        set V=2\r\necho %V%>>OUT.TXT\r\nLOOKS\r\nif errorlevel 1 echo has it>>OUT.TXT\r\n";
    let dir = scratch(
        "command_environment",
        &[
            ("SH.COM", &shell_out(" /C INNER.BAT")),
            ("INNER.BAT", inner),
            ("LOOKS.COM", &looks),
        ],
    );
    let mut cpu = machine(&dir);
    cpu.queue_batch_lines(["@SET V=1", "@SH", "@ECHO outside %V%>>OUT.TXT"]);
    run_batch_files(&mut cpu);
    let out = fs::read_to_string(dir.join("OUT.TXT")).unwrap();
    assert_eq!(out, "2\r\nhas it\r\noutside 1\r\n");
}
