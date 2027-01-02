//! `game_fixes`: the memory fixes are applied when a program resets the
//! DSP, the patched Sound Blaster drivers mix around the centre line, and
//! Jukebox Adventure's music player gets past effect Bxx, and Lands of
//! Lore 2's launchers, patched as they load, start the game with 32 MB
//! of virtual memory, and Whale's Voyage's CD intro, patched as it
//! loads, keeps its code through its VESA mode query, and Jungle Jack's
//! FM music driver, patched as it looks for the chip, writes the OPL's
//! registers without reading its status in between, and Rebel Assault
//! II's launcher, patched as DOS reads it, sets its Gravis UltraSound's
//! mixer instead of rewriting the timer's count, and Pajama Sam's data
//! file, patched as DOS reads it, hides one more sock in a new game. The
//! fixes that skip a program at EXEC are tested in exec_tests.rs.

use crate::pmrig;
use rust_dos::cpu::Cpu;
use rust_dos::exec::{NoHook, run_batch};
use rust_dos::game_fixes::{CodePatch, Kind, by_name};
use std::path::{Path, PathBuf};

/// The driver's code segment in these tests.
const CS: u16 = 0x2000;
const BASE: usize = (CS as usize) << 4;

/// Where the tests run each driver's code, by offset in its segment.
struct Layout {
    /// The fix's name.
    name: &'static str,
    /// Code around the patches that the tests run: xor cl,cl before the
    /// volume table's loop, mov al,es:[di] before and stosb / loop after
    /// the effect conversion, and what follows a patch the tests run on.
    around: &'static [(usize, &'static [u8])],
    /// The volume table's loops, from xor cl,cl to the end.
    volume_table: (u16, u16),
    /// The effect conversion's loop, from its first instruction to the end.
    effects: (u16, u16),
    /// The fill of a block without an effect.
    silence: (u16, u16),
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        name: "prehistorik2-sb-mix",
        around: &[
            (0x1E8E, &[0x32, 0xC9]),
            (0x1F3F, &[0x26, 0x8A, 0x05]),
            (0x1F48, &[0xAA, 0xE2, 0xF4]),
        ],
        volume_table: (0x1E8E, 0x1EB1),
        effects: (0x1F3F, 0x1F4B),
        silence: (0x2112, 0x2119),
    },
    Layout {
        name: "jukebox-sb-mix",
        around: &[
            (0x4278, &[0x32, 0xC9]),
            (0x4332, &[0x26, 0x8A, 0x05]),
            (0x433A, &[0xAA, 0xE2, 0xF5]),
            // The ramp after an effect, up to its rep stosb.
            (
                0x4509,
                &[
                    0xFE, 0xC8, 0x74, 0x05, 0xAA, 0xE2, 0xF9, 0xEB, 0x02, 0xF3, 0xAA,
                ],
            ),
        ],
        volume_table: (0x4278, 0x4292),
        effects: (0x4332, 0x433D),
        silence: (0x4552, 0x4559),
    },
];

/// The code of the fix called `name`.
fn code(name: &str) -> &'static CodePatch {
    match by_name(name).unwrap().kind {
        Kind::MemoryAtSoundReset(code) => code,
        Kind::SkipAtExec { .. }
        | Kind::DosProgramAtLoad { .. }
        | Kind::FileAtRead { .. }
        | Kind::Win32ProgramAtLoad { .. }
        | Kind::Win32BuildsAtLoad(_)
        | Kind::Win32ProgramAfterDecrypt { .. }
        | Kind::Shims { .. }
        | Kind::Win16ProgramAtLoad { .. } => {
            panic!("{name} isn't a memory fix")
        }
    }
}

/// Write the pieces of `code` at CS:0000.
fn load(cpu: &mut Cpu, code: &CodePatch) {
    let pieces = code
        .checks
        .iter()
        .map(|b| (b.at, b.bytes))
        .chain(code.patches.iter().map(|(old, _)| (old.at, old.bytes)));
    for (at, bytes) in pieces {
        for (i, &byte) in bytes.iter().enumerate() {
            cpu.bus.write_8(BASE + at + i, byte);
        }
    }
}

/// A machine with the driver's pieces at CS:0000, and the code around the
/// patches that the tests run.
fn machine(layout: &Layout) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    load(&mut cpu, code(layout.name));
    for &(at, bytes) in layout.around {
        for (i, &byte) in bytes.iter().enumerate() {
            cpu.bus.write_8(BASE + at + i, byte);
        }
    }
    cpu
}

/// Run from CS:`from` until IP is `to`.
fn run(cpu: &mut Cpu, (from, to): (u16, u16)) {
    cpu.set_cs(CS);
    cpu.set_ip(from);
    let mut steps = 0;
    while cpu.ip() != to {
        cpu.step();
        steps += 1;
        assert!(steps < 200_000, "stuck at {:04X}", cpu.ip());
    }
}

fn reset_dsp(cpu: &mut Cpu) {
    cpu.bus.io_write(0x226, 1);
    cpu.bus.io_write(0x226, 0);
}

fn read(cpu: &mut Cpu, addr: usize, len: usize) -> Vec<u8> {
    (0..len).map(|i| cpu.bus.read_8(addr + i)).collect()
}

/// A fix that applies is named once in `game_fixes_applied`, which an
/// almanac report sends: a second DSP reset patches nothing new, and a
/// fix turned off with `game_fixes_off` is never named.
#[test]
fn applied_fixes_are_named_once_for_the_almanac() {
    let mut cpu = machine(&LAYOUTS[0]);
    assert!(cpu.bus.game_fixes_applied.is_empty());
    reset_dsp(&mut cpu);
    reset_dsp(&mut cpu);
    assert_eq!(cpu.bus.game_fixes_applied, ["prehistorik2-sb-mix"]);

    let mut cpu = machine(&LAYOUTS[0]);
    cpu.bus.game_fixes_off = vec!["prehistorik2-sb-mix".to_string()];
    reset_dsp(&mut cpu);
    assert!(cpu.bus.game_fixes_applied.is_empty());
}

/// The fixes a report names go with a save state, whose memory holds
/// their patches, which the fixes don't find again: a load puts back the
/// state's, in this machine or another, and a state of a build that
/// didn't keep them (no `GFIX` section) has none.
#[test]
fn applied_fixes_go_with_a_save_state() {
    use rust_dos::savestate::machine::{load, save};
    let name = ["prehistorik2-sb-mix"];
    let mut cpu = machine(&LAYOUTS[0]);
    let unpatched = save(&cpu);
    reset_dsp(&mut cpu);
    let patched = save(&cpu);
    load(&mut cpu, &unpatched).unwrap();
    assert!(cpu.bus.game_fixes_applied.is_empty());
    load(&mut cpu, &patched).unwrap();
    assert_eq!(cpu.bus.game_fixes_applied, name);
    reset_dsp(&mut cpu);
    assert_eq!(
        cpu.bus.game_fixes_applied, name,
        "the code is patched already"
    );
    let mut other = Cpu::new(PathBuf::from("."));
    load(&mut other, &patched).unwrap();
    assert_eq!(other.bus.game_fixes_applied, name);

    // The section: its tag, version, length and the names.
    let at = patched.windows(4).rposition(|w| w == b"GFIX").unwrap();
    let len = u32::from_le_bytes(patched[at + 6..at + 10].try_into().unwrap());
    let mut older = patched.clone();
    older.drain(at..at + 10 + len as usize);
    load(&mut cpu, &older).unwrap();
    assert!(cpu.bus.game_fixes_applied.is_empty());
}

