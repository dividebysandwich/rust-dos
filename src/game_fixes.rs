//! Fixes for particular games, beyond what the real machine does
//! (`game_fixes`). Each is an entry in [`FIXES`]: the game, what goes
//! wrong, how rust-dos recognises it, and what it does about it. Nothing
//! changes for a program that isn't recognised, and `game_fixes = false`
//! or `game_fixes_off = <names>` turns them off. `game_fixes = <names>`
//! allows only the fixes it lists (`none`: no fix), and logs a line when
//! a program that a listed fix names starts and the fix doesn't apply to
//! it (`listed_misses`).
//!
//! There are nine kinds. A kind's name says what it changes and when:
//! what (`Memory`, a `DosProgram`, `Win16Program` or `Win32Program`, a
//! `File` DOS reads, the program's `Shims`, or `Skip` for a program not
//! run), then when (`AtLoad`, `AtRead`, `AtExec`, `AtSoundReset`,
//! `AfterDecrypt`). [`Kind::Shims`] alone has no when: a program has its
//! shims for as long as it runs. A new kind follows the same pattern.
//!
//! - [`Kind::MemoryAtSoundReset`]: code bytes in conventional memory,
//!   patched in place. The check runs when a program starts a reset of
//!   the Sound Blaster's DSP (a write of 1 to base + 6), which a sound
//!   driver does before it sets anything up, and when it resets the FM
//!   chip's timer flags (80h to register 4) with both timers masked and
//!   stopped, as an FM music driver does when it looks for the chip
//!   before it plays. It looks for each fix's first piece of code, and
//!   patches every copy where every piece is there as the game shipped
//!   it. A fix that changes what the driver builds as it sets up also
//!   needs the driver's IRQ handler to be out of the interrupt table. A
//!   driver that is already set up, as in a save state from a run without
//!   the fix, has built its tables the old way, and patching the rest
//!   could make things worse; it stays as it is until the game starts
//!   again.
//! - [`Kind::SkipAtExec`]: a program by name, which DOS's EXEC doesn't run
//!   but answers as if it had, with an exit code.
//! - [`Kind::DosProgramAtLoad`]: programs by name whose files are
//!   patched as DOS loads them, from the shell or by EXEC, before any of
//!   them runs. It is for what a program hands on before a sound driver
//!   could start, such as the environment Lands of Lore 2's launchers
//!   give DOS/4GW.
//! - [`Kind::FileAtRead`]: a file by name and size that DOS reads patched,
//!   for what no loader sees: the 32-bit code a DOS extender reads from the
//!   program's file itself, such as Rebel Assault II's launcher under
//!   DOS/4GW, and the scripts in a game's data file, such as Pajama Sam's.
//!   The file on the disk isn't changed.
//! - [`Kind::Win32ProgramAtLoad`]: a Win32 program, or a DLL that comes
//!   with one, by name and size whose file is patched as the built-in
//!   Windows loads it, such as Test Drive 4's. A file can have several,
//!   each turned on and off by itself, whose code doesn't overlap, such as
//!   Messiah's two. A DLL of that name that the fix isn't for gets a line
//!   in the log (`library_misses`). Windows booted from a disk image loads
//!   its programs itself, and they run as they are.
//! - [`Kind::Win32BuildsAtLoad`]: the same for a fault that several builds
//!   of a program have, such as M.I.A.'s three programs: one fix with one
//!   name, whose list gives each build's name, size and code. A macro
//!   holds the patch once and makes each build's code from its addresses.
//! - [`Kind::Win32ProgramAfterDecrypt`]: a Win32 program by name and size
//!   whose code a copy protection decrypts in memory after it starts, such
//!   as Carmageddon II's under SafeDisc, so the file holds no code to
//!   patch. It is patched in the process's memory once its code is there as
//!   the game shipped it, which the program's first calls of the built-in
//!   Windows from its own code show (`win32::decrypted_fix_call`).
//! - [`Kind::Shims`]: a Windows program (Win32 or Win16) by name and
//!   size that the built-in Windows runs with some behaviours of an older
//!   Windows (`win32::shims`), such as Win32s's for Lunicus and Windows
//!   3.1's version for the CHIP CD-ROM's shop. Its file isn't changed,
//!   and other programs keep Windows 98's behaviour.
//! - [`Kind::Win16ProgramAtLoad`]: a Win16 program by name and size whose
//!   code segments the built-in Windows patches as it loads them, after
//!   their relocations, such as NFL Football's. A patch can add code past a
//!   segment's end, which the segment grows to hold, for a fix that needs
//!   more room than the code it replaces. The added code can call the
//!   program's other segments and the functions of the modules it
//!   imports from, whose addresses the loader writes in. Windows booted
//!   from a disk image loads its programs itself, and they run as they
//!   are.
//!
//! The Sound Blaster fixes are for the driver of two Titus games of 1993
//! with the same sound engine: Prehistorik 2 and Blues Brothers: Jukebox
//! Adventure. The engine mixes four channels of MOD music and the sound
//! effects into 8-bit unsigned blocks for DSP command 14h. It turns each
//! signed sample into an unsigned 0-63, with its centre at 32, scales
//! that by the note's volume through a table of `volume * sample / 64`,
//! and adds the channels to a block that starts at 0. So a channel's
//! centre moves with its volume, and a silent channel adds 0 where a
//! playing one adds up to 32: every note that starts, stops or changes
//! volume moves the output's centre line, which is the click at the
//! start of every note, and the output sits far below 128. The patches:
//!
//! - The volume table's loop runs the sample from -32 to 31 instead of
//!   0 to 63 and multiplies signed, so the table holds
//!   `(sample - 32) * volume / 64` in the same places.
//! - Every block starts at 128 instead of 0.
//! - The sound effects, which the driver copies into the block as they
//!   are, are stored around 128 instead of 32 when they are loaded.
//! - What the driver did when a sample ends, to make up for the jump to
//!   0 (Prehistorik 2 ramps the block down, Jukebox Adventure holds a
//!   value derived from the mix so far), goes: an ended channel now just
//!   adds nothing to the centre.
//!
//! To add a fix: an entry in [`FIXES`] with a name of its own, a test that
//! runs it (`tests/program/game_fixes_tests.rs`,
//! `tests/dos/exec_tests.rs` for a program skipped at EXEC,
//! `tests/win32/win32_tests.rs` for a Win32 program,
//! `tests/win32/win32_library_fix_tests.rs` for a DLL,
//! `tests/win32/win32_shims_tests.rs` for one given shims, or
//! `tests/win16/win16_version_tests.rs` for a Win16 program given them),
//! and a line in CONFIGURATION.md's list of game fixes.
//!
//! A program made for Windows 3.1 or Win32s that needs a behaviour of that
//! Windows gets it from a shim, through a [`Kind::Shims`] entry: look
//! for one that already does it in `docs/compatibility-shims.md` before
//! you write code for it.
//!
//! A fix starts with a check of the game's version. Find its last patched
//! version first (the R2 patches bucket, the game's discs and readme, the
//! publisher's patches and later releases), install it, and show the bug
//! on it, since a patch may already fix it. The fix is written for that
//! version, as it shipped if no patch was found, or for GOG's release. A
//! fix for any other version needs a maintainer's approval first. The pull
//! request names the version the fix matches and where the check looked.

use crate::win32::shims::{Shim, Shims, win32s::WIN32S};
use memchr::memmem::Finder;
use std::sync::OnceLock;

/// Bytes at an offset in a program's code segment.
pub struct Bytes {
    pub at: usize,
    pub bytes: &'static [u8],
}

/// Code to recognise and patch, by offset in its code segment (or, for
/// [`Kind::DosProgramAtLoad`], in its program file, and for
/// [`Kind::Win32ProgramAtLoad`], [`Kind::Win32BuildsAtLoad`] and
/// [`Kind::Win32ProgramAfterDecrypt`], in its image: an RVA, and for
/// [`Kind::FileAtRead`], in the file).
pub struct CodePatch {
    /// Code that has to be there, unchanged, besides the patches' own.
    pub checks: &'static [Bytes],
    /// Where the driver's IRQ handler starts: once an interrupt vector
    /// points there, the driver is set up and isn't patched. None for
    /// patches that don't depend on what the driver set up, which can go
    /// in at any time.
    pub irq_handler: Option<usize>,
    /// What to change: the bytes there now, and what replaces them (of
    /// the same length). The first is what the search looks for.
    pub patches: &'static [(Bytes, &'static [u8])],
    /// Data the driver works on, as `patches` has its code: rewritten
    /// where it holds the bytes listed and left alone where it doesn't.
    /// It doesn't decide whether the code is the fix's: a copy of the
    /// driver with its data elsewhere is patched all the same. Only fixes
    /// found in memory (`Kind::MemoryAtSoundReset`) rewrite it.
    pub data: &'static [(Bytes, &'static [u8])],
}

/// How a fix recognises its game, and what it does.
pub enum Kind {
    /// Code in memory, patched when a program resets the DSP or the FM
    /// chip's timer flags.
    MemoryAtSoundReset(&'static CodePatch),
    /// A program that EXEC (AL=00h) doesn't run, when its file name is
    /// `program` and, with `beside`, that file is in the same directory.
    /// The parent gets `exit_code` from INT 21h AH=4Dh.
    SkipAtExec {
        program: &'static str,
        beside: Option<&'static str>,
        exit_code: u8,
    },
    /// Programs whose files are patched as DOS loads them: each program's
    /// file name with its code, for a file of that name that has, with
    /// `beside`, that file in the same directory. The offsets of the code
    /// are in the file, and only a file where every piece is as the game
    /// shipped it is patched.
    DosProgramAtLoad {
        programs: &'static [(&'static str, &'static CodePatch)],
        beside: Option<&'static str>,
    },
    /// A file whose bytes DOS reads patched: its file name, its size, and
    /// its code, by offset in the file. Only a file of that size where
    /// every piece is as the game shipped it is patched, and only reads
    /// through DOS (INT 21h AH=3Fh, which the built-in Windows' file reads
    /// use too) see it so. It is for the 32-bit programs that a DOS
    /// extender such as DOS/4GW reads from their files itself, which EXEC
    /// never loads, and for a game's data files, whose scripts the game
    /// reads. The extender applies its relocation fixups after it reads, so
    /// no piece may cover bytes a fixup changes.
    FileAtRead {
        program: &'static str,
        size: usize,
        code: &'static CodePatch,
    },
    /// A Win32 program, or a DLL that comes with one, whose file is
    /// patched as the built-in Windows loads it: its file name, the
    /// file's size, and its code, by RVA. Only a file of that size where
    /// every piece is as the game shipped it is patched. A DLL loaded as
    /// data (LOAD_LIBRARY_AS_DATAFILE), whose code doesn't run, isn't.
    Win32ProgramAtLoad {
        program: &'static str,
        size: usize,
        code: &'static CodePatch,
    },
    /// A Win32 program in several builds that have the same fault, each
    /// patched as [`Kind::Win32ProgramAtLoad`] patches its one. Two builds
    /// can have the same name and size: the code tells them apart.
    Win32BuildsAtLoad(&'static [Win32Build]),
    /// A Win32 program whose code a copy protection decrypts in memory
    /// after the built-in Windows has loaded it and started it, so its file
    /// holds no code to patch: its file name, the file's size, and its
    /// code, by RVA. The program is matched as [`Kind::Win32ProgramAtLoad`]
    /// is, by name and size, as it loads (`decrypted_fix`). Its code is
    /// patched in the process's memory, once every piece is there as the
    /// game shipped it. It is checked on the program's calls of the
    /// built-in DLLs made from the section that holds the code
    /// (`win32::decrypted_fix_call`): code that calls from there is
    /// decrypted, while the protection's own code, which decrypts it, runs
    /// from a section of its own. The fix gives up after
    /// [`DECRYPTED_CHECKS`] calls from there whose check fails, so a
    /// program of that name and size with other code pays nothing after its
    /// first calls. It is only for the game's own bugs: no piece may be in
    /// the protection's code or touch what it checks.
    Win32ProgramAfterDecrypt {
        program: &'static str,
        size: usize,
        code: &'static CodePatch,
    },
    /// A Windows program, Win32 or Win16, that the built-in Windows runs
    /// with `shims`: its file name and the file's size. Matched as
    /// [`Kind::Win32ProgramAtLoad`] is, by name and size alone, since the
    /// shims don't touch its code. A Win16 program's shims are its task's,
    /// and only those checked on the task ([`Shim::Win31Version`],
    /// [`Shim::Win31Ticks`], [`Shim::Win31Vmm`], [`Shim::Win31FileDialog`],
    /// [`Shim::Win31DibCosts`], [`Shim::Win31ResourceCosts`],
    /// [`Shim::Win31PaletteAtDestroy`]) change what it finds: the others are
    /// checked on the process, which the 16-bit programs share
    /// (`win32::shims`).
    Shims {
        program: &'static str,
        size: usize,
        shims: Shims,
    },
    /// A Win16 program whose code segments the built-in Windows patches
    /// as it loads them: its file name, the file's size, and the patches,
    /// one for each segment it changes. Only a file of that size where
    /// every piece is as the game shipped it, after the segment's
    /// relocations, is patched.
    Win16ProgramAtLoad {
        program: &'static str,
        size: usize,
        patches: &'static [Win16Patch],
    },
}

/// One of the builds a fix of [`Kind::Win32BuildsAtLoad`] is for.
#[derive(Clone, Copy)]
pub struct Win32Build {
    /// Which build it is, for the log. [`Fix::win32_builds`] leaves it
    /// empty for a fix for one build.
    pub build: &'static str,
    /// Its file name, the file's size and its code, by RVA, as in
    /// [`Kind::Win32ProgramAtLoad`].
    pub program: &'static str,
    pub size: usize,
    pub code: &'static CodePatch,
}

/// What a fix of [`Kind::Win16ProgramAtLoad`] changes in one code segment.
pub struct Win16Patch {
    /// The segment's number, from 1.
    pub segment: u8,
    /// Its code, by offset in the segment, as the loader has relocated
    /// it: no piece may cover bytes that a relocation writes.
    pub code: &'static CodePatch,
    /// Code added past the segment's end: `at` is the size the file gives
    /// the segment, which the loader grows by the code's length. A patch
    /// in `code` jumps to it.
    pub added: Option<Bytes>,
    /// Where `added` takes another of the program's segments' selectors,
    /// for a far call into it: an offset in `added` and the segment's
    /// number, from 1.
    pub selectors: &'static [(usize, u8)],
    /// Where `added` takes the address of a function that the program
    /// imports, for a far call to it: an offset in `added`, the module's
    /// name as the program's module table gives it, and the function's
    /// ordinal. The program must import from that module.
    pub imports: &'static [(usize, &'static str, u16)],
}

/// How many calls of the built-in DLLs from the code's section a fix of
/// [`Kind::Win32ProgramAfterDecrypt`] checks the code on before it gives
/// up. A protection that decrypts the whole section before it jumps to the
/// program's entry point, as SafeDisc 1 does, has the code there by the
/// first of them, the C runtime's GetVersion at the start; the others leave
/// room for one that decrypts the section in a few steps as the program
/// starts. A program whose code never matches, another version of the same
/// name and size, then costs no more than these checks of a few dozen
/// bytes.
pub const DECRYPTED_CHECKS: u32 = 16;

/// A fix for one game.
pub struct Fix {
    /// The name `game_fixes`, `game_fixes_off` and the log use.
    pub name: &'static str,
    pub game: &'static str,
    /// What goes wrong, in a few words, for the log.
    pub reason: &'static str,
    pub kind: Kind,
}

impl Fix {
    /// Whether `name` is this fix's, or one it had before ([`OLD_NAMES`]).
    fn is_called(&self, name: &str) -> bool {
        self.name == name || OLD_NAMES.contains(&(name, self.name))
    }

    /// The builds of a Win32 program, or the one of a program or a DLL,
    /// that this fix patches as they load. None for other kinds.
    pub fn win32_builds(&self) -> impl Iterator<Item = Win32Build> {
        let (one, several) = match self.kind {
            Kind::Win32ProgramAtLoad {
                program,
                size,
                code,
            } => {
                let build = "";
                let one = Win32Build {
                    build,
                    program,
                    size,
                    code,
                };
                (Some(one), &[][..])
            }
            Kind::Win32BuildsAtLoad(builds) => (None, builds),
            _ => (None, &[][..]),
        };
        one.into_iter().chain(several.iter().copied())
    }
}

/// The IRQ handler's loop that mixes a channel into the block: lodsb es:,
/// xlat, add [di],al, and the step through the sample. Both games have it.
const MIX_LOOP: &[u8] = &[
    0x26, 0xAC, 0xD7, 0x00, 0x05, 0x47, 0x03, 0xD5, 0x8A, 0xC6, 0x32, 0xF6, 0x98, 0x03, 0xF0, 0x3B,
    0xF4, 0x77, 0x04, 0xE2, 0xEB,
];

/// A block without a sound effect: from xor ax,ax / mov cx,54h / rep
/// stosw to mov ax,8080h / mov cl,54h / rep stosw. CX is 0 there: a JCXZ
/// leads to it.
const SILENCE: (&[u8], &[u8]) = (
    &[0x33, 0xC0, 0xB9, 0x54, 0x00, 0xF3, 0xAB],
    &[0xB8, 0x80, 0x80, 0xB1, 0x54, 0xF3, 0xAB],
);

/// Prehistorik 2's driver (PRE2.SQZ as CDRUN.COM unpacks it), by offset
/// in its code segment: the game's `CS`, whose IRQ handler is at 204Dh.
const PREHISTORIK_2_SB_MIX: CodePatch = CodePatch {
    checks: &[
        // The end of the volume table's loops: jne / inc cl / cmp cl,41h /
        // jne.
        Bytes {
            at: 0x1EA8,
            bytes: &[0x75, 0xE8, 0xFE, 0xC1, 0x80, 0xF9, 0x41, 0x75, 0xDF],
        },
        Bytes {
            at: 0x21E6,
            bytes: MIX_LOOP,
        },
        // The IRQ handler's start: push ax, bx, cx, dx.
        Bytes {
            at: 0x204D,
            bytes: &[0x50, 0x53, 0x51, 0x52],
        },
    ],
    irq_handler: Some(0x204D),
    patches: &[
        // The volume table: from
        //   xor ch,ch / mov al,cl / mul ch / shr ax,1 (6 times) / stosb /
        //   inc ch / cmp ch,40h
        // to
        //   mov ch,-20h / mov al,cl / imul ch / sar ax,1 (6 times) /
        //   stosb / inc ch / cmp ch,20h
        (
            Bytes {
                at: 0x1E90,
                bytes: &[
                    0x32, 0xED, 0x8A, 0xC1, 0xF6, 0xE5, 0xD1, 0xE8, 0xD1, 0xE8, 0xD1, 0xE8, 0xD1,
                    0xE8, 0xD1, 0xE8, 0xD1, 0xE8, 0xAA, 0xFE, 0xC5, 0x80, 0xFD, 0x40,
                ],
            },
            &[
                0xB5, 0xE0, 0x8A, 0xC1, 0xF6, 0xED, 0xD1, 0xF8, 0xD1, 0xF8, 0xD1, 0xF8, 0xD1, 0xF8,
                0xD1, 0xF8, 0xD1, 0xF8, 0xAA, 0xFE, 0xC5, 0x80, 0xFD, 0x20,
            ],
        ),
        // The sound effects, converted once as they are loaded: from
        // add al,80h / shr al,1 / shr al,1 (0 to 63) to
        // sar al,1 / sar al,1 / add al,80h (96 to 159).
        (
            Bytes {
                at: 0x1F42,
                bytes: &[0x04, 0x80, 0xD0, 0xE8, 0xD0, 0xE8],
            },
            &[0xD0, 0xF8, 0xD0, 0xF8, 0x04, 0x80],
        ),
        // The rest of a block after an effect ends: from
        //   sub ax,0A8h / neg ax / mov cx,ax / xor ax,ax / shr cx,1 /
        //   rep stosw
        // to
        //   mov cx,0A8h / sub cx,ax / shr cx,1 / mov ax,8080h /
        //   rep stosw / nop
        (
            Bytes {
                at: 0x20FB,
                bytes: &[
                    0x2D, 0xA8, 0x00, 0xF7, 0xD8, 0x8B, 0xC8, 0x33, 0xC0, 0xD1, 0xE9, 0xF3, 0xAB,
                ],
            },
            &[
                0xB9, 0xA8, 0x00, 0x2B, 0xC8, 0xD1, 0xE9, 0xB8, 0x80, 0x80, 0xF3, 0xAB, 0x90,
            ],
        ),
        (
            Bytes {
                at: 0x2112,
                bytes: SILENCE.0,
            },
            SILENCE.1,
        ),
        // The ramp down after a sample that doesn't loop: from
        // mov al,[di-1] / or al,al / je to a jump past it (jmp +0Dh).
        (
            Bytes {
                at: 0x222A,
                bytes: &[0x8A, 0x45, 0xFF, 0x0A, 0xC0, 0x74, 0x08],
            },
            &[0xEB, 0x0D, 0x90, 0x90, 0x90, 0x90, 0x90],
        ),
    ],
    // The two DMA buffers the music plays from, which sit at 0FB9:10C9h
    // when the code is at 05DA:0000h. The driver plays both once before
    // it has mixed anything into them: 40 ms of the zeros they hold
    // until then, which the patched mix's centre line of 80h makes the
    // lowest level the card has, a thump as the music starts.
    data: &[(
        Bytes {
            at: 0xAEB9,
            bytes: &[0; 2 * 0xA8],
        },
        &[0x80; 2 * 0xA8],
    )],
};

/// Blues Brothers: Jukebox Adventure's driver (BLUES.EXE as PKLITE
/// unpacks it), by offset in its code segment, whose IRQ handler is at
/// 444Bh. The same engine assembled for the 286.
const JUKEBOX_SB_MIX: CodePatch = CodePatch {
    checks: &[
        Bytes {
            at: 0x4289,
            bytes: &[0x75, 0xF1, 0xFE, 0xC1, 0x80, 0xF9, 0x41, 0x75, 0xE8],
        },
        Bytes {
            at: 0x461E,
            bytes: MIX_LOOP,
        },
        Bytes {
            at: 0x444B,
            bytes: &[0x50, 0x53, 0x51, 0x52],
        },
    ],
    irq_handler: Some(0x444B),
    patches: &[
        // The volume table: from
        //   xor ch,ch / mov al,cl / mul ch / shr ax,6 / stosb / inc ch /
        //   cmp ch,40h
        // to
        //   mov ch,-20h / mov al,cl / imul ch / sar ax,6 / stosb / inc ch /
        //   cmp ch,20h
        (
            Bytes {
                at: 0x427A,
                bytes: &[
                    0x32, 0xED, 0x8A, 0xC1, 0xF6, 0xE5, 0xC1, 0xE8, 0x06, 0xAA, 0xFE, 0xC5, 0x80,
                    0xFD, 0x40,
                ],
            },
            &[
                0xB5, 0xE0, 0x8A, 0xC1, 0xF6, 0xED, 0xC1, 0xF8, 0x06, 0xAA, 0xFE, 0xC5, 0x80, 0xFD,
                0x20,
            ],
        ),
        // The sound effects: from add al,80h / shr al,2 to
        // sar al,2 / add al,80h.
        (
            Bytes {
                at: 0x4335,
                bytes: &[0x04, 0x80, 0xC0, 0xE8, 0x02],
            },
            &[0xC0, 0xF8, 0x02, 0x04, 0x80],
        ),
        // The rest of a block after an effect ends, which ramped down from
        // the effect's last byte to 0: from mov al,es:[di-1] / or al,al /
        // je to mov al,80h and a jump to its rep stosb (jmp +0Dh).
        (
            Bytes {
                at: 0x4501,
                bytes: &[0x26, 0x8A, 0x45, 0xFF, 0x0A, 0xC0, 0x74, 0x09],
            },
            &[0xB0, 0x80, 0xEB, 0x0D, 0x90, 0x90, 0x90, 0x90],
        ),
        (
            Bytes {
                at: 0x4552,
                bytes: SILENCE.0,
            },
            SILENCE.1,
        ),
        // A sample that doesn't loop ends: the value the channel adds for
        // the rest of the block, and holds until its next note, from
        // mov al,[di-1] / xlat / shr al,1 to xor al,al.
        (
            Bytes {
                at: 0x4669,
                bytes: &[0x8A, 0x45, 0xFF, 0xD7, 0xD0, 0xE8],
            },
            &[0x32, 0xC0, 0x90, 0x90, 0x90, 0x90],
        ),
    ],
    data: &[],
};

/// Jukebox Adventure's MOD player, in the same code segment: before its
/// handler for effect Bxx (position jump) it has `cmp bx,0Bh` and a `je`
/// back to that `cmp`, a loop that never ends, in the IRQ handler with
/// interrupts off. The title song has a B06 at its last position, so the
/// game hangs about 75 s after the title screen comes up. Prehistorik 2's
/// player, the same engine, has no such check. Found in BLUES.EXE of
/// 25096 bytes, MD5 4e4e60dbc63bdd867f7ff65725b7e8b4 (TOSEC's [h1]
/// release, the only one to hand), which is Razor 1911's crack. The loop
/// comes out of the PKLITE unpacker as it is, in the middle of a
/// function, where a crack couldn't have put five bytes in, so it is
/// most likely the game's own. A fix of its own, so it can go if an
/// uncracked copy turns out not to have it.
///
/// Taking out the `je` doesn't depend on anything the driver set up, so
/// it goes in whenever the code is found, a set-up driver too.
const JUKEBOX_MOD_HANG: CodePatch = CodePatch {
    checks: &[
        // mov ax,[di+393h] / mov bl,ah / xor bh,bh: the effect's number.
        Bytes {
            at: 0x47AF,
            bytes: &[0x8B, 0x85, 0x93, 0x03, 0x8A, 0xDC, 0x32, 0xFF],
        },
        // shl bx,1 / jmp [bx+355h]: the handlers' table.
        Bytes {
            at: 0x47BC,
            bytes: &[0xD1, 0xE3, 0xFF, 0xA7, 0x55, 0x03],
        },
        Bytes {
            at: 0x444B,
            bytes: &[0x50, 0x53, 0x51, 0x52],
        },
    ],
    irq_handler: None,
    // cmp bx,0Bh / je -5 (to the cmp) loses the je.
    patches: &[(
        Bytes {
            at: 0x47B7,
            bytes: &[0x83, 0xFB, 0x0B, 0x74, 0xFB],
        },
        &[0x83, 0xFB, 0x0B, 0x90, 0x90],
    )],
    data: &[],
};

/// The DOS/4GW settings that Lands of Lore 2's launchers add to the
/// environment they start the game (LOLG.DAT, with DOS/4GW bound in)
/// with: LOLG.EXE, which starts the game, and SETUPG.EXE, which runs the
/// setup program (_SETUP.EXE) and then the game. DOS/4GW is its own DPMI
/// host for the game (rust-dos's host passes over a program that loads
/// Glide's overlay, and DOSBox and plain DOS have none), and
/// `VirtualSize:24M` makes its virtual memory manager give the program 24
/// MB of memory in all, whatever the machine has. The game takes up to 16
/// MB of that into its heap at its first allocation, and its C library's
/// malloc takes more from DOS/4GW (DPMI 0501h) whenever the heap runs
/// out. In Huline's cantina, after Baccata's first words, the game asks
/// for 1309694 bytes with about 23.6 MB in use, DOS/4GW refuses the block
/// with error 8016h, and the game stops with "Memory allocation of
/// 1309694 bytes failed!!". GOG's copy in DOSBox stops the same way, and
/// so would a real PC, which runs the same launchers.
///
/// The patch makes it `VirtualSize:32M`, of the same length. 32 MB is
/// what 16 MB of memory (`memsize`'s default up to a Pentium) and the 20
/// MB swap file the same string asks for (`SwapMin:20M`) cover, so
/// DOS/4GW can back it on a machine of the size the game asked for, or
/// one with more. It never gives the game less memory than 24 MB did.
/// Both launchers append the string with the same loop (mov si,offset /
/// lodsb / stosb / test al,al / jne / movsb), from their own offsets. For
/// version 1.30, GOG's copy: LOLG.EXE of 2847 bytes, MD5
/// 1036beaf32bf4d25de4109d4a245d1a0, and SETUPG.EXE of 2262 bytes, MD5
/// 6f4b513ea0dcd4af601446bfab178b38.
const LOL2_LAUNCHER: CodePatch = CodePatch {
    checks: &[
        // The string around the patch.
        Bytes {
            at: 0x481,
            bytes: b"DOS4GVM=VirtualMemory:ON,VirtualSize:",
        },
        Bytes {
            at: 0x4A8,
            bytes: b"M,SwapFileName:lolgswap.swp,SwapMin:20M,SwapInc:0\0",
        },
        // The loop that appends it, from DS:0071h.
        Bytes {
            at: 0x3DA,
            bytes: &[0xBE, 0x71, 0x00, 0xAC, 0xAA, 0x84, 0xC0, 0x75, 0xFA, 0xA4],
        },
    ],
    irq_handler: None,
    patches: &[(
        Bytes {
            at: 0x4A6,
            bytes: b"24",
        },
        b"32",
    )],
    data: &[],
};

/// SETUPG.EXE's copy of the settings `LOL2_LAUNCHER` patches.
const LOL2_SETUP_LAUNCHER: CodePatch = CodePatch {
    checks: &[
        Bytes {
            at: 0x441,
            bytes: b"DOS4GVM=VirtualMemory:ON,VirtualSize:",
        },
        Bytes {
            at: 0x468,
            bytes: b"M,SwapFileName:lolgswap.swp,SwapMin:20M,SwapInc:0\0",
        },
        // The loop that appends it, from DS:0061h.
        Bytes {
            at: 0x3DD,
            bytes: &[0xBE, 0x61, 0x00, 0xAC, 0xAA, 0x84, 0xC0, 0x75, 0xFA, 0xA4],
        },
    ],
    irq_handler: None,
    patches: &[(
        Bytes {
            at: 0x466,
            bytes: b"24",
        },
        b"32",
    )],
    data: &[],
};

