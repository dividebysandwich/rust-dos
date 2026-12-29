//! GLIDE2X.DLL: 3dfx's Glide 2.x, the library Windows games of 1996 to
//! 1999 drew on a Voodoo with, written against the emulated Voodoo's
//! registers as 3dfx's own library was against the card. GLIDE3X.DLL,
//! Glide 3, is the same library with Glide 3's functions (`glide3`).
//!
//! It has three layers:
//!
//! * `hw`: the card. Which board the machine has, its registers, its
//!   texture memory and linear frame buffer, and its display: a Voodoo
//!   Graphics or Voodoo2 add-on card takes the monitor from the VGA
//!   through its pass-through and gives it back; a Banshee or Voodoo3
//!   switches to a mode of its own, with the 3D engine's buffers in its
//!   memory, and back to the mode it was in.
//! * `api`: Glide's functions with Rust types, which keep Glide's
//!   shadows of the card's registers in `State` and write the card the
//!   way 3dfx's library did: combine units, blending, depth, fog, clip,
//!   triangles through the card's triangle setup registers, texture
//!   downloads, buffer clears and swaps, and the linear frame buffer.
//!   It also has what Direct3D's HAL needs of the card beside Glide's
//!   functions: drawing into a buffer at an address of the Banshee's
//!   memory, a depth buffer at another, and reading back a rectangle of
//!   a buffer.
//! * `exports`: GLIDE2X.DLL's functions by their stdcall names
//!   (`_grDrawTriangle@12`), which read what the program passes and call
//!   `api`, `gu`, Glide's utility functions (fog tables, the texture
//!   memory manager, clipped triangles), and `file3df`, the 3DF texture
//!   files gu3dfGetInfo and gu3dfLoad read.
//!
//! * `window`: what Windows and the program's window are told of the mode
//!   that Glide sets on a Banshee or Voodoo3.
//!
//! The process that opened the card (grSstWinOpen) owns it until it
//! closes it or ends; its end gives the screen back as grSstWinClose
//! does.
//!
//! ("Video" in docs/builtin-windows-architecture.md.)

pub mod api;
mod exports;
mod file3df;
mod glide3;
mod gu;
pub mod hw;
pub mod window;

use super::stubs::Dll;
use crate::cpu::Cpu;
use crate::savestate::Since;

pub static DLL: Dll = Dll {
    name: "GLIDE2X.DLL",
    base: 0xBFB0_0000,
    apis: exports::APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

/// GLIDE3X.DLL, beside GLIDE2X.DLL in the space the latter leaves.
pub static DLL3: Dll = Dll {
    name: "GLIDE3X.DLL",
    base: 0xBFB4_0000,
    apis: glide3::APIS,
    vars: glide3::VARS,
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

/// Whether `name` is one of Glide's DLLs, which are there with a 3dfx
/// card alone, as 3dfx's driver brings them.
pub fn is_glide(name: &str) -> bool {
    name == DLL.name || name == DLL3.name
}

/// Glide's state: the system's, as there is one card.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The process that has the Voodoo open (grSstWinOpen), or 0.
    pub owner: u32,
    /// The display the card shows and the buffers it draws into.
    pub screen: hw::Screen,
    /// Glide's shadows of the card's registers and its own settings.
    pub gc: api::Context,
    /// The utility library's texture memory manager.
    pub gu: gu::Gu,
    /// Glide 3's own state.
    pub g3: glide3::State,
    /// The window that grSstWinOpen made as large as its mode, and the
    /// mode's size.
    pub window: Since<{ window::WINDOW_SAVED }, window::Resized>,
}

crate::state_fields!(State {
    owner,
    screen,
    gc,
    gu,
    g3,
    window
});

pub fn state(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.glide
}

/// A process ended: the Voodoo it had open is closed, and the screen is
/// given back. Its memory, and its views of the card with it, is gone
/// already. So is its copy of GLIDE3X.DLL's data, where 3dfx's library
/// keeps Glide 3's vertex layout and depth range: if it had the DLL
/// (`had_glide3`), the next program starts without them, unless another
/// process has the card open and the state is that process's. The last
/// display's texture memory goes in the same way with a process that had
/// either library (`had_glide`).
pub fn process_ended(cpu: &mut Cpu, pid: u32, had_glide: bool, had_glide3: bool) {
    let owner = state(cpu).owner;
    if owner == pid {
        let s = state(cpu);
        s.screen.view = hw::View::default();
        s.screen.pipe_view = hw::View::default();
        *s.window = Default::default();
        api::close(cpu);
    }
    if had_glide && (owner == 0 || owner == pid) {
        state(cpu).screen.tex_size = [0; 2];
    }
    if had_glide3 && (owner == 0 || owner == pid) {
        state(cpu).g3 = glide3::State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that never had Glide can end beside a game whose display is
    /// closed, and the game's grTexMaxAddress stays. It goes with the game.
    #[test]
    fn another_programs_end_leaves_the_last_displays_texture_memory() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        state(&mut cpu).screen.tex_size = [0x69_E800; 2];
        process_ended(&mut cpu, 7, false, false);
        assert_eq!(state(&mut cpu).screen.tex_size, [0x69_E800; 2]);
        process_ended(&mut cpu, 8, true, false);
        assert_eq!(state(&mut cpu).screen.tex_size, [0; 2]);
    }
}