#[test]
fn the_patched_volume_table_scales_around_the_centre() {
    for layout in &LAYOUTS {
        let mut cpu = machine(layout);
        reset_dsp(&mut cpu);
        cpu.set_es(0x3000);
        cpu.set_di(0x12C1);
        run(&mut cpu, layout.volume_table);
        let table = read(&mut cpu, 0x3_12C1, 65 * 64);
        for volume in 0..=64i32 {
            for sample in 0..64i32 {
                let want = ((sample - 32) * volume).div_euclid(64) as i8;
                assert_eq!(
                    table[(volume * 64 + sample) as usize] as i8,
                    want,
                    "{}: volume {} sample {}",
                    layout.name,
                    volume,
                    sample
                );
            }
        }
        assert_eq!(cpu.bus.read_8(0x3_12C1 + 65 * 64), 0, "{}", layout.name);
    }
}

#[test]
fn the_patched_effects_and_empty_blocks_sit_at_128() {
    for layout in &LAYOUTS {
        let mut cpu = machine(layout);
        reset_dsp(&mut cpu);
        let samples = [0x80u8, 0xFF, 0x00, 0x7F];
        for (i, &s) in samples.iter().enumerate() {
            cpu.bus.write_8(0x4_0000 + i, s);
        }
        cpu.set_es(0x4000);
        cpu.set_di(0);
        cpu.set_cx(samples.len() as u16);
        run(&mut cpu, layout.effects);
        let converted = read(&mut cpu, 0x4_0000, 4);
        assert_eq!(converted, [96, 127, 128, 159], "{}", layout.name);

        // A block without an effect: 168 bytes of 80h.
        cpu.set_es(0x5000);
        cpu.set_di(0);
        cpu.set_cx(0);
        run(&mut cpu, layout.silence);
        let block = read(&mut cpu, 0x5_0000, 0xA9);
        assert!(block[..0xA8].iter().all(|&b| b == 0x80), "{}", layout.name);
        assert_eq!(block[0xA8], 0, "{}", layout.name);
    }
}

#[test]
fn jukebox_adventure_fills_the_rest_of_an_effects_block_with_128() {
    let layout = &LAYOUTS[1];
    let mut cpu = machine(layout);
    reset_dsp(&mut cpu);
    // The effect ended 40 bytes into the block, on a byte far from 128;
    // the driver ramped from there to 0.
    cpu.bus.write_8(0x5_0027, 0xF0);
    cpu.set_es(0x5000);
    cpu.set_di(0x28);
    cpu.set_cx(0xA8 - 0x28);
    run(&mut cpu, (0x4501, 0x4514));
    let block = read(&mut cpu, 0x5_0028, 0x81);
    assert!(block[..0x80].iter().all(|&b| b == 0x80));
    assert_eq!(block[0x80], 0);
}

#[test]
fn prehistorik_2_fills_the_rest_of_an_effects_block_with_128() {
    let layout = &LAYOUTS[0];
    let mut cpu = machine(layout);
    reset_dsp(&mut cpu);
    // The effect filled the block's first 40 bytes, AX of them; the driver
    // filled the rest with 0.
    cpu.set_ax(0x28);
    cpu.set_es(0x5000);
    cpu.set_di(0x28);
    run(&mut cpu, (0x20FB, 0x2108));
    let block = read(&mut cpu, 0x5_0028, 0x81);
    assert!(block[..0x80].iter().all(|&b| b == 0x80));
    assert_eq!(block[0x80], 0);
}

/// Where Prehistorik 2's two music buffers are, by offset from its code
/// segment, and their length.
const PREHISTORIK_2_BUFFERS: (usize, usize) = (0xAEB9, 2 * 0xA8);

#[test]
fn prehistorik_2s_music_buffers_start_at_the_centre() {
    let (at, len) = PREHISTORIK_2_BUFFERS;
    let mut cpu = machine(&LAYOUTS[0]);
    // The driver plays both buffers before it mixes into them, with the
    // zeros they hold until then.
    assert!(read(&mut cpu, BASE + at, len).iter().all(|&b| b == 0));
    reset_dsp(&mut cpu);
    let buffers = read(&mut cpu, BASE + at, len + 1);
    assert!(buffers[..len].iter().all(|&b| b == 0x80));
    assert_eq!(buffers[len], 0);

    // Buffers that hold something else stay as they are, and the code is
    // patched all the same.
    let mut cpu = machine(&LAYOUTS[0]);
    cpu.bus.write_8(BASE + at + 5, 0x7F);
    let before = read(&mut cpu, BASE + at, len);
    reset_dsp(&mut cpu);
    assert_eq!(read(&mut cpu, BASE + at, len), before);
    assert_eq!(cpu.bus.read_8(BASE + 0x222A), 0xEB);
}

#[test]
fn nothing_changes_with_the_fix_off() {
    for layout in &LAYOUTS {
        let mut cpu = machine(layout);
        let before = read(&mut cpu, BASE, 0x4800);
        cpu.bus.game_fixes = false;
        reset_dsp(&mut cpu);
        assert_eq!(read(&mut cpu, BASE, 0x4800), before, "{}", layout.name);
        cpu.bus.game_fixes = true;
        cpu.bus.game_fixes_off = vec![layout.name.to_string()];
        reset_dsp(&mut cpu);
        assert_eq!(read(&mut cpu, BASE, 0x4800), before, "{}", layout.name);
        cpu.bus.game_fixes_off.clear();
        reset_dsp(&mut cpu);
        assert_ne!(read(&mut cpu, BASE, 0x4800), before, "{}", layout.name);
    }
}

/// Jukebox Adventure with both its fixes' code at CS:0000, and DS:0355h's
/// table pointing effect B at its handler, 47D7h.
fn jukebox() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    load(&mut cpu, code("jukebox-sb-mix"));
    load(&mut cpu, code("jukebox-mod-hang"));
    cpu.bus.write_16(BASE + 0x355 + 2 * 0x0B, 0x47D7);
    cpu.set_ds(CS);
    cpu
}

/// Run the music player's effect dispatch for effect `effect` from
/// `cmp bx,0Bh`, for at most `steps` instructions: where IP ends up.
fn dispatch(cpu: &mut Cpu, effect: u16, steps: usize) -> u16 {
    cpu.set_cs(CS);
    cpu.set_ip(0x47B7);
    cpu.set_bx(effect);
    for _ in 0..steps {
        if cpu.ip() == 0x47D7 {
            break;
        }
        cpu.step();
    }
    cpu.ip()
}

#[test]
fn jukebox_adventures_music_player_gets_past_effect_b() {
    let mut cpu = jukebox();
    // As the game shipped: cmp / je round and round.
    assert_ne!(dispatch(&mut cpu, 0x0B, 100), 0x47D7);
    reset_dsp(&mut cpu);
    assert_eq!(dispatch(&mut cpu, 0x0B, 100), 0x47D7);
}