/// Test Drive 4's race camera, in the game's Win32 program (3.EXE, which
/// TD4_3DFX.EXE starts). Before a race the game shows four shots of the
/// cars, 40 of its 35-a-second ticks each, with the camera views 8 to 11
/// of its view table. The last shot, view 11, starts the camera 972800
/// units from the car and moves it closer by 3700h (14080) in every
/// frame drawn. The race then starts with the camera where the shot left
/// it, and it stays there: the view isn't reloaded until F4 picks
/// another. 40 steps end at 409600, the distance of the race's own chase
/// view (view 2), so the shot was made for a frame a tick, 35 frames a
/// second. At 30 frames a second the camera stops farther out, and at
/// 60, where a Voodoo 2 synchronised to a 60 Hz display runs it on a
/// fast PC, 68 steps or so take it to 15360: the race is seen from just
/// above the car. A real PC that fast does the same.
///
/// The fix moves the step from the frame to the tick: the frame's code
/// subtracts 0, and the tick's code for view 11, which only updates the
/// camera, subtracts 3700h before it does. The camera then ends the shot
/// at 409600 at any frame rate.
///
/// The tick runs its code for the intro's views whenever the intro's
/// counter (767408h) is set, but the frame only off track 12 (45A675h),
/// which has no intro: its race starts with the counter set and never
/// counts it down, in whatever view the last race left, which is 11
/// after a race without F4. There the tick's step would pull the camera
/// through the car, so the patched tick checks the track as the frame
/// does. Its code needs more room than view 11's, so view 10 takes view
/// 9's code, which is the same, and view 11 the room of both.
///
/// Offsets are RVAs: the program loads at 400000h. For version 1.2, the
/// one its patch TD42UP.EXE makes: 3.EXE of 451072 bytes, SHA-256
/// cce7cb8904a9e9d9976504dbe7989629f766f08dd9f0b0ad24cbcb08c7062601.
const TD4_INTRO_CAMERA: CodePatch = CodePatch {
    checks: &[
        // The frame's jump table, at view 11: the code the first patch
        // changes.
        Bytes {
            at: 0x84BD,
            bytes: &[0x2C, 0x85, 0x40, 0x00],
        },
        // The tick's camera update, which the patched tick jumps to:
        // push 1 / push [ebp+14h] / call / add esp,8 / jmp to the end.
        Bytes {
            at: 0x8699,
            bytes: &[
                0x6A, 0x01, 0x8B, 0x45, 0x14, 0x50, 0xE8, 0x67, 0xF3, 0xFF, 0xFF, 0x83, 0xC4, 0x08,
                0xEB, 0x6B,
            ],
        },
        // The tick's code for view 9, which view 10 takes: push 0 /
        // push [ebp+14h] / call / add esp,8 / jmp to the end.
        Bytes {
            at: 0x86E6,
            bytes: &[
                0x6A, 0x00, 0x8B, 0x45, 0x14, 0x50, 0xE8, 0x1A, 0xF3, 0xFF, 0xFF, 0x83, 0xC4, 0x08,
                0xEB, 0x1E,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // The frame: sub dword [46ADCCh],3700h subtracts 0.
        (
            Bytes {
                at: 0x852C,
                bytes: &[0x81, 0x2D, 0xCC, 0xAD, 0x46, 0x00, 0x00, 0x37, 0x00, 0x00],
            },
            &[0x81, 0x2D, 0xCC, 0xAD, 0x46, 0x00, 0x00, 0x00, 0x00, 0x00],
        ),
        // The tick's jump table at views 10 and 11: 4086F6h and 408706h
        // become 4086E6h (view 9's code) and 4086F6h.
        (
            Bytes {
                at: 0x86B1,
                bytes: &[0xF6, 0x86, 0x40, 0x00, 0x06, 0x87, 0x40, 0x00],
            },
            &[0xE6, 0x86, 0x40, 0x00, 0xF6, 0x86, 0x40, 0x00],
        ),
        // The tick's code for views 10 and 11, each a camera update,
        // becomes: cmp dword [45A675h],12 / je 8699h / the frame's sub /
        // jmp 8699h, the update view 11 made.
        (
            Bytes {
                at: 0x86F6,
                bytes: &[
                    0x6A, 0x00, 0x8B, 0x45, 0x14, 0x50, 0xE8, 0x0A, 0xF3, 0xFF, 0xFF, 0x83, 0xC4,
                    0x08, 0xEB, 0x0E, 0x6A, 0x01, 0x8B, 0x45, 0x14, 0x50, 0xE8, 0xFA, 0xF2, 0xFF,
                    0xFF, 0x83, 0xC4, 0x08,
                ],
            },
            &[
                0x83, 0x3D, 0x75, 0xA6, 0x45, 0x00, 0x0C, 0x74, 0x9A, 0x81, 0x2D, 0xCC, 0xAD,
                0x46, 0x00, 0x00, 0x37, 0x00, 0x00, 0xEB, 0x8E, 0x90, 0x90, 0x90, 0x90, 0x90,
                0x90, 0x90, 0x90, 0x90,
            ],
        ),
    ],
    data: &[],
};

/// Cyberswine's film player, Brilliant Digital's PROJECTOR.EXE. At the
/// display setting QUALITY=4 it keeps a cache of 4096 texture
/// descriptors, and a texture the film needs takes the next free one
/// (state 0) in the cache's ring. The search has no way out: when no
/// descriptor is free it goes round the ring for ever, and the film
/// stops on its last picture with the music still playing. A real PC
/// with Windows 95 stops in the same scene of the film.
///
/// The cache runs out because the player loses descriptors. When it
/// evicts a descriptor's texture, from a full cache, a frame's flush or
/// a texture the film drops, it calls the method that releases
/// everything a descriptor holds, which ends by setting state 5. A
/// descriptor that a texture still owns is loaded again through its
/// texture's handle, and one with a video memory copy left is kept, on
/// the kept list, for a texture of its size. The rest have no owner and
/// are on no list: the search takes only state 0, so no code takes them
/// again. An hour into the film (scene 95) none is free: at the stop,
/// 3718 of the 4096 descriptors are lost this way, 143 are kept and the
/// rest are in use.
///
/// The fix lets the search take a lost descriptor too: one in state 5
/// with no owner, on no list, and with no surface or texture interface.
/// It sets its state to 0, and the search goes on as for a free one,
/// whose setup fills in every field a texture uses. The search and the
/// two lookups by a texture's handle are the only code that reads the
/// ring, and where the player clears a descriptor's owner it also
/// clears the owner's handle to it, but in one place: the setup, when
/// it can't fill the new surface with the texture's picture, clears the
/// owner and leaves the handle. When that happens as a texture loads
/// its released descriptor again through its handle, the descriptor is
/// lost and the handle still names it. As the game shipped it, that
/// texture's next use reads through the owner the descriptor no longer
/// has and the player stops on a null pointer; with the fix, a texture
/// that takes the descriptor first shares it with the old one instead.
/// The search takes a free or a lost descriptor, whichever it meets
/// first in the ring's order.
///
/// The search's loop is rewritten in its own 31 bytes, with the check
/// for a free descriptor last, which jumps on to the check for a lost
/// one. That check takes four 14-byte stretches of padding between
/// functions, inside the code section's virtual size, chained by short
/// jumps.
///
/// Offsets are RVAs: the program loads at 400000h. PROJECTOR.EXE of
/// 864768 bytes, version 1997.10.29.2, SHA-256
/// d1b584eb50cfe01b43fe41aa7a85eed09c4088fc73c6174b521a78b1cdd44a6a.
const CYBERSWINE_TEXTURE_LEAK: CodePatch = CodePatch {
    checks: &[
        // The search starts after a failed lookup by handle, with edx 0:
        // cmp esi,edx / jne to the lookup's hit.
        Bytes {
            at: 0x5B6B5,
            bytes: &[0x3B, 0xF2, 0x0F, 0x85, 0xB3, 0x01, 0x00, 0x00],
        },
        // What the search does with the descriptor it takes: its setup,
        // through the descriptor's method table.
        Bytes {
            at: 0x5B6DC,
            bytes: &[
                0x8B, 0x44, 0x24, 0x1C, 0x8B, 0x4C, 0x24, 0x18, 0x8B, 0x16, 0x50, 0x51, 0x55, 0x8B,
                0xCE, 0xFF, 0x52, 0x18,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // The search's loop: the ring at [edi+400A0h], its table at
        // [ring], its position at [ring+4]. It becomes: mov eax,[ring+4]
        // / inc dword [ring+4] / and eax,0FFFh / esi = table[eax] / cmp
        // [esi+0Ch],edx / jne to the check for a lost descriptor (AC72h),
        // falling through to the setup when the state is 0.
        (
            Bytes {
                at: 0x5B6BD,
                bytes: &[
                    0x8B, 0x9F, 0xA0, 0x00, 0x04, 0x00, 0x8B, 0x0B, 0x8B, 0x43, 0x04, 0x8B, 0xF0,
                    0x81, 0xE6, 0xFF, 0x0F, 0x00, 0x00, 0x40, 0x8B, 0x34, 0xB1, 0x89, 0x43, 0x04,
                    0x39, 0x56, 0x0C, 0x75, 0xE9,
                ],
            },
            &[
                0x8B, 0x9F, 0xA0, 0x00, 0x04, 0x00, 0x8B, 0x43, 0x04, 0xFF, 0x43, 0x04, 0x25, 0xFF,
                0x0F, 0x00, 0x00, 0x8B, 0x33, 0x8B, 0x34, 0x86, 0x39, 0x56, 0x0C, 0x0F, 0x85, 0x96,
                0xF5, 0xFF, 0xFF,
            ],
        ),
        // Padding: cmp dword [esi+0Ch],5 / jne to the loop (B6C3h) / jmp
        // to AC92h.
        (
            Bytes {
                at: 0x5AC72,
                bytes: &[0x90; 14],
            },
            &[
                0x83, 0x7E, 0x0C, 0x05, 0x0F, 0x85, 0x47, 0x0A, 0x00, 0x00, 0xEB, 0x14, 0x90, 0x90,
            ],
        ),
        // Padding: eax = the owner (+20h) | the list (+24h) | the system
        // memory surface (+44h) | the video memory surface (+48h) / jmp
        // to ACB2h.
        (
            Bytes {
                at: 0x5AC92,
                bytes: &[0x90; 14],
            },
            &[
                0x8B, 0x46, 0x20, 0x0B, 0x46, 0x24, 0x0B, 0x46, 0x44, 0x0B, 0x46, 0x48, 0xEB, 0x12,
            ],
        ),
        // Padding: | the texture interface (+4Ch) / jne to the loop / mov
        // [esi+0Ch],eax, state 0 / jmp to ACD2h.
        (
            Bytes {
                at: 0x5ACB2,
                bytes: &[0x90; 14],
            },
            &[
                0x0B, 0x46, 0x4C, 0x0F, 0x85, 0x08, 0x0A, 0x00, 0x00, 0x89, 0x46, 0x0C, 0xEB, 0x12,
            ],
        ),
        // Padding: jmp to the setup (B6DCh).
        (
            Bytes {
                at: 0x5ACD2,
                bytes: &[0x90; 5],
            },
            &[0xE9, 0x05, 0x0A, 0x00, 0x00],
        ),
    ],
    data: &[],
};

/// Myth: The Fallen Lords 1.5, Project Magma's unofficial patch (build 264),
/// in its 3Dfx mode, which Bungie's 1.3 draws right. The patch brought an
/// OpenGL mode and changed code that both modes use, and four things in the
/// Glide mode no longer fit together:
///
/// - The table of the Glide mode's textures (004B0F70) has a record of 32
///   maps of 64x64 for the ground's light and one of a single map of 256x256
///   for a unit's shadow. 1.3 uses record 2 for the light (00460139) and 3
///   for the shadow (00461020), and 1.5 has the two swapped, so the ground
///   is multiplied by a map that is nearly all black.
/// - The panel at the top is 640x64 pixels, for ten textures of 64x64
///   (record 0). 1.3 cuts it into ten tiles (004273EE), and 1.5 into 32 of
///   20 pixels, which also overwrite the next record's textures.
/// - 1.5's ground covers the whole screen, where 1.3's starts below the
///   panel. Its OpenGL mode draws the panel last, if there is one
///   (00419984), but the Glide mode still draws it first, as 1.3 does, and
///   the ground hides it.
/// - 1.5 lays its picture out for the desktop's size, or for the size in its
///   file `resolution`, but opens Glide with 640x480 whatever that size is
///   (0048DA94). On a larger desktop the right and lower parts of the
///   picture, with the map, are off the screen.
///
/// The fix gives the light and the shadow their records back, cuts the panel
/// into ten tiles, draws it after the scene, and limits the size to 640x480
/// when the mode is for Glide. The other modes keep theirs. The new code is
/// in the padding behind the code section's end, in its last page.
///
/// Offsets are RVAs: the program loads at 400000h. MYTH_TFL.EXE of 745472
/// bytes, SHA-256
/// e1f88ebba7721f9debdb086156b28359618614b8a953fbe68af45eb06f918da6.
const MYTH_TFL_15_3DFX: CodePatch = CodePatch {
    checks: &[
        // grSstWinOpen's resolution: 7, 640x480.
        Bytes {
            at: 0x8DA94,
            bytes: &[0x6A, 0x07],
        },
        // The start of the texture table's records 0, 2 and 3: how many
        // textures, and their width and height.
        Bytes {
            at: 0xB0F70,
            bytes: &[0x0A, 0x00, 0x40, 0x00, 0x40, 0x00],
        },
        Bytes {
            at: 0xB0FC0,
            bytes: &[0x20, 0x00, 0x40, 0x00, 0x40, 0x00],
        },
        Bytes {
            at: 0xB0FE8,
            bytes: &[0x01, 0x00, 0x00, 0x01, 0x00, 0x01],
        },
    ],
    irq_handler: None,
    patches: &[
        // push 10 / pop ecx / cdq / idiv ecx / mov edi,eax / add esp,8 /
        // nops: a tile takes a tenth of the row's bytes.
        (
            Bytes {
                at: 0x178F3,
                bytes: &[
                    0x99, 0x83, 0xE2, 0x1F, 0x03, 0xC2, 0x8B, 0xF8, 0x83, 0xC4, 0x08, 0xC1, 0xFF,
                    0x05,
                ],
            },
            &[
                0x6A, 0x0A, 0x59, 0x99, 0xF7, 0xF9, 0x8B, 0xF8, 0x83, 0xC4, 0x08, 0x90, 0x90, 0x90,
            ],
        ),
        // And there are ten.
        (
            Bytes {
                at: 0x17907,
                bytes: &[0x20, 0x00, 0x00, 0x00],
            },
            &[0x0A, 0x00, 0x00, 0x00],
        ),
        // The scene is drawn through the padding's code below.
        (
            Bytes {
                at: 0x17D1D,
                bytes: &[0xE8, 0x7E, 0x87, 0x05, 0x00],
            },
            &[0xE8, 0xAE, 0x53, 0x08, 0x00],
        ),
        // The shadow map's first use of a record: the Glide mode's set-up
        // loads it empty. 1.3 does so at 0045FC91.
        (
            Bytes {
                at: 0x6EEAC,
                bytes: &[0x6A, 0x02],
            },
            &[0x6A, 0x03],
        ),
        // The light map's four.
        (
            Bytes {
                at: 0x6F270,
                bytes: &[0x6A, 0x03],
            },
            &[0x6A, 0x02],
        ),
        (
            Bytes {
                at: 0x6F27F,
                bytes: &[0x6A, 0x03],
            },
            &[0x6A, 0x02],
        ),
        (
            Bytes {
                at: 0x6F29F,
                bytes: &[0x6A, 0x03],
            },
            &[0x6A, 0x02],
        ),
        (
            Bytes {
                at: 0x6F2AA,
                bytes: &[0x6A, 0x03],
            },
            &[0x6A, 0x02],
        ),
        // The shadow map's other two.
        (
            Bytes {
                at: 0x703EA,
                bytes: &[0x6A, 0x02],
            },
            &[0x6A, 0x03],
        ),
        (
            Bytes {
                at: 0x703F6,
                bytes: &[0x6A, 0x02],
            },
            &[0x6A, 0x03],
        ),
        // The record whose slots are free again with each picture.
        (
            Bytes {
                at: 0x704F8,
                bytes: &[0x6A, 0x03],
            },
            &[0x6A, 0x02],
        ),
        // The scene no longer draws the panel first.
        (
            Bytes {
                at: 0x70502,
                bytes: &[0xE8, 0x19, 0xEA, 0xFF, 0xFF],
            },
            &[0x90; 5],
        ),
        // The largest size goes through the padding's code below.
        (
            Bytes {
                at: 0x7AB4E,
                bytes: &[0x8B, 0x54, 0x24, 0x14, 0x8B, 0x44, 0x24, 0x18],
            },
            &[0xE9, 0x4D, 0x25, 0x02, 0x00, 0x90, 0x90, 0x90],
        ),
        // Padding: cmp word [ebp+20h],1 / jne over / mov [esp+14h],480 / mov
        // [esp+18h],640 / over: mov edx,[esp+14h] / mov eax,[esp+18h] / jmp
        // back.
        (
            Bytes {
                at: 0x9D0A0,
                bytes: &[0x00; 36],
            },
            &[
                0x66, 0x83, 0x7D, 0x20, 0x01, 0x75, 0x10, 0xC7, 0x44, 0x24, 0x14, 0xE0, 0x01, 0x00,
                0x00, 0xC7, 0x44, 0x24, 0x18, 0x80, 0x02, 0x00, 0x00, 0x8B, 0x54, 0x24, 0x14, 0x8B,
                0x44, 0x24, 0x18, 0xE9, 0x92, 0xDA, 0xFD, 0xFF,
            ],
        ),
        // Padding: push the scene's two arguments again / call the scene / add
        // esp,8 / push 0 / call 4871C0h / pop ecx / test eax,eax / je over /
        // call the panel's drawing (46EF20h) / over: ret.
        (
            Bytes {
                at: 0x9D0D0,
                bytes: &[0x00; 34],
            },
            &[
                0xFF, 0x74, 0x24, 0x08, 0xFF, 0x74, 0x24, 0x08, 0xE8, 0xC3, 0x33, 0xFD, 0xFF, 0x83,
                0xC4, 0x08, 0x6A, 0x00, 0xE8, 0xD9, 0xA0, 0xFE, 0xFF, 0x59, 0x85, 0xC0, 0x74, 0x05,
                0xE8, 0x2F, 0x1E, 0xFD, 0xFF, 0xC3,
            ],
        ),
    ],
    data: &[],
};

/// Hardcore 4x4's palette fade (4X4.EXE, 00420CE0), which takes the
/// colours down a step a frame towards black: ECX is the frame's length
/// times 4, EDX the time now and EBX the time the fade ends. Each frame
/// it divides the time left by ECX (`div ebx` at 00420D47), which gives
/// how many frames of that length the fade has left, and takes one of
/// that many parts off each colour.
///
/// The game keeps a frame's length at 0048A700 as
/// `(GetTickCount() / 5 - last) * 0.3`, 1.0 for a frame of 1/60 s, and
/// 1.0 when the difference is 0. Most callers pass that length times 4, truncated,
/// which is at least 1. The quit from a race's pause menu (00423F3D)
/// truncates the length first and then multiplies by 4: a frame 1 to 3
/// of the clock's 5 ms steps long gives 0.3 to 0.9, which truncates to
/// 0, and the fade stops the game with a divide error. Windows 98 gives
/// the game the same clock (#2809, `fixtures/probe-tick-steps`), so a
/// real PC that draws the pause menu at 60 frames a second crashes on
/// most quits: the steps go 3, 3, 4.
///
/// The fix divides by 1 where the game would divide by 0: that frame
/// takes 1/1000 of each colour off, and the frames after it, through
/// the other callers, go on with the fade as they do after any quit. A
/// value of 1 or more in ECX divides as before. The check needs more
/// room than the code it replaces, so the code before the `div` moves
/// into the 15 bytes of padding after the function's `ret 4`, as a
/// subroutine that also makes an ECX of 0 into 1.
///
/// Offsets are RVAs: the program loads at 400000h. 4X4.EXE of 565248
/// bytes, from the European CD, SHA-256
/// bb7566f117ff008db41667cb3864e064f13fbb18223d174e2cafb82ce7d3fcb2.
const HARDCORE_4X4_QUIT_FADE: CodePatch = CodePatch {
    checks: &[
        // The fade's start: push esi, edi, ebp / sub esp,1Ch / the time
        // now to [esp+10h] / ebp = the end / ECX to [esp+0Ch] / cmp
        // byte [esp+2Ch],0 (no palette to copy) / je 0D39h.
        Bytes {
            at: 0x20CE0,
            bytes: &[
                0x56, 0x57, 0x55, 0x83, 0xEC, 0x1C, 0x89, 0x54, 0x24, 0x10, 0x89, 0xDD, 0x89, 0x4C,
                0x24, 0x0C, 0x80, 0x7C, 0x24, 0x2C, 0x00, 0x74, 0x42,
            ],
        },
        // mov edx,[esp+10h] / mov eax,ebp: the time now, and the end.
        Bytes {
            at: 0x20D39,
            bytes: &[0x8B, 0x54, 0x24, 0x10, 0x89, 0xE8],
        },
        // The fade's end: xor eax,eax / add esp,1Ch / pop ebp, edi, esi
        // / ret 4. The padding the fix takes follows it.
        Bytes {
            at: 0x20E26,
            bytes: &[
                0x31, 0xC0, 0x83, 0xC4, 0x1C, 0x5D, 0x5F, 0x5E, 0xC2, 0x04, 0x00,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov ebx,[esp+0Ch] / sub eax,edx / xor edx,edx / div ebx becomes
        // call 0E31h / three nops / div ebx, the div where it was.
        (
            Bytes {
                at: 0x20D3F,
                bytes: &[0x8B, 0x5C, 0x24, 0x0C, 0x29, 0xD0, 0x31, 0xD2, 0xF7, 0xF3],
            },
            &[0xE8, 0xED, 0x00, 0x00, 0x00, 0x90, 0x90, 0x90, 0xF7, 0xF3],
        ),
        // Padding: mov ebx,[esp+10h] (ECX, past the return address)
        // / sub eax,edx / xor edx,edx / test ebx,ebx / jnz +1 / inc ebx /
        // ret.
        (
            Bytes {
                at: 0x20E31,
                bytes: &[0x00; 14],
            },
            &[
                0x8B, 0x5C, 0x24, 0x10, 0x29, 0xD0, 0x31, 0xD2, 0x85, 0xDB, 0x75, 0x01, 0x43, 0xC3,
            ],
        ),
    ],
    data: &[],
};

/// Agile Warrior F-111X's frame limiter (AW.BIN, 00416403), which ends each
/// frame of a mission. It reads timeGetTime until 1000 divided by the
/// milliseconds since the last frame (`div ecx` at 0041641D) is at most
/// the frames a second it allows, 30 or 1000. In the millisecond of the
/// last frame's reading it divides by 0, and the game stops.
///
/// On Windows 98 SE the limiter does that when it runs twice in a row
/// (`limiter.c` in `fixtures/agile-warrior-f-111x`). The game's own frames
/// have to take less than a millisecond for it, as they do here, where
/// drawing with Direct3D takes no emulated time (#5774).
///
/// The fix reads the clock again while it still has the last frame's
/// millisecond, as the limiter itself does while a frame is too short.
/// From one millisecond on it divides as before. The code has the same
/// length: the jump takes the place of a copy of the time.
///
/// Offsets are RVAs: the program loads at 400000h. AW.BIN of 1460224
/// bytes, from the CD (version 1.0.1), SHA-256
/// 8220526d6633af99cc7073cbcb60eaaa4956241ce28d0bef8f578b6d8e2fcfbe.
const F111X_FRAME_TIME: CodePatch = CodePatch {
    checks: &[
        // mov esi,[timeGetTime] / call esi: the clock's reading.
        Bytes {
            at: 0x16403,
            bytes: &[0x8B, 0x35, 0x80, 0x18, 0x59, 0x00, 0xFF, 0xD6],
        },
        // mov eax,1000 / div ecx / mov edx,[52AF8C] / mov [52AF78],eax /
        // cmp eax,edx / jg 0x16409 / mov [4BBD9C],edi / pop edi, esi /
        // ret.
        Bytes {
            at: 0x16418,
            bytes: &[
                0xB8, 0xE8, 0x03, 0x00, 0x00, 0xF7, 0xF1, 0x8B, 0x15, 0x8C, 0xAF, 0x52, 0x00, 0xA3,
                0x78, 0xAF, 0x52, 0x00, 0x3B, 0xC2, 0x7F, 0xDB, 0x89, 0x3D, 0x9C, 0xBD, 0x4B, 0x00,
                0x5F, 0x5E, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov ecx,eax / mov edi,eax / mov eax,[4BBD9C] / sub edx,edx /
        // sub ecx,eax becomes mov edi,eax / xchg eax,ecx / sub
        // ecx,[4BBD9C] / jz 0x16409 / sub edx,edx.
        (
            Bytes {
                at: 0x1640B,
                bytes: &[
                    0x8B, 0xC8, 0x8B, 0xF8, 0xA1, 0x9C, 0xBD, 0x4B, 0x00, 0x2B, 0xD2, 0x2B, 0xC8,
                ],
            },
            &[
                0x8B, 0xF8, 0x91, 0x2B, 0x0D, 0x9C, 0xBD, 0x4B, 0x00, 0x74, 0xF3, 0x2B, 0xD2,
            ],
        ),
    ],
    data: &[],
};

/// Stratosphere's keys (STRAT.EXE), such as B for build mode, which it
/// takes on the frame a key goes down. Its WH_KEYBOARD hook (004E0430)
/// marks each key as down now (5EE0A0) and down this period (5EE1A0),
/// and as released this period (5EE3B8) when it goes up. A snapshot
/// (004E0980) moves this period's tables to the previous period's
/// (5EE5C0, 5EE4B8) and starts a new period: the main loop takes one at
/// 00424597 on every frame it draws, then reads the window messages
/// (where the hook runs), then runs the frame. A key counts as pressed
/// (004E4780) while it is down this period and wasn't down, unreleased,
/// in the previous one, so for one frame.
///
/// Some keys are read in the frame, such as M for the map (004D0854),
/// and some in the game's logic, such as B (004AEB10). The logic's steps
/// run on a clock of 32 ms (004A3D40: `[5BD948]` holds how many the
/// frame runs). A PC that draws faster than 31 frames a second, as one
/// with a Voodoo3 does at 60, runs them on every other frame or less,
/// and a press that comes in on a frame without a step is the previous
/// period's on the next frame: no step sees it, and about half of the
/// presses of B do nothing (#3308). Below 31 frames a second each frame
/// runs a step, and the frame and the steps see each press once. Windows
/// 98 SE, booted in rust-dos with a Voodoo3 and its driver, does the
/// same: with the emulated CPU fast enough for 75 to 84 frames a second,
/// 4 and 7 of 16 presses of B took; slowed to 25 frames, 11 of 12 did.
///
/// The fix keeps those presses for the next step and leaves the frame's
/// reads as they were. Before a frame's steps (004A4038), a frame without
/// any marks the keys pressed in its period in a table of its own
/// (5FF600). While a frame's steps run (a flag at 5FF700), the press
/// test finds a key marked there pressed. After the steps (004A4191),
/// the table is cleared. After more than four frames in a row without
/// a step (counted at 5FF701), as on a paused screen, the table is
/// cleared instead of marked, so an old press doesn't wait for the
/// logic to start again. The data is past .data's virtual size
/// (1FF56Ch), in the section's last page, which the loader maps and
/// zero-fills. The code is past the virtual sizes of .rdata (0053EB68)
/// and .text (0053ABE0), in the zeros that pad the sections to their
/// sizes in the file, which the loader maps and nothing uses.
///
/// Offsets are RVAs: the program loads at 400000h. STRAT.EXE of 2009088
/// bytes, from the English CD, SHA-256
/// 8f3caa8070ec4198cab3268c1dae2f367a45740225fd3f1b8450faf14b00a2a0.
const STRATOSPHERE_KEY_PRESSES: CodePatch = CodePatch {
    checks: &[
        // The step count: shr eax,5 / cmp eax,14h / mov [5BD948h],eax /
        // fstp / jbe / mov eax,6 / mov [5BD948h],eax / cmp [56BC24h],ebx /
        // jne / mov eax,1 / mov [5BD948h],eax.
        Bytes {
            at: 0xA3F41,
            bytes: &[
                0xC1, 0xE8, 0x05, 0x83, 0xF8, 0x14, 0xA3, 0x48, 0xD9, 0x5B, 0x00, 0xD9, 0x1D, 0x40,
                0xD9, 0x5B, 0x00, 0x76, 0x0A, 0xB8, 0x06, 0x00, 0x00, 0x00, 0xA3, 0x48, 0xD9, 0x5B,
                0x00, 0x39, 0x1D, 0x24, 0xBC, 0x56, 0x00, 0x75, 0x0A, 0xB8, 0x01, 0x00, 0x00, 0x00,
                0xA3, 0x48, 0xD9, 0x5B, 0x00,
            ],
        },
        // The steps' loop, after its step count: mov [5B3F74h],ebx /
        // cmp edi,ebx / mov [574CD0h],ebx / jbe 004A4191h (no steps).
        Bytes {
            at: 0xA403E,
            bytes: &[
                0x89, 0x1D, 0x74, 0x3F, 0x5B, 0x00, 0x3B, 0xFB, 0x89, 0x1D, 0xD0, 0x4C, 0x57, 0x00,
                0x0F, 0x86, 0x3F, 0x01, 0x00, 0x00,
            ],
        },
        // Its end: mov eax,[574CD0h] / inc eax / cmp eax,edi /
        // mov [574CD0h],eax / jb 004A4052h (the next step).
        Bytes {
            at: 0xA417E,
            bytes: &[
                0xA1, 0xD0, 0x4C, 0x57, 0x00, 0x40, 0x3B, 0xC7, 0xA3, 0xD0, 0x4C, 0x57, 0x00, 0x0F,
                0x82, 0xC1, 0xFE, 0xFF, 0xFF,
            ],
        },
        // xor esi,esi, after the loop's mov ecx,[5ACB90h].
        Bytes {
            at: 0xA4197,
            bytes: &[0x33, 0xF6],
        },
        // The press test (004E4780), around its two reads of the
        // previous period: one for a key the game maps through its
        // table at 5EEEB0 (EDX not 0), one for the key as it is.
        Bytes {
            at: 0xE4780,
            bytes: &[
                0x51, 0x85, 0xD2, 0x88, 0x4C, 0x24, 0x00, 0x74, 0x6A, 0xA1, 0xFC, 0xEF, 0x5E, 0x00,
                0x85, 0xC0, 0x74, 0x20, 0x33, 0xC0, 0x38, 0x88, 0xE8, 0xEF, 0x5E, 0x00, 0x75, 0x08,
                0x38, 0x88, 0xEC, 0xEF, 0x5E, 0x00, 0x75, 0x0A, 0x40, 0x83, 0xF8, 0x04, 0x7C, 0xEA,
                0x32, 0xC0, 0x59, 0xC3, 0xB0, 0x01, 0x59, 0xC3, 0x8B, 0x44, 0x24, 0x00, 0x25, 0xFF,
                0x00, 0x00, 0x00, 0x8A, 0x88, 0xB0, 0xEE, 0x5E, 0x00, 0x88, 0x4C, 0x24, 0x00, 0x8B,
                0x44, 0x24, 0x00, 0x25, 0xFF, 0x00, 0x00, 0x00,
            ],
        },
        Bytes {
            at: 0xE47D4,
            bytes: &[
                0x84, 0xC9, 0x74, 0x0A, 0x8A, 0x88, 0xB8, 0xE4, 0x5E, 0x00, 0x84, 0xC9, 0x74, 0x3F,
                0x8A, 0x88, 0xA0, 0xE1, 0x5E, 0x00, 0x84, 0xC9, 0x74, 0x35, 0xB8, 0x01, 0x00, 0x00,
                0x00, 0x59, 0xC3, 0x8B, 0x44, 0x24, 0x00, 0x25, 0xFF, 0x00, 0x00, 0x00,
            ],
        },
        Bytes {
            at: 0xE4802,
            bytes: &[
                0x84, 0xC9, 0x74, 0x0A, 0x8A, 0x88, 0xB8, 0xE4, 0x5E, 0x00, 0x84, 0xC9, 0x74, 0x11,
                0x8A, 0x88, 0xA0, 0xE1, 0x5E, 0x00, 0x84, 0xC9, 0x74, 0x07, 0xB8, 0x01, 0x00, 0x00,
                0x00, 0x59, 0xC3, 0x33, 0xC0, 0x59, 0xC3,
            ],
        },
        // The snapshot, whole: it starts a period only if the caller's
        // number (ECX) is the counter's, and gives the caller the new
        // number either way.
        Bytes {
            at: 0xE0980,
            bytes: &[
                0x8B, 0x15, 0xD4, 0xE6, 0x5E, 0x00, 0x53, 0x8B, 0xD9, 0x39, 0x13, 0x75, 0x4C, 0x57,
                0x56, 0xB9, 0x40, 0x00, 0x00, 0x00, 0xBE, 0xA0, 0xE1, 0x5E, 0x00, 0xBF, 0xC0, 0xE5,
                0x5E, 0x00, 0x42, 0xF3, 0xA5, 0xB9, 0x40, 0x00, 0x00, 0x00, 0xBE, 0xB8, 0xE3, 0x5E,
                0x00, 0xBF, 0xB8, 0xE4, 0x5E, 0x00, 0x33, 0xC0, 0xF3, 0xA5, 0xB9, 0x40, 0x00, 0x00,
                0x00, 0xBE, 0xA0, 0xE0, 0x5E, 0x00, 0xBF, 0xA0, 0xE1, 0x5E, 0x00, 0x89, 0x15, 0xD4,
                0xE6, 0x5E, 0x00, 0xF3, 0xA5, 0xB9, 0x40, 0x00, 0x00, 0x00, 0xBF, 0xB8, 0xE3, 0x5E,
                0x00, 0xF3, 0xAB, 0x5E, 0x5F, 0x89, 0x13, 0x5B, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // 0053EB68, in .rdata's padding (P is 5FF600, INSTEP 5FF700, G
        // 5FF701). Before the steps:
        //   mov edi,[5BD948h] / test edi,edi / jz none
        //   mov word [INSTEP],1 (INSTEP 1, G 0) / jmp 004A403Eh
        // none: inc byte [G] / cmp byte [G],4 / ja stale
        //   push ecx / xor ecx,ecx
        // key: cmp byte [ecx+5EE1A0h],0 / je next
        //   cmp byte [ecx+5EE5C0h],0 / je mark
        //   cmp byte [ecx+5EE4B8h],0 / je next
        // mark: mov byte [ecx+P],1
        // next: inc cl / jnz key / pop ecx / jmp 004A403Eh
        // stale: call clear / jmp 004A403Eh
        // 0053EBC8, clear: push edi, ecx, eax / mov edi,P / mov ecx,40h /
        //   xor eax,eax / rep stosd / pop eax, ecx, edi / ret
        // 0053EBDD, the press test's reads:
        //   cmp byte [INSTEP],0 / je old / cmp byte [eax+P],0 / je old
        //   add esp,4 / mov eax,1 / pop ecx / ret (pressed)
        // old: mov cl,[eax+5EE5C0h] / ret
        (
            Bytes {
                at: 0x13EB68,
                bytes: &[0x00; 152],
            },
            &[
                0x8B, 0x3D, 0x48, 0xD9, 0x5B, 0x00, 0x85, 0xFF, 0x74, 0x0E, 0x66, 0xC7, 0x05, 0x00,
                0xF7, 0x5F, 0x00, 0x01, 0x00, 0xE9, 0xBE, 0x54, 0xF6, 0xFF, 0xFE, 0x05, 0x01, 0xF7,
                0x5F, 0x00, 0x80, 0x3D, 0x01, 0xF7, 0x5F, 0x00, 0x04, 0x77, 0x2F, 0x51, 0x31, 0xC9,
                0x80, 0xB9, 0xA0, 0xE1, 0x5E, 0x00, 0x00, 0x74, 0x19, 0x80, 0xB9, 0xC0, 0xE5, 0x5E,
                0x00, 0x00, 0x74, 0x09, 0x80, 0xB9, 0xB8, 0xE4, 0x5E, 0x00, 0x00, 0x74, 0x07, 0xC6,
                0x81, 0x00, 0xF6, 0x5F, 0x00, 0x01, 0xFE, 0xC1, 0x75, 0xDA, 0x59, 0xE9, 0x80, 0x54,
                0xF6, 0xFF, 0xE8, 0x05, 0x00, 0x00, 0x00, 0xE9, 0x76, 0x54, 0xF6, 0xFF, 0x57, 0x51,
                0x50, 0xBF, 0x00, 0xF6, 0x5F, 0x00, 0xB9, 0x40, 0x00, 0x00, 0x00, 0x31, 0xC0, 0xF3,
                0xAB, 0x58, 0x59, 0x5F, 0xC3, 0x80, 0x3D, 0x00, 0xF7, 0x5F, 0x00, 0x00, 0x74, 0x13,
                0x80, 0xB8, 0x00, 0xF6, 0x5F, 0x00, 0x00, 0x74, 0x0A, 0x83, 0xC4, 0x04, 0xB8, 0x01,
                0x00, 0x00, 0x00, 0x59, 0xC3, 0x8A, 0x88, 0xC0, 0xE5, 0x5E, 0x00, 0xC3,
            ],
        ),
        // 0053ABE0, in .text's padding. After the steps:
        //   cmp byte [INSTEP],0 / je on / mov byte [INSTEP],0 / call clear
        // on: mov ecx,[5ACB90h] / jmp 004A4197h
        (
            Bytes {
                at: 0x13ABE0,
                bytes: &[0x00; 32],
            },
            &[
                0x80, 0x3D, 0x00, 0xF7, 0x5F, 0x00, 0x00, 0x74, 0x0C, 0xC6, 0x05, 0x00, 0xF7, 0x5F,
                0x00, 0x00, 0xE8, 0xD3, 0x3F, 0x00, 0x00, 0x8B, 0x0D, 0x90, 0xCB, 0x5A, 0x00, 0xE9,
                0x97, 0x95, 0xF6, 0xFF,
            ],
        ),
        // 004A4038: mov edi,[5BD948h] becomes jmp 0053EB68h, which does
        // it and goes back to 004A403E.
        (
            Bytes {
                at: 0xA4038,
                bytes: &[0x8B, 0x3D, 0x48, 0xD9, 0x5B, 0x00],
            },
            &[0xE9, 0x2B, 0xAB, 0x09, 0x00, 0x90],
        ),
        // 004A4191, after the steps: mov ecx,[5ACB90h] becomes
        // jmp 0053ABE0h, which does it and goes on at 004A4197.
        (
            Bytes {
                at: 0xA4191,
                bytes: &[0x8B, 0x0D, 0x90, 0xCB, 0x5A, 0x00],
            },
            &[0xE9, 0x4A, 0x6A, 0x09, 0x00, 0x90],
        ),
        // The press test's two reads of the previous period,
        // mov cl,[eax+5EE5C0h], become call 0053EBDDh.
        (
            Bytes {
                at: 0xE47CE,
                bytes: &[0x8A, 0x88, 0xC0, 0xE5, 0x5E, 0x00],
            },
            &[0xE8, 0x0A, 0xA4, 0x05, 0x00, 0x90],
        ),
        (
            Bytes {
                at: 0xE47FC,
                bytes: &[0x8A, 0x88, 0xC0, 0xE5, 0x5E, 0x00],
            },
            &[0xE8, 0xDC, 0xA3, 0x05, 0x00, 0x90],
        ),
    ],
    data: &[],
};

/// Carmageddon II's key that shows an opponent's view, in the 3dfx version
/// as SCi's Super Patch V2.0 leaves it (the menu shows "V1.02R"):
/// CARMA2_HW.ICD, which SafeDisc 1's loader CARMA2_HW.EXE starts and whose
/// code SafeDisc decrypts in memory, so the fix is of
/// [`Kind::Win32ProgramAfterDecrypt`]. Key action 72, T on the default
/// keymap, turns watching an opponent on and off (004945F0). 68D6F0 holds
/// the car the view is on: every frame while nothing is watched, the
/// frame's code clears it (00496C31) and sets it to the nearest car that
/// qualifies (004963CE); while a car is watched, it keeps that car. 68D8C4
/// holds the opponent shown last: Y, which picks the next opponent to
/// watch, stores it there and at 68D6F0 and turns watching on, and the
/// HUD's panel copies 68D6F0 there whenever that car is an opponent. So
/// once an opponent has been shown or picked, 68D8C4 stays set after the
/// car is out of range and 68D6F0 is 0 again. Nothing clears 68D8C4 when a
/// race ends either, so in the next race it can point at a car that has
/// been freed, whether or not Y was pressed. (Y's handler and the panel
/// were read in the Sold Out release's CARMA2_HW.EXE, whose code for the
/// key and the frame has the same logic as this one's.)
///
/// When T turns watching on, the handler checks that 68D8C4 holds a car
/// (0049461C), but takes the car for its message from 68D6F0: in a
/// single-player game `mov edx,[68D6F0]` (00494665) and the word at
/// [edx+80h], in a network game `mov ecx,[68D6F0]` (0049464F) for a call
/// that finds the car's player (004A69B0). With no car near, as at the
/// start of the Boulder Dash race, which has no opponents, 68D6F0 is 0.
/// In a single-player game the read at 0049466D faults on address 80h.
/// In a network game the call finds no player with that car and returns
/// 0, and the read of the string at 0+28h faults. Either way the game
/// stops on the press of T. The fault comes from the game's own
/// pointers, so a real PC stops the same way.
///
/// The fix adds the missing check, for 68D6F0, where the handler turns
/// watching on. The 20 bytes from 00494631 that toggle 68D8C8 become:
///
/// ```text
/// mov eax,[68D8C8]          ; watching?
/// or eax,[68D6F0]           ; or a car the view is on
/// jz 00494625               ; neither: the message for no car
/// xor dword [68D8C8],1      ; toggle watching
/// ```
///
/// and the game's own `je 004946D7` that follows takes the toggle's zero
/// flag, as it took that of the code it replaces. 68D8C8 holds only 0 or 1:
/// its writers are the toggle's store of its SETE's result (00494640),
/// stores of 0 (00494828, 004948A0), and the frame's store of ESI at
/// 00496C46, which is 0 there (`xor esi,esi` at 00496BE6). The handler's
/// ESI, which the replaced code loaded with the old flag, is written again
/// before its next read (00494697) and popped at the end. EAX, which the
/// patch leaves at another value, is written before it is read on every
/// path from there: the calls at 0049467F (004AE880 picks a case by ECX,
/// and each loads or clears EAX) and 00494655 (004A69B0 clears it first)
/// return it, and 00514D70, which the path that turns watching off calls,
/// is also called at 004946B1 with a string's length in EAX. So T behaves as
/// the game shipped it in every case but one: when it would turn watching
/// on with 68D8C4 set and 68D6F0 0, it shows the game's message for no car
/// to watch (string FAh), the message T gives when 68D8C4 is 0, and
/// watching stays off. The game as shipped faults in that case, except in a
/// network game whose player table holds a slot with no car, where 004A69B0
/// returns that slot for 0 and T turns watching on with no car. Making the
/// existing check test 68D6F0 in place of 68D8C4 would also fix the fault,
/// but would change T where 68D8C4 is 0 and a car is near, which the bug
/// doesn't need. Reading the car from 68D8C4 would fail too: in a race
/// after the one that stored it, it can be a freed block, whose word at
/// +80h can make the message's lookup (004AE880) return 0 for the string
/// the handler then reads.
///
/// Offsets are RVAs: the program loads at 400000h. CARMA2_HW.ICD of
/// 2679808 bytes, time stamp 3662D4F7h, whose .text (RVA 1000h) SafeDisc
/// decrypts before it jumps to the program's entry point, 005788A0. The
/// pieces are all in .text, apart from SafeDisc's code and data.
const CARMA2_HW_WATCH_TOGGLE: CodePatch = CodePatch {
    checks: &[
        // The handler's start, to the toggle: the check for a network game
        // where the key does nothing (68B918, 74B784), the check of
        // 68D8C4 and the message for no car (FAh), to 00494631.
        Bytes {
            at: 0x945F0,
            bytes: &[
                0x8B, 0x0D, 0x18, 0xB9, 0x68, 0x00, 0x81, 0xEC, 0x00, 0x02, 0x00, 0x00, 0x85, 0xC9,
                0x56, 0x57, 0x74, 0x1A, 0xA1, 0x84, 0xB7, 0x74, 0x00, 0x83, 0x78, 0x74, 0x07, 0x0F,
                0x84, 0xE6, 0x00, 0x00, 0x00, 0x8B, 0x50, 0x44, 0x85, 0xD2, 0x0F, 0x84, 0xDB, 0x00,
                0x00, 0x00, 0xA1, 0xC4, 0xD8, 0x68, 0x00, 0x85, 0xC0, 0x75, 0x0C, 0x6A, 0x00, 0xB9,
                0xFA, 0x00, 0x00, 0x00, 0xE9, 0xAD, 0x00, 0x00, 0x00,
            ],
        },
        // After the toggle, to the read that faults: je 004946D7, the
        // network game's mov ecx,[68D6F0] / call 004A69B0 / ... / jmp
        // 0049468A, and the single-player game's mov edx,[68D6F0] / xor
        // ecx,ecx / mov cx,[edx+80h].
        Bytes {
            at: 0x94645,
            bytes: &[
                0x0F, 0x84, 0x8C, 0x00, 0x00, 0x00, 0x85, 0xC9, 0x74, 0x16, 0x8B, 0x0D, 0xF0, 0xD6,
                0x68, 0x00, 0xE8, 0x56, 0x23, 0x01, 0x00, 0x8B, 0xF8, 0x8D, 0x54, 0x24, 0x08, 0x83,
                0xC7, 0x28, 0xEB, 0x25, 0x8B, 0x15, 0xF0, 0xD6, 0x68, 0x00, 0x33, 0xC9, 0x66, 0x8B,
                0x8A, 0x80, 0x00, 0x00, 0x00,
            ],
        },
    ],
    irq_handler: None,
    // mov esi,[68D8C8] / xor eax,eax / test esi,esi / sete al / test
    // eax,eax / mov [68D8C8],eax becomes the code above.
    patches: &[(
        Bytes {
            at: 0x94631,
            bytes: &[
                0x8B, 0x35, 0xC8, 0xD8, 0x68, 0x00, 0x33, 0xC0, 0x85, 0xF6, 0x0F, 0x94, 0xC0, 0x85,
                0xC0, 0xA3, 0xC8, 0xD8, 0x68, 0x00,
            ],
        },
        &[
            0xA1, 0xC8, 0xD8, 0x68, 0x00, 0x0B, 0x05, 0xF0, 0xD6, 0x68, 0x00, 0x74, 0xE7, 0x83,
            0x35, 0xC8, 0xD8, 0x68, 0x00, 0x01,
        ],
    )],
    data: &[],
};

/// The same fix for Carmageddon II's software version as Super Patch V2.0
/// leaves it: CARMA2_SW.ICD, which CARMA2_SW.EXE starts as the 3dfx
/// version's loader does. Its handler (004918F0) is the 3dfx one's, with
/// its own globals: 685E60 and 741E44 for the network game, 68791C for the
/// opponent shown last, 687920 for watching, 687748 for the car the view is
/// on, and 004A2B30 for the call that finds the car's player. T faults the
/// same way, at 0049196D. 687920's writers are as 68D8C8's are in the 3dfx
/// version: the toggle's store of its SETE's result (00491940), stores of 0
/// (00491B28, 00491BA0), and the frame's store of ESI (00493AE6), 0 from
/// `xor esi,esi` at 00493A86. EAX is written before it is read as in the
/// 3dfx version: by 004AA9F0 and 004A2B30, the calls at 0049197F and
/// 00491955. The patch is the same 20 bytes at 00491931.
///
/// Offsets are RVAs: the program loads at 400000h. CARMA2_SW.ICD of
/// 2656768 bytes, time stamp 3662DDADh, whose .text SafeDisc decrypts
/// before it jumps to the program's entry point, 00573F20.
const CARMA2_SW_WATCH_TOGGLE: CodePatch = CodePatch {
    checks: &[
        // The handler's start, to the toggle, as in CARMA2_HW.ICD.
        Bytes {
            at: 0x918F0,
            bytes: &[
                0x8B, 0x0D, 0x60, 0x5E, 0x68, 0x00, 0x81, 0xEC, 0x00, 0x02, 0x00, 0x00, 0x85, 0xC9,
                0x56, 0x57, 0x74, 0x1A, 0xA1, 0x44, 0x1E, 0x74, 0x00, 0x83, 0x78, 0x74, 0x07, 0x0F,
                0x84, 0xE6, 0x00, 0x00, 0x00, 0x8B, 0x50, 0x44, 0x85, 0xD2, 0x0F, 0x84, 0xDB, 0x00,
                0x00, 0x00, 0xA1, 0x1C, 0x79, 0x68, 0x00, 0x85, 0xC0, 0x75, 0x0C, 0x6A, 0x00, 0xB9,
                0xFA, 0x00, 0x00, 0x00, 0xE9, 0xAD, 0x00, 0x00, 0x00,
            ],
        },
        // After the toggle, to the read that faults (0049196D).
        Bytes {
            at: 0x91945,
            bytes: &[
                0x0F, 0x84, 0x8C, 0x00, 0x00, 0x00, 0x85, 0xC9, 0x74, 0x16, 0x8B, 0x0D, 0x48, 0x77,
                0x68, 0x00, 0xE8, 0xD6, 0x11, 0x01, 0x00, 0x8B, 0xF8, 0x8D, 0x54, 0x24, 0x08, 0x83,
                0xC7, 0x28, 0xEB, 0x25, 0x8B, 0x15, 0x48, 0x77, 0x68, 0x00, 0x33, 0xC9, 0x66, 0x8B,
                0x8A, 0x80, 0x00, 0x00, 0x00,
            ],
        },
    ],
    irq_handler: None,
    // mov esi,[687920] / xor eax,eax / test esi,esi / sete al / test
    // eax,eax / mov [687920],eax becomes mov eax,[687920] / or
    // eax,[687748] / jz 00491925 / xor dword [687920],1.
    patches: &[(
        Bytes {
            at: 0x91931,
            bytes: &[
                0x8B, 0x35, 0x20, 0x79, 0x68, 0x00, 0x33, 0xC0, 0x85, 0xF6, 0x0F, 0x94, 0xC0, 0x85,
                0xC0, 0xA3, 0x20, 0x79, 0x68, 0x00,
            ],
        },
        &[
            0xA1, 0x20, 0x79, 0x68, 0x00, 0x0B, 0x05, 0x48, 0x77, 0x68, 0x00, 0x74, 0xE7, 0x83,
            0x35, 0x20, 0x79, 0x68, 0x00, 0x01,
        ],
    )],
    data: &[],
};

/// Jane's F/A-18 Simulator's virtual cockpit (F1) on a PC without a
/// joystick, in version 1.01F: F18.ICD, which SafeDisc's loader F18.EXE
/// starts and whose code SafeDisc decrypts in memory, so the fix is of
/// [`Kind::Win32ProgramAfterDecrypt`].
///
/// The game keeps the joystick's state as a JOYINFOEX at 7F4D30, in its
/// .bss, whose POV is the dword at 7F4D58. Its joystick setup (004E0A00)
/// clears 7FB258 and asks joyGetPos for each of joyGetNumDevs' ids. Only
/// for the first one it finds does it set 7FB258 to 1 and fill 7F4D30
/// with centred values, the POV with FFFFh (JOY_POVCENTERED); each
/// frame's joyGetPosEx (004E1000) then copies the POV it reads there.
/// Without a joystick none of that runs, and 7F4D30 stays zero: a POV of
/// 0, the hat pushed forward. The test of a key or button for a game
/// action (004F1310) compares a binding of the hat (types 3 and 4,
/// through the jump table at 004F13E8) with that POV (004F1390), and the
/// default keymap, F18KEYS.INI, binds JOY1_HATUP=CAM_ROTATE_UP. So in
/// the virtual cockpit, whose camera the hat turns, the view turns up by
/// about 55 degrees a second from the moment it shows, until it looks up
/// through the canopy: the sky through the glass and the faint
/// reflection of the panels the game draws on it (#3672). The chase
/// view (F8), whose camera the hat turns too, shows only sky. Windows 98
/// SE with no joystick gives JOYERR_PARMS for joyGetPos at every id
/// (`fixtures/probe-joystick-none`), so a real PC without one does the
/// same.
///
/// The fix makes the hat's test fail while no joystick was found. The
/// 23 bytes at 004F1390 become:
///
/// ```text
/// xor eax,eax               ; not pressed
/// cmp [7FB258],eax          ; no joystick found?
/// je 004F13AB               ; then not pressed
/// cmp si,[7F4D58]           ; the binding's POV against the hat's
/// sete al
/// jmp 004F13AB              ; where the game's own code goes on
/// nop
/// ```
///
/// The game's code compared the binding's POV, a word, with the whole
/// dword at 7F4D58. Only the setup's FFFFh and joyGetPosEx's POV, which
/// is at most FFFFh, are stored there, so the word compare gives the
/// same result. Both paths leave the result in EAX for 004F13AB, as the
/// game's own code did; ECX and EDX, which it left with other values,
/// are written before they are read on each path from there. With a
/// joystick everything is as the game shipped it.
///
/// Offsets are RVAs: the program loads at 400000h. F18.ICD of 2490413
/// bytes, time stamp 224ECF48h, whose .text (RVA 1000h) SafeDisc
/// decrypts before it jumps to the program's entry point. The pieces are
/// all in .text, apart from SafeDisc's code and data.
const JANES_FA18_HAT_WITHOUT_JOYSTICK: CodePatch = CodePatch {
    checks: &[
        // The joystick setup, from its start to where it centres the POV
        // of the joystick it found: 7FB258 cleared, joyGetNumDevs,
        // joyGetPos for each id, 7FB258 set to 1, and the state at
        // [60BCFC] (7F4D30) centred.
        Bytes {
            at: 0xE0A00,
            bytes: &[
                0x83, 0xEC, 0x10, 0x53, 0x55, 0x56, 0x57, 0x33, 0xFF, 0x89, 0x3D, 0x58, 0xB2, 0x7F,
                0x00, 0x89, 0x3D, 0x54, 0xB2, 0x7F, 0x00, 0xFF, 0x15, 0x94, 0x84, 0x5F, 0x00, 0x8B,
                0xD8, 0x33, 0xF6, 0x3B, 0xDF, 0x0F, 0x8E, 0x16, 0x01, 0x00, 0x00, 0x8B, 0x2D, 0x9C,
                0x84, 0x5F, 0x00, 0x8D, 0x44, 0x24, 0x10, 0x50, 0x56, 0xFF, 0xD5, 0x85, 0xC0, 0x74,
                0x12, 0x46, 0x3B, 0xF3, 0x7C, 0xEF, 0xA1, 0x58, 0xB2, 0x7F, 0x00, 0x5F, 0x5E, 0x5D,
                0x5B, 0x83, 0xC4, 0x10, 0xC3, 0xA1, 0x54, 0xB2, 0x7F, 0x00, 0x68, 0x94, 0x01, 0x00,
                0x00, 0x03, 0xC6, 0x68, 0x98, 0xF8, 0x6F, 0x00, 0x50, 0xC7, 0x05, 0x58, 0xB2, 0x7F,
                0x00, 0x01, 0x00, 0x00, 0x00, 0xA3, 0x54, 0xB2, 0x7F, 0x00, 0xFF, 0x15, 0x98, 0x84,
                0x5F, 0x00, 0xA1, 0xFC, 0xBC, 0x60, 0x00, 0xB9, 0x00, 0x80, 0x00, 0x00, 0xBA, 0xFF,
                0xFF, 0x00, 0x00, 0x89, 0x48, 0x08, 0x89, 0x48, 0x0C, 0x89, 0x48, 0x10, 0x89, 0x48,
                0x14, 0x89, 0x48, 0x18, 0x89, 0x48, 0x1C, 0x89, 0x50, 0x28,
            ],
        },
        // The binding test, from its start to the hat's case: its checks
        // of the binding, the jump by type, and the keys' and the
        // buttons' cases.
        Bytes {
            at: 0xF1310,
            bytes: &[
                0xA1, 0xBC, 0x78, 0x83, 0x00, 0x83, 0xEC, 0x18, 0x85, 0xC0, 0x56, 0x57, 0x0F, 0x85,
                0xBB, 0x00, 0x00, 0x00, 0xA1, 0xC0, 0x0B, 0x61, 0x00, 0x85, 0xC0, 0x0F, 0x84, 0xAE,
                0x00, 0x00, 0x00, 0x8B, 0x74, 0x24, 0x24, 0x8B, 0x7C, 0x24, 0x26, 0x66, 0x85, 0xF6,
                0x75, 0x10, 0x66, 0x83, 0xFF, 0x03, 0x74, 0x0A, 0x66, 0x83, 0xFF, 0x04, 0x0F, 0x85,
                0x91, 0x00, 0x00, 0x00, 0x8B, 0xC7, 0x25, 0xFF, 0xFF, 0x00, 0x00, 0x83, 0xF8, 0x04,
                0x77, 0x4F, 0xFF, 0x24, 0x85, 0xE8, 0x13, 0x4F, 0x00, 0x8B, 0xC6, 0x25, 0xFF, 0xFF,
                0x00, 0x00, 0x50, 0xFF, 0x15, 0x08, 0x84, 0x5F, 0x00, 0x33, 0xC9, 0x66, 0x85, 0xC0,
                0x0F, 0x9C, 0xC1, 0x8B, 0xC1, 0xEB, 0x32, 0x8B, 0x0D, 0x50, 0x4D, 0x7F, 0x00, 0x8B,
                0xC6, 0x25, 0xFF, 0xFF, 0x00, 0x00, 0x23, 0xC1, 0xF7, 0xD8, 0x1B, 0xC0, 0xF7, 0xD8,
                0xEB, 0x1B,
            ],
        },
        // After the hat's case, to the end of the jump table: 004F13AB,
        // where the cases go on with the result in EAX, and the table,
        // whose types 3 and 4 go to 004F1390.
        Bytes {
            at: 0xF13A7,
            bytes: &[
                0x8B, 0x44, 0x24, 0x24, 0x8B, 0x4C, 0x24, 0x28, 0x66, 0x89, 0x74, 0x24, 0x08, 0x85,
                0xC0, 0x66, 0x89, 0x7C, 0x24, 0x0A, 0x89, 0x4C, 0x24, 0x0C, 0x74, 0x1C, 0x8D, 0x54,
                0x24, 0x08, 0x52, 0xE8, 0x35, 0x00, 0x00, 0x00, 0x83, 0xC4, 0x04, 0x85, 0xC0, 0x74,
                0x0B, 0x5F, 0xB8, 0x01, 0x00, 0x00, 0x00, 0x5E, 0x83, 0xC4, 0x18, 0xC3, 0x5F, 0x33,
                0xC0, 0x5E, 0x83, 0xC4, 0x18, 0xC3, 0x8D, 0x49, 0x00, 0x5F, 0x13, 0x4F, 0x00, 0x79,
                0x13, 0x4F, 0x00, 0x79, 0x13, 0x4F, 0x00, 0x90, 0x13, 0x4F, 0x00, 0x90, 0x13, 0x4F,
                0x00,
            ],
        },
    ],
    irq_handler: None,
    // mov ecx,[7F4D58] / mov edx,esi / and edx,0FFFFh / xor eax,eax /
    // cmp edx,ecx / sete al / jmp 004F13AB becomes the code above.
    patches: &[(
        Bytes {
            at: 0xF1390,
            bytes: &[
                0x8B, 0x0D, 0x58, 0x4D, 0x7F, 0x00, 0x8B, 0xD6, 0x81, 0xE2, 0xFF, 0xFF, 0x00, 0x00,
                0x33, 0xC0, 0x3B, 0xD1, 0x0F, 0x94, 0xC0, 0xEB, 0x04,
            ],
        },
        &[
            0x33, 0xC0, 0x39, 0x05, 0x58, 0xB2, 0x7F, 0x00, 0x74, 0x11, 0x66, 0x3B, 0x35, 0x58,
            0x4D, 0x7F, 0x00, 0x0F, 0x94, 0xC0, 0xEB, 0x05, 0x90,
        ],
    )],
    data: &[],
};

/// Jane's F-15's stick without a joystick. The game takes its stick from
/// a state of its own (00A21160, through the pointer at 00585D9C): the
/// axes, where 8000h is the middle, the hat, where FFFFh is centred, and
/// the buttons. The setup at 00410D50 asks joyGetPos for each of
/// joyGetNumDevs' ids and centres the state only where one answers.
/// Without a joystick the state stays zero: the stick held all the way
/// forward and to the left, and the hat pushed forward. The plane rolls
/// over by itself as soon as a flight starts, and only the autopilot
/// stops it (#5678). joyGetPosEx, which the game calls for each picture,
/// fails without a joystick and leaves the state alone. Windows 98 SE on
/// an emulated PC without a joystick shows the same: joyGetPos gives
/// JOYERR_PARMS for every id (`fixtures/probe-joystick-none`), the state
/// holds zeros in flight and the plane rolls over.
///
/// The hat doesn't turn the camera, as it does in F/A-18. The game's key
/// files bind JOY1_HATUP to VIEW_PILOT_FWD, the view ahead that F1 picks.
/// The test of the bindings (00410370) runs a command once when its hat
/// or button is pressed, and takes a binding without a modifier as let go
/// while Shift, Ctrl or Alt is down. So a hat stuck forward runs
/// VIEW_PILOT_FWD each time one of those keys comes up, and Shift+F8's
/// view, for one, goes back to the cockpit's.
///
/// The fix centres the state without a joystick too. The setup's two
/// ways out without one (joyGetNumDevs gives 0, and no id answers) go to
/// the padding after the function, at 00410E86:
///
/// ```text
/// mov esi,8000h             ; the middle, as the setup has it there
/// jmp 00410DBB              ; where it centres the state
/// ```
///
/// From there on it is the game's own code, which ends by returning
/// whether it found a joystick (005E17D8), still 0. The throttle and the
/// rudder stay the keys': the game takes them from the state only for a
/// joystick whose caps, which it asks for only with one, have a Z or R
/// axis. With a joystick the code runs as the game shipped it.
///
/// Offsets are RVAs: the program loads at 400000h. F15.EXE of 2011136
/// bytes, time stamp 36559CA8h, as Jane's patch 1.17F leaves it.
const JANES_F15_STICK_WITHOUT_JOYSTICK: CodePatch = CodePatch {
    checks: &[
        // The setup, from its start: no joystick yet (5E17D8), and
        // joyGetNumDevs.
        Bytes {
            at: 0x1_0D50,
            bytes: &[
                0x83, 0xEC, 0x10, 0x53, 0x56, 0x57, 0x33, 0xFF, 0x89, 0x3D, 0xD8, 0x17, 0x5E, 0x00,
                0x89, 0x3D, 0xD4, 0x17, 0x5E, 0x00, 0xFF, 0x15, 0xF8, 0x77, 0xC5, 0x00, 0x8B, 0xF0,
                0x85, 0xF6,
            ],
        },
        // joyGetPos for each id.
        Bytes {
            at: 0x1_0D74,
            bytes: &[
                0x8B, 0x1D, 0xFC, 0x77, 0xC5, 0x00, 0x8D, 0x44, 0x24, 0x0C, 0x50, 0x57, 0xFF, 0xD3,
                0x85, 0xC0, 0x74, 0x0A, 0x47, 0x3B, 0xFE, 0x7C, 0xEF,
            ],
        },
        // A joystick: its caps, then the state centred from 00410DBB on,
        // the deadzones, and the end.
        Bytes {
            at: 0x1_0D90,
            bytes: &[
                0x68, 0x94, 0x01, 0x00, 0x00, 0x01, 0x3D, 0xD4, 0x17, 0x5E, 0x00, 0x68, 0x48, 0x63,
                0x9B, 0x00, 0xA1, 0xD4, 0x17, 0x5E, 0x00, 0x50, 0xBE, 0x00, 0x80, 0x00, 0x00, 0xC7,
                0x05, 0xD8, 0x17, 0x5E, 0x00, 0x01, 0x00, 0x00, 0x00, 0xFF, 0x15, 0x00, 0x78, 0xC5,
                0x00, 0x8B, 0x15, 0x9C, 0x5D, 0x58, 0x00, 0xB8, 0xFF, 0xFF, 0x00, 0x00, 0x89, 0x72,
                0x08, 0x33, 0xC9, 0x89, 0x72, 0x0C, 0x89, 0x72, 0x10, 0x89, 0x72, 0x14, 0x89, 0x72,
                0x18, 0x89, 0x72, 0x1C, 0x89, 0x42, 0x28, 0x89, 0x4A, 0x20, 0x89, 0x4A, 0x24, 0x89,
                0x35, 0xE8, 0x17, 0x5E, 0x00, 0x89, 0x35, 0xEC, 0x17, 0x5E, 0x00, 0x89, 0x35, 0xF0,
                0x17, 0x5E, 0x00, 0x89, 0x35, 0xF4, 0x17, 0x5E, 0x00, 0x89, 0x35, 0xF8, 0x17, 0x5E,
                0x00, 0x89, 0x35, 0xFC, 0x17, 0x5E, 0x00, 0xA3, 0x08, 0x18, 0x5E, 0x00, 0x89, 0x0D,
                0x00, 0x18, 0x5E, 0x00, 0x89, 0x0D, 0x04, 0x18, 0x5E, 0x00, 0x89, 0x35, 0xA8, 0x17,
                0x5E, 0x00, 0x89, 0x35, 0xAC, 0x17, 0x5E, 0x00, 0x89, 0x35, 0xB0, 0x17, 0x5E, 0x00,
                0x89, 0x35, 0xB4, 0x17, 0x5E, 0x00, 0x89, 0x35, 0xB8, 0x17, 0x5E, 0x00, 0x89, 0x35,
                0xBC, 0x17, 0x5E, 0x00, 0xA3, 0xC8, 0x17, 0x5E, 0x00, 0x33, 0xC0, 0x89, 0x0D, 0xC0,
                0x17, 0x5E, 0x00, 0xA0, 0x29, 0x64, 0x9A, 0x00, 0x89, 0x0D, 0xC4, 0x17, 0x5E, 0x00,
                0xC1, 0xE0, 0x07, 0xA3, 0x18, 0x18, 0x5E, 0x00, 0x33, 0xC0, 0xA0, 0x38, 0x64, 0x9A,
                0x00, 0xC1, 0xE0, 0x07, 0xA3, 0x14, 0x18, 0x5E, 0x00, 0x33, 0xC0, 0xA0, 0x47, 0x64,
                0x9A, 0x00, 0xC1, 0xE0, 0x07, 0xA3, 0x1C, 0x18, 0x5E, 0x00, 0xA1, 0xD8, 0x17, 0x5E,
                0x00, 0x5F, 0x5E, 0x5B, 0x83, 0xC4, 0x10, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // No joystick ids: jle 00410E7A becomes jle 00410E86.
        (
            Bytes {
                at: 0x1_0D6E,
                bytes: &[0x0F, 0x8E, 0x06, 0x01, 0x00, 0x00],
            },
            &[0x0F, 0x8E, 0x12, 0x01, 0x00, 0x00],
        ),
        // No id answered: jmp 00410E7A becomes jmp 00410E86.
        (
            Bytes {
                at: 0x1_0D8B,
                bytes: &[0xE9, 0xEA, 0x00, 0x00, 0x00],
            },
            &[0xE9, 0xF6, 0x00, 0x00, 0x00],
        ),
        // The padding.
        (
            Bytes {
                at: 0x1_0E86,
                bytes: &[0xCC; 10],
            },
            &[0xBE, 0x00, 0x80, 0x00, 0x00, 0xE9, 0x2B, 0xFF, 0xFF, 0xFF],
        ),
    ],
    data: &[],
};

/// MechWarrior 4: Vengeance's MechLab view that the campaign map's LOAD
/// button leaves open, with Patch 3 (version 1.30.4.1908): MW4.ICD, which
/// SafeDisc's loader MW4.EXE starts and whose code SafeDisc decrypts in
/// memory, so the fix is of [`Kind::Win32ProgramAfterDecrypt`].
///
/// The menus are scripts that call the program by number (00578510). On
/// the campaign map the MECHLAB button's script makes call 12 (00579BE0),
/// which opens the MechLab's 3D view: its object goes to 83CCE8 and the
/// function that draws each frame, at 792614, becomes the MechLab's
/// (00650140). The LOAD button's script makes the same call, and no
/// script on the way back from the list of saved games makes call 3
/// (00579C80), which closes the view. A campaign mission's start closes it
/// (0057DCAD), Instant Action's doesn't: the mission runs, the MechLab's
/// function still draws, and it has no scene, so it neither draws nor
/// clears anything. The picture of the loading screen stays for good.
/// Every step is the scripts' and the program's own.
///
/// The campaign map's script makes call 8 as the map opens, also when it
/// opens again after the list of saved games. The fix closes a view that
/// is still open there. The MechLab is a screen of its own, and its view
/// opens on the way from the map to it, after call 8. The 14 bytes of
/// call 8 at 00578568 become:
///
/// ```text
/// call 00579C80             ; close the view, if one is open
/// call 00579D35             ; mov ecx,[81A328] / jmp 00579A70
/// ret 0Ch
/// nop
/// ```
///
/// 00579D35 holds the 11 bytes of padding after 00579C80. 00579C80 returns
/// at once while 83CCE8 is 0; it doesn't read ECX, and keeps EBX, ESI, EDI
/// and EBP. 00579A70, which the game's own code called here, gets the same
/// ECX as before.
///
/// Offsets are RVAs: the program loads at 400000h. MW4.ICD of 3698804
/// bytes, time stamp 3CD594A8h, whose .text (RVA 1000h) SafeDisc decrypts
/// before it jumps to the program's entry point. The pieces are all in
/// .text, apart from SafeDisc's code and data.
const MW4_MECHLAB_AFTER_LOAD: CodePatch = CodePatch {
    checks: &[
        // The start of what call 8 does.
        Bytes {
            at: 0x179A70,
            bytes: &[0x56, 0x8B, 0xF1, 0xE8, 0x28, 0x44, 0x00, 0x00],
        },
        // All of the function that closes the view.
        Bytes {
            at: 0x179C80,
            bytes: &[
                0xA1, 0xE8, 0xCC, 0x83, 0x00, 0x85, 0xC0, 0x0F, 0x84, 0xA2, 0x00, 0x00, 0x00, 0xA1,
                0x0C, 0x7C, 0x81, 0x00, 0x8B, 0x00, 0x56, 0x33, 0x05, 0x08, 0x7C, 0x81, 0x00, 0x8B,
                0x48, 0x14, 0x81, 0xF1, 0x31, 0x95, 0x73, 0x85, 0x74, 0x2C, 0x8B, 0x50, 0x0C, 0x81,
                0xF2, 0x31, 0x95, 0x73, 0x85, 0x8A, 0x4A, 0x17, 0x84, 0xC9, 0x75, 0x1C, 0x8B, 0x40,
                0x14, 0x35, 0x31, 0x95, 0x73, 0x85, 0x74, 0x08, 0x8B, 0x10, 0x6A, 0x01, 0x8B, 0xC8,
                0xFF, 0x12, 0x6A, 0x05, 0xE8, 0x41, 0x3F, 0xFB, 0xFF, 0x83, 0xC4, 0x04, 0xA1, 0x0C,
                0x7C, 0x81, 0x00, 0x8B, 0x08, 0x33, 0x0D, 0x08, 0x7C, 0x81, 0x00, 0x8B, 0x51, 0x0C,
                0x81, 0xF2, 0x31, 0x95, 0x73, 0x85, 0x8A, 0x42, 0x17, 0x84, 0xC0, 0x74, 0x0B, 0x8B,
                0x0D, 0x58, 0x81, 0x81, 0x00, 0xE8, 0x76, 0x9B, 0xFB, 0xFF, 0x8B, 0x35, 0xE8, 0xCC,
                0x83, 0x00, 0x85, 0xF6, 0x74, 0x10, 0x8B, 0xCE, 0xE8, 0x95, 0x33, 0x0D, 0x00, 0x56,
                0xE8, 0x6F, 0x35, 0xEF, 0xFF, 0x83, 0xC4, 0x04, 0xC7, 0x05, 0xE8, 0xCC, 0x83, 0x00,
                0x00, 0x00, 0x00, 0x00, 0xC7, 0x05, 0x14, 0x26, 0x79, 0x00, 0x10, 0x4E, 0x59, 0x00,
                0xB8, 0x01, 0x00, 0x00, 0x00, 0x5E, 0xC3, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov ecx,[81A328] / call 00579A70 / ret 0Ch
        (
            Bytes {
                at: 0x178568,
                bytes: &[
                    0x8B, 0x0D, 0x28, 0xA3, 0x81, 0x00, 0xE8, 0xFD, 0x14, 0x00, 0x00, 0xC2, 0x0C,
                    0x00,
                ],
            },
            &[
                0xE8, 0x13, 0x17, 0x00, 0x00, 0xE8, 0xC3, 0x17, 0x00, 0x00, 0xC2, 0x0C, 0x00, 0x90,
            ],
        ),
        // Padding.
        (
            Bytes {
                at: 0x179D35,
                bytes: &[0x90; 11],
            },
            &[
                0x8B, 0x0D, 0x28, 0xA3, 0x81, 0x00, 0xE9, 0x30, 0xFD, 0xFF, 0xFF,
            ],
        ),
    ],
    data: &[],
};

/// MechCommander 2's flags for a card that isn't in its list, in
/// MC2REL.EXE (version 00,1,6,2522).
///
/// VIDCARD.CSV lists the cards that the game's makers knew, up to the
/// GeForce 3, with flags for what each can't do. The game reads it into a
/// table of 24h bytes a card (its address at 76191C, the flags at +20h), and
/// keeps the card's place in the table at +BCCh of what it knows of the
/// card: -1 when no line has the card's vendor and device IDs. As it sets
/// up a full-screen mode (00599A00) it takes the flags from that place
/// without a look at the -1, so from the four bytes in front of the table,
/// which it has from malloc. On Windows 98 SE those are the heap's header of
/// the block, its size, A0001A14h or A0001A16h for the list on the disc
/// (`fixtures/probe-malloc-header`), and 800h in them is the flag
/// LowEndCard, for which the game drops the Direct3D device and draws
/// everything itself, the mission without its panels among it.
///
/// With the fix a card at -1 has no flags, as where the game first looks at
/// the card (005B5159), and as a card has whose line says None. The flags
/// of a card in the list stay what they are.
///
/// One read at -1 stays: with the switch `/gosconfig "A B"` on its command
/// line, which clears the bits A of a card's flags and sets the bits B
/// (the numbers count only in quotes), the game takes them in code of its
/// own (00599A75), which the fix doesn't patch.
const MC2_UNLISTED_CARD: CodePatch = CodePatch {
    checks: &[
        // Before the list is searched for the card: its place is -1,
        // and its name from the list none.
        Bytes {
            at: 0x1B4979,
            bytes: &[
                0xB8, 0x14, 0xC5, 0x75, 0x00, 0x89, 0x44, 0x24, 0x14, 0xC7, 0x00, 0xFF, 0xFF, 0xFF,
                0xFF, 0x89, 0x78, 0x0C,
            ],
        },
        // After the flags are read: a card of one vendor and device ID
        // that loses one flag, and at 00599AE9 the flags of a
        // windowed mode, xor eax,eax / mov [761828],eax.
        Bytes {
            at: 0x199AD1,
            bytes: &[
                0x75, 0x1D, 0x81, 0x79, 0x04, 0x42, 0x47, 0x00, 0x00, 0x75, 0x14, 0x38, 0x1D, 0x64,
                0x56, 0x77, 0x00, 0x74, 0x0C, 0x83, 0xE0, 0xBF, 0xEB, 0x02, 0x33, 0xC0, 0xA3, 0x28,
                0x18, 0x76, 0x00,
            ],
        },
        // The end of gos_GetMachineInformation: inc eax between
        // the pops, and ret 14h.
        Bytes {
            at: 0x1956F9,
            bytes: &[0x5F, 0x5E, 0x5B, 0x40, 0x8B, 0xE5, 0x5D, 0xC2, 0x14, 0x00],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov eax,[ecx+0BCCh] / mov edi,[76191C] / lea eax,[eax+eax*8]
        // / mov eax,[edi+eax*4+20h] / mov [761828],eax /
        // mov ecx,[ecx+0BCCh] / lea ecx,[ecx+ecx*8] /
        // mov esi,[edi+ecx*4] / cmp esi,1002h / lea ecx,[edi+ecx*4]
        // becomes
        // mov ecx,[ecx+0BCCh] / mov edi,[76191C] / test ecx,ecx /
        // js 00599AE9 / lea ecx,[ecx+ecx*8] / lea ecx,[edi+ecx*4] /
        // mov eax,[ecx+20h] / mov [761828],eax / mov esi,[ecx] /
        // cmp esi,1002h.
        (
            Bytes {
                at: 0x199AA4,
                bytes: &[
                    0x8B, 0x81, 0xCC, 0x0B, 0x00, 0x00, 0x8B, 0x3D, 0x1C, 0x19, 0x76, 0x00, 0x8D,
                    0x04, 0xC0, 0x8B, 0x44, 0x87, 0x20, 0xA3, 0x28, 0x18, 0x76, 0x00, 0x8B, 0x89,
                    0xCC, 0x0B, 0x00, 0x00, 0x8D, 0x0C, 0xC9, 0x8B, 0x34, 0x8F, 0x81, 0xFE, 0x02,
                    0x10, 0x00, 0x00, 0x8D, 0x0C, 0x8F,
                ],
            },
            &[
                0x8B, 0x89, 0xCC, 0x0B, 0x00, 0x00, 0x8B, 0x3D, 0x1C, 0x19, 0x76, 0x00, 0x85, 0xC9,
                0x78, 0x35, 0x8D, 0x0C, 0xC9, 0x8D, 0x0C, 0x8F, 0x8B, 0x41, 0x20, 0xA3, 0x28, 0x18,
                0x76, 0x00, 0x8B, 0x31, 0x81, 0xFE, 0x02, 0x10, 0x00, 0x00, 0x90, 0x90, 0x90, 0x90,
                0x90, 0x90, 0x90,
            ],
        ),
        // gos_GetMachineInformation, which says 2 for a card with the
        // flag RenderEqualZ (100h) and 1 for one without:
        // mov edx,[edx+75C514] / mov ecx,[76191C] /
        // lea eax,[edx+edx*8] / mov edx,[ecx+eax*4+20h] / test dh,1 /
        // mov eax,0 / setne al
        // becomes
        // mov edx,[edx+75C514] / xor eax,eax / inc edx / je 005956F9 /
        // lea edx,[edx+edx*8] / mov ecx,[76191C] /
        // test byte [ecx+edx*4-3],1 / setne al.
        (
            Bytes {
                at: 0x1956DB,
                bytes: &[
                    0x8B, 0x92, 0x14, 0xC5, 0x75, 0x00, 0x8B, 0x0D, 0x1C, 0x19, 0x76, 0x00, 0x8D,
                    0x04, 0xD2, 0x8B, 0x54, 0x81, 0x20, 0xF6, 0xC6, 0x01, 0xB8, 0x00, 0x00, 0x00,
                    0x00, 0x0F, 0x95, 0xC0,
                ],
            },
            &[
                0x8B, 0x92, 0x14, 0xC5, 0x75, 0x00, 0x31, 0xC0, 0x42, 0x74, 0x13, 0x8D, 0x14, 0xD2,
                0x8B, 0x0D, 0x1C, 0x19, 0x76, 0x00, 0xF6, 0x44, 0x91, 0xFD, 0x01, 0x0F, 0x95, 0xC0,
                0x90, 0x90,
            ],
        ),
    ],
    data: &[],
};

/// One of the seven calls of Rebel Assault II's launcher that set or clear
/// a bit of the Gravis UltraSound's mix control register (base + 0), at
/// `at` in the file: xor eax,eax / push `bit` / mov al,[port] / push eax /
/// call. The patch makes it push `bit` / movzx eax,word [port], with the
/// port's address where it was, which DOS/4GW's fixup rewrites as it
/// loads. The checks are the address as the file has it, before the
/// fixup, and the push eax / call that follow.
macro_rules! rebel2_gus_call {
    ($at:expr, $bit:expr) => {
        (
            Bytes {
                at: $at,
                bytes: &[0x31, 0xC0, 0x6A, $bit, 0xA0],
            },
            &[0x6A, $bit, 0x0F, 0xB7, 0x05],
        )
    };
}

/// The two helpers the calls go to, at `at` in the file: push ebx / push
/// ebp / mov ebp,esp / xor ebx,ebx / mov bl,[ebp+0Ch], the port, then
/// mov edx,ebx / in al,dx, the change of the bits, and out dx,al. The
/// patch reads the port as a word (movzx ebx,word [ebp+0Ch] / nop).
macro_rules! rebel2_gus_helper {
    ($at:expr) => {
        (
            Bytes {
                at: $at + 4,
                bytes: &[0x31, 0xDB, 0x8A, 0x5D, 0x0C],
            },
            &[0x0F, 0xB7, 0x5D, 0x0C, 0x90],
        )
    };
}

/// Orpheo's Curse expects 1024-byte scanlines in banked VESA mode 101h.
/// When it reads a nonzero CRTC Offset, it writes the new pitch to that
/// register. The Voodoo3's VESA scanout uses the video processor's stride
/// instead, so it displays the 1024-byte rows at the original 640-byte
/// pitch. Take the game's existing VBE 4F06h fallback for every CRTC
/// Offset. DOS/4GW reads this code from AFRAID.EXE on the English v1.0 CD.
const ORPHEO_VESA_PITCH: CodePatch = CodePatch {
    checks: &[
        // Read CRTC 13h and put its value in ECX before JECXZ.
        Bytes {
            at: 0x68A10,
            bytes: &[0xEE, 0x66, 0xBA, 0xD5, 0x03, 0xEC, 0x0F, 0xB6, 0xC8],
        },
        // The fallback sets AX=4F06h, BX=0 and CX=1024 for INT 10h.
        Bytes {
            at: 0x68A42,
            bytes: &[
                0x66, 0xC7, 0x05, 0x94, 0x52, 0x00, 0x00, 0x06, 0x4F, 0x66, 0xC7, 0x05, 0x96, 0x52,
                0x00, 0x00, 0x00, 0x00, 0x66, 0xC7, 0x05, 0x98, 0x52, 0x00, 0x00, 0x00, 0x04,
            ],
        },
    ],
    irq_handler: None,
    patches: &[(
        Bytes {
            at: 0x68A19,
            bytes: &[0xE3, 0x27],
        },
        &[0xEB, 0x27],
    )],
    data: &[],
};

/// The Gravis UltraSound setup of Rebel Assault II's launcher
/// (LAUNCH\RA2.EXE on the first disc, which REBEL2.EXE starts; a DOS/4GW
/// program). Addresses are in the file. The launcher keeps the card's
/// base port as a word (object 3, 31B3Ch) and reads it as a word for the
/// register select at base + 103h, but its seven calls of the helpers
/// that set or clear bits of the mix control register at base + 0 pass
/// only its low byte, and the helpers (4E9C0h sets bits, 4E9E0h clears
/// them) read their port argument as a byte. With the card at 240h, they
/// read and rewrite port 40h, the 8254's channel 0 counter, instead of
/// 240h: each reads a byte of the running count, ORs in or clears a bit
/// (1, 4, 2) and writes it back. The counter is in mode 3 with LSB then
/// MSB (control word 36h), so the bytes pair up as counts made of
/// whatever the counter held, down to 0Ah, and the timer interrupt comes
/// at up to 119 kHz. The launcher's IRQ 0 handler runs STI before its
/// re-entry check, nests into itself until its stack overwrites the far
/// pointer of the handler it chains to, and the next call through that
/// pointer faults: the launcher exits to DOS with code D1 (#3591). A real
/// 8254 takes these writes as rust-dos does (Intel 8254 data sheet,
/// 231164: reads and writes of a counter interleave, each with its own
/// byte order, an unlatched read gives the live count, and a count
/// written in mode 3 loads at the end of the half-cycle), so a real PC
/// with a Gravis UltraSound at 240h gets the same counts.
///
/// The patch passes the whole port to the helpers and has them read it
/// as a word, so they reach the mix control register. The seven are all
/// the file's direct calls of the helpers, and each loads the port the
/// same way. For the US rerelease of January 1996:
/// RA2.EXE of 657721 bytes, SHA-256
/// 3857f4fb616eed9b7c19804594bad856afcca0b0a0f82352632b0a0b11e89249.
const REBEL2_GUS_PORT: CodePatch = CodePatch {
    checks: &[
        // The port's address (31B3Ch in object 3, before the fixup) /
        // push eax / call, after each call's patch.
        Bytes {
            at: 0x4E61A,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E62C,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E63E,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E785,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E8A5,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E8B7,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        Bytes {
            at: 0x4E8C9,
            bytes: &[0x3C, 0x1B, 0x03, 0x00, 0x50, 0xE8],
        },
        // The helpers around their patches: push ebx / push ebp /
        // mov ebp,esp, then mov edx,ebx / sub eax,eax / in al,dx / or
        // al,[ebp+10h] (the first) or mov ah,[ebp+10h] / not ah / and
        // al,ah (the second) / out dx,al / pop ebp / pop ebx / ret.
        Bytes {
            at: 0x4E9C0,
            bytes: &[0x53, 0x55, 0x89, 0xE5],
        },
        Bytes {
            at: 0x4E9C9,
            bytes: &[
                0x89, 0xDA, 0x29, 0xC0, 0xEC, 0x0A, 0x45, 0x10, 0xEE, 0x5D, 0x5B, 0xC3,
            ],
        },
        Bytes {
            at: 0x4E9E0,
            bytes: &[0x53, 0x55, 0x89, 0xE5],
        },
        Bytes {
            at: 0x4E9E9,
            bytes: &[
                0x89, 0xDA, 0x29, 0xC0, 0xEC, 0x8A, 0x65, 0x10, 0xF6, 0xD4, 0x20, 0xE0, 0xEE, 0x5D,
                0x5B, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        rebel2_gus_call!(0x4E615, 0x01),
        rebel2_gus_call!(0x4E627, 0x04),
        rebel2_gus_call!(0x4E639, 0x02),
        rebel2_gus_call!(0x4E780, 0x02),
        rebel2_gus_call!(0x4E8A0, 0x01),
        rebel2_gus_call!(0x4E8B2, 0x04),
        rebel2_gus_call!(0x4E8C4, 0x02),
        rebel2_gus_helper!(0x4E9C0),
        rebel2_gus_helper!(0x4E9E0),
    ],
    data: &[],
};

/// What the player sees: the CD edition's intro (the title, the story
/// screens with the crew's portraits) was drawn twice, in 320x200 and in
/// 640x400 Super VGA. Without the fix it always plays the 320x200
/// version, blocky and with blurred small print, though the video card
/// has the 640x400 mode; with it, the sharp 640x400 one, without the
/// VESA driver the CD has for cards whose BIOS lacks VESA. The game
/// after the intro is 320x200 either way.
///
/// The VESA check of Whale's Voyage's CD intro (INTRO.EXE in \WV, which
/// WV.EXE starts). Addresses here are offsets in its code segment, which
/// starts 10h bytes into the file's load module, at 210h in the file; the
/// pieces below are at offsets in the file. The routine at 1CCBh asks
/// INT 10h AX=4F00h for the VbeInfoBlock into 1BA8h, and if that says
/// "VESA", AX=4F01h for the ModeInfoBlock of mode 100h (640x400 in 256
/// colours) into 1CA8h. Only 35 bytes are free there: the routine itself
/// starts at 1CCBh, and the 4F01h call returns to 1D04h. A VBE 1.1 or
/// later BIOS writes all 256 bytes of the block, zeros after the fields
/// it defines (`interrupts::vbe`'s `mode_info`): the block's fields from
/// 23h on land on the routine's first bytes, and zeros on the rest of
/// the intro's code up to 1DA7h, 1D04h among it. The intro then runs
/// the zeros, reaches code that finds its SVGA flag (1BA3h) unset and
/// plays in 320x200. A real PC with VBE in its video BIOS does the same.
///
/// The patch gives 4F01h the 4F00h buffer at 1BA8h instead, 256 bytes
/// up to 1CA7h. The intro is done with the VbeInfoBlock by then: it
/// reads only its signature, before the 4F01h call, and nothing else of
/// its code reads or writes 1BA8h-1CA7h, which 4F00h fills with 256
/// bytes anyway (the file has zeros there, not the "VBE2" that would
/// ask for 512). Of the ModeInfoBlock it reads only WinGranularity (at
/// 4), which the patch reads from 1BACh instead of 1CACh. Its own
/// variables at 1CC5h and 1CC9h, inside the old buffer, are left alone.
/// For the 1993 CD release: INTRO.EXE of 10446 bytes, SHA-256
/// 95a687dc9105903a96d430524963467e339efcefc20ccf78077ce8da18795d5c.
const WHALES_VOYAGE_VESA_INTRO: CodePatch = CodePatch {
    checks: &[
        // mov byte cs:[1BA3h],0 / 4F00h into ES:1BA8h / the "VESA"
        // checks / mov ax,4F01h / mov bx,cs / mov es,bx.
        Bytes {
            at: 0x1EDB,
            bytes: &[
                0x2E, 0xC6, 0x06, 0xA3, 0x1B, 0x00, 0xB8, 0x00, 0x4F, 0x8C, 0xCB, 0x8E, 0xC3, 0xBF,
                0xA8, 0x1B, 0xCD, 0x10, 0x2E, 0x81, 0x3E, 0xA8, 0x1B, 0x56, 0x45, 0x75, 0x56, 0x90,
                0x90, 0x2E, 0x81, 0x3E, 0xAA, 0x1B, 0x53, 0x41, 0x75, 0x4B, 0x90, 0x90, 0xB8, 0x01,
                0x4F, 0x8C, 0xCB, 0x8E, 0xC3,
            ],
        },
        // mov cx,cs:[1BA4h] / int 10h / xor eax,eax.
        Bytes {
            at: 0x1F0D,
            bytes: &[0x2E, 0x8B, 0x0E, 0xA4, 0x1B, 0xCD, 0x10, 0x66, 0x33, 0xC0],
        },
        // The rest: the granularity in bytes to 1CC5h, the mode sets
        // (4F02h with 1BA4h, then 1BA6h), the flag, ret.
        Bytes {
            at: 0x1F1B,
            bytes: &[
                0x66, 0xC1, 0xE0, 0x0A, 0x66, 0x2E, 0xA3, 0xC5, 0x1C, 0xB8, 0x02, 0x4F, 0x2E, 0x8B,
                0x1E, 0xA4, 0x1B, 0xCD, 0x10, 0x80, 0xFC, 0x00, 0x74, 0x13, 0x90, 0x90, 0xB8, 0x02,
                0x4F, 0x2E, 0x8B, 0x1E, 0xA6, 0x1B, 0xCD, 0x10, 0x80, 0xFC, 0x00, 0x75, 0x08, 0x90,
                0x90, 0x2E, 0xC6, 0x06, 0xA3, 0x1B, 0xFF, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov di,1CA8h becomes mov di,1BA8h.
        (
            Bytes {
                at: 0x1F0A,
                bytes: &[0xBF, 0xA8, 0x1C],
            },
            &[0xBF, 0xA8, 0x1B],
        ),
        // mov ax,cs:[1CACh] becomes mov ax,cs:[1BACh].
        (
            Bytes {
                at: 0x1F17,
                bytes: &[0x2E, 0xA1, 0xAC, 0x1C],
            },
            &[0x2E, 0xA1, 0xAC, 0x1B],
        ),
    ],
    data: &[],
};

/// Jungle Jack's FM music driver, SOUND\SBLASTER.MDI of the Miles Sound
/// System (15118 bytes, MD5 20fc92cf9e0d0d8e2447cd30252faee4), by offset
/// in its code segment, where the game's DOS/4GW loader puts the file
/// as it is, in conventional memory. Its routine that writes an OPL
/// register reads the status port 6 times after the index and 42 times
/// after the value, the waits an OPL2 needs. At an ISA bus's
/// microsecond a read, a chord's writes keep the timer interrupt busy
/// for 1 to 3.6 ms, and the game, which polls 3DAh for the vertical
/// retrace's 64 microseconds, misses the retrace whenever they cover it
/// and shows a frame twice: a stutter in the scrolling a few times a
/// second, in DOSBox too, and by the same timing on a real PC (#3115).
/// rust-dos's OPL takes a write at once, so the fix takes both waits
/// out. Each write keeps its register and value, but with less time in
/// the interrupt the game's own loop can change songs a few milliseconds
/// apart from the shipped driver's. The driver's search for the chip
/// reads the status through another routine, which stays as it is. The
/// checks are the driver's, not the game's: another game that loads this
/// build of the driver loses the same waits.
const JUNGLE_JACK_OPL_DELAY: CodePatch = CodePatch {
    checks: &[
        // mov dx,[0CF9h] (the OPL's port) / mov al,bl / out dx,al: the
        // index.
        Bytes {
            at: 0x2855,
            bytes: &[0x8B, 0x16, 0xF9, 0x0C, 0x8A, 0xC3, 0xEE],
        },
        // mov al,cl / inc dx / out dx,al / dec dx: the value.
        Bytes {
            at: 0x2863,
            bytes: &[0x8A, 0xC1, 0x42, 0xEE, 0x4A],
        },
        // ret.
        Bytes {
            at: 0x286F,
            bytes: &[0xC3],
        },
    ],
    irq_handler: None,
    // mov ah,n / in al,dx / dec ah / jne -5: each wait goes, for nops.
    patches: &[
        (
            Bytes {
                at: 0x285C,
                bytes: &[0xB4, 0x06, 0xEC, 0xFE, 0xCC, 0x75, 0xFB],
            },
            &[0x90; 7],
        ),
        (
            Bytes {
                at: 0x2868,
                bytes: &[0xB4, 0x2A, 0xEC, 0xFE, 0xCC, 0x75, 0xFB],
            },
            &[0x90; 7],
        ),
    ],
    data: &[],
};

/// Fur Fighters' effects, in FURFIGHTERS.EXE. The game keeps its live
/// effects (the front end's sparkles among them) on a list of 84h-byte
/// nodes, in an array that it takes from its own memory pool when a screen
/// starts (564340). A new screen first sets the pool back to an earlier
/// mark (53EF49), which frees everything taken since, the array included.
/// Quitting a level empties the effect list first (449748, through
/// 564630), but going from the front end to a level doesn't: the
/// character select's effect is still on the list when the level's load
/// sets the pool back, and the load then copies a sound bank over the old
/// array. The next walk of the list (564706) reads the bank as nodes and
/// faults, and the game's exception filter quits to the desktop. Windows
/// 98 SE in 86Box, with a Sound Blaster 16, does the same at four level
/// starts of four; without a sound card the bank isn't loaded and the
/// level starts.
///
/// The fix empties the list in the pool's reset itself, through the
/// game's own call that does it (564630), which removes each node with
/// its own clean-up (the node's function at +68h) while its memory is
/// still the game's. The reset's frame is dropped to make room: its two
/// calls stay, the second as a jump, whose return goes to the caller as
/// the reset's did. Where the game emptied the list itself the list is
/// already empty, and the call does nothing.
///
/// Offsets are RVAs: the program loads at 400000h. Version 1.2, the one
/// on the CD and in Acclaim's patch FFPCPatch_12.exe: FURFIGHTERS.EXE of
/// 1810432 bytes, SHA-256
/// 1d7c1102c98c4d01f90435fe67f2ff911617091cb7e0e1cf5e6571980a6ab8c8.
const FUR_FIGHTERS_LEVEL_EFFECTS: CodePatch = CodePatch {
    checks: &[
        // The call that empties the list (564630): while the head
        // (62296Ch) isn't 0, remove it with 564595 and go on to its next.
        Bytes {
            at: 0x164630,
            bytes: &[
                0x55, 0x8B, 0xEC, 0x83, 0xEC, 0x08, 0xA1, 0x6C, 0x29, 0x62, 0x00, 0x89, 0x45, 0xFC,
                0x83, 0x7D, 0xFC, 0x00, 0x74, 0x1D, 0x8B, 0x4D, 0xFC, 0x8B, 0x51, 0x7C, 0x89, 0x55,
                0xF8, 0x8B, 0x45, 0xFC, 0x50, 0xE8, 0x3F, 0xFF, 0xFF, 0xFF, 0x83, 0xC4, 0x04, 0x8B,
                0x4D, 0xF8, 0x89, 0x4D, 0xFC, 0xEB, 0xDD, 0x8B, 0xE5, 0x5D, 0xC3,
            ],
        },
    ],
    irq_handler: None,
    patches: &[
        // The pool's reset: push ebp / mov ebp,esp / call 56279F /
        // call 562836 / pop ebp / ret becomes call 564630 / call 56279F /
        // jmp 562836.
        (
            Bytes {
                at: 0x13EF49,
                bytes: &[
                    0x55, 0x8B, 0xEC, 0xE8, 0x4E, 0x38, 0x02, 0x00, 0xE8, 0xE0, 0x38, 0x02, 0x00,
                    0x5D, 0xC3,
                ],
            },
            &[
                0xE8, 0xE2, 0x56, 0x02, 0x00, 0xE8, 0x4C, 0x38, 0x02, 0x00, 0xE9, 0xDE, 0x38, 0x02,
                0x00,
            ],
        ),
    ],
    data: &[],
};

/// Jane's Attack Squadron's campaign saves, in JAS.exe. The game's parser
/// keeps a table of the names it has read, and what it reads later refers
/// to them: a campaign's start mission names a side and a mission. Loading
/// a saved campaign reads the campaign's own files, then the save's `logs`
/// part, resolves the names in it and empties the table (5CCFE5h), and only
/// then reads the save's `startmission` part, whose two names are no longer
/// there. Both become the parser's placeholder for a name it didn't find.
/// While no mission of the campaign has been flown, the game takes the next
/// mission from that part: the briefing of a campaign saved before its
/// first mission is blank after a load, and Fly reads the placeholder as a
/// mission and ends with a page fault at 48E1FDh. Windows 98 SE in 86Box
/// does the same, with the same fault (`fixtures/attack-squadron`).
///
/// The fix takes the first emptying out. The names stay for the
/// `startmission` part, and the game empties the table right after it has
/// resolved that part, as it did. The game writes both parts into every
/// campaign save, so the table never stays filled.
///
/// A save made at the blank briefing stays broken: the game writes the
/// placeholder's own text, `Name not found!`, as its side and its mission,
/// so the save no longer says which ones they were.
///
/// Offsets are RVAs: the program loads at 400000h. Version 1.01b, from
/// Xicat's patch jaspatch101b.exe, the last one: JAS.exe of 4939776 bytes,
/// SHA-256
/// 9672044e7ebbfe9719d202c513b586be02332a71b202b94762ecd9a0ba2b9bfe.
/// 1.00B's is as large and has the same bug with its code elsewhere, so
/// the fix leaves it alone.
const ATTACK_SQUADRON_CAMPAIGN_LOAD: CodePatch = CodePatch {
    checks: &[
        // The names in `logs` are resolved: mov edx,[eax] / push eax /
        // call [edx+28h].
        Bytes {
            at: 0x1C_CFD7,
            bytes: &[0x8B, 0x10, 0x50, 0xFF, 0x52, 0x28],
        },
        // Those in `startmission`, the same through ecx.
        Bytes {
            at: 0x1C_D077,
            bytes: &[0x8B, 0x08, 0x50, 0xFF, 0x51, 0x28],
        },
        // The table is emptied after them: mov edx,[eax] / push eax /
        // call [edx+2Ch].
        Bytes {
            at: 0x1C_D082,
            bytes: &[0x8B, 0x10, 0x50, 0xFF, 0x52, 0x2C],
        },
    ],
    irq_handler: None,
    patches: &[
        // The table is emptied after `logs`: mov ecx,[eax] / push eax /
        // call [ecx+2Ch], a method that takes its argument off the stack.
        (
            Bytes {
                at: 0x1C_CFE2,
                bytes: &[0x8B, 0x08, 0x50, 0xFF, 0x51, 0x2C],
            },
            &[0x90; 6],
        ),
    ],
    data: &[],
};

/// Impossible Creatures' configuration tool, ICConfig.exe: it ends with a
/// page fault as it opens when local.ini names a renderer that its list
/// doesn't have. When the renderer is changed in the game's options, the
/// game writes the name in lower case ("dx8 : hardware tnl"), and the tool
/// compares it with its own spelling ("Dx8 : Hardware TnL") byte by byte.
/// The name of a renderer that only another graphics card has fails too.
/// The tool then takes the entry after the list's last one, which is other
/// memory, and reads its modes. Windows 98 SE does the same
/// (`fixtures/probe-icconfig-renderer`).
///
/// The fix looks the name up as the tool has read all of local.ini's five
/// display settings (404B71h). It compares without case, with the C
/// library's _stricmp, and puts the list's own spelling in the name's
/// place, so that every later comparison finds it. A name that the list
/// doesn't have takes the tool's own way for a local.ini without these
/// settings (404B79h): its default renderer and mode. The new code is past
/// .text's virtual size (7361h), in the zeros that pad the section to its
/// size in the file, which the loader maps and nothing uses.
///
/// Offsets are RVAs: the program loads at 400000h. ICConfig.exe of 69632
/// bytes, from GOG's release (1.1 with Patch 3), SHA-256
/// 93e36e8d129e6c1792a763488e99d4e460cf3d66c21050e4c446a54bb542f9a1.
const ICCONFIG_RENDERER_NAME: CodePatch = CodePatch {
    checks: &[
        // The arguments for the last of the settings, "screengamma".
        Bytes {
            at: 0x4B67,
            bytes: &[0x8D, 0x4C, 0x24, 0x30, 0x51, 0x68, 0xC4, 0x9E, 0x40, 0x00],
        },
        // What gives the list of renderers: mov eax,40D7E4h / ret.
        Bytes {
            at: 0x6266,
            bytes: &[0xB8, 0xE4, 0xD7, 0x40, 0x00, 0xC3],
        },
    ],
    irq_handler: None,
    patches: &[
        // mov ecx,ebp / call ebx (ConfigFile::GetInt) / test al,al /
        // jne 404BBAh becomes jmp 408370h.
        (
            Bytes {
                at: 0x4B71,
                bytes: &[0x8B, 0xCD, 0xFF, 0xD3, 0x84, 0xC0, 0x75, 0x41],
            },
            &[0xE9, 0xFA, 0x37, 0x00, 0x00, 0x90, 0x90, 0x90],
        ),
        // Padding: the same call, with je 404B79h / call 406266h / ebx =
        // the first renderer, ebp = the end / at the end, jmp 404B79h /
        // _stricmp of its name and local.ini's (at [esp+9Ch]) / not equal:
        // the next one, 80h bytes on / equal: strncpy of its name over
        // local.ini's, in its 80h bytes / jmp 404BBAh.
        (
            Bytes {
                at: 0x8370,
                bytes: &[0x00; 87],
            },
            &[
                0x8B, 0xCD, 0xFF, 0xD3, 0x84, 0xC0, 0x0F, 0x84, 0xFD, 0xC7, 0xFF, 0xFF, 0xE8, 0xE5,
                0xDE, 0xFF, 0xFF, 0x8B, 0x18, 0x8B, 0x68, 0x04, 0x3B, 0xDD, 0x0F, 0x84, 0xEB, 0xC7,
                0xFF, 0xFF, 0x8D, 0x84, 0x24, 0x9C, 0x00, 0x00, 0x00, 0x50, 0xFF, 0x33, 0xFF, 0x15,
                0x24, 0x94, 0x40, 0x00, 0x83, 0xC4, 0x08, 0x85, 0xC0, 0x74, 0x05, 0x83, 0xEB, 0x80,
                0xEB, 0xDC, 0x68, 0x80, 0x00, 0x00, 0x00, 0xFF, 0x33, 0x8D, 0x84, 0x24, 0xA4, 0x00,
                0x00, 0x00, 0x50, 0xFF, 0x15, 0x20, 0x94, 0x40, 0x00, 0x83, 0xC4, 0x0C, 0xE9, 0xF3,
                0xC7, 0xFF, 0xFF,
            ],
        ),
    ],
    data: &[],
};

/// LEGO Island's film streaming, in LEGO1.DLL. A thread of its own reads
/// the films from the disc. To take the first read off its list, it locks
/// the list, looks at the read, unlocks the list and locks it again. When
/// the list is empty by then, it goes on to its end, which puts the read
/// it looked at, if it isn't NULL, on the list of those to delete. But
/// the list is only empty then because the main thread has stopped the
/// film in between, taken every read off and put them on that list
/// itself. The read is there twice, the next tick deletes it twice, and
/// the second time calls through freed memory: a click on a saved
/// player's name as the registration book has just opened can stop the
/// game with a page fault.
///
/// The fix makes the jump for the empty list, at D144Bh, skip the end's
/// delete (D1538h to D1549h), as it does when there was no read to look
/// at.
///
/// Offsets are RVAs. For version 1.0, on the CD with files of 8 August
/// 1997: LEGO1.DLL of 1134080 bytes, SHA-256
/// f840e37276b11ad86a5f63de57725b58cd356938bdab7109d0e9ef18276f0ab0. The
/// first check is its version resource, which says 1.0.0.0. The later
/// version 1.1, with files of 8 September 1997, wasn't at hand and stays
/// as it is.
const LEGO_ISLAND_READ_TWICE: CodePatch = CodePatch {
    checks: &[
        Bytes {
            at: 0x10_D478,
            bytes: &[
                0xBD, 0x04, 0xEF, 0xFE, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
                0x00, 0x00,
            ],
        },
        // Under the second lock: the list's count is 0, unlock.
        Bytes {
            at: 0xD_1439,
            bytes: &[
                0x83, 0x78, 0x5C, 0x00, 0x75, 0x11, 0xC7, 0x45, 0xFC, 0xFF, 0xFF, 0xFF, 0xFF, 0xE8,
                0x11, 0x01, 0x00, 0x00,
            ],
        },
        // The end: is there a read to delete?
        Bytes {
            at: 0xD_1538,
            bytes: &[0x83, 0x7D, 0xEC, 0x00, 0x74, 0x0C],
        },
        // What follows the delete.
        Bytes {
            at: 0xD_154A,
            bytes: &[0x6A, 0x00, 0x8B, 0x4D, 0xF0, 0x83, 0xC1, 0x10],
        },
    ],
    irq_handler: None,
    patches: &[(
        // jmp D1538h becomes jmp D154Ah.
        Bytes {
            at: 0xD_144B,
            bytes: &[0xE9, 0xE8, 0x00, 0x00, 0x00],
        },
        &[0xE9, 0xFA, 0x00, 0x00, 0x00],
    )],
    data: &[],
};

/// The decoder of Apple Video films ("Road Pizza", `rpza`) of QuickTime
/// 2.1.1 and 2.1.2 for Windows, RPZA32.QTC, on a desktop of 16-bit color
/// with 6 bits of green (565). It decodes a film 4 rows at a time. After
/// each run of blocks of 4x4 pixels, six of its loops move their pointer on
/// with `lea di,[edi+eax*8]`, which changes only the pointer's low 16 bits.
/// In a row of blocks whose first row of pixels crosses a multiple of 64
/// KB, the blocks after it are written 64 KB too low: over the film's own
/// rows, or before the film over other memory of the program's heap. A bar
/// of the film 4 pixels high stays black or keeps older blocks. Where the
/// film's memory lies decides whether there is one: QuickTime takes it from
/// the heap with GlobalAlloc, and it lies at any address there, on Windows
/// 98 SE too. Where the display driver has DCI, QuickTime draws on the
/// screen itself, whose lines can all lie clear of it.
///
/// The fix makes the six copies of the instruction change the whole
/// pointer, as the decoder's loops for other pictures do: a NOP takes the
/// place of the operand size prefix.
///
/// Offsets are RVAs. RPZA32.QTC of 229376 bytes in both versions, which
/// have the same code: 2.1.1.57, from the CD of Over the Reich, SHA-256
/// 2e03e7affdd62d1d0b0992c3460f6c335f675a9a5cb7cb7befef82b99cdf1b61, and
/// 2.1.2.59, from Great Adventures: Pirate Ship's,
/// 5cd43f0ff9b81a892b1f013ec7b9dbfe7adc67bd147b60c96667320a327502b2.
const QUICKTIME_RPZA_BARS: CodePatch = CodePatch {
    // The first copy's bytes from one row of pixels to the next, 2 a pixel
    // and a multiple of 2, and from one row of blocks to the next.
    checks: &[Bytes {
        at: 0x2_1039,
        bytes: &[
            0x03, 0xC0, 0x40, 0x24, 0xFE, 0x89, 0x45, 0xD4, 0xC1, 0xE0, 0x02, 0x89, 0x45, 0xCC,
        ],
    }],
    irq_handler: None,
    // pop edi / lea di,[edi+eax*8] / pop ecx / sub ecx,eax: the lea's 66h.
    patches: &[
        (
            Bytes {
                at: 0x2_1760,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
        (
            Bytes {
                at: 0x2_2BB0,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
        (
            Bytes {
                at: 0x2_35D0,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
        (
            Bytes {
                at: 0x2_3DF0,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
        (
            Bytes {
                at: 0x2_4600,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
        (
            Bytes {
                at: 0x2_4DB0,
                bytes: &RPZA_NEXT_BLOCKS,
            },
            &RPZA_NEXT_BLOCKS_32,
        ),
    ],
    data: &[],
};

const RPZA_NEXT_BLOCKS: [u8; 8] = [0x5F, 0x66, 0x8D, 0x3C, 0xC7, 0x59, 0x2B, 0xC8];
const RPZA_NEXT_BLOCKS_32: [u8; 8] = [0x5F, 0x90, 0x8D, 0x3C, 0xC7, 0x59, 0x2B, 0xC8];

/// The start of a sound that Hugo: Wild River streams from its data file
/// (SFX32DIRX.DLL, 34601830), for a slot of 50h bytes: EDI is the slot's
/// offset, and [ESI+478h] the slots. The buffer holds two seconds, and a
/// fill (34601550) writes half a second of it. The game makes the first
/// two fills before it clears the slot's loop flag (+19h, at 34601C39) and
/// sets it for a sound that loops.
///
/// So those two fills go by the flag of the slot's last sound. After a
/// looping one, such as the cart's in the mine, a sound shorter than the
/// second that they write starts again at its end. A fill takes all it
/// still needs from the sound's start in one read. For a sound shorter
/// than a quarter of a second, the first fill's goes past the sound's end
/// and leaves its position (+40h) past its length (+44h). The second fill
/// then asks the game's heap for the negative rest, gets 0 and copies from
/// there: a page fault at 346016B9. One shorter than a third of a second
/// ends the game there too, in the third fill, as it plays. A game left
/// alone ends so within a minute or two, with a sound of 0.2 s.
///
/// The fix clears the flag with the slot's streaming flag (+1Ah), before
/// the fills. The sound then gets its own flag as before. The room comes
/// from the load of ECX that follows, whose value EAX already has.
///
/// Offsets are RVAs: the DLL loads at 34600000h. SFX32DIRX.DLL of 53248
/// bytes, from the Finnish CD (Hugo Classic 4), SHA-256
/// 0d17427a38d442cf434637b895a5543b47f85a7ecd35f520ab14769c842cf3ac.
const HUGO_STREAM_LOOP: CodePatch = CodePatch {
    checks: &[
        // mov eax,[esi+478h] before the streaming flag.
        Bytes {
            at: 0x1B31,
            bytes: &[0x8B, 0x86, 0x78, 0x04, 0x00, 0x00],
        },
        // mov eax,[esi+478h] / mov byte [edi+eax+19h],0: the clearing
        // that comes too late.
        Bytes {
            at: 0x1C33,
            bytes: &[
                0x8B, 0x86, 0x78, 0x04, 0x00, 0x00, 0xC6, 0x44, 0x07, 0x19, 0x00,
            ],
        },
    ],
    irq_handler: None,
    patches: &[(
        // mov byte [edi+eax+1Ah],1 / mov ecx,[esi+478h], to
        // mov word [edi+eax+19h],100h / mov ecx,eax / a two-byte nop.
        Bytes {
            at: 0x1B37,
            bytes: &[
                0xC6, 0x44, 0x07, 0x1A, 0x01, 0x8B, 0x8E, 0x78, 0x04, 0x00, 0x00,
            ],
        },
        &[
            0x66, 0xC7, 0x44, 0x07, 0x19, 0x00, 0x01, 0x8B, 0xC8, 0x66, 0x90,
        ],
    )],
    data: &[],
};

/// The walk through the mouse events that wait for a menu's screen in
/// M.I.A.: Missing in Action, version 1.02 (4CB9F0 in MIAREL.EXE). The
/// events are a ring at [ESP+10h]. For each the walk calls the item under
/// the pointer, and only after the last does it free them all.
///
/// Mission Briefing plays the campaign's film from inside that call. The
/// film turns the menu's mouse off, but Esc pressed as the film opens
/// turns it on again and marks its events as old. The next Esc, which
/// skips the film, frees the old events (4CBD50) as it goes down, and
/// after the film the walk goes on with one of them. Once its memory has
/// been used for something else, that is a page fault at 4CBA43, with text
/// for its address. The ring can have events again by then: from that
/// press of Esc to the film's end, the mouse adds new ones to it.
///
/// After each call, the fix looks for the walk's event in the ring. When
/// it is there, the walk goes on as before. When it isn't, the walk
/// returns, and new events stay for the next frame's walk. If a new event
/// has taken the freed one's memory, the walk goes on with the one after
/// it. The search is in the padding after the walk's jump table. The room
/// for the jump to it comes from the second load of the ring's address,
/// which EAX has already; the jump that skips the walk for an empty ring
/// went to that load and now goes past it.
///
/// The three programs, all from the patch of 15 December 1998, have the
/// same bytes at other places. SHA-256 of MIAREL.EXE (1364480 bytes):
/// c294ac9af70ffde42ae1b3af2d6bdfc37cfad23e12ff62beaac83bf852854e4b.
macro_rules! mia_mouse_events {
    ($walk:literal) => {
        CodePatch {
            checks: &[
                // xor ebx,ebx / mov ebp,[esi+8] / mov eax,[ebp+4].
                Bytes {
                    at: $walk,
                    bytes: &[0x33, 0xDB, 0x8B, 0x6E, 0x08, 0x8B, 0x45, 0x04],
                },
                // The return: mov eax,[esp+18h] / pop ebp, edi, esi, ebx /
                // add esp,0Ch / ret.
                Bytes {
                    at: $walk + 0x289,
                    bytes: &[
                        0x8B, 0x44, 0x24, 0x18, 0x5D, 0x5F, 0x5E, 0x5B, 0x83, 0xC4, 0x0C, 0xC3,
                    ],
                },
            ],
            irq_handler: None,
            patches: &[
                (
                    // mov esi,[eax] / cmp esi,eax / je, four bytes further.
                    Bytes {
                        at: $walk - 10,
                        bytes: &[0x8B, 0x30, 0x3B, 0xF0, 0x0F, 0x84, 0x5F, 0x02, 0x00, 0x00],
                    },
                    &[0x8B, 0x30, 0x3B, 0xF0, 0x0F, 0x84, 0x63, 0x02, 0x00, 0x00],
                ),
                (
                    // mov esi,[esi] / mov eax,[esp+10h] / cmp esi,eax /
                    // jne to the next event / mov eax,[esp+10h], to
                    // mov eax,[esp+10h] / mov ecx,eax / jmp to the
                    // search / found: mov esi,[esi] / cmp esi,eax / jne
                    // to the next event.
                    Bytes {
                        at: $walk + 0x251,
                        bytes: &[
                            0x8B, 0x36, 0x8B, 0x44, 0x24, 0x10, 0x3B, 0xF0, 0x0F, 0x85, 0xA3, 0xFD,
                            0xFF, 0xFF, 0x8B, 0x44, 0x24, 0x10,
                        ],
                    },
                    &[
                        0x8B, 0x44, 0x24, 0x10, 0x8B, 0xC8, 0xEB, 0x7A, 0x8B, 0x36, 0x3B, 0xF0,
                        0x0F, 0x85, 0x9F, 0xFD, 0xFF, 0xFF,
                    ],
                ),
                (
                    // Padding, to the search: mov ecx,[ecx] / cmp ecx,esi /
                    // je found / cmp ecx,eax / jne back to the mov / jmp to
                    // the return.
                    Bytes {
                        at: $walk + 0x2D3,
                        bytes: &[0xCC; 12],
                    },
                    &[
                        0x8B, 0x09, 0x3B, 0xCE, 0x74, 0x80, 0x3B, 0xC8, 0x75, 0xF6, 0xEB, 0xAA,
                    ],
                ),
            ],
            data: &[],
        }
    };
}

/// The handler that closes InventorLabs' light bulb experiment, in
/// EDISON.DIR, whose compiled Lingo Director 4 reads from the file:
///
/// ```text
/// on mClose me
///   set the movieRate of sprite pQTsprite to 0
///   set the locV of sprite pQTsprite to -1000
///   ...
/// ```
///
/// Every button for an investigation, a lab or another part first closes
/// the experiment in gActiveFunctionObj, if there is one. The phonograph
/// and its like set the global to "" when they close, but the light bulb
/// doesn't, and nor does opening the diary from it, which leaves the
/// experiment open. So a later button closes it in another movie, where
/// sprite pQTsprite isn't a film, and the handler's first statement stops
/// with "Script error: Not a digital video sprite". The buttons are off by
/// then, and none works after Continue.
///
/// The patch puts `set gActiveFunctionObj = 0` in place of that statement.
/// The film needs no stopping: the handler goes on to move it off the
/// stage and free its sprite. For the 1996 CD: EDISON.DIR of 10751478
/// bytes, SHA-256
/// 7f41456aff22e615db1f87208eb722f02a09ddef51aff76e5def124f3a2f2ac7.
const INVENTOR_LABS_BULB_BUTTONS: CodePatch = CodePatch {
    checks: &[
        // set the locV of sprite pQTsprite to -1000, and the same for
        // pBulbSprite.
        Bytes {
            at: 0x2DF67,
            bytes: &[
                0x4A, 0xE9, 0x81, 0x03, 0xE8, 0x09, 0x41, 0x0E, 0x5D, 0x06, 0x8A, 0x03, 0x0F, 0x81,
                0x03, 0xE8, 0x09, 0x41, 0x0E, 0x5D, 0x06,
            ],
        },
    ],
    irq_handler: None,
    patches: &[(
        // pQTsprite / 0 / movieRate (15) / set the sprite's property.
        Bytes {
            at: 0x2DF60,
            bytes: &[0x4A, 0xE9, 0x03, 0x41, 0x0F, 0x5D, 0x06],
        },
        // 0 / set gActiveFunctionObj / jump to the next statement.
        &[0x03, 0x8F, 0x03, 0xFA, 0x93, 0x00, 0x03],
    )],
    data: &[],
};

/// Pajama Sam (the 1996 CD): the script in `PAJAMA.HE1` that hides the
/// socks of a new game before it draws the places of twenty of them. It
/// makes each sock's object unclickable (class 160), one after another,
/// and the draw makes the chosen ones clickable again and shows them. The
/// list leaves out object 228, the sock on the branch at the top right of
/// the forest path (room 10). Unless the draw picks it, that sock isn't
/// shown but can be clicked: the laundry room opens with no sock in the
/// hand, since the path has no sock's number, and a click there stops the
/// game with "Error: [65,203] GetGlobAddr Illegal Glob images 0".
///
/// The list has object 406 twice. The patch makes its second entry
/// object 228's, so the script keeps its length and still hides 406. The
/// file is XORed with 0x69; an entry is, decoded:
///
/// ```text
/// 01 96 01   push word 406
/// 00 A0      push byte 160
/// 00 01      push byte 1
/// 6E         setClass
/// ```
///
/// The 2002 release's list has both 406 twice and 228. For the 1996 CD:
/// PAJAMA.HE1 of 124,416,431 bytes, SHA-256
/// 350f43138ff6d1a5035f0075c1d60222b3bcedbf5b993617c0e383005df95e2c.
const PAJAMA_SAM_BRANCH_SOCK: CodePatch = CodePatch {
    checks: &[
        // Object 406's first entry.
        Bytes {
            at: 0x737A82B,
            bytes: &[0x68, 0xFF, 0x68, 0x69, 0xC9, 0x69, 0x68, 0x07],
        },
        // Object 227's entry, with 632's after it and none of 228's.
        Bytes {
            at: 0x737A872,
            bytes: &[
                0x69, 0x8A, 0x69, 0xC9, 0x69, 0x68, 0x07, 0x68, 0x11, 0x6B, 0x69, 0xC9, 0x69, 0x68,
                0x07,
            ],
        },
    ],
    irq_handler: None,
    patches: &[(
        // Object 406's second entry.
        Bytes {
            at: 0x737A919,
            bytes: &[0x68, 0xFF, 0x68, 0x69, 0xC9, 0x69, 0x68, 0x07],
        },
        // push word 228, and the rest as it was.
        &[0x68, 0x8D, 0x69, 0x69, 0xC9, 0x69, 0x68, 0x07],
    )],
    data: &[],
};

/// Ishar 3: The Seven Gates of Infinity's disk-speed benchmark in
/// `START.EXE` (GOG `1.00 GOG v2`, 110,467 bytes, SHA-256
/// `640db4e99841b7786c34e611193bca4327881218103667876f3274b3e1d7f393`).
/// Its DOS extender reads the 32-bit body past the MZ stub (`0x527`)
/// through DOS. After opening `s.tst` (214,852 bytes) and warming up
/// with four 5,000-byte reads, it records the 60 Hz tick counter at
/// `ds:[0FF62h]`, reads 30 x 5,000 = 150,000 bytes via INT 21h/3Fh,
/// computes `ecx = end - start`, and divides `150,000 * ds:[15C16h]`
/// (9,000,000) by `ecx` with no zero check. When those reads finish in
/// under one 60 Hz tick (16.67 ms, faster than ~9 MB/s: rust-dos's
/// default `hard_disk_speed=maximum`, `fast` at ~15 MB/s, or a fast
/// cached drive), `ecx` is 0 and `div ecx` raises `#DE`, aborting
/// startup with exit code 1.
///
/// The patch sits at file offset `0x799A` (34 bytes,
/// `002B:00003173..00003195`). It clamps `ecx` to at least 1 (`jne +1;
/// inc ecx`), keeping `ds:[15C16h]` and the rest of the calculation
/// unchanged, so a sub-tick read reports 9,000,000 bytes/s (above the
/// 200,000 bytes/s threshold that sets the fast-disk flag at
/// `ds:[0FF6Ch]`). It makes room for those three bytes by dropping the
/// redundant `mov bx, ds:[0FE5Eh]` before closing the handle: the loop
/// right before always runs 30 times, loads `bx` from `ds:[0FE5Eh]`,
/// and calls INT 21h/3Fh, which preserves `bx`. Four trailing NOPs keep
/// the fallback at `002B:00003195` and the comparison at `002B:0000319F`
/// at their original addresses.
const ISHAR3_DISK_SPEED_DIV_ZERO: CodePatch = CodePatch {
    checks: &[
        // mov bx,ds:[0FE5Eh] / mov ah,3Fh / int 21h / pop ecx / loop
        // 314Dh / mov ecx,ds:[0FF62h] / sub ecx,ds:[12D68h]: the loop
        // exit leaves the file handle in bx and elapsed ticks in ecx.
        Bytes {
            at: 0x7980,
            bytes: &[
                0x66, 0x8B, 0x1D, 0x5E, 0xFE, 0x00, 0x00, 0xB4, 0x3F, 0xCD, 0x21, 0x59, 0xE2, 0xE6,
                0x8B, 0x0D, 0x62, 0xFF, 0x00, 0x00, 0x2B, 0x0D, 0x68, 0x2D, 0x01, 0x00,
            ],
        },
        // mov dword ptr ds:[129BCh],493E0h / cmp dword ptr
        // ds:[129BCh],30D40h: the open-failed fallback and threshold.
        Bytes {
            at: 0x79BC,
            bytes: &[
                0xC7, 0x05, 0xBC, 0x29, 0x01, 0x00, 0xE0, 0x93, 0x04, 0x00, 0x81, 0x3D, 0xBC, 0x29,
                0x01, 0x00, 0x40, 0x0D, 0x03, 0x00,
            ],
        },
        // "s.tst\0"
        Bytes {
            at: 0x17587,
            bytes: b"s.tst\0",
        },
    ],
    irq_handler: None,
    patches: &[(
        Bytes {
            at: 0x799A,
            bytes: &[
                0xB8, 0xF0, 0x49, 0x02, 0x00, // mov eax,249F0h
                0x0F, 0xB7, 0x15, 0x16, 0x5C, 0x01, 0x00, // movzx edx,word ptr ds:[15C16h]
                0xF7, 0xE2, // mul edx
                0xF7, 0xF1, // div ecx
                0xA3, 0xBC, 0x29, 0x01, 0x00, // mov ds:[129BCh],eax
                0x66, 0x8B, 0x1D, 0x5E, 0xFE, 0x00, 0x00, // mov bx,ds:[0FE5Eh]
                0xB4, 0x3E, // mov ah,3Eh
                0xCD, 0x21, // int 21h
                0xEB, 0x0A, // jmp short +0Ah
            ],
        },
        &[
            0x75, 0x01, // jne +1
            0x41, // inc ecx
            0xB8, 0xF0, 0x49, 0x02, 0x00, // mov eax,249F0h
            0x0F, 0xB7, 0x15, 0x16, 0x5C, 0x01, 0x00, // movzx edx,word ptr ds:[15C16h]
            0xF7, 0xE2, // mul edx
            0xF7, 0xF1, // div ecx
            0xA3, 0xBC, 0x29, 0x01, 0x00, // mov ds:[129BCh],eax
            0xB4, 0x3E, // mov ah,3Eh
            0xCD, 0x21, // int 21h
            0xEB, 0x0E, // jmp short +0Eh
            0x90, 0x90, 0x90, 0x90, // nop x4
        ],
    )],
    data: &[],
};

// Brickbuster's BUSTER.EXE (79,872 bytes), segment 2. A successful
// PeekMessage reaches the comparison with WM_MOUSEMOVE. Check for WM_QUIT
// there as well, so the existing return at 08EFh uses MSG.wParam and the
// game returns before drawing in the WM_QUIT iteration.
const BRICKBUSTER_QUIT: CodePatch = CodePatch {
    checks: &[
        // or ax,ax / je 087Eh: an empty peek still goes around the patch.
        Bytes {
            at: 0x085F,
            bytes: &[0x0B, 0xC0, 0x74, 0x1B],
        },
        // je 087Eh, the original skip for WM_MOUSEMOVE.
        Bytes {
            at: 0x0868,
            bytes: &[0x74, 0x14],
        },
        // mov ax,[bp-14h] / jmp 0806h, the return with MSG.wParam.
        Bytes {
            at: 0x08EF,
            bytes: &[0x8B, 0x46, 0xEC, 0xE9, 0x11, 0xFF],
        },
    ],
    irq_handler: None,
    patches: &[(
        // cmp word [bp-16h],0200h, to jmp 0933h / nop / nop.
        Bytes {
            at: 0x0863,
            bytes: &[0x81, 0x7E, 0xEA, 0x00, 0x02],
        },
        &[0xE9, 0xCD, 0x00, 0x90, 0x90],
    )],
    data: &[],
};

// At 0933h, preserve the original comparison for every other message.
// The jump back to 0868h preserves its flags for the original branch.
const BRICKBUSTER_QUIT_ADDED: &[u8] = &[
    0x83, 0x7E, 0xEA, 0x12, // cmp word [bp-16h],WM_QUIT
    0x74, 0x08, // je 0941h
    0x81, 0x7E, 0xEA, 0x00, 0x02, // cmp word [bp-16h],WM_MOUSEMOVE
    0xE9, 0x27, 0xFF, // jmp 0868h
    0xE9, 0xAB, 0xFF, // jmp 08EFh
];

/// NFL Football's NFL.EXE (295,040 bytes), segment 1: the routine that
/// changes the screen (02EEh). As it leaves the coin toss (state 3), it
/// destroys the main window's children in a loop and deletes a bitmap, but
/// leaves the coin toss's animations running: its flag waves on over the
/// next screens, which draw every running animation, after File > New
/// there. The loop's end, which also stored each child's handle in a local
/// nothing reads, jumps to code added past the segment's end (E5E2h)
/// instead, which stops each of the three animation slots that runs, as the
/// coin toss's own buttons do, and jumps back to the bitmap's deletion.
const NFL_COIN_TOSS_LEAVE: CodePatch = CodePatch {
    checks: &[
        // The loop: push ax / call DestroyWindow (a relocation), then
        // mov es,[5424h] / push es:[273Eh] / push 5 (GW_CHILD) / call
        // GetWindow.
        Bytes {
            at: 0x0378,
            bytes: &[0x50, 0x9A],
        },
        Bytes {
            at: 0x037E,
            bytes: &[
                0x8E, 0x06, 0x24, 0x54, 0x26, 0xFF, 0x36, 0x3E, 0x27, 0x6A, 0x05, 0x9A,
            ],
        },
        // After it: push [162h] / call DeleteObject, then jmp 036Fh.
        Bytes {
            at: 0x0395,
            bytes: &[0xFF, 0x36, 0x62, 0x01, 0x9A],
        },
        Bytes {
            at: 0x039E,
            bytes: &[0xEB, 0xCF],
        },
    ],
    irq_handler: None,
    patches: &[(
        // mov [bp-4],ax / or ax,ax / jne 0378h, to or ax,ax / jne 0378h /
        // jmp E5E2h.
        Bytes {
            at: 0x038E,
            bytes: &[0x89, 0x46, 0xFC, 0x0B, 0xC0, 0x75, 0xE3],
        },
        &[0x0B, 0xC0, 0x75, 0xE6, 0xE9, 0x4D, 0xE2],
    )],
    data: &[],
};

/// NFL.EXE's segment 3, which the code added to segment 1 calls: the
/// routine that stops animation slot N (076Eh), which frees the slot's
/// block and clears its running flag at 68AEh + 16h * N in DGROUP.
const NFL_STOP_ANIMATION: CodePatch = CodePatch {
    checks: &[
        Bytes {
            at: 0x076E,
            bytes: &[0x55, 0x8B, 0xEC, 0x33, 0xC0, 0x9A],
        },
        Bytes {
            at: 0x079F,
            bytes: &[0x6B, 0xD8, 0x16, 0x88, 0xA7, 0xAE, 0x68],
        },
    ],
    irq_handler: None,
    patches: &[],
    data: &[],
};

/// The code added to NFL.EXE's segment 1 at E5E2h: for each slot N of
/// 0, 1 and 2, cmp byte [68AEh + 16h * N],0 / je over / push N / call
/// far segment 3:076Eh / add sp,2; then jmp 0395h. The loader writes
/// segment 3's selector into the calls.
const NFL_STOP_SLOTS: &[u8] = &[
    0x80, 0x3E, 0xAE, 0x68, 0x00, 0x74, 0x0A, 0x6A, 0x00, 0x9A, 0x6E, 0x07, 0x00, 0x00, 0x83, 0xC4,
    0x02, //
    0x80, 0x3E, 0xC4, 0x68, 0x00, 0x74, 0x0A, 0x6A, 0x01, 0x9A, 0x6E, 0x07, 0x00, 0x00, 0x83, 0xC4,
    0x02, //
    0x80, 0x3E, 0xDA, 0x68, 0x00, 0x74, 0x0A, 0x6A, 0x02, 0x9A, 0x6E, 0x07, 0x00, 0x00, 0x83, 0xC4,
    0x02, //
    0xE9, 0x7D, 0x1D,
];

/// NFL Football's NFL.EXE (295,040 bytes), segment 2: the Penalties
/// dialog's WM_TIMER, which draws the referee's animation through GetDC
/// of the dialog's owner-drawn button (id 428h), which it sized to the
/// 312x260 box. Some penalties' animations place a frame past the
/// button's right edge, and BUTTON has CS_PARENTDC, so its DC draws on
/// the whole dialog: the frame's first two columns stay on the dialog's
/// right edge, a red line. The store of the DC's handle after GetDC
/// jumps to code added past the segment's end (E962h) instead, which
/// clips the DC to the button's 312x260, then pushes the drawing
/// routine's arguments and jumps back to its call.
const NFL_PENALTY_CLIP: CodePatch = CodePatch {
    checks: &[
        // push [bp+0Eh] / push 428h / call GetDlgItem.
        Bytes {
            at: 0xC948,
            bytes: &[0xFF, 0x76, 0x0E, 0x68, 0x28, 0x04, 0x9A],
        },
        // push ax / call GetDC.
        Bytes {
            at: 0xC953,
            bytes: &[0x50, 0x9A],
        },
        // The call of the drawing routine, then add sp,4 / push [bp+0Eh]
        // / push 428h / call GetDlgItem.
        Bytes {
            at: 0xC960,
            bytes: &[0x9A],
        },
        Bytes {
            at: 0xC965,
            bytes: &[0x83, 0xC4, 0x04, 0xFF, 0x76, 0x0E, 0x68, 0x28, 0x04, 0x9A],
        },
    ],
    irq_handler: None,
    patches: &[(
        // mov [bp-8],ax / push [bp+0Eh] / push ax, to jmp E962h / nop x4.
        Bytes {
            at: 0xC959,
            bytes: &[0x89, 0x46, 0xF8, 0xFF, 0x76, 0x0E, 0x50],
        },
        &[0xE9, 0x06, 0x20, 0x90, 0x90, 0x90, 0x90],
    )],
    data: &[],
};

/// The code added to NFL.EXE's segment 2 at E962h: mov [bp-8],ax /
/// IntersectClipRect(ax, 0, 0, 312, 260) / push [bp+0Eh] / push [bp-8] /
/// jmp C960h. The loader writes GDI.IntersectClipRect's address into
/// the call.
const NFL_PENALTY_CLIP_ADDED: &[u8] = &[
    0x89, 0x46, 0xF8, 0x50, 0x6A, 0x00, 0x6A, 0x00, 0x68, 0x38, 0x01, 0x68, 0x04, 0x01, 0x9A,
    0x00, 0x00, 0x00, 0x00, 0xFF, 0x76, 0x0E, 0xFF, 0x76, 0xF8, 0xE9, 0xE2, 0xDF,
];

/// Messiah's programs are linked at this address, so an address in their
/// code is an RVA past it.
const MESSIAH_BASE: usize = 0x40_0000;

/// The bytes of the address at `rva` in Messiah's code.
const fn messiah_address(rva: usize) -> [u8; 4] {
    ((MESSIAH_BASE + rva) as u32).to_le_bytes()
}

/// A near call at `at` of the code at `to`, both RVAs.
const fn call(at: usize, to: usize) -> [u8; 5] {
    let [a, b, c, d] = (to as u32).wrapping_sub(at as u32 + 5).to_le_bytes();
    [0xE8, a, b, c, d]
}

/// `parts` one after the other, `N` bytes in all, for a patch that holds
/// a build's addresses. It doesn't compile with another `N`.
const fn joined<const N: usize>(parts: &[&[u8]]) -> [u8; N] {
    let mut bytes = [0; N];
    let (mut n, mut part) = (0, 0);
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            bytes[n] = parts[part][i];
            n += 1;
            i += 1;
        }
        part += 1;
    }
    assert!(n == N);
    bytes
}

/// Messiah opens the CD audio device before it creates its window, and
/// keeps the window's handle of that moment, 0, for the notification of
/// every play. MM_MCINOTIFY then goes nowhere, on Windows 98 SE too
/// (fixtures/probe-null-notify-mono-primary), and the window procedure's
/// answer to it, which starts a looping track again, never runs: a level's
/// music plays once and stops. Update 0.2's readme says that it "fixed
/// various problems with CD music loops", so the music is meant to loop.
/// The store of the new window's handle now calls code in the padding
/// between two functions, which stores it in the CD object too.
///
/// With a window, the message of a play that ends at once comes too, as
/// for a data track (fixtures/probe-mcicda-data-track): the game would
/// play that track again for ever and draw no more. So would that of a
/// stop or a pause, which the game asks for as well, start a track again
/// that plays by then. Each play therefore drops the messages that wait
/// once it has begun.
///
/// The full game's Direct3D program and the demo's two have the same code
/// at other addresses. The full game's Glide program creates its window
/// first, and its music loops. A build gives these, all RVAs:
///
/// - `window_used`: where the play of a track takes the CD object's window
///   for the notification;
/// - `create`: the call of CreateWindowExA, and the jump for no window that
///   follows the store and the test of the handle;
/// - `open_cd`: the CD object's set-up, which gets the address of the
///   handle; `cd` and `window`: that object and that handle;
/// - `plays`: the two plays' calls of mciSendCommandA, of a track from its
///   start and of one that was paused;
/// - `padding`: 13 bytes of it between two functions; `end`: zeros after
///   the program's code;
/// - `create_window`, `send_command` and `peek_message`: the import slots
///   of CreateWindowExA, mciSendCommandA and PeekMessageA.
macro_rules! messiah_music_loop {
    (
        window_used: $used:literal,
        create: ($create:literal, $no_window:expr),
        open_cd: $open_cd:literal,
        cd: $cd:literal,
        window: $window:literal,
        plays: ($start:literal, $resume:literal),
        padding: $padding:literal,
        end: $end:literal,
        create_window: $create_window:literal,
        send_command: $send_command:literal,
        peek_message: $peek_message:literal,
    ) => {
        CodePatch {
            checks: &[
                // mov edx,[ebx+0Ch] / mov [ebp-1Ch],edx.
                Bytes {
                    at: $used,
                    bytes: &[0x8B, 0x53, 0x0C, 0x89, 0x55, 0xE4],
                },
                // call [CreateWindowExA].
                Bytes {
                    at: $create,
                    bytes: &joined::<6>(&[&[0xFF, 0x15], &messiah_address($create_window)]),
                },
                // After the patch: je, no window.
                Bytes {
                    at: $create + 11,
                    bytes: $no_window,
                },
                // mov ecx,the CD object / mov dword [esp],the window's
                // handle / call.
                Bytes {
                    at: $open_cd,
                    bytes: &joined::<13>(&[
                        &[0xB9],
                        &messiah_address($cd),
                        &[0xC7, 0x04, 0x24],
                        &messiah_address($window),
                        &[0xE8],
                    ]),
                },
            ],
            irq_handler: None,
            patches: &[
                // mov [ebx+38h],eax / test eax,eax, to a call of the code
                // in the padding.
                (
                    Bytes {
                        at: $create + 6,
                        bytes: &[0x89, 0x43, 0x38, 0x85, 0xC0],
                    },
                    &call($create + 6, $padding),
                ),
                // Padding, to mov [ebx+38h],eax / mov [the CD object's
                // window],eax / test eax,eax / ret.
                (
                    Bytes {
                        at: $padding,
                        bytes: &[
                            0x8D, 0xB6, 0x00, 0x00, 0x00, 0x00, 0x8D, 0xBC, 0x27, 0x00, 0x00, 0x00,
                            0x00,
                        ],
                    },
                    &joined::<13>(&[
                        &[0x89, 0x43, 0x38, 0xA3],
                        &messiah_address($cd + 0x0C),
                        &[0x85, 0xC0, 0xC3, 0x90, 0x90],
                    ]),
                ),
                // The two plays: call [mciSendCommandA], to a call of the
                // code after the program's own.
                (
                    Bytes {
                        at: $start,
                        bytes: &joined::<6>(&[&[0xFF, 0x15], &messiah_address($send_command)]),
                    },
                    &joined::<6>(&[&call($start, $end), &[0x90]]),
                ),
                (
                    Bytes {
                        at: $resume,
                        bytes: &joined::<6>(&[&[0xFF, 0x15], &messiah_address($send_command)]),
                    },
                    &joined::<6>(&[&call($resume, $end), &[0x90]]),
                ),
                // The zeros after the program's code, to the same call of
                // mciSendCommandA, then, until it returns 0,
                // PeekMessageA(&msg, 0, MM_MCINOTIFY, MM_MCINOTIFY,
                // PM_REMOVE).
                (
                    Bytes {
                        at: $end,
                        bytes: &[0; 60],
                    },
                    &joined::<60>(&[
                        &[
                            0xFF, 0x74, 0x24, 0x10, 0xFF, 0x74, 0x24, 0x10, 0xFF, 0x74, 0x24, 0x10,
                            0xFF, 0x74, 0x24, 0x10, 0xFF, 0x15,
                        ],
                        &messiah_address($send_command),
                        &[
                            0x50, 0x83, 0xEC, 0x1C, 0x8B, 0xC4, 0x6A, 0x01, 0x68, 0xB9, 0x03, 0x00,
                            0x00, 0x68, 0xB9, 0x03, 0x00, 0x00, 0x6A, 0x00, 0x50, 0xFF, 0x15,
                        ],
                        &messiah_address($peek_message),
                        &[
                            0x85, 0xC0, 0x75, 0xE5, 0x83, 0xC4, 0x1C, 0x58, 0xC2, 0x10, 0x00,
                        ],
                    ]),
                ),
            ],
            data: &[],
        }
    };
}

/// The full game's MessiahD3D.exe (Shiny's Update 0.2, its last patch, as
/// GOG has it).
const MESSIAH_MUSIC_LOOP_D3D: CodePatch = messiah_music_loop! {
    window_used: 0x1A3C,
    create: (0xFC94, &[0x74, 0x7C]),
    open_cd: 0x1_02A5,
    cd: 0xF_C1C0,
    window: 0xF_DAEC,
    plays: (0x1B00, 0x1E65),
    padding: 0x1773,
    end: 0xE_7090,
    create_window: 0xE_820C,
    send_command: 0xE_8260,
    peek_message: 0xE_81FC,
};

/// The last public demo's MessiahD3D.exe, of 6 June 2000.
const MESSIAH_MUSIC_LOOP_DEMO_D3D: CodePatch = messiah_music_loop! {
    window_used: 0x177C,
    create: (0xF9E4, &[0x74, 0x7C]),
    open_cd: 0xFED4,
    cd: 0xF_7750,
    window: 0xF_907C,
    plays: (0x1840, 0x1BA5),
    padding: 0x1583,
    end: 0xE_3D70,
    create_window: 0xE_41F0,
    send_command: 0xE_4244,
    peek_message: 0xE_41E0,
};

/// The same demo's MessiahGlide3x.exe.
const MESSIAH_MUSIC_LOOP_DEMO_GLIDE: CodePatch = messiah_music_loop! {
    window_used: 0x177C,
    create: (0x1F64, &[0x0F, 0x84, 0x93, 0x00, 0x00, 0x00]),
    open_cd: 0x2423,
    cd: 0xE_C6C0,
    window: 0xE_C75C,
    plays: (0x1840, 0x1BA5),
    padding: 0x1583,
    end: 0xD_8370,
    create_window: 0xD_917C,
    send_command: 0xD_9234,
    peek_message: 0xD_9180,
};

/// Messiah sets DirectSound's primary buffer to one channel, which
/// Windows 98 SE then mixes to (fixtures/probe-null-notify-mono-primary),
/// so films lose their stereo and the 3D sound its directions. It asks
/// for two. The game's programs have the same code at other places:
/// `$format` is the RVA of the buffer's format.
macro_rules! messiah_stereo {
    ($format:literal) => {
        CodePatch {
            checks: &[
                // The primary buffer's format: mov eax,1, both its tag
                // (PCM) and its channels / mov edx,10h, its bits.
                Bytes {
                    at: $format,
                    bytes: &[0xB8, 0x01, 0x00, 0x00, 0x00, 0xBA, 0x10, 0x00, 0x00, 0x00],
                },
                // The rest of the format from ECX, its bytes a frame, at
                // 22050 Hz, then IDirectSoundBuffer::SetFormat.
                Bytes {
                    at: $format + 0x17,
                    bytes: &[
                        0x0F, 0xB7, 0xC9, 0x66, 0x89, 0x55, 0x96, 0x69, 0xC1, 0x22, 0x56, 0x00,
                        0x00, 0x66, 0x89, 0x4D, 0x94, 0x89, 0x45, 0x90, 0xC7, 0x45, 0x8C, 0x22,
                        0x56, 0x00, 0x00, 0x8B, 0x43, 0x18, 0x83, 0xC4, 0xF8, 0x8D, 0x55, 0x88,
                        0x89, 0x04, 0x24, 0x89, 0x54, 0x24, 0x04, 0x8B, 0x00, 0xFF, 0x50, 0x38,
                    ],
                },
            ],
            irq_handler: None,
            patches: &[
                // The format's channels at [ebp-76h] and its tag at
                // [ebp-78h], both from AX, 1. The tag has to stay 1: with
                // any other, SetFormat fails, and the game gives up
                // DirectSound and has no sound but its music. So the tag is
                // stored before AX goes up to 2: from
                //   movzx ecx,ax / mov [ebp-76h],ax / add ecx,ecx /
                //   mov [ebp-78h],ax
                // to
                //   mov [ebp-78h],ax / inc eax / mov [ebp-76h],ax /
                //   lea ecx,[eax+eax] / nop
                (
                    Bytes {
                        at: $format + 0x0A,
                        bytes: &[
                            0x0F, 0xB7, 0xC8, 0x66, 0x89, 0x45, 0x8A, 0x03, 0xC9, 0x66, 0x89, 0x45,
                            0x88,
                        ],
                    },
                    &[
                        0x66, 0x89, 0x45, 0x88, 0x40, 0x66, 0x89, 0x45, 0x8A, 0x8D, 0x0C, 0x00,
                        0x90,
                    ],
                ),
            ],
            data: &[],
        }
    };
}

/// The fixes rust-dos knows.
pub const FIXES: &[Fix] = &[
    Fix {
        name: "prehistorik2-sb-mix",
        game: "Prehistorik 2",
        reason: "its Sound Blaster mix clicks and sits off centre",
        kind: Kind::MemoryAtSoundReset(&PREHISTORIK_2_SB_MIX),
    },
    Fix {
        name: "jukebox-sb-mix",
        game: "Blues Brothers: Jukebox Adventure",
        reason: "its Sound Blaster mix clicks and sits off centre",
        kind: Kind::MemoryAtSoundReset(&JUKEBOX_SB_MIX),
    },
    Fix {
        name: "jukebox-mod-hang",
        game: "Blues Brothers: Jukebox Adventure",
        reason: "its music player hangs on effect Bxx",
        kind: Kind::MemoryAtSoundReset(&JUKEBOX_MOD_HANG),
    },
    // MicroProse's games (F-117, F-19, Gunship, Covert Action) ship two
    // helpers that can't work without the original install disks:
    //
    // - DSWAP.EXE verifies the install disk with INT 13h sector reads.
    //   Without a real disk image the check fails and hangs on "insert
    //   disk". F117.COM tests `AL != 0` after it, so it gets 1.
    // - PLAYER.EXE animates the title and cutscene screens. Its stream
    //   decoder checks a buffer the copy protection's path should have
    //   filled; when the data is zero it loops forever looking for its
    //   terminator word. The parent doesn't look at its exit code.
    //
    // Both are non-essential for play. PLAYER.EXE is a common name
    // (Millennia's intro player has it too): only the one with DSWAP.EXE
    // beside it is MicroProse's.
    Fix {
        name: "microprose-dswap",
        game: "MicroProse's games",
        reason: "DSWAP.EXE wants the original install disk",
        kind: Kind::SkipAtExec {
            program: "DSWAP.EXE",
            beside: None,
            exit_code: 1,
        },
    },
    Fix {
        name: "jungle-jack-opl-delay",
        game: "Jungle Jack",
        reason: "its music driver's waits for the OPL cover the retrace, and frames show twice",
        kind: Kind::MemoryAtSoundReset(&JUNGLE_JACK_OPL_DELAY),
    },
    Fix {
        name: "lol2-virtual-size",
        game: "Lands of Lore: Guardians of Destiny",
        reason: "its launchers give DOS/4GW too little memory for Huline's cantina",
        kind: Kind::DosProgramAtLoad {
            programs: &[
                ("LOLG.EXE", &LOL2_LAUNCHER),
                ("SETUPG.EXE", &LOL2_SETUP_LAUNCHER),
            ],
            beside: Some("LOLG.DAT"),
        },
    },
    Fix {
        name: "microprose-player",
        game: "MicroProse's games",
        reason: "PLAYER.EXE loops without the copy protection's data",
        kind: Kind::SkipAtExec {
            program: "PLAYER.EXE",
            beside: Some("DSWAP.EXE"),
            exit_code: 0,
        },
    },
    Fix {
        name: "td4-intro-camera",
        game: "Test Drive 4",
        reason: "its race camera is as close as the intro's frame rate took it",
        kind: Kind::Win32ProgramAtLoad {
            program: "3.EXE",
            size: 451_072,
            code: &TD4_INTRO_CAMERA,
        },
    },
    Fix {
        name: "cyberswine-texture-leak",
        game: "Cyberswine",
        reason: "at QUALITY=4 the film stops for good in scene 95, its player out of texture \
                 descriptors",
        kind: Kind::Win32ProgramAtLoad {
            program: "PROJECTOR.EXE",
            size: 864_768,
            code: &CYBERSWINE_TEXTURE_LEAK,
        },
    },
    Fix {
        name: "myth-tfl-15-3dfx",
        game: "Myth: The Fallen Lords 1.5",
        reason: "in the 3Dfx mode the ground is black, and the panel and the map are missing",
        kind: Kind::Win32ProgramAtLoad {
            program: "MYTH_TFL.EXE",
            size: 745_472,
            code: &MYTH_TFL_15_3DFX,
        },
    },
    Fix {
        name: "hardcore-4x4-quit-fade",
        game: "Hardcore 4x4",
        reason: "quitting a race can stop the game with a divide error after a frame \
                 shorter than 20 ms",
        kind: Kind::Win32ProgramAtLoad {
            program: "4X4.EXE",
            size: 565_248,
            code: &HARDCORE_4X4_QUIT_FADE,
        },
    },
    Fix {
        name: "f111x-frame-time",
        game: "Agile Warrior F-111X 1.0.1",
        reason: "a mission stops with a divide error at a frame that takes less than a \
                 millisecond",
        kind: Kind::Win32ProgramAtLoad {
            program: "AW.BIN",
            size: 1_460_224,
            code: &F111X_FRAME_TIME,
        },
    },
    Fix {
        name: "stratosphere-key-presses",
        game: "Stratosphere: Conquest of the Skies",
        reason: "about half of the key presses in a mission, such as B for build mode, do \
                 nothing when it draws faster than its logic runs",
        kind: Kind::Win32ProgramAtLoad {
            program: "STRAT.EXE",
            size: 2_009_088,
            code: &STRATOSPHERE_KEY_PRESSES,
        },
    },
    Fix {
        name: "lego-island-read-twice",
        game: "LEGO Island",
        reason: "a click on a saved player as the book opens can stop it with a page fault",
        kind: Kind::Win32ProgramAtLoad {
            program: "LEGO1.DLL",
            size: 1_134_080,
            code: &LEGO_ISLAND_READ_TWICE,
        },
    },
    Fix {
        name: "hugo-stream-loop",
        game: "Hugo: Wild River",
        reason: "a short sound after a looping one can stop the game with a page fault",
        kind: Kind::Win32ProgramAtLoad {
            program: "SFX32DIRX.DLL",
            size: 53_248,
            code: &HUGO_STREAM_LOOP,
        },
    },
    Fix {
        name: "quicktime-rpza-bars",
        game: "QuickTime 2.1 (Over the Reich)",
        reason: "a film can have black bars 4 pixels high, where its memory crosses a multiple \
                 of 64 KB",
        kind: Kind::Win32ProgramAtLoad {
            program: "RPZA32.QTC",
            size: 229_376,
            code: &QUICKTIME_RPZA_BARS,
        },
    },
    Fix {
        name: "mia-skipped-film",
        game: "M.I.A.: Missing in Action 1.02",
        reason: "skipping a campaign's film with Esc can stop the game with a page fault",
        kind: Kind::Win32BuildsAtLoad(&[
            Win32Build {
                build: "MIAREL.EXE",
                program: "MIAREL.EXE",
                size: 1_364_480,
                code: &mia_mouse_events!(0xC_BA41),
            },
            Win32Build {
                build: "MIARELSA.EXE",
                program: "MIARELSA.EXE",
                size: 1_431_040,
                code: &mia_mouse_events!(0xD_C4C1),
            },
            Win32Build {
                build: "MIARELSW.EXE, the software renderer",
                program: "MIARELSW.EXE",
                size: 1_979_904,
                code: &mia_mouse_events!(0x16_2341),
            },
        ]),
    },
    Fix {
        name: "fur-fighters-level-effects",
        game: "Fur Fighters 1.2",
        reason: "a level started from the front end quits to the desktop at the end of its \
                 load: the front end's effects are walked after the level's sound is loaded \
                 over them",
        kind: Kind::Win32ProgramAtLoad {
            program: "FURFIGHTERS.EXE",
            size: 1_810_432,
            code: &FUR_FIGHTERS_LEVEL_EFFECTS,
        },
    },
    Fix {
        name: "attack-squadron-campaign-load",
        game: "Jane's Attack Squadron 1.01b",
        reason: "a campaign saved before its first mission has a blank briefing after a load, \
                 and Fly stops the game with a page fault",
        kind: Kind::Win32ProgramAtLoad {
            program: "JAS.EXE",
            size: 4_939_776,
            code: &ATTACK_SQUADRON_CAMPAIGN_LOAD,
        },
    },
    Fix {
        name: "icconfig-renderer-name",
        game: "Impossible Creatures 1.1 Patch 3 (GOG), the configuration tool",
        reason: "after a change of the renderer in the game's options, the tool ends with a \
                 page fault as it opens",
        kind: Kind::Win32ProgramAtLoad {
            program: "ICCONFIG.EXE",
            size: 69_632,
            code: &ICCONFIG_RENDERER_NAME,
        },
    },
    Fix {
        name: "carma2-hw-watch-toggle",
        game: "Carmageddon II with SCi's Super Patch V2.0 (3dfx version)",
        reason: "T, which shows an opponent's view, stops the game with a page fault when no \
                 car is near; the fix needs the Super Patch V2.0 installed",
        kind: Kind::Win32ProgramAfterDecrypt {
            program: "CARMA2_HW.ICD",
            size: 2_679_808,
            code: &CARMA2_HW_WATCH_TOGGLE,
        },
    },
    Fix {
        name: "carma2-sw-watch-toggle",
        game: "Carmageddon II with SCi's Super Patch V2.0 (software version)",
        reason: "T, which shows an opponent's view, stops the game with a page fault when no \
                 car is near; the fix needs the Super Patch V2.0 installed",
        kind: Kind::Win32ProgramAfterDecrypt {
            program: "CARMA2_SW.ICD",
            size: 2_656_768,
            code: &CARMA2_SW_WATCH_TOGGLE,
        },
    },
    Fix {
        name: "janes-fa18-hat-without-joystick",
        game: "Jane's F/A-18 Simulator 1.01F",
        reason: "without a joystick the virtual cockpit's and the chase view's camera \
                 turns up into the sky by itself: the joystick hat reads as pushed forward",
        kind: Kind::Win32ProgramAfterDecrypt {
            program: "F18.ICD",
            size: 2_490_413,
            code: &JANES_FA18_HAT_WITHOUT_JOYSTICK,
        },
    },
    Fix {
        name: "janes-f15-stick-without-joystick",
        game: "Jane's F-15 1.17F",
        reason: "without a joystick the plane rolls over by itself as soon as a flight \
                 starts: the stick reads as held forward and to the left",
        kind: Kind::Win32ProgramAtLoad {
            program: "F15.EXE",
            size: 2_011_136,
            code: &JANES_F15_STICK_WITHOUT_JOYSTICK,
        },
    },
    Fix {
        name: "messiah-music-loop",
        game: "Messiah with Update 0.2 (GOG), or its last public demo",
        reason: "a level's music stops after its track has played once",
        kind: Kind::Win32BuildsAtLoad(&[
            Win32Build {
                build: "the full game, Direct3D",
                program: "MESSIAHD3D.EXE",
                size: 1_130_496,
                code: &MESSIAH_MUSIC_LOOP_D3D,
            },
            Win32Build {
                build: "the demo, Direct3D",
                program: "MESSIAHD3D.EXE",
                size: 1_105_920,
                code: &MESSIAH_MUSIC_LOOP_DEMO_D3D,
            },
            Win32Build {
                build: "the demo, Glide",
                program: "MESSIAHGLIDE3X.EXE",
                size: 1_052_672,
                code: &MESSIAH_MUSIC_LOOP_DEMO_GLIDE,
            },
        ]),
    },
    Fix {
        name: "messiah-stereo",
        game: "Messiah with Update 0.2 (GOG), or its last public demo",
        reason: "films and effects play in mono",
        kind: Kind::Win32BuildsAtLoad(&[
            Win32Build {
                build: "the full game, Direct3D",
                program: "MESSIAHD3D.EXE",
                size: 1_130_496,
                code: &messiah_stereo!(0x1_9FE3),
            },
            Win32Build {
                build: "the full game, Glide",
                program: "MESSIAHGLIDE3X.EXE",
                size: 1_052_672,
                code: &messiah_stereo!(0x1_0A0B),
            },
            Win32Build {
                build: "the demo, Direct3D",
                program: "MESSIAHD3D.EXE",
                size: 1_105_920,
                code: &messiah_stereo!(0x1_9BE3),
            },
            Win32Build {
                build: "the demo, Glide",
                program: "MESSIAHGLIDE3X.EXE",
                size: 1_052_672,
                code: &messiah_stereo!(0x1_1123),
            },
        ]),
    },
    Fix {
        name: "mechcommander-2-unlisted-card",
        game: "MechCommander 2",
        reason: "with a 3D card that isn't in its VIDCARD.CSV, such as the ToadForce, it \
                 draws everything itself, at a few pictures a second",
        kind: Kind::Win32ProgramAfterDecrypt {
            program: "MC2REL.EXE",
            size: 4_381_195,
            code: &MC2_UNLISTED_CARD,
        },
    },
    Fix {
        name: "mechwarrior-4-mechlab-after-load",
        game: "MechWarrior 4: Vengeance with Patch 3",
        reason: "after LOAD on the campaign map, Instant Action stays on its loading \
                 picture: LOAD opens the MechLab's 3D view and nothing closes it",
        kind: Kind::Win32ProgramAfterDecrypt {
            program: "MW4.ICD",
            size: 3_698_804,
            code: &MW4_MECHLAB_AFTER_LOAD,
        },
    },
    // Cyberflix's engine of 1994 was made for Win32s. Its wrappers of
    // GlobalLock (LUNICUS.EXE 414A39 and 414A85, JDEMO.EXE 4066D6 and
    // 40672B) stop the program when GlobalFlags says a block is locked,
    // which Win32s never did, and Windows 98 does after every lock:
    // Windows 98 lists the game as incompatible. Its LUNIFX.DLL blits
    // each frame in bands that start where UTLinearToSelectorOffset's
    // pointers say, and sizes them for Win32s's tiled selectors of the
    // frame's region (`Shim::UtRegionSelectors`): with Windows 98's 32 KB
    // blocks the 3D view's last rows are noise. The CD's demo player,
    // PREVIEWS\JDEMO.EXE, plays the demos of Cyberflix's games with the
    // same engine.
    Fix {
        name: "lunicus-win32s",
        game: "Lunicus",
        reason: "it stops with \"bad lock use count\" unless GlobalFlags is Win32s's, and \
                 draws its frames with a bitmap it finds in Windows 3.1's GDI heap, in bands \
                 sized for Win32s's UTLinearToSelectorOffset",
        kind: Kind::Shims {
            program: "LUNICUS.EXE",
            size: 206_336,
            shims: WIN32S,
        },
    },
    Fix {
        name: "cyberflix-demo-win32s",
        game: "Lunicus (the CD's demo player)",
        reason: "it stops with \"bad lock use count\" unless GlobalFlags is Win32s's",
        kind: Kind::Shims {
            program: "JDEMO.EXE",
            size: 83_456,
            shims: WIN32S,
        },
    },
    Fix {
        name: "chip-esd-win31",
        game: "CHIP CD-ROM (its shop, ESD.EXE)",
        reason: "the shop stops with \"only under Windows 3.1x\" unless GetVersion gives 3.1x, \
                 which Windows 95's 3.95 isn't (INT 2Fh 1600h follows), and needs Windows 3.1's \
                 enhanced-mode VMM",
        kind: Kind::Shims {
            program: "ESD.EXE",
            size: 2_422_544,
            shims: Shims::of(&[Shim::Win31Version, Shim::Win31Vmm]),
        },
    },
    Fix {
        name: "ishar3-disk-speed-div-zero",
        game: "Ishar 3: The Seven Gates of Infinity",
        reason: "its startup disk-speed benchmark divides by zero and exits with code 1 \
                 when reading s.tst takes less than one 60 Hz tick",
        kind: Kind::FileAtRead {
            program: "START.EXE",
            size: 110_467,
            code: &ISHAR3_DISK_SPEED_DIV_ZERO,
        },
    },
    Fix {
        name: "inventor-labs-bulb-buttons",
        game: "InventorLabs",
        reason: "after the light bulb experiment, leaving an investigation or the diary shows a \
                 script error and the buttons stop working",
        kind: Kind::FileAtRead {
            program: "EDISON.DIR",
            size: 10_751_478,
            code: &INVENTOR_LABS_BULB_BUTTONS,
        },
    },
    Fix {
        name: "pajama-sam-branch-sock",
        game: "Pajama Sam: No Need to Hide When It's Dark Outside (1996)",
        reason: "in many games the forest path has a sock that can't be seen, and picking it up \
                 crashes the game",
        kind: Kind::FileAtRead {
            program: "PAJAMA.HE1",
            size: 124_416_431,
            code: &PAJAMA_SAM_BRANCH_SOCK,
        },
    },
    Fix {
        name: "brickbuster-quit",
        game: "Brickbuster (1995)",
        reason: "closing the game destroys its window but leaves its message loop running",
        kind: Kind::Win16ProgramAtLoad {
            program: "BUSTER.EXE",
            size: 79_872,
            patches: &[Win16Patch {
                segment: 2,
                code: &BRICKBUSTER_QUIT,
                added: Some(Bytes {
                    at: 0x0933,
                    bytes: BRICKBUSTER_QUIT_ADDED,
                }),
                selectors: &[],
                imports: &[],
            }],
        },
    },
    Fix {
        name: "nfl-football-coin-toss-flag",
        game: "NFL Football (Konami, for Windows)",
        reason: "File > New at the coin toss leaves its flag waving over the next screens: \
                 leaving the coin toss doesn't stop its animations",
        kind: Kind::Win16ProgramAtLoad {
            program: "NFL.EXE",
            size: 295_040,
            patches: &[
                Win16Patch {
                    segment: 1,
                    code: &NFL_COIN_TOSS_LEAVE,
                    added: Some(Bytes {
                        at: 0xE5E2,
                        bytes: NFL_STOP_SLOTS,
                    }),
                    selectors: &[(12, 3), (29, 3), (46, 3)],
                    imports: &[],
                },
                Win16Patch {
                    segment: 3,
                    code: &NFL_STOP_ANIMATION,
                    added: None,
                    selectors: &[],
                    imports: &[],
                },
            ],
        },
    },
    Fix {
        name: "nfl-football-penalty-line",
        game: "NFL Football (Konami, for Windows)",
        reason: "some Penalties dialogs leave a red line at the dialog's right edge: the \
                 referee's animation draws a frame past the box through a DC that covers the \
                 whole dialog",
        kind: Kind::Win16ProgramAtLoad {
            program: "NFL.EXE",
            size: 295_040,
            patches: &[Win16Patch {
                segment: 2,
                code: &NFL_PENALTY_CLIP,
                added: Some(Bytes {
                    at: 0xE962,
                    bytes: NFL_PENALTY_CLIP_ADDED,
                }),
                selectors: &[],
                imports: &[(15, "GDI", 22)],
            }],
        },
    },
    Fix {
        name: "nfl-football-win31-ticks",
        game: "NFL Football (Konami, for Windows)",
        reason: "its play clock gains each frame's GetTickCount milliseconds divided by 10, \
                 the remainder dropped, so it stands still and the ball is never snapped \
                 when frames take less than 10 ms: Windows 3.1's GetTickCount moves on in \
                 steps of 54.925 ms, and every millisecond here; and its helmet animation, \
                 whose frames take some 65 ms each to load and convert at WfW 3.11's \
                 measured costs, shows for a fifth of the second reported there (#4700)",
        kind: Kind::Shims {
            program: "NFL.EXE",
            size: 295_040,
            shims: Shims::of(&[
                Shim::Win31Ticks,
                Shim::Win31DibCosts,
                Shim::Win31ResourceCosts,
            ]),
        },
    },
    Fix {
        name: "orpheo-vesa-pitch",
        game: "Are You Afraid of the Dark? The Tale of Orpheo's Curse",
        reason: "the intro repeats across the screen when the VESA display's scanline length \
                 does not follow the VGA Offset register",
        kind: Kind::FileAtRead {
            program: "AFRAID.EXE",
            size: 573_163,
            code: &ORPHEO_VESA_PITCH,
        },
    },
    Fix {
        name: "rebel2-gus-port",
        game: "Star Wars: Rebel Assault II",
        reason: "accepting the first start's hardware detection drops to the DOS prompt: the \
                 launcher sets the Gravis UltraSound's mixer through the timer's port",
        kind: Kind::FileAtRead {
            program: "RA2.EXE",
            size: 657_721,
            code: &REBEL2_GUS_PORT,
        },
    },
    Fix {
        name: "bad-mojo-win31-ticks",
        game: "Bad Mojo",
        reason: "its films end when QuickTime's work, which a multimedia timer starts every \
                 35 ms, finds a WM_TIMER of the game waiting: the two can miss each other for \
                 ever, as on Windows 98 SE, whose ticks are 55 ms apart, so the screen stays \
                 black, where Windows 3.1's ticks of 54.925 ms soon meet the other timer",
        kind: Kind::Shims {
            program: "BADMOJO.EXE",
            size: 511_760,
            shims: Shims::of(&[Shim::Win31Ticks]),
        },
    },
    Fix {
        name: "vampires-coffin-win31-ticks",
        game: "The Vampire's Coffin (Victor Vector & Yondo)",
        reason: "its scenes wait for GetTickCount to pass a time, which moves on in steps of \
                 54.925 ms on Windows 3.1 and every millisecond here, so its opening runs ahead",
        kind: Kind::Shims {
            program: "VAMPIRE.EXE",
            size: 370_837,
            shims: Shims::of(&[Shim::Win31Ticks]),
        },
    },
    Fix {
        name: "hell-cab-win31-palette",
        game: "Hell Cab",
        reason: "the airport hall after the intro is black and white on a desktop of 256 colours, \
                 on Windows 98 SE too: its film player closes a window whose palette holds \
                 254 entries, which Windows 98 leaves on the screen since the game's own \
                 window has a palette, where Windows 3.1 lets the game's palette have them",
        kind: Kind::Shims {
            program: "HELLCAB.EXE",
            size: 375_246,
            shims: Shims::of(&[Shim::Win31PaletteAtDestroy]),
        },
    },
    Fix {
        name: "whales-voyage-vesa-intro",
        game: "Whale's Voyage",
        reason: "the CD intro plays in 320x200 instead of its 640x400 Super VGA version",
        kind: Kind::DosProgramAtLoad {
            programs: &[("INTRO.EXE", &WHALES_VOYAGE_VESA_INTRO)],
            beside: Some("WVD.EXE"),
        },
    },
];

/// Names that fixes had before, each with the fix's name now. A name in a
/// `game_fixes` or `game_fixes_off` list, or in a save state, that is an
/// old one means the fix that took its place, for every build it is for.
const OLD_NAMES: &[(&str, &str)] = &[
    ("mia-skipped-film-sa", "mia-skipped-film"),
    ("mia-skipped-film-sw", "mia-skipped-film"),
];

/// The fix called `name`, now or before.
pub fn by_name(name: &str) -> Option<&'static Fix> {
    FIXES.iter().find(|fix| fix.is_called(name))
}

/// Whether `fix` applies, with `game_fixes` at `on`, `only` the names a
/// `game_fixes` list allows (None without a list: every fix), and `off`
/// the names `game_fixes_off` leaves out.
pub fn enabled(fix: &Fix, on: bool, only: Option<&[String]>, off: &[String]) -> bool {
    let named = |names: &[String]| names.iter().any(|name| fix.is_called(name));
    on && only.is_none_or(named) && !named(off)
}

/// Where a program starts, for [`listed_misses`]: DOS loads it (by EXEC
/// or from the shell), the built-in Windows loads a Win32 program, or it
/// starts a Win16 task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Dos,
    Win32,
    Win16,
}

/// The fixes in `only`, a `game_fixes` list, that are for the program
/// file `file` by its name but don't apply to it as it starts at `start`
/// from `path`: its size or code isn't the game's, or, for a program
/// that EXEC skips or DOS patches as it loads, the file it needs beside
/// it is missing. `is_file` says whether a path names a file. A fix of
/// [`Kind::MemoryAtSoundReset`], which looks for its code in memory and
/// names no program, is never one of them.
pub fn listed_misses(
    start: Start,
    path: &str,
    file: &[u8],
    is_file: impl Fn(&str) -> bool,
    only: &[String],
) -> Vec<&'static Fix> {
    let named = |program: &str| is_program(path, program, None, &is_file);
    let misses = |fix: &'static Fix| match (start, &fix.kind) {
        // EXEC answers it without loading it when the fix applies.
        (Start::Dos, Kind::SkipAtExec { program, .. }) => named(program),
        (Start::Dos, Kind::DosProgramAtLoad { programs, beside }) => {
            programs.iter().any(|(program, _)| named(program))
                && !programs.iter().any(|(program, code)| {
                    is_program(path, program, *beside, &is_file) && matches(file, 0, code)
                })
        }
        // A DOS extender reads it from the file that DOS loads.
        (
            Start::Dos,
            Kind::FileAtRead {
                program,
                size,
                code,
            },
        ) => named(program) && !(file.len() == *size && matches(file, 0, code)),
        (Start::Win32, Kind::Win32ProgramAtLoad { .. } | Kind::Win32BuildsAtLoad(_)) => {
            misses_win32(fix, path, file)
        }
        (Start::Win32, Kind::Win32ProgramAfterDecrypt { program, size, .. })
        | (Start::Win32 | Start::Win16, Kind::Shims { program, size, .. })
        | (Start::Win16, Kind::Win16ProgramAtLoad { program, size, .. }) => {
            named(program) && file.len() != *size
        }
        _ => false,
    };
    FIXES
        .iter()
        .filter(|fix| only.iter().any(|name| fix.is_called(name)) && misses(fix))
        .collect()
}

/// Whether `ram` holds `b` at `base`.
fn has(ram: &[u8], base: usize, b: &Bytes) -> bool {
    ram.get(base + b.at..base + b.at + b.bytes.len()) == Some(b.bytes)
}

/// Whether `ram` holds every piece of `code` at `base`, its checks and
/// the bytes its patches replace, as the game shipped them.
fn matches(ram: &[u8], base: usize, code: &CodePatch) -> bool {
    code.checks.iter().all(|b| has(ram, base, b))
        && code.patches.iter().all(|(old, _)| has(ram, base, old))
}

/// The fixes of [`Kind::MemoryAtSoundReset`] that `enabled` lets through
/// whose code is in `ram` (conventional memory), unpatched and, where it
/// matters, not yet set up: each with its code and the linear address of
/// its code segment, once for every copy. Only the fixes `enabled` lets
/// through are searched for, so a `game_fixes` list keeps the search to
/// its fixes.
pub fn find_code(
    ram: &[u8],
    enabled: impl Fn(&Fix) -> bool,
) -> Vec<(&'static Fix, &'static CodePatch, usize)> {
    // A searcher for each such fix's first piece, built once.
    static FINDERS: OnceLock<Vec<Option<Finder<'static>>>> = OnceLock::new();
    let finders = FINDERS.get_or_init(|| {
        FIXES
            .iter()
            .map(|fix| match fix.kind {
                Kind::MemoryAtSoundReset(code) => Some(Finder::new(code.patches[0].0.bytes)),
                Kind::SkipAtExec { .. }
                | Kind::DosProgramAtLoad { .. }
                | Kind::FileAtRead { .. }
                | Kind::Win32ProgramAtLoad { .. }
                | Kind::Win32BuildsAtLoad(_)
                | Kind::Win32ProgramAfterDecrypt { .. }
                | Kind::Shims { .. }
                | Kind::Win16ProgramAtLoad { .. } => None,
            })
            .collect()
    });
    let mut found = Vec::new();
    for (fix, finder) in FIXES.iter().zip(finders) {
        let (Kind::MemoryAtSoundReset(code), Some(finder)) = (&fix.kind, finder) else {
            continue;
        };
        if !enabled(fix) {
            continue;
        }
        let first = &code.patches[0].0;
        let Some(after) = ram.get(first.at..) else {
            continue;
        };
        // A match's index in what follows `first.at` is the base it would
        // be at. Every copy, so that one left in a buffer below the code
        // that runs doesn't take its place.
        let bases = finder.find_iter(after).filter(|&base| {
            matches(ram, base, code) && !code.irq_handler.is_some_and(|at| set_up(ram, base + at))
        });
        found.extend(bases.map(|base| (fix, *code, base)));
    }
    found
}

/// Whether a vector in the interrupt table of `ram` points at the linear
/// address `handler`.
fn set_up(ram: &[u8], handler: usize) -> bool {
    ram.get(..0x400).is_some_and(|table| {
        table.as_chunks::<4>().0.iter().any(|&[o0, o1, s0, s1]| {
            let offset = u16::from_le_bytes([o0, o1]) as usize;
            let segment = u16::from_le_bytes([s0, s1]) as usize;
            (segment << 4) + offset == handler
        })
    })
}

/// The bytes to write for `code` at `base`: (linear address, byte).
pub fn writes(code: &CodePatch, base: usize) -> impl Iterator<Item = (usize, u8)> + '_ {
    code.patches.iter().flat_map(move |(old, new)| {
        debug_assert_eq!(old.bytes.len(), new.len());
        new.iter()
            .enumerate()
            .map(move |(i, &byte)| (base + old.at + i, byte))
    })
}

/// The bytes to write for the data of `code` at `base` that `ram` holds as
/// listed (see `CodePatch::data`): (linear address, byte).
pub fn data_writes<'a>(
    ram: &'a [u8],
    code: &'a CodePatch,
    base: usize,
) -> impl Iterator<Item = (usize, u8)> + 'a {
    code.data
        .iter()
        .filter(move |(old, _)| has(ram, base, old))
        .flat_map(move |(old, new)| {
            new.iter()
                .enumerate()
                .map(move |(i, &byte)| (base + old.at + i, byte))
        })
}

/// The fix, and the exit code it gives, for an EXEC (AL=00h) of `path`:
/// `is_file` says whether a path names a file, `enabled` whether a fix
/// applies.
pub fn skip_at_exec(
    path: &str,
    is_file: impl Fn(&str) -> bool,
    enabled: impl Fn(&Fix) -> bool,
) -> Option<(&'static Fix, u8)> {
    FIXES.iter().find_map(|fix| match fix.kind {
        Kind::SkipAtExec {
            program,
            beside,
            exit_code,
        } if is_program(path, program, beside, &is_file) && enabled(fix) => Some((fix, exit_code)),
        _ => None,
    })
}

/// The fix for the program file `bytes` that DOS loads from `path`, and
/// the file as the fix patches it: `is_file` says whether a path names a
/// file, `enabled` whether a fix applies. None when no fix is for the
/// program, or its file isn't as the game shipped it.
pub fn patch_at_load(
    path: &str,
    bytes: &[u8],
    is_file: impl Fn(&str) -> bool,
    enabled: impl Fn(&Fix) -> bool,
) -> Option<(&'static Fix, Vec<u8>)> {
    FIXES.iter().filter(|fix| enabled(fix)).find_map(|fix| {
        let Kind::DosProgramAtLoad { programs, beside } = fix.kind else {
            return None;
        };
        let (_, code) = programs.iter().find(|(program, code)| {
            is_program(path, program, beside, &is_file) && matches(bytes, 0, code)
        })?;
        let mut patched = bytes.to_vec();
        for (at, byte) in writes(code, 0) {
            patched[at] = byte;
        }
        Some((fix, patched))
    })
}

/// The path of a file of `size` bytes that a fix of [`Kind::FileAtRead`]
/// could be for, going by its size and name alone: only such a file is
/// worth checking with `read_fix`. DOS reads every file through this
/// check, so `path` is only asked for when the size is a fix's.
pub fn read_candidate(size: u64, path: impl FnOnce() -> Option<String>) -> Option<String> {
    let reads = move || {
        FIXES.iter().filter_map(move |fix| match fix.kind {
            Kind::FileAtRead {
                program,
                size: wanted,
                ..
            } if size == wanted as u64 => Some(program),
            _ => None,
        })
    };
    reads().next()?;
    let path = path()?;
    reads()
        .any(|program| is_program(&path, program, None, &|_| false))
        .then_some(path)
}

/// The fix of [`Kind::FileAtRead`] for the file of `size` bytes at `path`,
/// whether or not it is enabled: None when no fix is for the file, or the
/// file isn't as the game shipped it. `read` fills a buffer from an offset
/// in the file, and says whether it could. It is asked only for the bytes
/// the fix compares, since a game's data file can have over 100 MB.
pub fn read_fix(
    path: &str,
    size: usize,
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Option<&'static Fix> {
    FIXES.iter().find(|fix| match fix.kind {
        Kind::FileAtRead {
            program,
            size: wanted,
            code,
        } => {
            size == wanted
                && is_program(path, program, None, &|_| false)
                && code_is_shipped(code, &mut read)
        }
        _ => false,
    })
}

/// Whether `buf`, read unpatched from `offset` of the file of `fix` (of
/// [`Kind::FileAtRead`]), is as the game shipped it where it covers a
/// piece of the fix's code. A file that `read_fix` found to be the game's
/// can have been written since, and a read that finds it so has it
/// checked again.
pub fn read_unchanged(fix: &Fix, offset: u64, buf: &[u8]) -> bool {
    let Kind::FileAtRead { code, .. } = fix.kind else {
        return false;
    };
    let end = offset + buf.len() as u64;
    let mut pieces = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old));
    pieces.all(|b| {
        b.bytes.iter().enumerate().all(|(i, &byte)| {
            let at = (b.at + i) as u64;
            !(offset..end).contains(&at) || buf[(at - offset) as usize] == byte
        })
    })
}

/// What `fix` (of [`Kind::FileAtRead`]) changes in a read of `buf.len()`
/// bytes from `offset` of its file: `buf` patched where the read covers
/// the code. Every piece in the file was checked (`read_fix`), and so was
/// the read (`read_unchanged`), so a read of part of a piece gets that
/// part.
pub fn patch_read(fix: &Fix, offset: u64, buf: &mut [u8]) {
    let Kind::FileAtRead { code, .. } = fix.kind else {
        return;
    };
    let end = offset + buf.len() as u64;
    for (at, byte) in writes(code, 0) {
        let at = at as u64;
        if (offset..end).contains(&at) {
            buf[(at - offset) as usize] = byte;
        }
    }
}

/// The fixes that patch a Win32 file, each with the build it took the file
/// for, and the file as they patch it.
pub type PatchedWin32 = (Vec<(&'static Fix, Win32Build)>, Vec<u8>);

/// The fixes for the Win32 program or DLL file `bytes` that the built-in
/// Windows loads from `path`, and the file as they patch it: `enabled`
/// says whether a fix applies. Each is checked against the file as it is
/// on the drive, and they don't overlap, so each patches it whatever
/// others do, and comes with the build it took the file for. None when no
/// fix is for the file, or it isn't as the game shipped it.
pub fn patch_win32(
    path: &str,
    bytes: &[u8],
    enabled: impl Fn(&Fix) -> bool,
) -> Option<PatchedWin32> {
    let mut found = Vec::new();
    let mut patched = Vec::new();
    for fix in FIXES.iter().filter(|fix| enabled(fix)) {
        let matched = fix.win32_builds().find_map(|build| {
            if bytes.len() != build.size || !is_program(path, build.program, None, &|_| false) {
                return None;
            }
            Some((win32_places(bytes, build.code)?, build))
        });
        let Some((places, build)) = matched else {
            continue;
        };
        if found.is_empty() {
            patched = bytes.to_vec();
        }
        for (i, new) in places {
            patched[i..i + new.len()].copy_from_slice(new);
        }
        found.push((fix, build));
    }
    (!found.is_empty()).then_some((found, patched))
}

/// Whether `fix` is for a Win32 program or DLL of the name of `path`, but
/// patches none of its builds in `bytes`, the file there.
fn misses_win32(fix: &'static Fix, path: &str, bytes: &[u8]) -> bool {
    fix.win32_builds()
        .any(|build| is_program(path, build.program, None, &|_| false))
        && patch_win32(path, bytes, |other| std::ptr::eq(other, fix)).is_none()
}

/// Where the Win32 file `bytes` gets each patch of `code`, whose pieces
/// are at RVAs, and the patch: None when a piece isn't there as the game
/// shipped it.
fn win32_places(bytes: &[u8], code: &CodePatch) -> Option<Vec<(usize, &'static [u8])>> {
    let headers = rust_dos_pe::Headers::parse(bytes).ok()?;
    let at = |b: &Bytes| {
        let rva = u32::try_from(b.at).ok()?;
        let i = rust_dos_pe::file_offset(&headers, rva, b.bytes.len() as u32, bytes.len())?;
        (bytes[i..i + b.bytes.len()] == *b.bytes).then_some(i)
    };
    if !code.checks.iter().all(|b| at(b).is_some()) {
        return None;
    }
    let patches = code.patches.iter();
    patches.map(|(old, new)| Some((at(old)?, *new))).collect()
}

/// The fixes that `enabled` lets through and that are for a DLL of this
/// name, but don't patch the DLL file `bytes` that the built-in Windows
/// loads from `path`: for each of them it is another version of the DLL,
/// also when another fix patches it. Unlike a program's (`listed_misses`),
/// a DLL's misses are found without a `game_fixes` list, since a DLL's
/// name says which game it is more often than one such as 3.EXE.
pub fn library_misses(
    path: &str,
    bytes: &[u8],
    enabled: impl Fn(&Fix) -> bool,
) -> Vec<&'static Fix> {
    FIXES
        .iter()
        .filter(|fix| enabled(fix) && misses_win32(fix, path, bytes))
        .collect()
}

/// The fix of [`Kind::Win32ProgramAfterDecrypt`] for the Win32 program file
/// of `size` bytes that the built-in Windows loads from `path`, with its
/// code: `enabled` says whether a fix applies. None when no fix is for a
/// program of that name and size. Its code is checked later, in memory
/// (`code_is_shipped`).
pub fn decrypted_fix(
    path: &str,
    size: usize,
    enabled: impl Fn(&Fix) -> bool,
) -> Option<(&'static Fix, &'static CodePatch)> {
    FIXES
        .iter()
        .filter(|fix| enabled(fix))
        .find_map(|fix| match fix.kind {
            Kind::Win32ProgramAfterDecrypt {
                program,
                size: wanted,
                code,
            } if size == wanted && is_program(path, program, None, &|_| false) => Some((fix, code)),
            _ => None,
        })
}

/// Whether every piece of `code`, its checks and the bytes its patches
/// replace, is there as the game shipped it: `read` fills a buffer from
/// an RVA, or an offset in the file for [`Kind::FileAtRead`], and says
/// whether it could.
pub fn code_is_shipped(code: &CodePatch, mut read: impl FnMut(usize, &mut [u8]) -> bool) -> bool {
    let mut pieces = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old));
    pieces.all(|b| {
        let mut bytes = vec![0; b.bytes.len()];
        read(b.at, &mut bytes) && bytes == b.bytes
    })
}

/// The RVAs from the start of the first piece of `code` to the end of
/// its last.
pub fn code_span(code: &CodePatch) -> std::ops::Range<usize> {
    let pieces = || {
        code.checks
            .iter()
            .chain(code.patches.iter().map(|(old, _)| old))
    };
    let start = pieces().map(|b| b.at).min().unwrap_or(0);
    let end = pieces().map(|b| b.at + b.bytes.len()).max().unwrap_or(0);
    start..end
}

/// The fixes that give the program file of `size` bytes, a Win32 or a
/// Win16 program's, which the built-in Windows loads from `path`, shims,
/// each with its shims: `enabled` says whether a fix applies.
pub fn win32_shims(
    path: &str,
    size: usize,
    enabled: impl Fn(&Fix) -> bool,
) -> Vec<(&'static Fix, Shims)> {
    FIXES
        .iter()
        .filter(|fix| enabled(fix))
        .filter_map(|fix| match fix.kind {
            Kind::Shims {
                program,
                size: wanted,
                shims,
            } if size == wanted && is_program(path, program, None, &|_| false) => {
                Some((fix, shims))
            }
            _ => None,
        })
        .collect()
}

/// The fixes of [`Kind::Win16ProgramAtLoad`] for the Win16 program file
/// of `size` bytes that the built-in Windows loads from `path`, each
/// with its patches: `enabled` says whether a fix applies. Empty when no
/// fix is for a program of that name and size. The loader checks every
/// segment's code in the file first ([`win16_unshipped`]), and each
/// segment's again as it loads (`patch_win16_segment`). Two fixes for
/// one program add code to different segments.
pub fn win16_fixes(
    path: &str,
    size: usize,
    enabled: impl Fn(&Fix) -> bool,
) -> Vec<(&'static Fix, &'static [Win16Patch])> {
    FIXES
        .iter()
        .filter(|fix| enabled(fix))
        .filter_map(|fix| match fix.kind {
            Kind::Win16ProgramAtLoad {
                program,
                size: wanted,
                patches,
            } if size == wanted && is_program(path, program, None, &|_| false) => {
                Some((fix, patches))
            }
            _ => None,
        })
        .collect()
}

/// How many bytes `patches` add past the end of segment `segment` (from
/// 1), whose file gives it `size` bytes: 0 when none of them adds any
/// there, or the segment isn't the size the fix was written for.
pub fn win16_added(patches: &[Win16Patch], segment: u8, size: u32) -> u32 {
    patches
        .iter()
        .filter(|p| p.segment == segment)
        .filter_map(|p| p.added.as_ref())
        .filter(|added| added.at == size as usize)
        .map(|added| added.bytes.len() as u32)
        .sum()
}

/// The first segment (from 1) where a piece of `patches` isn't as the
/// game shipped it in the program's file, or None when every piece is:
/// `contents` gives a segment's bytes in the file, before its
/// relocations, and the size the file gives it, or None when the loader
/// doesn't load it. No piece covers bytes that a relocation writes, so
/// this checks every segment before the loader patches any, and a fix
/// whose code is in two segments is applied to both or to neither.
pub fn win16_unshipped(
    patches: &[Win16Patch],
    contents: impl Fn(u8) -> Option<(Vec<u8>, u32)>,
) -> Option<u8> {
    patches
        .iter()
        .find(|p| {
            let Some((bytes, size)) = contents(p.segment) else {
                return true;
            };
            !matches(&bytes, 0, p.code)
                || p.added.as_ref().is_some_and(|added| added.at != size as usize)
        })
        .map(|p| p.segment)
}

/// Segment `segment` (from 1) of a program that a fix of
/// [`Kind::Win16ProgramAtLoad`] is for, patched: `bytes` is the segment as
/// the loader relocated it, grown by [`win16_added`], whose first `size`
/// bytes are the file's; `selector` gives the selector of each of the
/// program's segments, and `import` the address (selector and offset) of
/// a module's function by its ordinal, as relocations get it. Returns
/// whether a patch is for the segment, and false with `bytes` unchanged
/// when its code isn't as the game shipped it, as `Some(patched)`; None
/// when no patch is for the segment.
pub fn patch_win16_segment(
    patches: &[Win16Patch],
    segment: u8,
    size: u32,
    bytes: &mut [u8],
    selector: impl Fn(u8) -> Option<u16>,
    import: impl Fn(&str, u16) -> Option<u32>,
) -> Option<bool> {
    let mine: Vec<&Win16Patch> = patches.iter().filter(|p| p.segment == segment).collect();
    if mine.is_empty() {
        return None;
    }
    let shipped = &bytes[..(size as usize).min(bytes.len())];
    let fits = |p: &Win16Patch| {
        matches(shipped, 0, p.code)
            && p.added.as_ref().is_none_or(|added| {
                added.at == size as usize && bytes.len() >= added.at + added.bytes.len()
            })
            && p.selectors.iter().all(|&(_, n)| selector(n).is_some())
            && p.imports.iter().all(|&(_, m, o)| import(m, o).is_some())
    };
    if !mine.iter().all(|p| fits(p)) {
        return Some(false);
    }
    for p in mine {
        for (at, byte) in writes(p.code, 0) {
            bytes[at] = byte;
        }
        if let Some(added) = &p.added {
            let to = &mut bytes[added.at..added.at + added.bytes.len()];
            to.copy_from_slice(added.bytes);
            for &(at, n) in p.selectors {
                if let Some(sel) = selector(n) {
                    to[at..at + 2].copy_from_slice(&sel.to_le_bytes());
                }
            }
            for &(at, module, ordinal) in p.imports {
                if let Some(address) = import(module, ordinal) {
                    to[at..at + 4].copy_from_slice(&address.to_le_bytes());
                }
            }
        }
    }
    Some(true)
}

/// Whether `path` names the file `program` and, with `beside`, a file of
/// that name is in the same directory: `is_file` says whether a path
/// names a file.
fn is_program(
    path: &str,
    program: &str,
    beside: Option<&str>,
    is_file: &impl Fn(&str) -> bool,
) -> bool {
    let upper = path.to_ascii_uppercase();
    let name = upper.rsplit(&['\\', '/', ':'][..]).next().unwrap_or("");
    let dir = &path[..path.len() - name.len()];
    name == program && beside.is_none_or(|other| is_file(&format!("{dir}{other}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The memory fixes ([`Kind::MemoryAtSoundReset`]), each with its code.
    fn memory_codes() -> impl Iterator<Item = (&'static Fix, &'static CodePatch)> {
        FIXES.iter().filter_map(|fix| match fix.kind {
            Kind::MemoryAtSoundReset(code) => Some((fix, code)),
            Kind::SkipAtExec { .. }
            | Kind::DosProgramAtLoad { .. }
            | Kind::FileAtRead { .. }
            | Kind::Win32ProgramAtLoad { .. }
            | Kind::Win32BuildsAtLoad(_)
            | Kind::Win32ProgramAfterDecrypt { .. }
            | Kind::Shims { .. }
            | Kind::Win16ProgramAtLoad { .. } => None,
        })
    }

    /// Every fix that patches bytes, in memory or in a program's file,
    /// each with its code.
    fn all_codes() -> impl Iterator<Item = (&'static Fix, &'static CodePatch)> {
        FIXES.iter().flat_map(|fix| match fix.kind {
            Kind::MemoryAtSoundReset(code) => vec![(fix, code)],
            Kind::DosProgramAtLoad { programs, .. } => {
                programs.iter().map(|&(_, code)| (fix, code)).collect()
            }
            Kind::FileAtRead { code, .. }
            | Kind::Win32ProgramAtLoad { code, .. }
            | Kind::Win32ProgramAfterDecrypt { code, .. } => vec![(fix, code)],
            Kind::Win32BuildsAtLoad(builds) => builds.iter().map(|b| (fix, b.code)).collect(),
            Kind::Win16ProgramAtLoad { patches, .. } => {
                patches.iter().map(|p| (fix, p.code)).collect()
            }
            Kind::SkipAtExec { .. } | Kind::Shims { .. } => vec![],
        })
    }

    /// The code's pieces, checks and patches' old bytes.
    fn pieces(code: &CodePatch) -> impl Iterator<Item = &Bytes> {
        code.checks
            .iter()
            .chain(code.patches.iter().map(|(old, _)| old))
    }

    /// `len` zeros with a copy of the code's pieces at `base`.
    fn placed(code: &CodePatch, base: usize, len: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; len];
        for b in pieces(code) {
            bytes[base + b.at..base + b.at + b.bytes.len()].copy_from_slice(b.bytes);
        }
        bytes
    }

    /// A copy of the code's pieces at `base` in 640 KB of zeros.
    fn memory(code: &CodePatch, base: usize) -> Vec<u8> {
        placed(code, base, 0xA0000)
    }

    fn names(found: &[(&Fix, &CodePatch, usize)]) -> Vec<(&'static str, usize)> {
        found
            .iter()
            .map(|(fix, _, base)| (fix.name, *base))
            .collect()
    }

    #[test]
    fn names_are_unique() {
        for (i, fix) in FIXES.iter().enumerate() {
            assert!(
                FIXES[..i].iter().all(|other| other.name != fix.name),
                "{}",
                fix.name
            );
            assert_eq!(by_name(fix.name).map(|f| f.game), Some(fix.game));
        }
    }

    /// Two Win16 fixes for one program that both added code past the end
    /// of one segment would write it to the same place, as each finds the
    /// added code at the size the file gives the segment.
    #[test]
    fn win16_fixes_add_code_to_different_segments() {
        let mut seen: Vec<(&str, usize, u8, &str)> = Vec::new();
        for fix in FIXES {
            let Kind::Win16ProgramAtLoad {
                program,
                size,
                patches,
            } = fix.kind
            else {
                continue;
            };
            for p in patches.iter().filter(|p| p.added.is_some()) {
                if let Some(other) = seen
                    .iter()
                    .find(|s| (s.0, s.1, s.2) == (program, size, p.segment))
                {
                    panic!("{} and {} add code to one segment", other.3, fix.name);
                }
                seen.push((program, size, p.segment, fix.name));
            }
        }
    }

    /// The almanac takes a report's fix names only as 1 to 64 lower-case
    /// letters, digits and dashes (rust-dos-almanac's
    /// `reports::game_fixes`), and refuses the whole report otherwise.
    #[test]
    fn names_are_what_the_almanac_takes() {
        for fix in FIXES {
            let plain = fix
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            assert!(plain && (1..=64).contains(&fix.name.len()), "{}", fix.name);
        }
    }

    #[test]
    fn finds_each_code_wherever_it_is_loaded() {
        for (fix, code) in memory_codes() {
            for base in [0x1_2340, 0x8_0000] {
                let ram = memory(code, base);
                assert_eq!(names(&find_code(&ram, |_| true)), [(fix.name, base)]);
            }
        }
    }

    #[test]
    fn leaves_code_that_differs_in_any_piece() {
        let base = 0x2_0000;
        for (fix, code) in memory_codes() {
            for b in pieces(code) {
                let mut ram = memory(code, base);
                ram[base + b.at + b.bytes.len() - 1] ^= 1;
                assert!(
                    find_code(&ram, |_| true).is_empty(),
                    "{} found with {:04X} changed",
                    fix.name,
                    b.at
                );
            }
        }
        assert!(find_code(&vec![0u8; 0xA0000], |_| true).is_empty());
    }

    #[test]
    fn leaves_code_that_is_already_set_up() {
        let base = 0x5_DA00;
        for (fix, code) in memory_codes() {
            let mut ram = memory(code, base);
            // IRQ 7's vector (int 0Fh) at the handler, as 5DA0:offset.
            let vector = 0x0F * 4;
            let offset = code.irq_handler.unwrap_or(0x444B) as u16;
            ram[vector..vector + 2].copy_from_slice(&offset.to_le_bytes());
            ram[vector + 2..vector + 4].copy_from_slice(&0x5DA0u16.to_le_bytes());
            // A patch that doesn't depend on the set-up still goes in.
            let want = if code.irq_handler.is_some() {
                vec![]
            } else {
                vec![(fix.name, base)]
            };
            assert_eq!(names(&find_code(&ram, |_| true)), want, "{}", fix.name);
        }
    }

    #[test]
    fn finds_every_copy() {
        for (fix, code) in memory_codes() {
            let mut ram = memory(code, 0x1_0000);
            let other = memory(code, 0x4_0000);
            ram[0x4_0000..].copy_from_slice(&other[0x4_0000..]);
            assert_eq!(
                names(&find_code(&ram, |_| true)),
                [(fix.name, 0x1_0000), (fix.name, 0x4_0000)]
            );
        }
    }

    #[test]
    fn leaves_fixes_that_are_turned_off() {
        let base = 0x3_0000;
        for (fix, code) in memory_codes() {
            let ram = memory(code, base);
            assert!(find_code(&ram, |_| false).is_empty());
            let off = vec![fix.name.to_string()];
            assert!(find_code(&ram, |f| enabled(f, true, None, &off)).is_empty());
            let others = vec!["no-such-fix".to_string()];
            assert_eq!(
                find_code(&ram, |f| enabled(f, true, None, &others)).len(),
                1
            );
        }
    }

    /// A `game_fixes` list: a memory fix it doesn't name isn't searched for
    /// or applied where its code is, one it names is, and `game_fixes_off`
    /// still leaves one out.
    #[test]
    fn a_list_allows_only_its_fixes() {
        let base = 0x3_0000;
        for (fix, code) in memory_codes() {
            let ram = memory(code, base);
            let own = [fix.name.to_string()];
            let other = FIXES.iter().find(|other| other.name != fix.name).unwrap();
            let others = [other.name.to_string()];
            let none: [String; 0] = [];
            for (only, off, found) in [
                (&own[..], &none[..], 1),
                (&others[..], &none[..], 0),
                (&none[..], &none[..], 0),
                (&own[..], &own[..], 0),
            ] {
                let found_now = find_code(&ram, |f| enabled(f, true, Some(only), off)).len();
                assert_eq!(found_now, found, "{}: only {only:?}, off {off:?}", fix.name);
            }
            // `game_fixes=false` turns a listed fix off too.
            assert!(find_code(&ram, |f| enabled(f, false, Some(&own), &none)).is_empty());
        }
    }

    /// The fixes of a list that name a program are logged when it starts
    /// and doesn't match: by its size, or its code.
    #[test]
    fn listed_fixes_that_miss_their_program() {
        let only = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let names = |misses: Vec<&Fix>| misses.iter().map(|f| f.name).collect::<Vec<_>>();
        let nfl = by_name("nfl-football-win31-ticks").unwrap();
        let Kind::Shims { program, size, .. } = nfl.kind else {
            panic!("{} isn't a fix of shims", nfl.name);
        };
        let list = only(&[nfl.name]);
        let path = format!("C:\\NFL\\{program}");
        let no_file = |_: &str| false;
        // Its own size: it applies, so nothing to say.
        let file = vec![0u8; size];
        assert!(listed_misses(Start::Win16, &path, &file, no_file, &list).is_empty());
        // Another size: the line.
        let other = vec![0u8; size + 1];
        assert_eq!(
            names(listed_misses(Start::Win16, &path, &other, no_file, &list)),
            [nfl.name]
        );
        // Another program, or no list naming it: nothing.
        let elsewhere = listed_misses(Start::Win16, "C:\\OTHER.EXE", &other, no_file, &list);
        assert!(elsewhere.is_empty());
        let unlisted = only(&["whales-voyage-vesa-intro"]);
        assert!(listed_misses(Start::Win16, &path, &other, no_file, &unlisted).is_empty());
        // A Win16 program's fixes are its task's, not the DOS loader's.
        assert!(listed_misses(Start::Dos, &path, &other, no_file, &list).is_empty());

        // A program DOS patches as it loads: its name with the code the fix
        // looks for, and the file beside it, applies; zeros don't.
        let whales = by_name("whales-voyage-vesa-intro").unwrap();
        let Kind::DosProgramAtLoad { programs, beside } = whales.kind else {
            panic!("{} isn't a fix at load", whales.name);
        };
        let (program, code) = programs[0];
        let list = only(&[whales.name]);
        let path = format!("C:\\WV\\{program}");
        let shipped = placed(code, 0, code_span(code).end + 16);
        let beside_it = |p: &str| p.ends_with(beside.unwrap());
        let missed = |file: &[u8], is_file: &dyn Fn(&str) -> bool| {
            names(listed_misses(Start::Dos, &path, file, is_file, &list))
        };
        assert!(missed(&shipped, &beside_it).is_empty());
        assert_eq!(missed(&shipped, &no_file), [whales.name]);
        assert_eq!(missed(&vec![0u8; shipped.len()], &beside_it), [whales.name]);
    }

    #[test]
    fn patches_once() {
        let base = 0x3_0000;
        for (fix, code) in memory_codes() {
            let mut ram = memory(code, base);
            let found = find_code(&ram, |_| true);
            let &[(_, found_code, at)] = found.as_slice() else {
                panic!("{}: {:?}", fix.name, names(&found));
            };
            for (addr, byte) in writes(found_code, at).collect::<Vec<_>>() {
                ram[addr] = byte;
            }
            for (old, new) in code.patches {
                assert_eq!(&ram[base + old.at..base + old.at + new.len()], *new);
            }
            assert!(
                find_code(&ram, |_| true).is_empty(),
                "{} is found again once patched",
                fix.name
            );
        }
    }

    #[test]
    fn patches_keep_their_lengths_and_stay_apart() {
        for (fix, code) in all_codes() {
            let mut all: Vec<_> = pieces(code).collect();
            all.sort_by_key(|b| b.at);
            for pair in all.windows(2) {
                assert!(
                    pair[0].at + pair[0].bytes.len() <= pair[1].at,
                    "{} overlaps at {:04X}",
                    fix.name,
                    pair[1].at
                );
            }
            for (old, new) in code.patches.iter().chain(code.data) {
                assert_eq!(old.bytes.len(), new.len(), "{} at {:04X}", fix.name, old.at);
            }
            for (old, _) in code.data {
                assert!(
                    all.iter().all(|b| b.at + b.bytes.len() <= old.at
                        || old.at + old.bytes.len() <= b.at),
                    "{}'s data at {:04X} overlaps its code",
                    fix.name,
                    old.at
                );
            }
        }
    }

    #[test]
    fn only_memory_fixes_have_data() {
        // `Kind::DosProgramAtLoad`, `Kind::FileAtRead`,
        // `Kind::Win32ProgramAtLoad`, `Kind::Win32BuildsAtLoad` and
        // `Kind::Win32ProgramAfterDecrypt` patch files and images, which
        // never apply `CodePatch::data`: data listed there would do nothing.
        for fix in FIXES {
            let files: Vec<&CodePatch> = match fix.kind {
                Kind::DosProgramAtLoad { programs, .. } => {
                    programs.iter().map(|&(_, c)| c).collect()
                }
                Kind::FileAtRead { code, .. }
                | Kind::Win32ProgramAtLoad { code, .. }
                | Kind::Win32ProgramAfterDecrypt { code, .. } => vec![code],
                Kind::Win32BuildsAtLoad(builds) => builds.iter().map(|b| b.code).collect(),
                Kind::Win16ProgramAtLoad { patches, .. } => {
                    patches.iter().map(|p| p.code).collect()
                }
                Kind::MemoryAtSoundReset(_) | Kind::SkipAtExec { .. } | Kind::Shims { .. } => {
                    vec![]
                }
            };
            for code in files {
                assert!(code.data.is_empty(), "{} has data it never writes", fix.name);
            }
        }
    }

    #[test]
    fn data_is_rewritten_only_where_it_is_as_listed() {
        let base = 0x3_0000;
        for (fix, code) in memory_codes().filter(|(_, code)| !code.data.is_empty()) {
            let mut ram = memory(code, base);
            let all: Vec<_> = data_writes(&ram, code, base).collect();
            let want: usize = code.data.iter().map(|(_, new)| new.len()).sum();
            assert_eq!(all.len(), want, "{}", fix.name);
            for (old, _) in code.data {
                ram[base + old.at] ^= 1;
            }
            assert_eq!(data_writes(&ram, code, base).count(), 0, "{}", fix.name);
            // The code is still the fix's.
            assert_eq!(names(&find_code(&ram, |_| true)), [(fix.name, base)]);
        }
    }

    #[test]
    fn skips_microproses_helpers_at_exec() {
        let only = |files: &'static [&'static str]| move |path: &str| files.contains(&path);
        let skip =
            |path, files| skip_at_exec(path, only(files), |_| true).map(|(f, code)| (f.name, code));
        assert_eq!(
            skip("C:\\F117\\DSWAP.EXE", &[]),
            Some(("microprose-dswap", 1))
        );
        assert_eq!(skip("dswap.exe", &[]), Some(("microprose-dswap", 1)));
        assert_eq!(
            skip("C:\\F117\\player.exe", &["C:\\F117\\DSWAP.EXE"]),
            Some(("microprose-player", 0))
        );
        // Millennia's PLAYER.EXE has no DSWAP.EXE beside it.
        assert_eq!(skip("C:\\MILL\\PLAYER.EXE", &["C:\\F117\\DSWAP.EXE"]), None);
        assert_eq!(skip("C:\\F117\\F117.COM", &["C:\\F117\\DSWAP.EXE"]), None);
        let off = vec!["microprose-dswap".to_string()];
        assert!(skip_at_exec("DSWAP.EXE", |_| false, |f| enabled(f, true, None, &off)).is_none());
        assert!(skip_at_exec("DSWAP.EXE", |_| false, |f| enabled(f, false, None, &[])).is_none());
    }

    /// A program file of zeros, a little longer than the code's last
    /// piece, with the code's pieces in it.
    fn file(code: &CodePatch) -> Vec<u8> {
        let end = pieces(code).map(|b| b.at + b.bytes.len()).max().unwrap();
        placed(code, 0, end + 0x40)
    }

    #[test]
    fn patches_a_program_as_it_loads() {
        // The fixes that patch a program as it loads, each with its
        // program, the file that has to be beside it and its code.
        let at_load: Vec<_> = FIXES
            .iter()
            .flat_map(|fix| match fix.kind {
                Kind::DosProgramAtLoad { programs, beside } => programs
                    .iter()
                    .map(|&(program, code)| (fix, program, beside, code))
                    .collect(),
                _ => vec![],
            })
            .collect();
        assert!(!at_load.is_empty());
        for (fix, program, beside, code) in at_load {
            let bytes = file(code);
            let dir = "C:\\GAME\\";
            let path = format!("{dir}{}", program.to_ascii_lowercase());
            let other = beside.map(|beside| format!("{dir}{beside}"));
            let is_file = |p: &str| other.as_ref().is_some_and(|o| p.eq_ignore_ascii_case(o));
            let (found, patched) = patch_at_load(&path, &bytes, is_file, |_| true).unwrap();
            assert_eq!(found.name, fix.name);
            assert_eq!(patched.len(), bytes.len());
            for (old, new) in code.patches {
                assert_eq!(&patched[old.at..old.at + new.len()], *new, "{}", fix.name);
            }
            // Patched once: the result isn't the file as the game shipped it.
            assert!(patch_at_load(&path, &patched, is_file, |_| true).is_none());
            // Not without the file beside it, with the fix off, or under
            // another name.
            if beside.is_some() {
                assert!(patch_at_load(&path, &bytes, |_| false, |_| true).is_none());
            }
            let off = vec![fix.name.to_string()];
            assert!(
                patch_at_load(&path, &bytes, is_file, |f| enabled(f, true, None, &off)).is_none()
            );
            let renamed = format!("{dir}OTHER.EXE");
            assert!(patch_at_load(&renamed, &bytes, is_file, |_| true).is_none());
            // Not when any piece differs, or the file is too short for it.
            for b in pieces(code) {
                let mut changed = bytes.clone();
                changed[b.at] ^= 1;
                assert!(patch_at_load(&path, &changed, is_file, |_| true).is_none());
                let short = &bytes[..b.at + b.bytes.len() - 1];
                assert!(patch_at_load(&path, short, is_file, |_| true).is_none());
            }
        }
    }

    #[test]
    fn lands_of_lore_2_gets_32_mb_of_virtual_memory() {
        let Kind::DosProgramAtLoad { programs, .. } = by_name("lol2-virtual-size").unwrap().kind
        else {
            panic!("lol2-virtual-size patches the launchers as they load");
        };
        let is_file = |p: &str| p == "LOLG.DAT";
        // Each launcher, with where its string starts in the file.
        for (program, at) in [("LOLG.EXE", 0x481), ("SETUPG.EXE", 0x441)] {
            let (_, code) = programs.iter().find(|(name, _)| *name == program).unwrap();
            let bytes = file(code);
            let (_, patched) = patch_at_load(program, &bytes, is_file, |_| true).unwrap();
            assert_eq!(
                &patched[at..at + 89],
                b"DOS4GVM=VirtualMemory:ON,VirtualSize:32M,SwapFileName:lolgswap.swp,SwapMin:20M,SwapInc:0\0",
                "{program}"
            );
            // Each launcher's code is its own.
            let other = if program == "LOLG.EXE" {
                "SETUPG.EXE"
            } else {
                "LOLG.EXE"
            };
            assert!(patch_at_load(other, &bytes, is_file, |_| true).is_none());
        }
    }

    /// A Win32 program file of `size` bytes at 400000h with the code's
    /// pieces in its one section, at 1000h.
    fn win32_file(code: &CodePatch, size: usize) -> Vec<u8> {
        let end = pieces(code).map(|b| b.at + b.bytes.len()).max().unwrap();
        let section = placed(code, 0, end + 0x40).split_off(0x1000);
        let mut b = rust_dos_pe::Builder::exe(0x40_0000);
        assert_eq!(b.section(".text", &section, rust_dos_pe::SCN_CODE), 0x1000);
        b.entry(0x1000);
        let mut file = b.build();
        assert!(file.len() <= size);
        file.resize(size, 0);
        file
    }

    #[test]
    fn patches_a_win32_program_as_it_loads() {
        let win32: Vec<_> = FIXES
            .iter()
            .flat_map(|fix| fix.win32_builds().map(move |build| (fix, build)))
            .collect();
        assert!(!win32.is_empty());
        for (fix, build) in win32 {
            let Win32Build {
                program,
                size,
                code,
                ..
            } = build;
            let bytes = win32_file(code, size);
            let path = format!("C:\\GAME\\{}", program.to_ascii_lowercase());
            let headers = rust_dos_pe::Headers::parse(&bytes).unwrap();
            let offset = |rva: usize| rva - 0x1000 + headers.sections[0].raw_offset as usize;
            let (found, patched) = patch_win32(&path, &bytes, |_| true).unwrap();
            let found: Vec<_> = found.iter().map(|(fix, b)| (fix.name, b.build)).collect();
            assert_eq!(found, [(fix.name, build.build)]);
            assert_eq!(patched.len(), bytes.len());
            for (old, new) in code.patches {
                let at = offset(old.at);
                assert_eq!(&patched[at..at + new.len()], *new, "{}", fix.name);
            }
            // Patched once.
            assert!(patch_win32(&path, &patched, |_| true).is_none());
            // Not with the fix off, under another name, or of another
            // size.
            let off = vec![fix.name.to_string()];
            assert!(patch_win32(&path, &bytes, |f| enabled(f, true, None, &off)).is_none());
            assert!(patch_win32("C:\\GAME\\OTHER.EXE", &bytes, |_| true).is_none());
            let mut longer = bytes.clone();
            longer.push(0);
            assert!(patch_win32(&path, &longer, |_| true).is_none());
            // Not when any piece differs.
            for b in pieces(code) {
                let mut changed = bytes.clone();
                changed[offset(b.at)] ^= 1;
                assert!(patch_win32(&path, &changed, |_| true).is_none());
            }
        }
    }

    /// A fix that took the place of others still has their names, in the
    /// lists and in a save state, for each of its builds.
    #[test]
    fn an_old_name_means_the_fix_that_took_its_place() {
        for &(old, now) in OLD_NAMES {
            let fix = by_name(old).unwrap();
            assert_eq!(fix.name, now);
            assert!(FIXES.iter().all(|fix| fix.name != old), "{old}");
            let list = [old.to_string()];
            assert!(enabled(fix, true, Some(&list), &[]));
            assert!(!enabled(fix, true, None, &list));
            for build in fix.win32_builds() {
                let path = format!("C:\\GAME\\{}", build.program);
                let mut bytes = win32_file(build.code, build.size);
                let only = |f: &Fix| enabled(f, true, Some(&list), &[]);
                assert!(patch_win32(&path, &bytes, only).is_some());
                let listed = |bytes: &[u8]| {
                    listed_misses(Start::Win32, &path, bytes, |_| false, &list).len()
                };
                assert_eq!(listed(&bytes), 0);
                bytes.push(0);
                assert_eq!(listed(&bytes), 1);
            }
        }
    }

    /// A file with the code of one of its fixes and not the other's gets
    /// the one, and the log can name the other.
    #[test]
    fn a_win32_file_takes_and_misses_each_fix_by_itself() {
        let fixes = ["messiah-music-loop", "messiah-stereo"];
        let names = |found: Vec<&Fix>| found.iter().map(|f| f.name).collect::<Vec<_>>();
        for (own, other) in [(fixes[0], fixes[1]), (fixes[1], fixes[0])] {
            let build = by_name(own).unwrap().win32_builds().next().unwrap();
            let Win32Build {
                program,
                size,
                code,
                ..
            } = build;
            let bytes = win32_file(code, size);
            let path = format!("C:\\GAME\\{program}");
            let (found, _) = patch_win32(&path, &bytes, |_| true).unwrap();
            assert_eq!(names(found.iter().map(|(fix, _)| *fix).collect()), [own]);
            assert_eq!(names(library_misses(&path, &bytes, |_| true)), [other]);
            let off = [other.to_string()];
            let on = |f: &Fix| enabled(f, true, None, &off);
            assert!(library_misses(&path, &bytes, on).is_empty());
            let list = fixes.map(String::from);
            let listed = listed_misses(Start::Win32, &path, &bytes, |_| false, &list);
            assert_eq!(names(listed), [other]);
        }
    }

    /// Two fixes for one file each check it as it shipped, so neither
    /// would notice that the other changes what it checks or patches.
    #[test]
    fn fixes_for_one_win32_file_do_not_overlap() {
        let mut files: Vec<(&str, Win32Build)> = Vec::new();
        let mut shared = 0;
        let all = FIXES
            .iter()
            .flat_map(|fix| fix.win32_builds().map(move |build| (fix, build)));
        for (fix, file) in all {
            let range = |b: &Bytes| b.at..b.at + b.bytes.len();
            for &(other, other_file) in &files {
                if (other_file.program, other_file.size) != (file.program, file.size) {
                    continue;
                }
                // Two builds can have one name and size, and no file is both.
                let (build, other_build) = (file.build, other_file.build);
                if !build.is_empty() && !other_build.is_empty() && build != other_build {
                    continue;
                }
                shared += 1;
                let (code, other_code) = (file.code, other_file.code);
                for (a, b) in [(code, other_code), (other_code, code)] {
                    for (old, _) in a.patches {
                        let old = range(old);
                        for piece in pieces(b).map(range) {
                            assert!(
                                old.end <= piece.start || piece.end <= old.start,
                                "{} and {other}: {old:x?} and {piece:x?}",
                                fix.name
                            );
                        }
                    }
                }
            }
            files.push((fix.name, file));
        }
        assert!(shared > 0, "Messiah's two are for one file");
    }

    #[test]
    fn patches_what_dos_reads_of_a_file() {
        let at_read: Vec<_> = FIXES
            .iter()
            .filter_map(|fix| match fix.kind {
                Kind::FileAtRead {
                    program,
                    size,
                    code,
                } => Some((fix, program, size, code)),
                _ => None,
            })
            .collect();
        assert!(!at_read.is_empty());
        for (fix, program, size, code) in at_read {
            // The part of the file that holds the pieces: a game's data
            // file can have over 100 MB.
            let span = code_span(code);
            assert!(span.end <= size, "{}", fix.name);
            let start = span.start;
            let mut bytes = vec![0u8; span.len()];
            for b in pieces(code) {
                bytes[b.at - start..][..b.bytes.len()].copy_from_slice(b.bytes);
            }
            let path = format!("D:\\LAUNCH\\{}", program.to_ascii_lowercase());
            let candidate = |path: &str, size: usize| {
                read_candidate(size as u64, || Some(path.to_string())).is_some()
            };
            let found = |path: &str, bytes: &[u8]| {
                let mut read = read(bytes);
                read_fix(path, size, |at, buf| read(at - start, buf))
            };
            assert!(candidate(&path, size), "{}", fix.name);
            assert_eq!(found(&path, &bytes).map(|f| f.name), Some(fix.name));
            // Read whole, and in parts that cut through the patches, the
            // file comes out patched in the same places.
            let mut whole = bytes.clone();
            patch_read(fix, start as u64, &mut whole);
            for (old, new) in code.patches {
                assert_eq!(&whole[old.at - start..][..new.len()], *new, "{}", fix.name);
            }
            for step in [3, 4093] {
                let mut parts = Vec::new();
                for (i, chunk) in bytes.chunks(step).enumerate() {
                    let at = (start + i * step) as u64;
                    let mut chunk = chunk.to_vec();
                    assert!(read_unchanged(fix, at, &chunk), "{}", fix.name);
                    patch_read(fix, at, &mut chunk);
                    parts.extend(chunk);
                }
                assert_eq!(parts, whole, "{}", fix.name);
            }
            // Patched once: the result isn't the file as the game shipped it.
            assert!(found(&path, &whole).is_none());
            // Not under another name, or of another size, which doesn't
            // ask for the path.
            assert!(!candidate("D:\\LAUNCH\\OTHER.EXE", size));
            assert!(found("D:\\LAUNCH\\OTHER.EXE", &bytes).is_none());
            assert!(read_candidate(size as u64 + 1, || panic!("asked for the path")).is_none());
            assert!(read_fix(&path, size + 1, |_, _| panic!("read the file")).is_none());
            // Not when a piece can't be read.
            assert!(read_fix(&path, size, |_, _| false).is_none());
            // Not when any piece differs, and a read that covers the
            // changed byte shows the file was written since its check.
            for b in pieces(code) {
                let at = b.at - start;
                bytes[at] ^= 1;
                assert!(found(&path, &bytes).is_none(), "{}", fix.name);
                assert!(!read_unchanged(fix, b.at as u64, &bytes[at..at + 1]));
                assert!(read_unchanged(fix, start as u64, &bytes[..at]));
                bytes[at] ^= 1;
            }
        }
    }

    /// Reads of `image` by RVA, for `code_is_shipped`.
    fn read(image: &[u8]) -> impl FnMut(usize, &mut [u8]) -> bool + '_ {
        move |at, buf| match image.get(at..at + buf.len()) {
            Some(bytes) => {
                buf.copy_from_slice(bytes);
                true
            }
            None => false,
        }
    }

    #[test]
    fn finds_a_decrypted_program_by_name_and_size_and_checks_its_code() {
        let decrypted: Vec<_> = FIXES
            .iter()
            .filter_map(|fix| match fix.kind {
                Kind::Win32ProgramAfterDecrypt {
                    program,
                    size,
                    code,
                } => Some((fix, program, size, code)),
                _ => None,
            })
            .collect();
        assert!(!decrypted.is_empty());
        for (fix, program, size, code) in decrypted {
            let path = format!("C:\\GAME\\{}", program.to_ascii_lowercase());
            let (found, found_code) = decrypted_fix(&path, size, |_| true).unwrap();
            assert_eq!(found.name, fix.name);
            assert_eq!(code_span(found_code), code_span(code));
            // Not with the fix off, under another name, or of another
            // size.
            let off = vec![fix.name.to_string()];
            assert!(decrypted_fix(&path, size, |f| enabled(f, true, None, &off)).is_none());
            assert!(decrypted_fix("C:\\GAME\\OTHER.EXE", size, |_| true).is_none());
            assert!(decrypted_fix(&path, size + 1, |_| true).is_none());
            // The code as it shipped, by RVA, over the span of its pieces.
            let span = code_span(code);
            let image = placed(code, 0, span.end);
            assert!(code_is_shipped(code, read(&image)));
            // Not when any piece differs, as it does while it is still
            // encrypted, nor once it is patched, nor where it can't be read.
            for b in pieces(code) {
                let mut changed = image.clone();
                changed[b.at] ^= 1;
                assert!(!code_is_shipped(code, read(&changed)));
            }
            let mut patched = image.clone();
            for (at, byte) in writes(code, 0) {
                patched[at] = byte;
            }
            assert!(!code_is_shipped(code, read(&patched)));
            assert!(!code_is_shipped(code, read(&image[..span.end - 1])));
            assert!(span.start > 0 && span.end > span.start, "{}", fix.name);
        }
    }

    #[test]
    fn gives_win32_shims_to_a_program_of_its_name_and_size() {
        let shimmed: Vec<_> = FIXES
            .iter()
            .filter_map(|fix| match fix.kind {
                Kind::Shims {
                    program,
                    size,
                    shims,
                } => Some((fix, program, size, shims)),
                _ => None,
            })
            .collect();
        assert!(!shimmed.is_empty());
        for (fix, program, size, shims) in shimmed {
            assert!(!shims.is_empty(), "{}", fix.name);
            let path = format!("C:\\GAME\\{}", program.to_ascii_lowercase());
            let found = win32_shims(&path, size, |_| true);
            let names: Vec<_> = found.iter().map(|(f, _)| f.name).collect();
            assert_eq!(names, [fix.name]);
            assert_eq!(found[0].1, shims);
            // Not with the fix off, under another name, or of another
            // size.
            let off = vec![fix.name.to_string()];
            assert!(win32_shims(&path, size, |f| enabled(f, true, None, &off)).is_empty());
            assert!(win32_shims("C:\\GAME\\OTHER.EXE", size, |_| true).is_empty());
            assert!(win32_shims(&path, size + 1, |_| true).is_empty());
        }
    }
}