#[test]
fn a_fix_left_out_by_name_stays_out() {
    let mut cpu = jukebox();
    cpu.bus.game_fixes_off = vec!["jukebox-mod-hang".to_string()];
    let volume_table = BASE + 0x427A;
    let before = cpu.bus.read_8(volume_table);
    reset_dsp(&mut cpu);
    // The mix is fixed, the hang isn't.
    assert_ne!(cpu.bus.read_8(volume_table), before);
    assert_ne!(dispatch(&mut cpu, 0x0B, 100), 0x47D7);
    // With game_fixes off, neither is.
    let mut cpu = jukebox();
    cpu.bus.game_fixes = false;
    reset_dsp(&mut cpu);
    assert_eq!(cpu.bus.read_8(volume_table), before);
    assert_ne!(dispatch(&mut cpu, 0x0B, 100), 0x47D7);
}

/// One of Lands of Lore 2's launchers: its file name and size, where its
/// data segment starts in its load module (in paragraphs), and the offset
/// in its code of the loop that appends its DOS/4GW settings.
struct Launcher {
    name: &'static str,
    len: usize,
    data: u8,
    append: u16,
}

const LAUNCHERS: [Launcher; 2] = [
    Launcher {
        name: "LOLG.EXE",
        len: 2847,
        data: 0x21,
        append: 0x1DA,
    },
    Launcher {
        name: "SETUPG.EXE",
        len: 2262,
        data: 0x1E,
        append: 0x1DD,
    },
];

/// The code `lol2-virtual-size` patches the launcher with.
fn lol2_code(launcher: &Launcher) -> &'static CodePatch {
    let Kind::DosProgramAtLoad { programs, .. } = by_name("lol2-virtual-size").unwrap().kind else {
        panic!("lol2-virtual-size patches the launchers as they load");
    };
    programs
        .iter()
        .find(|(name, _)| *name == launcher.name)
        .unwrap()
        .1
}

/// A launcher that does what one of Lands of Lore 2's does with its
/// DOS/4GW settings, with the pieces `lol2-virtual-size` checks at their
/// offsets in the file: it builds an environment of the settings with the
/// launcher's own loop, and EXECs LOLG.DAT with it.
fn lol2_launcher(launcher: &Launcher) -> Vec<u8> {
    let code = lol2_code(launcher);
    // The launcher's size, 512 bytes of header and the load module.
    let mut file = vec![0u8; launcher.len];
    for b in code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old))
    {
        file[b.at..b.at + b.bytes.len()].copy_from_slice(b.bytes);
    }
    let header: [u16; 14] = [
        0x5A4D,
        (file.len() % 512) as u16,
        file.len().div_ceil(512) as u16,
        0,                                        // no relocations
        0x20,                                     // header paragraphs
        0x20,                                     // MINALLOC
        0xFFFF,                                   // MAXALLOC
        (file.len() - 0x200).div_ceil(16) as u16, // SS: after the load module
        0x100,                                    // SP
        0,
        0, // IP
        0, // CS
        0x1C,
        0,
    ];
    for (i, word) in header.iter().enumerate() {
        file[i * 2..i * 2 + 2].copy_from_slice(&word.to_le_bytes());
    }
    let [call_lo, call_hi] = (launcher.append - 0x1E).to_le_bytes();
    #[rustfmt::skip]
    let start = [
        0x8C, 0xC5,             // MOV BP,ES: the PSP
        0x8C, 0xC8,             // MOV AX,CS
        0x05, launcher.data, 0x00, // ADD AX,data: the data segment
        0x8E, 0xD8,             // MOV DS,AX
        0x8E, 0xC5,             // MOV ES,BP
        0xBB, 0x00, 0x01,       // MOV BX,100h
        0xB4, 0x4A,             // MOV AH,4Ah: keep 4 KB
        0xCD, 0x21,             // INT 21h
        0x8C, 0xC8,             // MOV AX,CS
        0x05, 0x60, 0x00,       // ADD AX,60h: the environment's block
        0x8E, 0xC0,             // MOV ES,AX
        0x31, 0xFF,             // XOR DI,DI
        0xE8, call_lo, call_hi, // CALL append: append the settings
        0x8C, 0xC0,             // MOV AX,ES
        0xA3, 0x20, 0x03,       // MOV [320h],AX: EXEC's environment
        0x8C, 0xD8,             // MOV AX,DS
        0xA3, 0x24, 0x03,       // MOV [324h],AX: the command tail's segment
        0xA3, 0x28, 0x03,       // MOV [328h],AX: FCB 1's
        0xA3, 0x2C, 0x03,       // MOV [32Ch],AX: FCB 2's
        0x1E,                   // PUSH DS
        0x07,                   // POP ES
        0xBB, 0x20, 0x03,       // MOV BX,320h
        0xBA, 0x00, 0x03,       // MOV DX,300h: LOLG.DAT
        0xB8, 0x00, 0x4B,       // MOV AX,4B00h
        0xCD, 0x21,             // INT 21h
        0xF4,                   // HLT
    ];
    file[0x200..0x200 + start.len()].copy_from_slice(&start);
    // RET after the loop.
    file[0x200 + launcher.append as usize + 10] = 0xC3;
    let data = 0x200 + launcher.data as usize * 16;
    file[data + 0x300..data + 0x309].copy_from_slice(b"LOLG.DAT\0");
    file[data + 0x322..data + 0x324].copy_from_slice(&0x340u16.to_le_bytes());
    file[data + 0x326..data + 0x328].copy_from_slice(&0x350u16.to_le_bytes());
    file[data + 0x32A..data + 0x32C].copy_from_slice(&0x350u16.to_le_bytes());
    file[data + 0x341] = 0x0D;
    file
}

/// Run the launcher in a directory of its own, with LOLG.DAT (a HLT)
/// beside it when `game`, until a program halts: the environment LOLG.DAT
/// got, or the launcher's own string when it couldn't start it.
fn run_lol2_launcher(
    launcher: &Launcher,
    name: &str,
    game: bool,
    setup: impl Fn(&mut Cpu),
) -> String {
    let dir = PathBuf::from("target/test_game_fixes").join(format!("{name}_{}", launcher.name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(launcher.name), lol2_launcher(launcher)).unwrap();
    if game {
        std::fs::write(dir.join("LOLG.DAT"), [0xF4]).unwrap();
    }
    let mut cpu = Cpu::new(dir);
    setup(&mut cpu);
    assert!(cpu.load_executable(launcher.name, None));
    let psp = cpu.current_psp;
    let mut steps = 0;
    while cpu.bus.read_8(cpu.get_physical_addr(cpu.cs(), cpu.ip())) != 0xF4 {
        cpu.step();
        steps += 1;
        assert!(steps < 10_000, "stuck at {:04X}:{:04X}", cpu.cs(), cpu.ip());
    }
    // LOLG.DAT runs only when it is there.
    assert_eq!(cpu.current_psp != psp, game);
    let text = if game {
        let child = cpu.current_psp as usize * 16;
        let env = cpu.bus.read_16(child + 0x2C) as usize * 16;
        read(&mut cpu, env, 0x100)
    } else {
        // The string in the launcher's load module.
        let at = lol2_code(launcher).checks[0].at - 0x200;
        read(&mut cpu, (psp as usize + 0x10) * 16 + at, 0x5A)
    };
    let end = text.iter().position(|&b| b == 0).unwrap();
    String::from_utf8(text[..end].to_vec()).unwrap()
}

const SETTINGS: &str =
    "DOS4GVM=VirtualMemory:ON,VirtualSize:XXM,SwapFileName:lolgswap.swp,SwapMin:20M,SwapInc:0";

#[test]
fn lands_of_lore_2_starts_with_32_mb_of_virtual_memory() {
    for launcher in &LAUNCHERS {
        let got = run_lol2_launcher(launcher, "lol2", true, |_| {});
        assert_eq!(got, SETTINGS.replace("XX", "32"), "{}", launcher.name);
    }
}

#[test]
fn lands_of_lore_2_keeps_its_settings_with_the_fix_off() {
    for launcher in &LAUNCHERS {
        let off = run_lol2_launcher(launcher, "lol2_fixes_off", true, |cpu| {
            cpu.bus.game_fixes = false;
        });
        assert_eq!(off, SETTINGS.replace("XX", "24"), "{}", launcher.name);
        let left_out = run_lol2_launcher(launcher, "lol2_fix_left_out", true, |cpu| {
            cpu.bus.game_fixes_off = vec!["lol2-virtual-size".to_string()];
        });
        assert_eq!(left_out, SETTINGS.replace("XX", "24"), "{}", launcher.name);
    }
}

#[test]
fn a_launcher_without_lolg_dat_beside_it_isnt_patched() {
    for launcher in &LAUNCHERS {
        let got = run_lol2_launcher(launcher, "lol2_alone", false, |_| {});
        assert_eq!(got, SETTINGS.replace("XX", "24"), "{}", launcher.name);
    }
}

/// The code `whales-voyage-vesa-intro` patches INTRO.EXE with.
fn whales_voyage_code() -> &'static CodePatch {
    let Kind::DosProgramAtLoad { programs, .. } = by_name("whales-voyage-vesa-intro").unwrap().kind
    else {
        panic!("whales-voyage-vesa-intro patches INTRO.EXE as it loads");
    };
    programs[0].1
}

/// Where Whale's Voyage's INTRO.EXE has its code segment in the file, and
/// its VESA routine, its SVGA flag and the 4F01h call's return in it.
const WV_CODE: usize = 0x210;
const WV_VESA: u16 = 0x1CCB;
const WV_FLAG: usize = 0x1BA3;
const WV_RETURN: u16 = 0x1D04;

/// A program with the pieces of Whale's Voyage's intro that
/// `whales-voyage-vesa-intro` checks at their offsets in the file, as the
/// intro has them, with the intro's data that the routine uses: it calls
/// the intro's VESA routine and halts.
fn whales_voyage_intro() -> Vec<u8> {
    let code = whales_voyage_code();
    let mut file = vec![0u8; 0x28CE];
    for b in code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old))
    {
        file[b.at..b.at + b.bytes.len()].copy_from_slice(b.bytes);
    }
    // The modes it asks for: 100h, then 101h.
    file[WV_CODE + 0x1BA4..WV_CODE + 0x1BA8].copy_from_slice(&[0x00, 0x01, 0x01, 0x01]);
    let header: [u16; 14] = [
        0x5A4D,
        (file.len() % 512) as u16,
        file.len().div_ceil(512) as u16,
        0,                                               // no relocations
        0x20,                                            // header paragraphs
        0x40,                                            // MINALLOC
        0xFFFF,                                          // MAXALLOC
        (file.len() - 0x200).div_ceil(16) as u16 + 0x10, // SS: after the load module
        0x100,                                           // SP
        0,
        0,    // IP
        0x01, // CS: the intro's code segment, 10h bytes in
        0x1C,
        0,
    ];
    for (i, word) in header.iter().enumerate() {
        file[i * 2..i * 2 + 2].copy_from_slice(&word.to_le_bytes());
    }
    let [lo, hi] = (WV_VESA - 3).to_le_bytes();
    // CALL the VESA routine / HLT.
    file[WV_CODE..WV_CODE + 4].copy_from_slice(&[0xE8, lo, hi, 0xF4]);
    file
}

/// Run the intro's VESA routine on the generic Super VGA, from a
/// directory with WVD.EXE beside INTRO.EXE when `game`: whether the
/// intro's code survived the 4F01h call (the routine returned to the HLT)
/// and its SVGA flag.
fn run_whales_voyage_intro(name: &str, game: bool, setup: impl Fn(&mut Cpu)) -> (bool, u8) {
    let dir = PathBuf::from("target/test_game_fixes").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("INTRO.EXE"), whales_voyage_intro()).unwrap();
    if game {
        std::fs::write(dir.join("WVD.EXE"), [0xF4]).unwrap();
    }
    let mut cpu = Cpu::new(dir);
    setup(&mut cpu);
    assert!(cpu.load_executable("INTRO.EXE", None));
    let cs = cpu.cs();
    let mut steps = 0;
    let survived = loop {
        let at = cpu.get_physical_addr(cpu.cs(), cpu.ip());
        if cpu.cs() == cs && cpu.ip() == 3 {
            break true;
        }
        // The 4F01h call returns to zeros where its code was.
        if cpu.cs() == cs && cpu.ip() == WV_RETURN && cpu.bus.read_8(at) == 0 {
            break false;
        }
        cpu.step();
        steps += 1;
        assert!(
            steps < 100_000,
            "stuck at {:04X}:{:04X}",
            cpu.cs(),
            cpu.ip()
        );
    };
    let flag = cpu.bus.read_8(((cs as usize) << 4) + WV_FLAG);
    (survived, flag)
}

#[test]
fn whales_voyages_intro_keeps_its_code_and_sets_its_vesa_mode() {
    assert_eq!(run_whales_voyage_intro("wv", true, |_| {}), (true, 0xFF));
}

#[test]
fn whales_voyages_intro_loses_its_code_without_the_fix() {
    let off = run_whales_voyage_intro("wv_fixes_off", true, |cpu| {
        cpu.bus.game_fixes_off = vec!["whales-voyage-vesa-intro".to_string()];
    });
    assert_eq!(off, (false, 0));
    // Another program called INTRO.EXE isn't patched.
    assert_eq!(
        run_whales_voyage_intro("wv_alone", false, |_| {}),
        (false, 0)
    );
}

/// Jungle Jack's FM driver with its OPL port, 228h, at DS:0CF9h.
fn jungle_jack() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    load(&mut cpu, code("jungle-jack-opl-delay"));
    cpu.bus.write_16(BASE + 0xCF9, 0x228);
    cpu.set_ds(CS);
    cpu.bus.port_log = Some(rust_dos::bus::port_log::PortLog::new(1000));
    cpu
}

/// The OPL's ports that the driver's register write (`value` to register
/// `reg`) reads and writes: (port, write).
fn write_opl(cpu: &mut Cpu, reg: u8, value: u8) -> Vec<(u16, bool)> {
    cpu.bus.port_log.as_mut().unwrap().clear();
    cpu.set_bx(reg as u16);
    cpu.set_cx(value as u16);
    run(cpu, (0x2855, 0x286F));
    cpu.bus.port_log.as_ref().unwrap().iter().map(|a| (a.port, a.write)).collect()
}

/// What a driver does as it looks for the chip: mask and stop both
/// timers, then reset their flags.
fn look_for_opl(cpu: &mut Cpu) {
    for value in [0x60, 0x80] {
        cpu.bus.io_write(0x228, 4);
        cpu.bus.io_write(0x229, value);
    }
}

#[test]
fn jungle_jacks_fm_driver_writes_without_waiting_once_it_looks_for_the_chip() {
    let mut cpu = jungle_jack();
    let waits = |n| std::iter::repeat_n((0x228, false), n);
    let shipped: Vec<_> = [(0x228, true)]
        .into_iter()
        .chain(waits(6))
        .chain([(0x229, true)])
        .chain(waits(42))
        .collect();
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31), shipped);
    // No DSP reset: looking for the chip is enough.
    look_for_opl(&mut cpu);
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31), [(0x228, true), (0x229, true)]);
}

#[test]
fn jungle_jacks_fm_driver_isnt_patched_by_a_running_timers_flag_reset() {
    let mut cpu = jungle_jack();
    // Timer 1 runs, unmasked: a program that uses it resets the flags
    // at each of its interrupts.
    for (reg, value) in [(4, 0x60), (2, 0xFF), (4, 0x01), (4, 0x80)] {
        cpu.bus.io_write(0x228, reg);
        cpu.bus.io_write(0x229, value);
    }
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31).len(), 50);
    cpu.bus.game_fixes_off = vec!["jungle-jack-opl-delay".to_string()];
    look_for_opl(&mut cpu);
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31).len(), 50);
}

#[test]
fn jungle_jacks_fm_driver_isnt_patched_through_the_second_bank_or_with_the_fixes_off() {
    let mut cpu = jungle_jack();
    // Register 104h of an OPL3's second bank isn't the timers' control.
    for value in [0x60, 0x80] {
        cpu.bus.io_write(0x22A, 4);
        cpu.bus.io_write(0x22B, value);
    }
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31).len(), 50);
    cpu.bus.game_fixes = false;
    look_for_opl(&mut cpu);
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31).len(), 50);
    cpu.bus.game_fixes = true;
    look_for_opl(&mut cpu);
    assert_eq!(write_opl(&mut cpu, 0xB0, 0x31).len(), 2);
}

#[test]
fn orpheo_always_branches_to_its_vesa_scanline_length_call() {
    use iced_x86::{Decoder, DecoderOptions, Mnemonic};

    let fix = by_name("orpheo-vesa-pitch").unwrap();
    let branch_offset = 0x68A19;
    let mut branch = [0xE3, 0x27];
    rust_dos::game_fixes::patch_read(fix, branch_offset, &mut branch);
    let instruction = Decoder::with_ip(32, &branch, branch_offset, DecoderOptions::NONE).decode();
    assert_eq!(instruction.mnemonic(), Mnemonic::Jmp);
    assert_eq!(instruction.near_branch_target(), 0x68A42);
}

/// The code `rebel2-gus-port` patches RA2.EXE with as DOS reads it.
fn rebel2_code() -> (&'static str, usize, &'static CodePatch) {
    let Kind::FileAtRead {
        program,
        size,
        code,
    } = by_name("rebel2-gus-port").unwrap().kind
    else {
        panic!("rebel2-gus-port patches RA2.EXE as DOS reads it");
    };
    (program, size, code)
}

/// Where the launcher's first three calls of the mixer helpers start
/// (xor eax,eax), and where the code after them goes on.
const RA2_CALLS: (usize, usize) = (0x4E615, 0x4E64B);
/// The part of RA2.EXE the tests read and run: the calls and both helpers.
const RA2_PART: (usize, usize) = (0x4E600, 0x4EA00);

/// RA2.EXE as zeros of the launcher's size, with the pieces
/// `rebel2-gus-port` checks at their offsets and, between the first three
/// calls' pieces, their call offsets and add esp,8.
fn rebel2_launcher() -> Vec<u8> {
    let (_, size, code) = rebel2_code();
    let mut file = vec![0u8; size];
    let pieces = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old));
    for b in pieces {
        file[b.at..b.at + b.bytes.len()].copy_from_slice(b.bytes);
    }
    for (at, bytes) in [
        (0x4E620, [0x9C, 0x03, 0x00, 0x00, 0x83, 0xC4, 0x08]),
        (0x4E632, [0xAA, 0x03, 0x00, 0x00, 0x83, 0xC4, 0x08]),
        (0x4E644, [0x78, 0x03, 0x00, 0x00, 0x83, 0xC4, 0x08]),
    ] {
        file[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    file
}

/// Where the reading program puts what it reads, in its segment.
const READ_BUFFER: u16 = 0x1000;

/// A program that opens LAUNCH\RA2.EXE, reads `RA2_PART` of it in two
/// reads, the first ending inside the first call's patch, and halts, or
/// with `exit` ends.
fn rebel2_reader(exit: bool) -> Vec<u8> {
    use iced_x86::code_asm::*;
    let name = 0x0F00u16;
    let first = (RA2_CALLS.0 + 3 - RA2_PART.0) as u32;
    let rest = (RA2_PART.1 - RA2_PART.0) as u32 - first;
    let mut code = pmrig::asm16(0x100, |a| {
        a.mov(ax, 0x3D00)?;
        a.mov(dx, name as u32)?;
        a.int(0x21)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x4200)?;
        a.mov(cx, (RA2_PART.0 >> 16) as u32)?;
        a.mov(dx, (RA2_PART.0 & 0xFFFF) as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, first)?;
        a.mov(dx, READ_BUFFER as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, rest)?;
        a.mov(dx, READ_BUFFER as u32 + first)?;
        a.int(0x21)?;
        if exit {
            a.mov(ax, 0x4C00)?;
            a.int(0x21)
        } else {
            a.hlt()
        }
    });
    code.resize((name - 0x100) as usize, 0);
    code.extend(b"LAUNCH\\RA2.EXE\0");
    code
}

/// Run the reader beside a synthetic LAUNCH\RA2.EXE (`file`), and give
/// back what it read.
fn read_rebel2_launcher(name: &str, file: &[u8], setup: impl Fn(&mut Cpu)) -> Vec<u8> {
    let dir = PathBuf::from("target/test_game_fixes").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("LAUNCH")).unwrap();
    std::fs::write(dir.join("LAUNCH").join("RA2.EXE"), file).unwrap();
    std::fs::write(dir.join("READ.COM"), rebel2_reader(false)).unwrap();
    let mut cpu = Cpu::new(dir);
    setup(&mut cpu);
    assert!(cpu.load_executable("READ.COM", None));
    let mut steps = 0;
    while cpu.bus.read_8(cpu.get_physical_addr(cpu.cs(), cpu.ip())) != 0xF4 {
        cpu.step();
        steps += 1;
        assert!(steps < 10_000, "stuck at {:04X}:{:04X}", cpu.cs(), cpu.ip());
    }
    let at = ((cpu.cs() as usize) << 4) + READ_BUFFER as usize;
    read(&mut cpu, at, RA2_PART.1 - RA2_PART.0)
}

/// Run the first three calls of what was read of RA2.EXE (`part`) in
/// protected mode, with the Gravis UltraSound's base port, 240h, in the
/// word their fixed-up address points to, and the 8254's channel 0 in
/// mode 3 with a count of 0F89h, as the launcher sets it. Gives back the
/// count that channel 0 has been given since.
fn run_rebel2_calls(part: &[u8]) -> u16 {
    use iced_x86::code_asm::*;
    const LOADED: u32 = 0x30000;
    let port = pmrig::DATA;
    let mut rig = pmrig::Rig::new();
    rig.load(LOADED, part);
    // DOS/4GW's fixups: each call's address of the port.
    for at in [0x4E61A, 0x4E62C, 0x4E63E] {
        rig.write32(LOADED + (at - RA2_PART.0) as u32, port);
    }
    rig.load(LOADED + (RA2_CALLS.1 - RA2_PART.0) as u32, &[0xF4]);
    rig.write16(port, 0x240);
    rig.cpu.bus.io_write(0x43, 0x36);
    rig.cpu.bus.io_write(0x40, 0x89);
    rig.cpu.bus.io_write(0x40, 0x0F);
    let calls = LOADED + (RA2_CALLS.0 - RA2_PART.0) as u32;
    rig.run(|a| {
        a.mov(eax, calls)?;
        a.jmp(eax)
    });
    rig.cpu.bus.pit0_divisor
}

#[test]
fn rebel_assault_2s_launcher_sets_its_gus_mixer_without_touching_the_timer() {
    let (_, _, code) = rebel2_code();
    let file = rebel2_launcher();
    let part = read_rebel2_launcher("rebel2", &file, |_| {});
    // Read in two pieces that cut a patch in half, the code comes out
    // patched where the fix patches it.
    for (old, new) in code.patches {
        if (RA2_PART.0..RA2_PART.1).contains(&old.at) {
            let at = old.at - RA2_PART.0;
            assert_eq!(&part[at..at + new.len()], *new);
        }
    }
    // The helpers reach the mixer at 240h: channel 0 keeps its count.
    assert_eq!(run_rebel2_calls(&part), 0x0F89);
}

/// A report names the fixes that applied since the prompt started the
/// program it is about (`almanac::Shell::last_program`): those of a game
/// played before go. A file that DOS has read before, which
/// `Bus::read_fixes` knows to be the game's, reads patched without the
/// check, and its fix is named again.
#[test]
fn applied_fixes_start_afresh_with_each_program_the_prompt_starts() {
    let dir = PathBuf::from("target/test_game_fixes/rebel2_prompt");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("LAUNCH")).unwrap();
    std::fs::write(dir.join("LAUNCH").join("RA2.EXE"), rebel2_launcher()).unwrap();
    std::fs::write(dir.join("READ.COM"), rebel2_reader(true)).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.load_shell();
    cpu.bus.game_fix_applied("prehistorik2-sb-mix");
    for run in 0..2 {
        rust_dos::exec::run_command_line(&mut cpu, "READ");
        let mut batches = 0;
        while !cpu.shell_idle() {
            let end = cpu.bus.clock.icount + 10_000;
            cpu.bus.start_batch(end);
            run_batch(&mut cpu, &mut NoHook, false);
            batches += 1;
            assert!(batches < 1000, "run {run}: READ doesn't end");
        }
        assert_eq!(cpu.bus.game_fixes_applied, ["rebel2-gus-port"], "run {run}");
    }
}

#[test]
fn rebel_assault_2s_launcher_rewrites_the_timer_without_the_fix() {
    let file = rebel2_launcher();
    let unpatched = &file[RA2_PART.0..RA2_PART.1];
    for (name, setup) in [
        (
            "rebel2_fixes_off",
            (|cpu: &mut Cpu| cpu.bus.game_fixes = false) as fn(&mut Cpu),
        ),
        ("rebel2_fix_left_out", |cpu: &mut Cpu| {
            cpu.bus.game_fixes_off = vec!["rebel2-gus-port".to_string()];
        }),
    ] {
        assert_eq!(
            read_rebel2_launcher(name, &file, setup),
            unpatched,
            "{name}"
        );
    }
    // A file of another size isn't patched.
    let mut longer = file.clone();
    longer.push(0);
    assert_eq!(
        read_rebel2_launcher("rebel2_other", &longer, |_| {}),
        unpatched
    );
    // The helpers read the timer's count and write it back with bits
    // changed: channel 0 gets a count made of what it held.
    assert_ne!(run_rebel2_calls(unpatched), 0x0F89);
}

/// The code `ishar3-disk-speed-div-zero` patches START.EXE with as DOS
/// reads it.
fn ishar3_code() -> (&'static str, usize, &'static CodePatch) {
    let Kind::FileAtRead {
        program,
        size,
        code,
    } = by_name("ishar3-disk-speed-div-zero").unwrap().kind
    else {
        panic!("ishar3-disk-speed-div-zero patches START.EXE as DOS reads it");
    };
    (program, size, code)
}

/// The part of START.EXE read and executed by the Ishar 3 tests.
const ISHAR3_PART: (usize, usize) = (0x7980, 0x79D0);
/// Offset of the benchmark tail (`mov ecx,ds:[0FF62h]`..`jmp short +0Ah`)
/// executed by the Ishar 3 tests inside START.EXE.
const ISHAR3_PATCH_AT: usize = 0x798E;

/// Synthetic START.EXE of Ishar 3's exact size with the fix's checks and
/// original patch bytes at their offsets.
fn ishar3_exe() -> Vec<u8> {
    let (_, size, code) = ishar3_code();
    let mut file = vec![0u8; size];
    for b in code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old))
    {
        file[b.at..b.at + b.bytes.len()].copy_from_slice(b.bytes);
    }
    file
}

/// A program that opens START.EXE, reads `ISHAR3_PART` in two reads that
/// split inside the modified bytes (`0x799A..0x79BC`), and halts.
fn ishar3_reader() -> Vec<u8> {
    use iced_x86::code_asm::*;
    let name = 0x0F00u16;
    let first = (0x79A2 - ISHAR3_PART.0) as u32;
    let rest = (ISHAR3_PART.1 - ISHAR3_PART.0) as u32 - first;
    let mut code = pmrig::asm16(0x100, |a| {
        a.mov(ax, 0x3D00)?;
        a.mov(dx, name as u32)?;
        a.int(0x21)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x4200)?;
        a.mov(cx, (ISHAR3_PART.0 >> 16) as u32)?;
        a.mov(dx, (ISHAR3_PART.0 & 0xFFFF) as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, first)?;
        a.mov(dx, READ_BUFFER as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, rest)?;
        a.mov(dx, READ_BUFFER as u32 + first)?;
        a.int(0x21)?;
        a.hlt()
    });
    code.resize((name - 0x100) as usize, 0);
    code.extend(b"START.EXE\0");
    code
}

/// Run `ishar3_reader` beside a synthetic `START.EXE` (`file`) and return
/// the bytes read from `ISHAR3_PART`.
fn read_ishar3_exe(name: &str, file: &[u8], setup: impl Fn(&mut Cpu)) -> Vec<u8> {
    let dir = PathBuf::from("target/test_game_fixes").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("START.EXE"), file).unwrap();
    std::fs::write(dir.join("READ.COM"), ishar3_reader()).unwrap();
    let mut cpu = Cpu::new(dir);
    setup(&mut cpu);
    assert!(cpu.load_executable("READ.COM", None));
    let mut steps = 0;
    while cpu.bus.read_8(cpu.get_physical_addr(cpu.cs(), cpu.ip())) != 0xF4 {
        cpu.step();
        steps += 1;
        assert!(steps < 10_000, "stuck at {:04X}:{:04X}", cpu.cs(), cpu.ip());
    }
    let at = ((cpu.cs() as usize) << 4) + READ_BUFFER as usize;
    read(&mut cpu, at, ISHAR3_PART.1 - ISHAR3_PART.0)
}

/// Execute the Ishar 3 benchmark tail (`part`, starting at `ISHAR3_PATCH_AT`)
/// in protected mode with `start_tick`, `end_tick`, `hz` and open file
/// handle `bx = 5`. Returns `(fault_vector, speed, close_ax, close_bx)`.
fn run_ishar3_bench(part: &[u8], start_tick: u32, end_tick: u32, hz: u16) -> (u32, u32, u16, u16) {
    use iced_x86::code_asm::*;
    const LOADED: u32 = 0x30000;
    const DS_BASE: u32 = 0x100000;
    let ds_sel = pmrig::FREE;
    let mut rig = pmrig::Rig::new();
    rig.set_gdt(
        ds_sel,
        pmrig::seg_desc(DS_BASE, 0xFFFFF, pmrig::DATA_R0, pmrig::G32),
    );
    let routine = &part[ISHAR3_PATCH_AT - ISHAR3_PART.0..];
    rig.load(LOADED, routine);
    // Landing at 002B:0000319Fh (0x79C6) halts after the close call.
    rig.load(LOADED + (0x79C6 - ISHAR3_PATCH_AT) as u32, &[0xF4]);
    rig.record(0x00);
    // Record AX and BX on INT 21h close call, then return to the jmp.
    rig.handler(0x21, 0, |a| {
        a.push(eax)?;
        a.push(ds)?;
        a.mov(cx, ax)?;
        a.mov(ax, pmrig::DATA32 as u32)?;
        a.mov(ds, ax)?;
        a.mov(dword_ptr(pmrig::RESULT), 0x21u32)?;
        a.mov(word_ptr(pmrig::RESULT + 4), cx)?;
        a.mov(word_ptr(pmrig::RESULT + 6), bx)?;
        a.pop(ds)?;
        a.pop(eax)?;
        a.iretd()
    });
    rig.write32(DS_BASE + 0x0FF62, end_tick);
    rig.write32(DS_BASE + 0x12D68, start_tick);
    rig.write16(DS_BASE + 0x15C16, hz);
    rig.write16(DS_BASE + 0x0FE5E, 5);
    rig.write32(DS_BASE + 0x129BC, 0);
    rig.write32(pmrig::RESULT, 0xFFFF);
    rig.run(|a| {
        a.mov(ax, ds_sel as u32)?;
        a.mov(ds, ax)?;
        a.mov(bx, 5u32)?;
        a.mov(eax, LOADED)?;
        a.jmp(eax)
    });
    let vec = rig.read32(pmrig::RESULT);
    let speed = rig.read32(DS_BASE + 0x129BC);
    let close_ax = rig.cpu.bus.read_16((pmrig::RESULT + 4) as usize);
    let close_bx = rig.cpu.bus.read_16((pmrig::RESULT + 6) as usize);
    (vec, speed, close_ax, close_bx)
}

#[test]
fn ishar3_disk_speed_benchmark_clamps_zero_ticks_and_closes_handle() {
    let (_, _, code) = ishar3_code();
    let file = ishar3_exe();
    let part = read_ishar3_exe("ishar3", &file, |_| {});
    for (old, new) in code.patches {
        let at = old.at - ISHAR3_PART.0;
        assert_eq!(&part[at..at + new.len()], *new);
    }
    // Zero elapsed ticks: no #DE, reports 150,000 * 60 = 9,000,000 bytes/s,
    // and closes handle 5 via INT 21h/3Eh.
    let (vec, speed, close_ax, close_bx) = run_ishar3_bench(&part, 3, 3, 60);
    assert_eq!(vec, 0x21);
    assert_eq!(speed, 9_000_000);
    assert_eq!(close_ax >> 8, 0x3E);
    assert_eq!(close_bx, 5);
    // Non-zero elapsed ticks keep the original division result.
    let (vec, speed, close_ax, close_bx) = run_ishar3_bench(&part, 3, 6, 60);
    assert_eq!(vec, 0x21);
    assert_eq!(speed, 3_000_000);
    assert_eq!(close_ax >> 8, 0x3E);
    assert_eq!(close_bx, 5);
}

#[test]
fn ishar3_disk_speed_benchmark_divides_by_zero_without_the_fix() {
    let file = ishar3_exe();
    let unpatched = &file[ISHAR3_PART.0..ISHAR3_PART.1];
    for (name, setup) in [
        (
            "ishar3_fixes_off",
            (|cpu: &mut Cpu| cpu.bus.game_fixes = false) as fn(&mut Cpu),
        ),
        ("ishar3_fix_left_out", |cpu: &mut Cpu| {
            cpu.bus.game_fixes_off = vec!["ishar3-disk-speed-div-zero".to_string()];
        }),
    ] {
        assert_eq!(read_ishar3_exe(name, &file, setup), unpatched, "{name}");
    }
    let mut longer = file.clone();
    longer.push(0);
    assert_eq!(read_ishar3_exe("ishar3_other", &longer, |_| {}), unpatched);
    // Unpatched code faults with #DE (vector 0) when elapsed ticks is 0.
    let (vec, _, _, _) = run_ishar3_bench(unpatched, 3, 3, 60);
    assert_eq!(vec, 0x00);
}

/// The code `inventor-labs-bulb-buttons` patches EDISON.DIR with as DOS
/// reads it.
fn inventor_labs_code() -> (&'static str, usize, &'static CodePatch) {
    let Kind::FileAtRead {
        program,
        size,
        code,
    } = by_name("inventor-labs-bulb-buttons").unwrap().kind
    else {
        panic!("inventor-labs-bulb-buttons patches EDISON.DIR as DOS reads it");
    };
    (program, size, code)
}

/// The first two statements of the handler that closes InventorLabs'
/// light bulb experiment.
const INVENTOR_LABS_PART: (usize, usize) = (0x2DF60, 0x2DF71);

/// What a program reads through DOS of the file `file_name` from `from` to
/// `to`, in two reads, the first of `first` bytes. `write` makes the file
/// at the path it is given.
fn read_in_two(
    name: &str,
    file_name: &str,
    (from, to): (usize, usize),
    first: u32,
    write: impl Fn(&Path),
    setup: impl Fn(&mut Cpu),
) -> Vec<u8> {
    use iced_x86::code_asm::*;
    let path = 0x0F00u32;
    let rest = (to - from) as u32 - first;
    let mut reader = pmrig::asm16(0x100, |a| {
        a.mov(ax, 0x3D00)?;
        a.mov(dx, path)?;
        a.int(0x21)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x4200)?;
        a.mov(cx, (from >> 16) as u32)?;
        a.mov(dx, (from & 0xFFFF) as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, first)?;
        a.mov(dx, READ_BUFFER as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(cx, rest)?;
        a.mov(dx, READ_BUFFER as u32 + first)?;
        a.int(0x21)?;
        a.hlt()
    });
    reader.resize(path as usize - 0x100, 0);
    reader.extend(file_name.as_bytes());
    reader.push(0);
    let dir = PathBuf::from("target/test_game_fixes").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir.join(file_name));
    std::fs::write(dir.join("READ.COM"), reader).unwrap();
    let mut cpu = Cpu::new(dir);
    setup(&mut cpu);
    assert!(cpu.load_executable("READ.COM", None));
    let mut steps = 0;
    while cpu.bus.read_8(cpu.get_physical_addr(cpu.cs(), cpu.ip())) != 0xF4 {
        cpu.step();
        steps += 1;
        assert!(steps < 10_000, "stuck at {:04X}:{:04X}", cpu.cs(), cpu.ip());
    }
    let at = ((cpu.cs() as usize) << 4) + READ_BUFFER as usize;
    read(&mut cpu, at, to - from)
}

/// What a program reads of a synthetic EDISON.DIR, in two reads that cut
/// the patch in half.
fn read_inventor_labs(name: &str, file: &[u8], setup: impl Fn(&mut Cpu)) -> Vec<u8> {
    let write = |path: &Path| std::fs::write(path, file).unwrap();
    read_in_two(name, "EDISON.DIR", INVENTOR_LABS_PART, 4, write, setup)
}

/// Runs the Lingo of `part`: what it stores in the global
/// gActiveFunctionObj, and the properties it sets of sprite pQTsprite,
/// with their values.
fn run_inventor_labs(part: &[u8]) -> (Option<i32>, Vec<(i32, i32)>) {
    // pQTsprite's value, unlike the numbers in the script.
    const SPRITE: i32 = 12345;
    let (mut at, mut stack) = (0, Vec::new());
    let (mut global, mut set) = (None, Vec::new());
    while at != part.len() {
        let op = part[at];
        let (operand, len) = match op {
            0x00..=0x3F => (0, 1),
            0x40..=0x7F => (part[at + 1] as usize, 2),
            _ => (u16::from_be_bytes([part[at + 1], part[at + 2]]) as usize, 3),
        };
        at += len;
        match (op, operand) {
            (0x03, _) => stack.push(0),
            (0x09, _) => {
                let v = stack.pop().unwrap();
                stack.push(-v);
            }
            (0x41 | 0x81, v) => stack.push(v as i32),
            (0x4A, 0xE9) => stack.push(SPRITE),
            // Set a sprite's property: its number, the value, the sprite.
            (0x5D, 0x06) => {
                let (property, value) = (stack.pop().unwrap(), stack.pop().unwrap());
                assert_eq!(stack.pop(), Some(SPRITE));
                set.push((property, value));
            }
            (0x8F, 0x03FA) => global = stack.pop(),
            // A jump, by its distance from its own start.
            (0x93, by) => at += by - len,
            _ => panic!("{op:02X} {operand:X} before {at:X}"),
        }
    }
    assert!(stack.is_empty());
    (global, set)
}

/// InventorLabs' light bulb experiment is forgotten as it closes. On the
/// CD's bytes it stays in gActiveFunctionObj, and the next button closes
/// it again in another movie, where setting its film's rate (property 15)
/// stops the game's scripts with an error.
#[test]
fn inventor_labs_light_bulb_is_forgotten_as_it_closes() {
    let (_, size, code) = inventor_labs_code();
    let mut file = vec![0u8; size];
    let pieces = code.checks.iter();
    for b in pieces.chain(code.patches.iter().map(|(old, _)| old)) {
        file[b.at..b.at + b.bytes.len()].copy_from_slice(b.bytes);
    }
    let shipped = &file[INVENTOR_LABS_PART.0..INVENTOR_LABS_PART.1];
    // The film's rate, and its place off the stage (locV, property 14).
    assert_eq!(
        run_inventor_labs(shipped),
        (None, vec![(15, 0), (14, -1000)])
    );

    let patched = read_inventor_labs("inventor_labs", &file, |_| {});
    assert_eq!(run_inventor_labs(&patched), (Some(0), vec![(14, -1000)]));

    let off = |cpu: &mut Cpu| {
        cpu.bus.game_fixes_off = vec!["inventor-labs-bulb-buttons".to_string()];
    };
    assert_eq!(read_inventor_labs("inventor_labs_off", &file, off), shipped);
}

/// The part of Pajama Sam's PAJAMA.HE1 where a new game hides the socks,
/// from object 406's first entry to its second.
const PAJAMA_SAM_PART: (usize, usize) = (0x737A82B, 0x737A921);

/// What a program reads of that part, in two reads that cut the patch in
/// half, of a synthetic PAJAMA.HE1 that is `longer` bytes longer than the
/// CD's.
fn read_pajama_sam(name: &str, longer: u64, setup: impl Fn(&mut Cpu)) -> Vec<u8> {
    use std::io::{Seek, SeekFrom, Write};
    let Kind::FileAtRead {
        program,
        size,
        code,
    } = by_name("pajama-sam-branch-sock").unwrap().kind
    else {
        panic!("pajama-sam-branch-sock patches PAJAMA.HE1 as DOS reads it");
    };
    assert_eq!((program, size), ("PAJAMA.HE1", 124_416_431));
    let (from, to) = PAJAMA_SAM_PART;
    let write = |path: &Path| {
        let mut file = std::fs::File::create(path).unwrap();
        file.set_len(size as u64 + longer).unwrap();
        let pieces = code.checks.iter();
        for b in pieces.chain(code.patches.iter().map(|(old, _)| old)) {
            file.seek(SeekFrom::Start(b.at as u64)).unwrap();
            file.write_all(b.bytes).unwrap();
        }
    };
    let first = (to - from) as u32 - 6;
    let part = read_in_two(name, program, PAJAMA_SAM_PART, first, write, setup);
    let _ = std::fs::remove_dir_all(PathBuf::from("target/test_game_fixes").join(name));
    part
}

/// The objects that the statements at `at` in `part` make unclickable, up
/// to `end`: push object, push 160, push 1, setClass, XORed with 0x69.
fn hidden_objects(part: &[u8], at: std::ops::Range<usize>) -> Vec<u16> {
    let start = PAJAMA_SAM_PART.0;
    let code: Vec<u8> = part[at.start - start..at.end - start]
        .iter()
        .map(|b| b ^ 0x69)
        .collect();
    let (mut at, mut objects) = (0, Vec::new());
    while at < code.len() {
        let (object, len) = match code[at] {
            0 => (code[at + 1] as u16, 2),
            1 => (u16::from_le_bytes([code[at + 1], code[at + 2]]), 3),
            op => panic!("not a push: {op:#x}"),
        };
        assert_eq!(code[at + len..at + len + 5], [0, 160, 0, 1, 0x6E]);
        objects.push(object);
        at += len + 5;
    }
    objects
}

/// Pajama Sam's new game hides the sock on the forest path's branch,
/// object 228, too. On the CD's bytes its list has object 406 twice in
/// place of it, so the branch can be clicked with no sock there.
#[test]
fn pajama_sams_new_game_hides_the_sock_on_the_branch() {
    let lists = |part: &[u8]| {
        [
            hidden_objects(part, 0x737A82B..0x737A833),
            hidden_objects(part, 0x737A872..0x737A881),
            hidden_objects(part, 0x737A919..0x737A921),
        ]
        .concat()
    };
    let shipped = [406, 227, 632, 406];
    let patched = read_pajama_sam("pajama_sam", 0, |_| {});
    assert_eq!(lists(&patched), [406, 227, 632, 228]);

    let off = |cpu: &mut Cpu| {
        cpu.bus.game_fixes_off = vec!["pajama-sam-branch-sock".to_string()];
    };
    assert_eq!(lists(&read_pajama_sam("pajama_sam_off", 0, off)), shipped);
    // Another version of the file.
    let other = read_pajama_sam("pajama_sam_other", 1, |_| {});
    assert_eq!(lists(&other), shipped);
}
