//! A 3dfx Voodoo Graphics (SST-1): the PCI card DOS and Windows 95 games
//! program through Glide, which draws textured, shaded, depth-buffered
//! triangles into its own frame buffer and puts that on the monitor in
//! place of the VGA's picture, which it otherwise passes through.
//!
//! The card is a port of DOSBox-X's Voodoo emulation (voodoo_emu.cpp,
//! voodoo_interface.cpp, voodoo.cpp and the SST device of pci_bus.cpp),
//! itself MAME's SST-1 core by Aaron Giles, with what DOSBox-X leaves out
//! filled in from MAME: the gamma table (clutData), swaps that wait for the
//! vertical retrace as the swapbufferCMD asks, the pending swap count and
//! busy bits the status register reports meanwhile, and the vertical
//! retrace from the card's own video timing.
//!
//! The card sits on the PCI bus as device 0 (vendor 121Ah, device 0001h,
//! a multimedia video device), where DOSBox-X has it and so where a
//! Windows 95 installed there knows it. Its 16 MB BAR0 window holds the
//! registers (0-3FFFFFh), the linear frame buffer (400000h-7FFFFFh) and
//! the texture memory (800000h up).
//!
//! `voodoo_memory` gives it DOSBox-X's `voodoo_maxmem` board, a 4 MB frame
//! buffer and two texture units with 4 MB each, or a retail board's 2 MB
//! frame buffer and one texture unit with 2 MB.
//!
//! `voodoo_model=voodoo2` makes it a Voodoo2 (device 0002h, 8 or 12 MB),
//! which DOSBox-X doesn't have. Its parts come from the Voodoo2 Graphics
//! specification (revision 1.16), 3dfx's Glide 3 sources for it (cvg),
//! 86Box's Voodoo2 and MAME's voodoo_2 device: the command FIFO
//! (`cmdfifo`), the triangle setup engine (`tsu`), the 2D blitter
//! (`blit`), and the constants where the two chips differ (`chip`).

// The emulation is derived from MAME's 3dfx Voodoo emulation by Aaron
// Giles (voodoo.cpp and voodoo_2.cpp, license:BSD-3-Clause,
// copyright-holders:Aaron Giles), through DOSBox-X's copy, whose notice
// follows.
//
//     Copyright Aaron Giles
//     All rights reserved.
//
//     Redistribution and use in source and binary forms, with or without
//     modification, are permitted provided that the following conditions
//     are met:
//
//         * Redistributions of source code must retain the above
//           copyright notice, this list of conditions and the following
//           disclaimer.
//         * Redistributions in binary form must reproduce the above
//           copyright notice, this list of conditions and the following
//           disclaimer in the documentation and/or other materials
//           provided with the distribution.
//         * Neither the name 'MAME' nor the names of its contributors may
//           be used to endorse or promote products derived from this
//           software without specific prior written permission.
//
//     THIS SOFTWARE IS PROVIDED BY AARON GILES ''AS IS'' AND ANY EXPRESS
//     OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
//     WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
//     ARE DISCLAIMED. IN NO EVENT SHALL AARON GILES BE LIABLE FOR ANY
//     DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
//     DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
//     GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
//     INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
//     IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR
//     OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN
//     IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// DOSBox-X's voodoo_interface.cpp, voodoo.cpp and pci_bus.cpp are under the
// GPL 2.0 or later: Copyright (C) 2002-2021 The DOSBox Team.

pub mod backlog;
pub mod banshee;
pub mod blit;
pub mod chip;
pub mod cmdfifo;
pub mod float_triangle;
#[cfg(feature = "voodoo-gl")]
pub mod gl;
pub mod gpu;
pub mod lfb;
pub mod mem;
pub mod mirror;
pub mod overlay;
pub mod raster;
pub mod register;
pub mod regs;
mod replay;
pub mod setup;
pub mod tables;
pub mod texture;
pub mod tracker;
pub mod tsu;
pub mod watch;
pub mod workers;

use crate::savestate::{Reader, Result, State, StateError, Writer};
use crate::timer::PIT_HZ;
use crate::video::crt::CrtTiming;
use mem::Vram;
use raster::Stats;
use regs::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use texture::Tmu;
use backlog::{Access, Backlog, Footprint, TileLayout};
use workers::{Buffer, Job, Word};

/// The size of the card's memory window.
pub const WINDOW: u32 = 16 << 20;
/// Where the BIOS puts it (DOSBox-X's `VOODOO_INITIAL_LFB`).
pub const INITIAL_BASE: u32 = 0xD000_0000;

/// The chip a board carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Model {
    /// The Voodoo Graphics (SST-1).
    #[default]
    Voodoo1,
    /// The Voodoo2 (CVG): its command FIFO, triangle setup engine, 2D
    /// blitter and the rest it added.
    Voodoo2,
    /// The Banshee and Voodoo3 (`banshee`): the Voodoo2's 3D engine on a
    /// display adapter.
    Banshee,
}

impl Model {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "voodoo1" | "voodoo" | "1" => Some(Model::Voodoo1),
            "voodoo2" | "2" => Some(Model::Voodoo2),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Voodoo1 => "voodoo1",
            Model::Voodoo2 => "voodoo2",
            Model::Banshee => "banshee",
        }
    }
}

/// The boards: a Voodoo Graphics with 4 or 12 MB, a Voodoo2 with 8 or 12.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Board {
    /// 2 MB frame buffer, one texture unit with 2 MB (4 MB in all).
    Standard,
    /// 4 MB frame buffer, two texture units with 4 MB each (12 MB).
    #[default]
    Max,
    /// A Voodoo2: 4 MB frame buffer, two texture units with 2 MB each (8 MB).
    Voodoo2,
    /// A Voodoo2: 4 MB frame buffer, two texture units with 4 MB each (12 MB).
    Voodoo2Max,
    /// A Voodoo Banshee with 16 MB, the display adapter
    /// (`machine=svga_banshee`), not an add-on card.
    Banshee,
    /// A Voodoo3 3000 with 16 MB, the display adapter
    /// (`machine=svga_voodoo3`).
    Voodoo3,
}

crate::state_enum!(Board {
    Board::Standard,
    Board::Max,
    Board::Voodoo2,
    Board::Voodoo2Max,
    Board::Banshee,
    Board::Voodoo3,
});

impl Board {
    /// The boards in the order saves and recordings number them.
    pub const ALL: [Board; 4] = [Board::Standard, Board::Max, Board::Voodoo2, Board::Voodoo2Max];

    /// The board `voodoo_memory` names ("4", "8" or "12"), before
    /// `voodoo_model` picks the chip (`of`).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "4" | "4mb" => Some(Board::Standard),
            "8" | "8mb" => Some(Board::Voodoo2),
            "12" | "12mb" => Some(Board::Max),
            _ => None,
        }
    }

    /// How the settings menu names it.
    pub fn describe(self) -> &'static str {
        match self {
            Board::Standard => "Voodoo Graphics, 4 MB (one texture unit)",
            Board::Max => "Voodoo Graphics, 12 MB (two texture units)",
            Board::Voodoo2 => "Voodoo2, 8 MB",
            Board::Voodoo2Max => "Voodoo2, 12 MB",
            Board::Banshee => "Voodoo Banshee, 16 MB",
            Board::Voodoo3 => "Voodoo3 3000, 16 MB",
        }
    }

    /// The board of `model` with `megabytes` of memory: the nearest it
    /// comes in (a Voodoo Graphics 4 or 12 MB, a Voodoo2 8 or 12).
    pub fn of(model: Model, megabytes: u32) -> Self {
        match (model, megabytes) {
            (Model::Voodoo1, ..=4) => Board::Standard,
            (Model::Voodoo1, _) => Board::Max,
            (Model::Voodoo2, ..=8) => Board::Voodoo2,
            (Model::Voodoo2, _) => Board::Voodoo2Max,
            (Model::Banshee, _) => Board::Voodoo3,
        }
    }

    pub fn model(self) -> Model {
        match self {
            Board::Standard | Board::Max => Model::Voodoo1,
            Board::Voodoo2 | Board::Voodoo2Max => Model::Voodoo2,
            Board::Banshee | Board::Voodoo3 => Model::Banshee,
        }
    }

    /// Which display adapter it is, if it is one.
    pub fn banshee(self) -> Option<banshee::Kind> {
        match self {
            Board::Banshee => Some(banshee::Kind::Banshee),
            Board::Voodoo3 => Some(banshee::Kind::Voodoo3),
            _ => None,
        }
    }

    /// Its number in `ALL`.
    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|&b| b == self).unwrap_or(0) as u32
    }

    /// The memory in MB, as `voodoo_memory` names it.
    pub fn megabytes(self) -> u32 {
        match self {
            Board::Standard => 4,
            Board::Max | Board::Voodoo2Max => 12,
            Board::Voodoo2 => 8,
            Board::Banshee | Board::Voodoo3 => 16,
        }
    }

    fn frame_buffer(self) -> usize {
        match self {
            Board::Standard => 2 << 20,
            Board::Banshee | Board::Voodoo3 => banshee::MEMORY,
            _ => 4 << 20,
        }
    }

    fn texture_units(self) -> usize {
        match self {
            Board::Standard | Board::Banshee => 1,
            _ => 2,
        }
    }

    fn texture_memory(self) -> usize {
        match self {
            Board::Standard | Board::Voodoo2 => 2 << 20,
            Board::Max | Board::Voodoo2Max => 4 << 20,
            Board::Banshee | Board::Voodoo3 => banshee::MEMORY,
        }
    }
}

/// The file that marks a setup of the card's OpenGL renderer
/// (`crate::setup_guard`), in rust-dos's directory, or in the libretro
/// core's save folder.
pub const SETUP_MARK: &str = "voodoo-opengl-setup";

/// Why OpenGL doesn't draw the 3dfx card after the last run on this
/// graphics driver crashed while it set the renderer up. The screen shows it
/// up to the bracket (`render::host::draws_in_software`).
pub const SETUP_CRASHED: &str = "rust-dos ended while it set up the 3dfx card's OpenGL \
    renderer on this graphics driver last time. A start with renderer=opengl tries it again \
    (as does a new graphics driver or a new rust-dos)";

pub use crate::render::Renderer;

/// Whether textures use the game's filters or always fetch one texel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextureSampling {
    #[default]
    Default,
    Unfiltered,
}

impl TextureSampling {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" => Some(Self::Default),
            "unfiltered" => Some(Self::Unfiltered),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Unfiltered => "unfiltered",
        }
    }
}

/// The `voodoo` settings: whether there is a card, which board, and how
/// the host draws for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoodooSettings {
    pub enabled: bool,
    pub board: Board,
    pub texture_sampling: TextureSampling,
    /// How many times the native size OpenGL draws at.
    pub scale: u32,
    /// Whether the CRT look's lines follow `scale`, so they stay as thin
    /// as the card's own lines.
    pub scale_shader: bool,
    /// The samples a pixel OpenGL's multisampling takes, 1 for none.
    pub msaa: u32,
    /// The texture anisotropy OpenGL uses, 1 for none.
    pub anisotropy: u32,
    /// Glide's gamma factor for the guest's SST_*GAMMA variables, if set.
    pub gamma: Option<f32>,
    /// Whether OpenGL dithers to 5-6-5 as the card does where a game
    /// turns dithering on (`voodoo_dither`), or keeps 8 bits a colour.
    pub dither: bool,
    /// Whether reads of the buffers get OpenGL's pictures of them
    /// (`voodoo_readback=gpu`), or what the software renderer draws from
    /// the same commands (`exact`).
    pub gpu_reads: bool,
    /// What a GLIDE2X.OVL of a game's that is for another board gives
    /// (`voodoo_glide_file`).
    pub glide_file: overlay::GlideFile,
}

impl Default for VoodooSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            board: Board::Max,
            texture_sampling: TextureSampling::Default,
            scale: 2,
            scale_shader: true,
            msaa: 1,
            anisotropy: 1,
            gamma: None,
            dither: true,
            gpu_reads: true,
            glide_file: overlay::GlideFile::Ask,
        }
    }
}

impl VoodooSettings {
    /// The card the machine has, if any.
    pub fn board(&self) -> Option<Board> {
        self.enabled.then_some(self.board)
    }

    /// The guest variables Glide reads its gamma from, empty without the card.
    pub fn environment(&self) -> Vec<crate::env_inject::Rule> {
        let gamma = self.gamma.filter(|_| self.enabled).map(|g| g.to_string());
        ["SST_RGAMMA", "SST_GGAMMA", "SST_BGAMMA"].into_iter().map(|name| (name, gamma.clone())).collect()
    }
}

/// The time of an access, in the two units the card works with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    pub ns: u64,
    pub ticks: u64,
}

/// What a write asks of the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    /// A swap waits for a retrace: the next event changed.
    pub reschedule: bool,
    /// The FIFO is full behind a pending swap: the CPU waits until PIT
    /// tick `stall_to`.
    pub stall_to: Option<u64>,
    /// A swap waits for its turn under the frame rate cap: the program
    /// waits until PIT tick `hold_to`, interrupts going on (`Bus::hold`).
    pub hold_to: Option<u64>,
    /// A Banshee's video registers changed: the display's mode and timing
    /// need working out again.
    pub settle: bool,
    /// The program made a swap that waits for a retrace: whether it came
    /// late for the retrace it was due at (`Voodoo::late_swap`).
    pub retrace_swap: Option<bool>,
}

/// Where jobs draw (`Voodoo::drawn`): colour buffers by their word
/// offset, and the byte ranges of texture data queued, each with the
/// batch of the latest job there.
#[derive(Default)]
struct Drawn {
    buffers: Vec<(usize, u64)>,
    bytes: Vec<(u32, u64, u64)>,
}

/// A place a job draws into (`Voodoo::note_drawn`).
pub(crate) enum Place {
    Buffer(usize),
    Bytes(u32, u64),
}

impl Drawn {
    fn note(&mut self, place: Place, batch: u64) {
        match place {
            Place::Buffer(dest) => match self.buffers.iter_mut().find(|(d, _)| *d == dest) {
                Some(entry) => entry.1 = batch,
                None => self.buffers.push((dest, batch)),
            },
            // A texture downloaded again over the same bytes keeps one
            // entry, as a buffer drawn into again does.
            Place::Bytes(at, len) => {
                match self.bytes.iter_mut().find(|(a, l, _)| (*a, *l) == (at, len)) {
                    Some(entry) => entry.2 = batch,
                    None => self.bytes.push((at, len, batch)),
                }
            }
        }
    }

    /// The jobs in batches up to `mark` are drawn with it.
    fn forget_before(&mut self, mark: u64) {
        self.buffers.retain(|&(_, batch)| batch > mark);
        self.bytes.retain(|&(_, _, batch)| batch > mark);
    }

    fn clear(&mut self) {
        self.buffers.clear();
        self.bytes.clear();
    }
}

/// A swap waiting for the vertical retrace it is due at: the retrace's
/// number (`CrtTiming::retraces`) and when it begins, in PIT ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingSwap {
    pub retrace: u64,
    pub due: u64,
}

crate::state_fields!(PendingSwap { retrace, due });

/// A Banshee's picture held while a swap waits for its retrace
/// (`Voodoo::hold_shown`): the video processor's registers it showed
/// (`Voodoo::shown_regs`) when the program first drew into the buffer it
/// shows, and the copy of the picture taken then (None where the OpenGL
/// renderer drew it and none was taken).
struct Held {
    regs: [u32; 7],
    copy: Option<HeldCopy>,
}

/// Where the copy of a held picture is.
#[derive(Clone, Copy)]
enum HeldCopy {
    /// In `held_words`, drawn when a picture is asked for.
    Words,
    /// In `held_rgba`, drawn as wide as this.
    Picture(usize),
}

/// The frame buffer interface chip (FBI): the frame buffer and what is
/// drawn into it.
#[derive(Clone, Debug)]
pub struct Fbi {
    pub ram: Vram,
    /// Byte mask of the frame buffer.
    pub mask: watch::Watched<u32>,
    /// Byte offsets of the three colour buffers and the auxiliary buffer,
    /// NONE where there is none (`recompute_video_memory`).
    pub rgboffs: [u32; 3],
    pub auxoffs: u32,
    pub frontbuf: u8,
    pub backbuf: u8,
    /// Y origin at the bottom: rows count up from this line.
    pub yorigin: u32,
    pub width: u32,
    pub height: u32,
    pub rowpixels: u32,
    /// How the rows of the colour buffers and of the auxiliary buffer lie
    /// in memory (a Banshee's own, or `rowpixels` apart), and the bits of
    /// a row counted from the Y origin.
    pub stride: raster::Stride,
    pub aux_stride: raster::Stride,
    pub ymask: i32,
    /// The memory FIFO's size in entries, 0 when it is off.
    pub fifo_size: u32,

    /// The triangle's vertices (12.4) and start values and gradients.
    pub ax: i16,
    pub ay: i16,
    pub bx: i16,
    pub by: i16,
    pub cx: i16,
    pub cy: i16,
    pub startr: i32,
    pub startg: i32,
    pub startb: i32,
    pub starta: i32,
    pub startz: i32,
    pub startw: i64,
    pub drdx: i32,
    pub dgdx: i32,
    pub dbdx: i32,
    pub dadx: i32,
    pub dzdx: i32,
    pub dwdx: i64,
    pub drdy: i32,
    pub dgdy: i32,
    pub dbdy: i32,
    pub dady: i32,
    pub dzdy: i32,
    pub dwdy: i64,

    /// The fog table.
    pub fogblend: [u8; 64],
    pub fogdelta: [u8; 64],
}

pub const NONE: u32 = u32::MAX;

crate::state_fields!(Fbi {
    ram, frontbuf, backbuf, width, height,
    ax, ay, bx, by, cx, cy,
    startr, startg, startb, starta, startz, startw,
    drdx, dgdx, dbdx, dadx, dzdx, dwdx, drdy, dgdy, dbdy, dady, dzdy, dwdy,
    fogblend, fogdelta,
} skip { mask, rgboffs, auxoffs, yorigin, rowpixels, stride, aux_stride, ymask, fifo_size });

impl State for Vram {
    fn save(&self, w: &mut Writer) {
        (self.bytes() as u64).save(w);
        w.bytes(&self.to_bytes());
    }
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        let len = r.count()?;
        if len != self.bytes() {
            return Err(StateError::Mismatch(format!(
                "its 3dfx card has {} KB where this one has {} KB",
                len / 1024,
                self.bytes() / 1024
            )));
        }
        self.load_bytes(r.take(len)?);
        Ok(())
    }
}

impl Fbi {
    fn new(bytes: usize) -> Self {
        Self {
            ram: Vram::new(bytes),
            mask: watch::Watched::new(bytes as u32 - 1),
            rgboffs: [0; 3],
            auxoffs: NONE,
            frontbuf: 0,
            backbuf: 1,
            yorigin: 0,
            width: 640,
            height: 480,
            rowpixels: 640,
            stride: raster::Stride::linear(640),
            aux_stride: raster::Stride::linear(640),
            ymask: 0x3FF,
            fifo_size: 0,
            ax: 0,
            ay: 0,
            bx: 0,
            by: 0,
            cx: 0,
            cy: 0,
            startr: 0,
            startg: 0,
            startb: 0,
            starta: 0,
            startz: 0,
            startw: 0,
            drdx: 0,
            dgdx: 0,
            dbdx: 0,
            dadx: 0,
            dzdx: 0,
            dwdx: 0,
            drdy: 0,
            dgdy: 0,
            dbdy: 0,
            dady: 0,
            dzdy: 0,
            dwdy: 0,
            fogblend: [0; 64],
            fogdelta: [0; 64],
        }
    }
}

/// The card's PCI configuration: the command register, BAR0, initEnable
/// and the video clock (config C0h turns it on, E0h off).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciConfig {
    pub command: u16,
    pub bar: u32,
    pub init_enable: u32,
    pub clock_enabled: bool,
}

crate::state_fields!(PciConfig { command, bar, init_enable, clock_enabled });

impl Default for PciConfig {
    fn default() -> Self {
        Self { command: 0x0002, bar: INITIAL_BASE, init_enable: 0, clock_enabled: false }
    }
}

/// The card.
pub struct Voodoo {
    pub board: Board,
    /// What the board's chip is: its register map, field widths, IDs
    /// and power-on values.
    pub(crate) chip: &'static chip::Chip,
    /// A host rendering preference, not a guest register or saved state.
    texture_sampling: TextureSampling,
    chipmask: u32,
    tmu_config: u32,
    /// The registers: the FBI's at 0, TMU 0's at 100h, TMU 1's at 200h.
    pub reg: Box<[u32; 0x400]>,
    pub pci: PciConfig,
    dac: [u8; 8],
    dac_read: u8,
    /// The DAC's PLL registers, an ICS5342's, which Glide finds it is
    /// (`dac_register`): each M in its low byte, N and P in its high one,
    /// written a byte at a time from the PLL write address (dacData's
    /// register 4); and whether the next byte is a register's second.
    pll: [u16; 16],
    pll_high: bool,
    pub fbi: Fbi,
    pub tmu: Vec<Tmu>,
    send_config: bool,
    /// The pixel counters not yet added to the registers.
    stats: Stats,
    /// The gamma table: 33 entries of RGB (clutData).
    clut: [u32; 33],
    /// Swaps waiting for their retrace, oldest first; the retrace the last
    /// swap happened at; and the FIFO writes since the oldest pending one.
    pub swaps: VecDeque<PendingSwap>,
    last_swap: u64,
    fifo_writes: u32,
    /// The machine's frame rate cap (`fps_cap`), shared with the bus, and
    /// a swap waiting for its turn under it: its swapbufferCMD and when it
    /// is due, in PIT ticks.
    pub(crate) frame_cap: crate::frame_cap::Shared,
    deferred: watch::Watched<Option<(u32, u64)>>,
    /// The picture changed since the display last looked, or the card
    /// took or gave back the monitor.
    display_dirty: bool,
    /// Whether the display last saw the card's picture on the screen.
    showing: bool,
    /// Buffer swaps since the bus last counted them as frames drawn.
    pub swapped: u64,
    /// fastfillCMDs that filled something, from the card's creation.
    /// Nothing in the emulator reads them; tests tell from them whether
    /// a fill was the card's (`blt::depth_fill`).
    pub fastfills: u64,
    /// What the last triangle drew with, kept until a register or a
    /// setting it is made from changes (`raster_changed`), and the
    /// triangles that made it anew, from the card's creation, for the
    /// debugger.
    kept_raster: Option<setup::KeptRaster>,
    raster_states: u64,
    /// Counts `raster_changed`: a triangle takes `kept_raster` out while
    /// it draws, and puts it back if this is the same.
    raster_changes: u64,
    /// The video timing the card's registers describe, and whether the
    /// DAC's video clock gave its rate (`retime`).
    timing: CrtTiming,
    timing_clocked: bool,
    /// RGB of each 5-6-5 pixel through the gamma table, rebuilt when it
    /// changes.
    palette: Vec<[u8; 3]>,
    palette_dirty: bool,
    /// The workers that draw, and the colour buffers drawn into since
    /// they last finished.
    pool: workers::Pool,
    drawn_to: Vec<usize>,
    /// What the picture shown needs drawn (`catch_up_shown`): the last
    /// batch given out before the swap that showed it. None where that
    /// isn't known: no swap since a load or a reset, or jobs held back
    /// then.
    front_jobs: Option<u64>,
    /// The same for each Banshee swap waiting for its retrace, beside
    /// its `overlay_queue`.
    swap_marks: VecDeque<Option<u64>>,
    /// A Banshee's picture held while a swap waits for its retrace
    /// (`hold_shown`), and the copy of it the software picture shows
    /// meanwhile, kept from hold to hold: the memory's words where the
    /// video processor shows nothing but a 16-bit desktop, which is drawn
    /// only if a picture is asked for during the hold, else the picture.
    held: Option<Held>,
    held_words: banshee::display::ShownWords,
    held_rgba: Vec<u8>,
    /// From the card's creation, for the debugger: the holds that kept
    /// the memory's words (`hold_shown`), the pictures drawn from them
    /// because one was asked for during the hold (`render`), and the
    /// holds that drew the picture at once.
    held_keeps: u64,
    held_conversions: std::cell::Cell<u64>,
    held_copies: u64,
    /// Where the jobs given out or waiting since the workers last
    /// finished draw (`note_drawn`), each with the batch of the latest
    /// job there: one after `front_jobs` if it is a later batch.
    drawn: RefCell<Drawn>,
    /// Jobs were given to the workers since they last finished, and the
    /// texture units queued triangles read.
    outstanding: watch::WatchedCell<bool>,
    tmu_in_use: Cell<u8>,
    /// The memory the jobs given out since then, and the frame buffer
    /// writes waiting to be, may read or write.
    footprint: RefCell<Footprint>,
    /// Frame buffer writes behind queued jobs, not yet a job themselves.
    words: watch::WatchedRefCell<Vec<Word>>,
    /// The buffers `words` are in (`Job::Pixels`).
    words_in: Cell<[Option<Buffer>; 2]>,
    /// Some of `words` came while jobs were held back: they aren't in the
    /// footprint, and the backlog hasn't seen them (`spare`).
    words_unseen: Cell<bool>,
    /// While the OpenGL renderer draws the picture: the jobs held back
    /// until something reads the memory (`backlog`), whether they may be
    /// (`RUST_DOS_VOODOO_PRUNE=0` says no), whether a program read the
    /// pixel counters, which dropped jobs would miss, and how often
    /// something made them draw.
    backlog: watch::WatchedRefCell<Backlog>,
    prune: bool,
    counters_read: Cell<bool>,
    catch_ups: Cell<u64>,
    /// How many reads of a Banshee's memory (`banshee_memory_read`) found
    /// jobs queued and waited for the workers to draw them, and how many
    /// moves within it were made (`banshee_memory_copy`).
    read_waits: Cell<u64>,
    card_copies: Cell<u64>,
    /// Writes that came from the bus one at a time (`Bus::voodoo_write`),
    /// and runs of writes that came together (calls of `write_run`, more
    /// than one for a triangle that writes with effects split) with the
    /// writes in them: what the bus's work for each write is done for.
    pub(crate) bus_writes: u64,
    runs: u64,
    run_writes: u64,
    /// Triangles drawn whole (`float_triangle`), without the writes that
    /// would make them.
    whole_triangles: u64,
    /// Whether the display wants the card's picture from its memory,
    /// which it doesn't while the OpenGL renderer draws it.
    software_picture: bool,
    /// The drawing recorded for the OpenGL renderer, while it draws.
    mirror: watch::WatchedRefCell<Option<Box<mirror::Mirror>>>,
    /// With `voodoo_readback=gpu`: whether the renderer's pictures of the
    /// buffers are what reads of them get (`gpu_reads`), whether the
    /// memory is behind them (jobs since were left to the renderer
    /// alone; which bytes are, the tracker in `gpu` keeps), and the read
    /// backs and the jobs left to the renderer, for the debugger. Whether
    /// the renderer has the alpha planes the program read, the recording
    /// keeps (`gpu_alpha`). And the program's writes of whole pixels
    /// that went to the renderer without a read back (`gpu_write_ahead`).
    gpu_reads: bool,
    gpu_behind: watch::WatchedCell<bool>,
    gpu_read_backs: Cell<u64>,
    /// What the reads back covered (`gpu::ReadRows`).
    gpu_rows: RefCell<gpu::ReadRows>,
    gpu_only: Cell<u64>,
    /// The jobs drawn here while the renderer draws them too, by why, for
    /// the debugger.
    gpu_too: gpu::DrawnToo,
    gpu_writes_ahead: Cell<u64>,
    /// The triangles and fills left to the renderer, kept for a program
    /// that reads a few pixels in the middle of its frames (`replay`), and
    /// whether any are.
    replay: RefCell<replay::Replay>,
    replaying: Cell<bool>,
    /// What the renderer has of the card's memory (`tracker`): which
    /// pages of a Banshee's memory it lacks (`banshee_scanout`), and which
    /// bytes only it has, in its copy of the memory or in its 3D buffers.
    gpu: watch::WatchedRefCell<gpu::Gpu>,
    /// A Banshee's picture changed, which the software picture took
    /// first (`prepare_display`), so the renderer's scanout still has to
    /// hear of it.
    scanout_dirty: bool,
    /// Messages already logged once.
    logged: u32,
    /// Where the card's accesses are recorded (`RUST_DOS_VOODOO_RECORD`),
    /// for `tests/video/voodoo_tests.rs` to replay and compare.
    recorder: std::cell::RefCell<Option<std::io::BufWriter<std::fs::File>>>,
    /// Lines for the log, which the bus writes out.
    pub log: Vec<String>,
    /// A Voodoo2's command FIFO, the setup engine's vertices (the last
    /// three, oldest first, and how many since the strip or fan began)
    /// and its blitter's CPU-to-screen copy.
    pub(crate) cmdfifo: cmdfifo::CmdFifo,
    pub(crate) svert: [tsu::Vertex; 3],
    pub(crate) sverts: u32,
    /// Whether the setup engine's three vertex slots hold `svert` with
    /// two of them swapped, which turns the triangle's winding around
    /// (`Voodoo::add_vertex`).
    pub(crate) sslots_swapped: bool,
    pub(crate) blt: blit::Blit,
    /// `blt_queue_dest`'s answer for the copy under way, until a register
    /// write or a new layout drops it (`blt_queue_stale`), and what it was
    /// worked out from (`blt_queue_key`), for debug builds to check: a
    /// copy sends its data a word at a time, tens of thousands a frame.
    blt_queue: Cell<Option<([u32; 15], Option<usize>)>>,
    /// The Banshee's or Voodoo3's own state when the card is one: the
    /// display adapter around the 3D engine, whose memory it shares.
    pub banshee: Option<Box<banshee::Banshee>>,
}

/// Frame buffer writes that go out to the workers together.
const WORDS_A_JOB: usize = 4096;
/// Frame buffer writes that wait together while jobs are held back
/// (`queue_words`). Nothing draws them before the jobs held are, so a
/// batch can be larger: Moto Racer's sky, 40,000 data words or 80,000
/// pixels a frame, goes to the backlog in two batches instead of 20. A
/// batch of all of them would save the job's growth, but costs a copy of
/// 640 KB a frame instead, and measured no faster.
const WORDS_HELD: usize = 1 << 16;

/// Retraces past the one it was due at that a swap may come and still be
/// a frame that took too long (`Voodoo::late_swap`): a frame of a game
/// that waits for each swap and draws 20 frames a second on a 60 Hz
/// display comes two late.
const LATE_RETRACES: u64 = 2;

/// One-time log messages.
const LOG_BYTE: u32 = 1;
const LOG_RESERVED: u32 = 2;
const LOG_DIRECT: u32 = 4;
pub(crate) const LOG_IGNORED: u32 = 8;

impl Voodoo {
    pub fn new(board: Board) -> Self {
        Self::with_workers(board, workers::Pool::default_workers())
    }

    /// A card that draws with `workers` threads (0: none).
    pub fn with_workers(board: Board, workers: usize) -> Self {
        let units = board.texture_units();
        let chip = chip::Chip::of(board.model());
        let mut v = Self {
            board,
            chip,
            texture_sampling: TextureSampling::Default,
            chipmask: if units == 2 { 0x07 } else { 0x03 },
            tmu_config: chip.tmu_config[units - 1],
            reg: Box::new([0; 0x400]),
            pci: PciConfig::default(),
            dac: [0; 8],
            dac_read: 0,
            pll: [0; 16],
            pll_high: false,
            fbi: Fbi::new(board.frame_buffer()),
            tmu: Vec::new(),
            send_config: false,
            stats: Stats::default(),
            clut: default_clut(),
            swaps: VecDeque::new(),
            last_swap: 0,
            fifo_writes: 0,
            frame_cap: Default::default(),
            deferred: watch::Watched::new(None),
            display_dirty: true,
            showing: false,
            swapped: 0,
            fastfills: 0,
            kept_raster: None,
            raster_states: 0,
            raster_changes: 0,
            timing: CrtTiming::VESA_480,
            timing_clocked: false,
            palette: vec![[0; 3]; 65536],
            palette_dirty: true,
            pool: workers::Pool::new(workers),
            drawn_to: Vec::new(),
            front_jobs: None,
            swap_marks: VecDeque::new(),
            held: None,
            held_words: Default::default(),
            held_rgba: Vec::new(),
            held_keeps: 0,
            held_conversions: Default::default(),
            held_copies: 0,
            drawn: RefCell::new(Drawn::default()),
            outstanding: watch::WatchedCell::new(false),
            tmu_in_use: Cell::new(0),
            footprint: RefCell::new(Footprint::default()),
            words: watch::WatchedRefCell::new(Vec::new()),
            words_in: Cell::new([None; 2]),
            words_unseen: Cell::new(false),
            backlog: watch::WatchedRefCell::new(Backlog::default()),
            prune: std::env::var("RUST_DOS_VOODOO_PRUNE").map_or(true, |v| v != "0"),
            counters_read: Cell::new(false),
            catch_ups: Cell::new(0),
            read_waits: Cell::new(0),
            card_copies: Cell::new(0),
            bus_writes: 0,
            runs: 0,
            run_writes: 0,
            whole_triangles: 0,
            software_picture: true,
            mirror: watch::WatchedRefCell::new(None),
            gpu_reads: false,
            gpu_behind: watch::WatchedCell::new(false),
            gpu_read_backs: Cell::new(0),
            gpu_rows: RefCell::default(),
            gpu_only: Cell::new(0),
            gpu_too: gpu::DrawnToo::default(),
            gpu_writes_ahead: Cell::new(0),
            replay: RefCell::default(),
            replaying: Cell::new(false),
            gpu: watch::WatchedRefCell::new(gpu::Gpu::new(board.frame_buffer())),
            scanout_dirty: false,
            logged: 0,
            recorder: std::cell::RefCell::new(None),
            log: Vec::new(),
            cmdfifo: Default::default(),
            svert: Default::default(),
            sverts: 0,
            sslots_swapped: false,
            blt: Default::default(),
            blt_queue: Cell::new(None),
            banshee: board.banshee().map(|kind| Box::new(banshee::Banshee::new(kind))),
        };
        v.tmu = (0..units)
            .map(|i| {
                let base = 0x100 * (i + 1);
                if v.banshee.is_some() {
                    // One memory for everything, a Voodoo2's texture
                    // formats, and base addresses in bytes.
                    let mut tmu = Tmu::with_ram(v.fbi.ram.clone(), base);
                    tmu.v2 = true;
                    tmu.byte_base = true;
                    return tmu;
                }
                let mut tmu = Tmu::new(board.texture_memory(), base);
                tmu.v2 = chip.v2();
                tmu
            })
            .collect();
        v.reset();
        v
    }

    /// Change sampling for subsequent draws without altering guest registers.
    pub fn set_texture_sampling(&mut self, sampling: TextureSampling) {
        self.texture_sampling = sampling;
        self.raster_changed();
    }

    /// A PCI reset: the power-on registers, the monitor given back to the
    /// VGA, nothing pending. The memory keeps what it had.
    pub fn reset(&mut self) {
        self.flush();
        self.blt_queue_stale();
        self.pool.reset_stats();
        self.counters_read.set(false);
        if let Some(mirror) = self.mirror.get_mut() {
            mirror.forget_alpha_lost();
        }
        self.reg.fill(0);
        self.pci = PciConfig::default();
        self.dac = [0; 8];
        self.dac_read = 0;
        self.pll = [0; 16];
        self.pll_high = false;
        self.send_config = false;
        self.stats = Stats::default();
        self.clut = default_clut();
        self.swaps.clear();
        self.swap_marks.clear();
        self.held = None;
        self.front_jobs = None;
        self.last_swap = 0;
        self.fifo_writes = 0;
        *self.deferred = None;
        self.fbi.frontbuf = 0;
        self.fbi.backbuf = 1;
        self.fbi.width = 640;
        self.fbi.height = 480;
        self.fbi.fogblend = [0; 64];
        self.fbi.fogdelta = [0; 64];
        for tmu in &mut self.tmu {
            tmu.reset();
        }
        let init = [FBI_INIT0, FBI_INIT1, FBI_INIT2, FBI_INIT3, FBI_INIT4, FBI_INIT5, FBI_INIT6, FBI_INIT7];
        // A Banshee has none: its buffers are where its 3D registers say.
        let values = if self.banshee.is_some() { [0; 8] } else { self.chip.fbi_init };
        for (reg, value) in init.into_iter().zip(values) {
            // fbiInit5-7 are a Voodoo2's, 0 on a Voodoo Graphics.
            self.reg[reg] = value;
        }
        self.cmdfifo = Default::default();
        self.svert = Default::default();
        self.sverts = 0;
        self.sslots_swapped = false;
        self.blt = Default::default();
        self.fbi.yorigin = 0;
        self.recompute_video_memory();
        self.timing = CrtTiming::VESA_480;
        self.timing_clocked = false;
        self.palette_dirty = true;
        self.display_dirty = true;
        if let Some(mirror) = self.mirror.get_mut() {
            mirror.forget_textures();
        }
        if let Some(b) = &mut self.banshee {
            b.reset();
        }
    }

    // --- PCI ---

    /// A byte of the configuration space.
    pub fn config_read(&self, reg: u8) -> u8 {
        if let Some(b) = &self.banshee {
            return b.config_read(reg);
        }
        let dword = match reg & 0xFC {
            0x00 => (self.chip.device_id as u32) << 16 | 0x121A,
            0x04 => 0x0080_0000 | self.pci.command as u32,
            // Revision 2, a multimedia video device.
            0x08 => 0x0400_0002,
            0x10 => self.pci.bar | 0x08,
            0x3C => 0x0000_00FF,
            // A Voodoo2 reads 5 in bits 15:12 (86Box).
            0x40 if self.chip.v2() => (self.pci.init_enable & 0xFFFF_0FFF) | 0x5000,
            0x40 => self.pci.init_enable,
            _ => 0,
        };
        (dword >> (8 * (reg & 3))) as u8
    }

    /// A byte of the configuration space written. True if the card's
    /// window or its video clock changed.
    pub fn config_write(&mut self, reg: u8, value: u8) -> bool {
        self.record(b'P', [reg as u32, value as u32, 0]);
        if let Some(b) = &mut self.banshee {
            return b.config_write(reg, value);
        }
        match reg {
            0x04 => self.pci.command = (self.pci.command & 0xFF00) | (value & 0x23) as u16,
            0x05 => self.pci.command = (self.pci.command & 0x00FF) | ((value & 0x01) as u16) << 8,
            // BAR0: 16 MB aligned, so only its top byte.
            0x13 => {
                self.pci.bar = (value as u32) << 24;
                return true;
            }
            0x40..=0x43 => {
                let shift = 8 * (reg - 0x40) as u32;
                self.pci.init_enable = (self.pci.init_enable & !(0xFF << shift)) | (value as u32) << shift;
            }
            0xC0 | 0xE0 => {
                let on = reg == 0xC0;
                if on != self.pci.clock_enabled {
                    self.pci.clock_enabled = on;
                    self.display_dirty = true;
                }
                return true;
            }
            _ => {}
        }
        false
    }

    /// Where the card's window is, if it has one.
    pub fn base(&self) -> Option<u32> {
        (self.pci.bar != 0).then_some(self.pci.bar)
    }

    /// Whether the card is a Voodoo2.
    pub(crate) fn v2(&self) -> bool {
        self.chip.v2()
    }

    /// Whether writes to the fbiInit registers are allowed (initEnable
    /// bit 0).
    fn init_writes(&self) -> bool {
        self.pci.init_enable & 1 != 0
    }

    // --- The memory window ---

    /// A dword of the window at byte `offset`, 4-aligned (`voodoo_r`).
    pub fn read(&self, offset: u32, now: Now) -> u32 {
        if self.banshee.is_some() {
            return self.banshee_read(offset & !3, now);
        }
        let index = (offset >> 2) & 0x3F_FFFF;
        if index & (0xC0_0000 / 4) == 0 {
            self.register_read(index, now)
        } else if index & (0x80_0000 / 4) == 0 {
            let value = self.lfb_read(index);
            self.record(b'R', [index, value, 0]);
            value
        } else {
            0xFFFF_FFFF
        }
    }

    /// Record an access as `tests/video/voodoo_tests.rs` replays it: a kind
    /// and three words, little-endian.
    fn record(&self, kind: u8, words: [u32; 3]) {
        use std::io::Write;
        let mut recorder = self.recorder.borrow_mut();
        let Some(out) = recorder.as_mut() else { return };
        let mut bytes = [kind; 13];
        for (i, w) in words.iter().enumerate() {
            bytes[1 + 4 * i..5 + 4 * i].copy_from_slice(&w.to_le_bytes());
        }
        let _ = out.write_all(&bytes);
    }

    /// Start recording the card's accesses into `path`, beginning with the
    /// board.
    pub fn record_into(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        *self.recorder.borrow_mut() = Some(std::io::BufWriter::new(std::fs::File::create(path)?));
        self.record(b'B', [self.board.index(), 0, 0]);
        Ok(())
    }

    /// Dwords of the window written one after another, each `(offset,
    /// data)` as `write` writes it with every byte, until a write has an
    /// effect the machine has to carry out before the next one: how many
    /// were written, and that effect (the default after all of them).
    ///
    /// A Banshee's triangle parameters and triangleCMD go straight to the
    /// register (`banshee_parameter`) while its FIFO has nothing to do at
    /// `now`, which doesn't move within the run: `write` would find the
    /// same, after decoding the offset three times and servicing the FIFO
    /// for each write (#2904).
    pub fn write_run(&mut self, writes: &[(u32, u32)], now: Now) -> (usize, Effect) {
        self.runs += 1;
        let mut quiet = self.banshee_fifo_quiet(now);
        for (n, &(offset, data)) in writes.iter().enumerate() {
            if quiet && let Some((regnum, chips)) = self.banshee_parameter(offset) {
                // No swap or packet comes of these: the FIFO stays quiet.
                let mut effect = Effect::default();
                self.register_to(regnum, chips, data, now, &mut effect);
                debug_assert!(effect == Effect::default());
                continue;
            }
            let effect = self.write(offset, data, u32::MAX, now);
            quiet = self.banshee_fifo_quiet(now);
            if effect != Effect::default() {
                self.run_writes += n as u64 + 1;
                return (n + 1, effect);
            }
        }
        self.run_writes += writes.len() as u64;
        (writes.len(), Effect::default())
    }

    /// Whole dwords written to a Banshee's or Voodoo3's frame buffer from
    /// byte `offset` of the window on, inside its LFB (`lfb_run`), one
    /// after another, as `write` writes each with every byte. There they
    /// have no effect and don't reach the FIFO, so they go through the
    /// frame buffer's run (`lfb_write_run`). Counted as a run of writes.
    pub fn lfb_write_dwords(&mut self, offset: u32, data: &[u32]) {
        debug_assert!(self.lfb_run(offset, 4 * data.len() as u32).is_some());
        self.runs += 1;
        self.run_writes += data.len() as u64;
        self.lfb_write_run((offset & 0xFF_FFFC) >> 2, data.iter().copied());
    }

    /// A dword of the window written, or the half `mask` selects
    /// (`voodoo_w`).
    pub fn write(&mut self, offset: u32, data: u32, mask: u32, now: Now) -> Effect {
        if self.banshee.is_some() {
            return self.banshee_write(offset & !3, data, mask, now);
        }
        let index = (offset >> 2) & 0x3F_FFFF;
        self.record(b'W', [index, data, mask]);
        let mut effect = Effect::default();
        let fifo = if index & (0xC0_0000 / 4) == 0 {
            self.register_write(index, data, now, &mut effect)
        } else if index & (0x80_0000 / 4) == 0 {
            self.lfb_write(index, data, mask);
            true
        } else {
            self.texture_write(index, data);
            true
        };
        if fifo {
            self.fifo_write(now, &mut effect);
        }
        if index == regs::SWAPBUFFER_CMD as u32 && self.recorder.borrow().is_some() {
            // What the frame buffer holds at each swap, to compare.
            let bytes = self.frame_buffer().to_bytes();
            let hash = bytes.iter().fold(2166136261u32, |h, &b| (h ^ b as u32).wrapping_mul(16777619));
            self.record(b'S', [0, hash, 0]);
        }
        effect
    }

    /// Byte accesses, which the card doesn't take.
    pub fn byte_write(&mut self) {
        self.log_once(LOG_BYTE, "[3DFX] Byte writes to the card are ignored");
    }

    fn log_once(&mut self, flag: u32, message: &str) {
        if self.logged & flag == 0 {
            self.logged |= flag;
            self.log.push(message.to_string());
        }
    }

    /// The frame buffer's memory, with everything drawn into it, the
    /// GPU's 2D operations too.
    pub fn frame_buffer(&self) -> &Vram {
        self.catch_up();
        self.gpu_sync_all();
        &self.fbi.ram
    }

    /// Wait until the workers drew everything given to them.
    pub fn flush(&mut self) {
        self.catch_up();
        self.drawn_to.clear();
    }

    /// The same where what comes reads only `ranges` of the memory's
    /// bytes (`catch_up_in`). The rows of the 3D buffers read back there
    /// turn hot if the program waits for them too often
    /// (`gpu_catch_up_hot`).
    pub(crate) fn flush_in(&mut self, ranges: &[(u32, u32)]) {
        for &(start, end) in ranges {
            self.gpu_catch_up_hot(start, end);
        }
        self.catch_up_workers();
        self.drawn_to.clear();
    }

    /// Draw everything queued, and wait for it.
    pub(crate) fn catch_up(&self) {
        self.catch_up_in(None);
    }

    /// The same where what comes reads only bytes `start..end` of the
    /// memory (with None any of it): of the buffers behind the OpenGL
    /// renderer (`gpu_behind`), only the rows there are read back.
    pub(crate) fn catch_up_in(&self, range: Option<(u32, u32)>) {
        match range {
            Some((start, end)) => self.gpu_catch_up_read(start, end),
            None => self.gpu_catch_up(),
        }
        self.catch_up_workers();
    }

    /// Draw the jobs held back and queued in software, and wait for them.
    fn catch_up_workers(&self) {
        if !self.backlog.borrow().is_empty() {
            self.catch_ups.set(self.catch_ups.get() + 1);
        }
        self.submit_words();
        self.release_backlog();
        {
            let _zone = crate::profile::zone(crate::profile::Zone::VoodooWait);
            self.pool.flush();
        }
        self.drawn.borrow_mut().clear();
        self.outstanding.set(false);
        self.tmu_in_use.set(0);
        self.footprint.borrow_mut().clear();
    }

    /// Whether the workers are still drawing, with everything queued
    /// given to them first but without waiting for them: a Banshee's busy
    /// bits, which a program polls until they clear. Jobs held back
    /// (`backlog`) stay held: as far as the program can tell they are
    /// drawn, since whatever reads what they draw catches up first.
    ///
    /// In deterministic mode the workers' progress would show the
    /// program the host's speed, and a polling loop would run a different
    /// number of times on another host. The card reads idle there, as if
    /// it drew at once, the same way as held jobs: the workers go on, and
    /// what reads what they draw still waits for them.
    pub(crate) fn drawing(&self) -> bool {
        if !self.writes_queue() {
            return false;
        }
        if !self.deferring() {
            self.submit_words();
            self.release_backlog();
        }
        self.pool.give_out();
        if crate::deterministic::active() {
            return false;
        }
        let busy = self.pool.busy();
        if !busy && self.words.borrow().is_empty() {
            // The jobs given out are drawn; those held keep their own
            // footprint.
            self.footprint.borrow_mut().clear();
            if self.backlog.borrow().is_empty() {
                self.outstanding.set(false);
                self.tmu_in_use.set(0);
            }
        }
        busy
    }

    /// Whether jobs are held back (`backlog`): while the OpenGL renderer
    /// draws, unless a program reads the pixel counters or the buffers'
    /// layout gives the tiles no meaning.
    fn deferring(&self) -> bool {
        self.recording()
            && self.prune
            && !self.counters_read.get()
            && self.backlog.borrow().layout.prunable
    }

    /// What a job does to the tiles (`f` of their layout), when jobs are
    /// held back.
    pub(crate) fn access<T>(&self, f: impl FnOnce(&TileLayout) -> T) -> Option<T> {
        self.deferring().then(|| f(&self.backlog.borrow().layout))
    }

    /// Queue `job` after the frame buffer writes before it: left to the
    /// renderer, held back with its `access`, or given to the workers.
    pub(crate) fn submit(&self, job: Job, access: Option<Access>) {
        if let Some(bytes) = access.as_ref().and_then(|a| self.gpu_takes(&job, a)) {
            self.gpu_left(&job, bytes);
            return;
        }
        self.submit_drawn(job, access);
    }

    /// `submit` for a job the renderer doesn't take (`gpu_takes`): held
    /// back with its `access`, or given to the workers.
    pub(crate) fn submit_drawn(&self, job: Job, access: Option<Access>) {
        // Drawn here, over the memory as the renderer has it.
        self.gpu_draws_here(&job);
        if let Job::Triangle { texcount, .. } = &job {
            self.tmu_in_use.set(self.tmu_in_use.get() | ((1u8 << texcount) - 1));
        }
        // A job into memory the program reads back every frame (hot) goes
        // to the workers at once, after those held: the read comes before
        // the frame ends, and would otherwise wait on this thread for the
        // whole frame's jobs to be drawn then, instead of the last few.
        let hot = access.is_some() && self.gpu_job_hot(&job);
        self.gpu_drawn_too(access.is_some(), hot);
        if hot {
            self.submit_words();
            self.release_backlog();
            self.hand_over([job]);
            return;
        }
        self.submit_outside(job, access);
    }

    /// Queue `job`, which writes only memory the renderer's pictures of
    /// the buffers don't hold, as `submit` does, without reading back
    /// what is behind them first.
    pub(crate) fn submit_outside(&self, job: Job, access: Option<Access>) {
        self.submit_words();
        match access {
            Some(access) if self.deferring() => {
                let out = self.backlog.borrow_mut().push(job, access);
                self.hand_over(out);
            }
            _ => self.hand_over([job]),
        }
    }

    /// Give the workers `jobs`, after those held back.
    fn hand_over(&self, jobs: impl IntoIterator<Item = Job>) {
        if !self.backlog.borrow().is_empty() && !self.deferring() {
            self.release_backlog();
        }
        // Without workers a job is drawn as it is given: it reaches
        // nothing after.
        let workers = self.pool.workers() > 0;
        for job in jobs {
            if workers {
                self.footprint.borrow_mut().add(&job);
            }
            self.outstanding.set(workers);
            self.pool.submit(job);
        }
    }

    /// The jobs held back, pruned, to the workers without waiting.
    fn release_backlog(&self) {
        if self.backlog.borrow().is_empty() {
            return;
        }
        let (held, reach) = self.backlog.borrow_mut().take();
        let workers = self.pool.workers() > 0;
        if workers {
            self.footprint.borrow_mut().merge(&reach);
        }
        for job in held {
            self.outstanding.set(workers);
            self.pool.submit(job);
        }
    }

    /// The frame buffer writes queued behind jobs, as a job of their own:
    /// held back after the jobs held, or after them to the workers. Those
    /// queued while jobs were held back aren't in the footprint yet
    /// (`queue_words`): handed over, they go into it.
    fn submit_words(&self) {
        self.words_unseen.set(false);
        if self.words.borrow().is_empty() {
            return;
        }
        let buffers = self.words_in.get();
        if self.deferring() {
            // The backlog copies them, and `words` keeps its room for the
            // next ones, which a copy adds a few at a time.
            let words = self.words.borrow();
            let mut backlog = self.backlog.borrow_mut();
            let out = backlog.push_words(&self.fbi.ram, buffers, &words);
            drop(backlog);
            drop(words);
            self.words.borrow_mut().clear();
            self.hand_over(out);
        } else {
            let words = std::mem::take(&mut *self.words.borrow_mut());
            self.hand_over([Job::Pixels {
                fb: self.fbi.ram.clone(),
                buffers,
                words,
            }]);
        }
    }

    /// Make bytes `start..end` of the frame buffer's memory free to be
    /// written before the jobs given out or held back are drawn, where
    /// that can be done: the jobs held back that take texels from there
    /// get a copy of them as they are (`Backlog::spare`). False if the
    /// jobs have to be drawn first.
    pub(crate) fn spare(&self, start: u32, end: u32) -> bool {
        if !self.writes_queue() {
            return true;
        }
        // Writes waiting from while jobs were held back may land in that
        // range: the backlog has to see them, as the write comes after
        // them. The others are in the footprint already, and stay in a
        // batch.
        if self.words_unseen.get() {
            self.submit_words();
        }
        let given_out = self.footprint.borrow();
        let range = (start as u64, end as u64);
        self.backlog
            .borrow_mut()
            .spare(range, &given_out, |a, b| self.gpu_sync_quiet(a as u32, b as u32))
    }

    /// Whether frame buffer writes have to wait their turn behind jobs:
    /// those the workers draw (`workers_queue`), or those left to the
    /// OpenGL renderer.
    pub(crate) fn writes_queue(&self) -> bool {
        self.workers_queue() || self.gpu_behind.get()
    }

    /// Whether jobs or frame buffer writes wait for the workers
    /// (`catch_up_workers`). A Banshee's read or write of its memory that
    /// reads back the rows behind the renderer there first (`gpu_sync`)
    /// needs to catch up only these: the read back catches them up too.
    fn workers_queue(&self) -> bool {
        self.outstanding.get()
            || !self.words.borrow().is_empty()
            || !self.backlog.borrow().is_empty()
    }

    /// Frame buffer writes for the queue (`writes_queue`): held back with
    /// the jobs, or every so many out as a job, or straight into memory
    /// when the workers are done by then. Held back, they wait here until
    /// there are enough of them or something else comes: the backlog
    /// works out what a batch of them touches at once, which per write
    /// would cost more than drawing the jobs held (a Voodoo2 CPU-to-screen
    /// copy is tens of thousands of writes a frame). They are in
    /// `buffers`, each on its own row there (`Job::Pixels`). Writes
    /// waiting that are in others become a job first.
    pub(crate) fn queue_words(&self, new: &[Word], buffers: [Option<Buffer>; 2]) {
        // Behind the renderer, with nothing else waiting: the renderer
        // gets them from the recording, and the memory has them at once,
        // which a read back of the buffers writes over with the same.
        if self.gpu_behind.get()
            && !self.outstanding.get()
            && self.words.borrow().is_empty()
            && self.backlog.borrow().is_empty()
        {
            let ram = &self.fbi.ram;
            for w in new {
                if (w.at as usize) < ram.len() {
                    ram.set(w.at as usize, w.value);
                }
            }
            return;
        }
        if self.words_in.get() != buffers {
            self.submit_words();
            self.words_in.set(buffers);
        }
        if self.deferring() {
            let mut words = self.words.borrow_mut();
            words.extend_from_slice(new);
            self.words_unseen.set(true);
            if words.len() >= WORDS_HELD {
                drop(words);
                self.submit_words();
            }
            return;
        }
        self.footprint.borrow_mut().words(new);
        self.release_backlog();
        let mut words = self.words.borrow_mut();
        words.extend_from_slice(new);
        if words.len() < WORDS_A_JOB {
            return;
        }
        if self.pool.busy() {
            drop(words);
            self.submit_words();
        } else {
            let ram = &self.fbi.ram;
            for w in words.drain(..) {
                if (w.at as usize) < ram.len() {
                    ram.set(w.at as usize, w.value);
                }
            }
            self.words_unseen.set(false);
            self.outstanding.set(false);
            self.tmu_in_use.set(0);
            self.footprint.borrow_mut().clear();
        }
    }

    /// The pixel counters, the workers' included.
    fn counted(&self) -> Stats {
        self.catch_up();
        let mut stats = self.stats;
        stats.add(&self.pool.stats());
        stats
    }

    fn texture_write(&mut self, index: u32, data: u32) {
        let unit = ((index >> 19) & 3) as usize;
        if self.chipmask & (2 << unit) == 0 || unit >= self.tmu.len() {
            return;
        }
        // Queued triangles read the texture memory as they draw: they
        // keep it as it is, and the write goes into a copy, which no job
        // has yet; or they are drawn first. A Banshee's is the frame
        // buffer, which they draw in.
        if self.tmu_in_use.get() & (1 << unit) != 0 {
            let shared = self.tmu[unit].ram.same(&self.fbi.ram);
            // SAFETY: the texture memory is written only here, on the
            // emulator's thread; the workers only read it.
            if !shared && unsafe { self.tmu[unit].detach() } {
                self.tmu_in_use.set(self.tmu_in_use.get() & !(1 << unit));
                // The unit's memory is another now, and the RAM left to
                // the jobs is free again once they are drawn.
                self.raster_changed();
            } else {
                self.flush();
            }
        }
        if self.reg[self.tmu[unit].base + T_LOD] & (1 << 27) != 0 {
            self.log_once(LOG_DIRECT, "[3DFX] Direct texture writes are ignored");
            return;
        }
        let (reg, tmu) = (&self.reg[..], &mut self.tmu[unit]);
        tmu.write(reg, index, data);
    }

    // --- Video memory layout and output ---

    /// A Voodoo Graphics' buffers: two colour buffers and an auxiliary
    /// one, or three colour buffers (fbiInit2 bit 4), rows of 64-pixel
    /// tiles (fbiInit1 bits 7:4).
    fn layout_v1(&self) -> (u32, u32) {
        ((self.reg[FBI_INIT2] >> 4) & 1, 64 * ((self.reg[FBI_INIT1] >> 4) & 0xF))
    }

    /// A Voodoo2's: fbiInit5 bits 10:9 can also ask for three colour
    /// buffers and an auxiliary one, and its tiles are 32 pixels wide, with
    /// two more bits of their count in fbiInit1 bit 24 and fbiInit6 bit 30
    /// (MAME's `voodoo_2_device::recompute_video_memory`).
    fn layout_v2(&self) -> (u32, u32) {
        let config = if self.reg[FBI_INIT2] & (1 << 4) != 0 { 1 } else { (self.reg[FBI_INIT5] >> 9) & 3 };
        let init1 = self.reg[FBI_INIT1];
        let xtiles = (self.reg[FBI_INIT6] >> 30) & 1 | ((init1 >> 4) & 0xF) << 1 | ((init1 >> 24) & 1) << 5;
        (config, 32 * xtiles)
    }

    /// Where the buffers are, from the fbiInit registers (`recompute_video_memory`).
    pub(crate) fn recompute_video_memory(&mut self) {
        self.blt_queue_stale();
        self.raster_changed();
        if self.banshee.is_some() {
            self.banshee_buffers();
            return;
        }
        let (config, rowpixels) = if self.v2() { self.layout_v2() } else { self.layout_v1() };
        let buffer_pages = (self.reg[FBI_INIT2] >> 11) & 0x1FF;
        let fifo_start = (self.reg[FBI_INIT4] >> 8) & 0x3FF;
        let mut fifo_last = (self.reg[FBI_INIT4] >> 18) & 0x3FF;
        let fbi = &mut self.fbi;
        fbi.rowpixels = rowpixels;
        fbi.stride = raster::Stride::linear(rowpixels as usize);
        fbi.aux_stride = fbi.stride;
        fbi.rgboffs[0] = 0;
        fbi.rgboffs[1] = buffer_pages * 0x1000;
        match config {
            // Three colour buffers and none.
            1 => {
                fbi.rgboffs[2] = 2 * buffer_pages * 0x1000;
                fbi.auxoffs = NONE;
            }
            // Three colour buffers and an auxiliary buffer.
            2 => {
                fbi.rgboffs[2] = 2 * buffer_pages * 0x1000;
                fbi.auxoffs = 3 * buffer_pages * 0x1000;
            }
            // Two colour buffers and an auxiliary buffer (3 is reserved).
            _ => {
                fbi.rgboffs[2] = NONE;
                fbi.auxoffs = 2 * buffer_pages * 0x1000;
            }
        }
        for offs in &mut fbi.rgboffs {
            if *offs != NONE && *offs > *fbi.mask {
                *offs = *fbi.mask;
            }
        }
        if fbi.auxoffs != NONE && fbi.auxoffs > *fbi.mask {
            fbi.auxoffs = *fbi.mask;
        }
        fifo_last = fifo_last.min(*fbi.mask / 0x1000);
        fbi.fifo_size = if fifo_start <= fifo_last && (self.reg[FBI_INIT0] >> 13) & 1 != 0 {
            ((fifo_last + 1 - fifo_start) * 0x1000 / 4).min(65536 * 2)
        } else {
            0
        };
        if fbi.rgboffs[2] == NONE {
            if fbi.frontbuf == 2 {
                fbi.frontbuf = 0;
            }
            if fbi.backbuf == 2 {
                fbi.backbuf = 0;
            }
        }
        self.update_tiles();
    }

    /// The tiles held-back jobs are worked out on, for the buffers where
    /// they are now. Jobs held back for the old ones go to the workers.
    /// A Banshee's are the buffers the recording keeps
    /// (`banshee_mirror_key`): the one colBufferAddr points at and those
    /// drawn into lately, which a program swaps between, so that the
    /// frames drawn into one stay held while it draws into another.
    /// Without a recording, both of its colour buffers are colBufferAddr's,
    /// and nothing is held.
    pub(crate) fn update_tiles(&mut self) {
        let fbi = &self.fbi;
        let word = |offs: u32| (offs != NONE).then_some(offs as usize / 2);
        let recorded = self
            .banshee
            .is_some()
            .then(|| self.mirror_layout())
            .flatten();
        let words = fbi.ram.len();
        let layout = match recorded {
            Some(key) => {
                // The backlog's tiles have one stride and width for the
                // colour buffers, and three of them: colBufferAddr's, and
                // the recording's others that share its stride and width,
                // in the recording's order, which a swap between them
                // leaves as it is.
                let current = key.color_at(fbi.rgboffs[0]).or(key.colors().next());
                let current = current.copied().unwrap_or(mirror::BufferKey::NONE);
                let mut others = 0;
                let mut colour = key.colors().filter(|b| {
                    let take = (b.stride, b.width) == (current.stride, current.width)
                        && (b.at == current.at || others < 2);
                    others += (take && b.at != current.at) as usize;
                    take
                });
                let mut bases = [None, None, None, word(key.aux.at)];
                for slot in &mut bases[..3] {
                    *slot = colour.next().and_then(|b| word(b.at));
                }
                let size = (current.width, key.height);
                TileLayout::new(bases, size, current.stride, key.aux.stride, words)
            }
            None => {
                let [a, b, c] = fbi.rgboffs.map(word);
                let bases = [a, b, c, word(fbi.auxoffs)];
                let size = (fbi.width, fbi.height);
                TileLayout::new(bases, size, fbi.stride, fbi.aux_stride, words)
            }
        };
        if layout != self.backlog.borrow().layout {
            self.release_backlog();
            self.backlog.borrow_mut().layout = layout;
        }
    }

    /// Whether the card drives the monitor: fbiInit0 turns off the VGA
    /// pass-through, and on a Voodoo Graphics its video clock runs.
    pub fn output(&self) -> bool {
        if let Some(b) = &self.banshee {
            return b.extended();
        }
        (self.pci.clock_enabled || !self.chip.pci_video_clock) && self.reg[FBI_INIT0] & 1 != 0
    }

    /// The size of the picture it shows, in the mode's own pixels.
    pub fn size(&self) -> (u32, u32) {
        if let Some(b) = &self.banshee {
            return b.desktop_size();
        }
        (self.fbi.width.max(1), self.fbi.height.max(1))
    }

    /// The size of the picture as the monitor shows it, which `render`
    /// draws: `size`, but a Banshee's or Voodoo3's narrow modes are
    /// twice as wide (`Banshee::picture_size`).
    pub fn picture_size(&self) -> (u32, u32) {
        match &self.banshee {
            Some(b) => b.picture_size(),
            None => self.size(),
        }
    }

    /// The refresh rate of its picture.
    pub fn refresh_hz(&self) -> f64 {
        self.timing.hz()
    }

    /// The video timing of its picture.
    pub fn timing(&self) -> CrtTiming {
        self.timing
    }

    /// A Banshee's video timing, which its VGA core's registers give.
    /// Retraces are counted from time 0 at the timing's rate, so the
    /// swaps' retrace numbers are counted again at the new one: a mode
    /// with a lower refresh rate would otherwise put the next swap as far
    /// ahead as the old rate had counted past the new one, minutes after
    /// a long session, and hold the command FIFOs up until then.
    pub fn set_timing(&mut self, timing: CrtTiming, now: Now) {
        let changed = timing != self.timing;
        let vint_pending = changed && self.banshee_vint_pending(now);
        self.timing = timing;
        if !changed || timing.frame_ns() == 0 {
            return;
        }
        let current = timing.retraces(now.ns);
        self.last_swap = self.last_swap.min(current);
        for s in &mut self.swaps {
            let ns = (s.due as u128 * 1_000_000_000 / PIT_HZ as u128) as u64;
            s.retrace = timing.retraces(ns);
        }
        // The armed retrace interrupt counts retraces the same way: it
        // stays pending, or waits for the next retrace at the new rate.
        if let Some(armed) = self.banshee.as_mut().and_then(|b| b.vint.as_mut()) {
            *armed = if vint_pending { current.saturating_sub(1) } else { current };
        }
    }

    /// Get the picture ready to be drawn (the gamma table's colours), and
    /// say whether the screen changed: the picture shown did, or the card
    /// took or gave back the monitor.
    pub fn prepare_display(&mut self) -> bool {
        let output = self.output();
        let switched = std::mem::replace(&mut self.showing, output) != output;
        let changed = std::mem::take(&mut self.display_dirty);
        if !output {
            return switched;
        }
        if !self.picture_wanted() {
            // The OpenGL renderer draws it: nothing needs the memory. The
            // change stays marked, and a Banshee's video processor's, for
            // the renderer (`banshee_scanout`) or the next picture that
            // does.
            self.display_dirty |= changed;
            return switched;
        }
        // The copy of the picture shown stands in for the memory until the
        // swap shows the next (`hold_shown`).
        if self.held_copy().is_some() {
            let dirty = self.banshee.as_mut().is_some_and(|b| std::mem::take(&mut b.dirty));
            let draw = changed || switched || dirty;
            if self.recording() {
                self.scanout_dirty |= draw;
            }
            return draw;
        }
        if let Some(b) = &mut self.banshee {
            let dirty = std::mem::take(&mut b.dirty);
            let draw = changed || switched || dirty;
            // The OpenGL renderer may show the picture all the same (a
            // recording or a screenshot wants it from memory too): its
            // scanout needs the change as well.
            if self.recording() {
                self.scanout_dirty |= draw;
            }
            // Jobs may still be drawing into what it shows. Those that draw
            // elsewhere, into the next frame, go on beside the program.
            if draw && self.writes_queue() {
                self.catch_up_shown();
            }
            return draw;
        }
        // Jobs may still be drawing into the buffer shown.
        let front = self.fbi.rgboffs[self.fbi.frontbuf as usize];
        if front != NONE && self.drawn_to.contains(&(front as usize / 2)) {
            self.catch_up_shown();
        }
        if self.palette_dirty {
            self.build_palette();
        }
        changed || switched
    }

    /// Whether a Banshee's picture is the one it showed before the program
    /// drew into the buffer the video processor shows while a swap waited
    /// for its retrace (`hold_shown`), the video processor showing the
    /// same memory since. The hold ends when the swap shows
    /// (`banshee_show`), when the card is reset or loaded, and when the
    /// program changes what the video processor shows.
    pub(crate) fn picture_held(&self) -> bool {
        let Some(held) = &self.held else { return false };
        !self.swaps.is_empty() && Some(held.regs) == self.shown_regs()
    }

    /// The copy of the picture held (`hold_shown`): None if the picture
    /// isn't held, or the hold began while the OpenGL renderer drew it,
    /// which keeps its own (`Scanout::held`). The software picture is then
    /// drawn from the memory.
    fn held_copy(&self) -> Option<HeldCopy> {
        let copy = self.held.as_ref()?.copy?;
        self.picture_held().then_some(copy)
    }

    /// The program is about to draw into colour buffer `dest`. On the
    /// card, the drawing commands after a swapbufferCMD that waits for the
    /// retrace wait in the FIFO behind it, and the buffer shown isn't
    /// drawn into until the swap shows the next one. Here they go ahead
    /// beside the program, into the memory, so a Banshee that shows `dest`
    /// while a swap waits holds its picture (`picture_held`): the software
    /// picture as a copy made now, before the drawing, from the frame the
    /// swap that showed it needs (`catch_up_shown`), so that what it shows
    /// is the same however the host's frames fall. Most holds end with no
    /// host frame in them, so the copy keeps the memory's words where it
    /// can (`Banshee::take_shown`), which `render` draws only if asked. A
    /// read of the buffer shown in the meantime (the linear frame buffer,
    /// a 2D blit from it) still gets the next frame's drawing where the
    /// card would give the frame shown (#1179).
    fn hold_shown(&mut self, dest: usize) {
        if self.swaps.is_empty() || self.picture_held() {
            return;
        }
        let Some(b) = &self.banshee else { return };
        if !b.shows(dest as u32 * 2) {
            return;
        }
        let Some(regs) = self.shown_regs() else { return };
        let copy = self.picture_wanted().then(|| {
            if self.writes_queue() {
                self.catch_up_shown();
            }
            // The host may not have drawn this picture yet.
            self.display_dirty = true;
            // The picture is drawn from the memory, which needs the GPU's
            // 2D operations.
            self.gpu_sync_all();
            if let Some(b) = &self.banshee
                && b.take_shown(&self.fbi.ram, &mut self.held_words)
            {
                self.held_keeps += 1;
                return HeldCopy::Words;
            }
            let (w, h) = self.picture_size();
            let (w, h) = (w as usize, h as usize);
            let mut rgba = std::mem::take(&mut self.held_rgba);
            rgba.clear();
            rgba.resize(w * h * 4, 0);
            self.render_memory(&mut rgba, w);
            self.held_rgba = rgba;
            self.held_copies += 1;
            HeldCopy::Picture(w)
        });
        self.held = Some(Held { regs, copy });
    }

    /// What a Banshee shows: whether the video processor drives the
    /// monitor, its mode and size, the desktop's and the overlay's memory,
    /// and the desktop's size from the CRTC, which sizes the picture
    /// (`picture_size`): a new size ends a hold as a new mode does, since
    /// the card never shows the frame held at another size.
    fn shown_regs(&self) -> Option<[u32; 7]> {
        use banshee::{VGA_INIT0, VID_DESKTOP_OVERLAY_STRIDE, VID_DESKTOP_START_ADDR};
        use banshee::{VID_PROC_CFG, VID_SCREEN_SIZE};
        let b = self.banshee.as_ref()?;
        let (width, height) = b.desktop_size();
        Some([
            b.reg(VGA_INIT0),
            b.reg(VID_PROC_CFG),
            b.reg(VID_SCREEN_SIZE),
            b.reg(VID_DESKTOP_START_ADDR),
            b.reg(VID_DESKTOP_OVERLAY_STRIDE),
            b.overlay_addr,
            width << 16 | height,
        ])
    }

    /// Wait for the jobs the picture shown needs: those given out before
    /// the swap that showed it (`front_jobs`). The later ones draw the
    /// next frame into another buffer, beside the program, unless one of
    /// them draws into what the card shows now: then, or where the swap's
    /// jobs aren't known, wait for all of them. What they draw into is
    /// looked at now, not as they come, so a buffer drawn into while it
    /// was shown (double buffering's next frame, sent before the retrace
    /// of its swap) and hidden since doesn't count, and one drawn into
    /// while hidden and shown since does. Of the later jobs, the queue
    /// keeps at most half of what it may hold (`Pool::wait_for_shown`).
    fn catch_up_shown(&mut self) {
        match self.front_jobs {
            Some(number)
                if self.words.borrow().is_empty()
                    && self.backlog.borrow().is_empty()
                    && !self.gpu_behind.get()
                    && !self.drawn_shown(number) =>
            {
                self.pool.wait_for_shown(number)
            }
            _ => self.flush(),
        }
    }

    /// Whether a job in a batch after `number` draws into what the card
    /// shows.
    fn drawn_shown(&self, number: u64) -> bool {
        let drawn = self.drawn.borrow();
        let mut buffers = drawn.buffers.iter().filter(|&&(_, batch)| batch > number);
        let mut bytes = drawn.bytes.iter().filter(|&&(_, _, batch)| batch > number);
        match &self.banshee {
            Some(b) => {
                buffers.any(|&(dest, _)| b.shows(dest as u32 * 2))
                    || bytes.any(|&(at, len, _)| b.shows_bytes(at, Some(len)))
            }
            None => {
                let front = self.color_buffer(0);
                buffers.any(|&(dest, _)| front == Some(dest))
            }
        }
    }

    /// A swap shows what the jobs up to batch `mark` drew
    /// (`swap_mark`): what came before it is drawn when the picture is.
    /// A swap still waiting for its retrace has an earlier mark when one
    /// is shown at once past it, and what was drawn after its mark stays
    /// noted for when it shows its buffer.
    fn shown_up_to(&mut self, mark: Option<u64>) {
        self.gpu_shown();
        self.front_jobs = mark;
        if let Some(mark) = mark {
            let waiting = self.swap_marks.iter().flatten().copied().min();
            let drawn = waiting.map_or(mark, |w| w.min(mark));
            self.drawn.get_mut().forget_before(drawn);
        }
    }

    /// The job just submitted draws into `place`: colour buffer `dest`
    /// (a word offset), or `len` bytes from byte `at`.
    pub(crate) fn note_drawn(&self, place: Place) {
        // Frame buffer writes waiting (`words`) go out with the next job
        // submitted, or at the next swap, in the batch after the last one
        // given out. Jobs held back for the OpenGL renderer go out in a
        // batch not known yet, which may come after a swap's from before
        // the recording: noted as later than any, they hold the picture
        // until the workers catch up.
        let batch = if self.deferring() {
            u64::MAX
        } else if self.words.borrow().is_empty() {
            self.pool.latest_batch()
        } else {
            self.pool.next_batch()
        };
        self.drawn.borrow_mut().note(place, batch);
    }

    /// The batch the jobs submitted so far end with, given out (with the
    /// frame buffer writes waiting): what a swap now needs drawn before
    /// the buffer it shows is. None while jobs are held back for the
    /// OpenGL renderer, which `catch_up_shown` doesn't wait for apart.
    pub(crate) fn swap_mark(&self) -> Option<u64> {
        if self.recording() || !self.backlog.borrow().is_empty() {
            return None;
        }
        self.submit_words();
        Some(self.pool.mark())
    }

    /// Draw the front buffer into `rgba` (RGBA8, `width` pixels a row,
    /// `picture_size` big), through the gamma table (see
    /// `prepare_display`). A picture held is drawn from its copy
    /// (`hold_shown`).
    pub fn render(&self, rgba: &mut [u8], width: usize) {
        match self.held_copy() {
            None => self.render_memory(rgba, width),
            Some(HeldCopy::Words) => {
                self.held_conversions.set(self.held_conversions.get() + 1);
                self.held_words.render(rgba, width);
            }
            Some(HeldCopy::Picture(from)) => {
                if width == 0 || from == 0 {
                    return;
                }
                let held = self.held_rgba.chunks(from * 4);
                for (out, row) in rgba.chunks_mut(width * 4).zip(held) {
                    let n = out.len().min(row.len());
                    out[..n].copy_from_slice(&row[..n]);
                }
            }
        }
    }

    /// Draw the picture the card shows into `rgba`, as `render` does, once
    /// the jobs that draw into what it shows have caught up, as for a
    /// screenshot (`prepare_display` with the picture wanted from
    /// memory), also while the OpenGL renderer draws it (#3326). The
    /// debugger's frame hash takes it this way, at points in emulated
    /// time where the workers may still be drawing, as far as the host's
    /// speed took them. What `prepare_display` tells the window and the
    /// renderer stays for them: the change, the Banshee's video
    /// processor's, and the card taking the monitor (`showing`).
    pub fn render_shown(&mut self, rgba: &mut [u8], width: usize) {
        let showing = self.showing;
        let changed = self.display_dirty;
        let dirty = self.banshee.as_ref().is_some_and(|b| b.dirty);
        let software = self.software_picture;
        // Marked changed, so that the jobs drawing into it catch up.
        self.software_picture = true;
        self.display_dirty = true;
        self.prepare_display();
        self.software_picture = software;
        self.showing = showing;
        self.display_dirty |= changed;
        if let Some(b) = &mut self.banshee {
            b.dirty |= dirty;
        }
        self.render(rgba, width);
    }

    /// Draw the picture the card's memory holds into `rgba`, as `render`
    /// does, held or not: a save state's thumbnail shows what a load of
    /// it shows, since a load lets the hold go.
    pub fn render_memory(&self, rgba: &mut [u8], width: usize) {
        if let Some(b) = &self.banshee {
            // The picture is drawn from the memory, which needs the
            // GPU's 2D operations.
            self.gpu_sync_all();
            b.render(&self.fbi.ram, rgba, width);
            return;
        }
        let (w, h) = (self.fbi.width as usize, self.fbi.height as usize);
        let base = self.fbi.rgboffs[self.fbi.frontbuf as usize];
        if base == NONE {
            return;
        }
        let base = base as usize / 2;
        let ram = &self.fbi.ram;
        for y in 0..h {
            let Some(row) = rgba.get_mut(y * width * 4..(y * width + w.min(width)) * 4) else {
                break;
            };
            let src = base + y * self.fbi.rowpixels as usize;
            for (x, out) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = src + x;
                let pixel = if at < ram.len() { ram.get(at) } else { 0 };
                let [r, g, b] = self.palette[pixel as usize];
                *out = [r, g, b, 255];
            }
        }
    }

    /// The 5-6-5 pixels' colours through the gamma table: each component
    /// scaled to 8 bits and interpolated between the table's 33 entries
    /// (MAME's `screen_update`).
    fn build_palette(&mut self) {
        let table = gamma_table(&self.clut);
        let (mut rt, mut gt, mut bt) = ([0u8; 32], [0u8; 64], [0u8; 32]);
        for x in 0..32usize {
            let y = (x << 3) | (x >> 2);
            rt[x] = table[y][0];
            bt[x] = table[y][2];
        }
        for (v, g) in gt.iter_mut().enumerate() {
            *g = table[(v << 2) | (v >> 4)][1];
        }
        for (pixel, out) in self.palette.iter_mut().enumerate() {
            *out = [rt[pixel >> 11], gt[(pixel >> 5) & 0x3F], bt[pixel & 0x1F]];
        }
        self.palette_dirty = false;
    }

    // --- Timing, swaps and the FIFO ---

    /// The video timing the registers give (`register_timing`), as after
    /// a load, whose swaps were saved counted at it.
    fn update_timing(&mut self) {
        if let Some(timing) = self.register_timing() {
            self.timing = timing;
            self.timing_clocked = self.video_clock().is_some();
        }
    }

    /// The video timing after a write to the video or DAC registers at
    /// `now`. Where the DAC's video clock gives the rate, before or
    /// after, a change counts the swaps' retraces again at the new rate
    /// (`set_timing`); the frame of 60 Hz is taken as it was before the
    /// clock was modelled.
    fn retime(&mut self, now: Now) {
        let Some(timing) = self.register_timing() else {
            return;
        };
        let clocked = self.video_clock().is_some();
        if clocked || self.timing_clocked {
            self.set_timing(timing, now);
        } else {
            self.timing = timing;
        }
        self.timing_clocked = clocked;
    }

    /// The video timing the registers give: hSync, vSync and
    /// videoDimensions' frame at the DAC's video clock (`video_clock`),
    /// or at 60 Hz while the DAC's clock 0 comes from its select pins,
    /// which the emulator doesn't model: a program that never programs
    /// the PLL runs the card at 60 Hz, as DOSBox-X does. None while the
    /// registers describe no frame.
    fn register_timing(&self) -> Option<CrtTiming> {
        let (h, v, dims) = (self.reg[H_SYNC], self.reg[V_SYNC], self.reg[VIDEO_DIMENSIONS]);
        let video = self.chip.video;
        let (vsync_on, vsync_off) = chip::fields(v, video.vsync);
        let (xwidth, vvis) = chip::fields(dims, video.dimensions);
        let vtotal = vsync_off + vsync_on;
        if h == 0 || v == 0 || dims == 0 || vvis == 0 || vtotal <= vvis {
            return None;
        }
        let htotal = self.htotal();
        let line_ns = match self.video_clock() {
            Some(hz) => ((htotal as u64 * 1_000_000_000 + hz / 2) / hz).min(u32::MAX as u64) as u32,
            None => (1_000_000_000 / 60 / vtotal as u64) as u32,
        };
        let hvis = xwidth.min(htotal);
        let sync = vsync_on.clamp(1, vtotal - vvis);
        Some(CrtTiming {
            line_ns,
            hdisplay_ns: (line_ns as u64 * hvis as u64 / htotal.max(1) as u64) as u32,
            total: vtotal,
            display: vvis,
            retrace_start: vvis,
            retrace_end: vvis + sync,
        })
    }

    /// The pixel clock the DAC gives the card, in Hz, once the PLL
    /// control register (0Eh) has clock 0 come from a PLL register (bit
    /// 5, which Glide sets) instead of the select pins: the register its
    /// bits 2:0 pick, 14.318 MHz x (M + 2) / ((N + 2) x 2^P). The colour
    /// modes that take two clocks a pixel (2, 6 and 7 in the command
    /// register's high nibble, 7 being Glide's 24-bit output) halve it,
    /// as in 86Box. None while the pins select it.
    fn video_clock(&self) -> Option<u64> {
        let ctrl = self.pll[0x0E] as u8;
        if self.banshee.is_some() || ctrl & 0x20 == 0 {
            return None;
        }
        let v = self.pll[(ctrl & 7) as usize] as u64;
        let (m, n, p) = (v & 0x7F, (v >> 8) & 0x1F, (v >> 13) & 3);
        let hz = 14_318_180 * (m + 2) / ((n + 2) << p);
        let two_clocks = matches!(self.dac[6] >> 4, 2 | 6 | 7);
        Some(if two_clocks { hz / 2 } else { hz })
    }

    /// A write of `data` to DAC register `reg` through dacData at `now`.
    /// The PLL's data register (5) fills the PLL register the write
    /// address (4) points at, its low byte and then its high one, and
    /// moves the address on after the second; writing the address starts
    /// again at a low byte.
    pub(crate) fn dac_write(&mut self, reg: usize, data: u8, now: Now) {
        if reg == 5 {
            let at = (self.dac[4] & 0x0F) as usize;
            let r = &mut self.pll[at];
            *r = if self.pll_high {
                *r & 0x00FF | (data as u16) << 8
            } else {
                *r & 0xFF00 | data as u16
            };
            if self.pll_high {
                self.dac[4] = self.dac[4].wrapping_add(1);
            }
            self.pll_high = !self.pll_high;
        } else if reg == 4 {
            self.pll_high = false;
        }
        self.dac[reg] = data;
        if matches!(reg, 5 | 6) {
            self.retime(now);
        }
    }

    /// The pixels of a line, sync included, from hSync.
    fn htotal(&self) -> u32 {
        let (on, off) = chip::fields(self.reg[H_SYNC], self.chip.video.hsync);
        off + 1 + on + 1
    }

    /// hvRetrace: the line in bits 12:0 and the pixel in it in bits 26:16.
    pub(crate) fn hv_retrace(&self, now: Now) -> u32 {
        let line = self.timing.line_ns.max(1) as u64;
        let hpos = (now.ns % self.timing.frame_ns().max(1)) % line * self.htotal() as u64 / line;
        (self.scanline(now) & 0x1FFF) | (hpos as u32 & 0x7FF) << 16
    }

    /// The number of retraces that began up to `ns`.
    fn retraces(&self, ns: u64) -> u64 {
        self.timing.retraces(ns)
    }

    /// When retrace number `k` begins, in PIT ticks, rounded up.
    fn retrace_ticks(&self, k: u64) -> u64 {
        (self.retrace_ns(k) as u128 * PIT_HZ as u128).div_ceil(1_000_000_000) as u64
    }

    /// When retrace number `k` begins, in ns.
    fn retrace_ns(&self, k: u64) -> u64 {
        let line = self.timing.line_ns as u64;
        k.saturating_sub(1) * self.timing.frame_ns() + self.timing.retrace_start as u64 * line
    }

    /// The retrace a swap with the swapbufferCMD `data` is due at: the
    /// interval in `bits 8:1` is the retraces to wait after the last
    /// swap's, less one, as 3dfx's Glide writes it (`swap_cmd`) and as
    /// 86Box swaps once its retrace count passes it. MAME swaps once its
    /// count reaches the field, which puts fields 0 and 1 on the same
    /// retrace and would make grBufferSwap(2) swap at every retrace:
    /// Glide's encoding rules that out. None for a swap without bit 0,
    /// which happens at once.
    fn swap_due(&self, data: u32) -> Option<u64> {
        if data & 1 == 0 {
            return None;
        }
        let interval = ((data >> 1) & 0xFF) as u64;
        let after = self.swaps.back().map_or(self.last_swap, |s| s.retrace);
        Some(after + interval + 1)
    }

    /// The retrace a swap with the swapbufferCMD `data` made now waits
    /// for: the one it is due at (`swap_due`), and at least the next.
    /// None for a swap without bit 0, which happens at once.
    pub(crate) fn swap_retrace(&self, data: u32, now: Now) -> Option<u64> {
        self.swap_due(data).map(|due| due.max(self.retraces(now.ns) + 1))
    }

    /// For a swap with the swapbufferCMD `data` made now that waits for a
    /// retrace, whether it came late: the retrace it was due at
    /// (`swap_due`) had begun, so it shows one or more retraces after
    /// that. Late by more than `LATE_RETRACES` is a program that stopped
    /// swapping for a while (a menu, a load), not a frame that took a
    /// little too long. None for a swap without bit 0.
    fn late_swap(&self, data: u32, now: Now) -> Option<bool> {
        let due = self.swap_due(data)?;
        let begun = self.retraces(now.ns);
        Some((due..=due + LATE_RETRACES).contains(&begun))
    }

    /// When a swap with the swapbufferCMD `data` made now would show, in
    /// ns: at once, or at the retrace it waits for.
    pub fn swap_shows_at(&self, data: u32, now: Now) -> u64 {
        match self.swap_retrace(data, now) {
            None => now.ns,
            Some(k) => self.retrace_ns(k),
        }
    }

    /// The display's frame time for a swap with the swapbufferCMD `data`
    /// if it waits for a retrace, as the frame rate cap takes it
    /// (`FrameCap::wait`).
    pub fn swap_refresh_ns(&self, data: u32) -> Option<u64> {
        (data & 1 != 0).then(|| self.timing.frame_ns())
    }

    /// swapbufferCMD: the buffers swap now; with bit 0, the swap also
    /// stays pending until the retrace it waits for (`swap_retrace`). A
    /// swap the frame rate cap holds back (`FrameCap::wait`) waits for
    /// its turn, and the program with it (`Effect::hold_to`), so frames
    /// come at an even pace when it could draw them faster.
    pub(crate) fn swap(&mut self, data: u32, now: Now, effect: &mut Effect) {
        self.backlog.borrow_mut().swapped();
        effect.retrace_swap = self.late_swap(data, now);
        let at = self.swap_shows_at(data, now);
        let turn = self.frame_cap.wait(at, self.swap_refresh_ns(data));
        if let Some(until) = turn {
            let due = (until as u128 * PIT_HZ as u128).div_ceil(1_000_000_000) as u64;
            if due > now.ticks {
                *self.deferred = Some((data, due));
                effect.hold_to = Some(due);
                effect.reschedule = true;
                return;
            }
        }
        self.swap_now(data, now, turn.unwrap_or(0), effect);
    }

    /// The swap with the swapbufferCMD `data` goes ahead, its turn under
    /// the frame rate cap having come at `turn` ns (0 for none): a Voodoo
    /// Graphics' or Voodoo2's, or a Banshee's (`banshee_swap`).
    fn swap_now(&mut self, data: u32, now: Now, turn: u64, effect: &mut Effect) {
        // Within the PIT tick of its turn, a swap counts from its turn.
        let at = self.swap_shows_at(data, now).max(turn);
        self.frame_cap.shown_later(at, self.swap_refresh_ns(data));
        if self.banshee.is_some() {
            self.banshee_swap(data, now, effect);
            return;
        }
        let mark = self.swap_mark();
        self.rotate_buffers();
        self.shown_up_to(mark);
        match self.swap_retrace(data, now) {
            None => self.last_swap = self.retraces(now.ns),
            Some(retrace) => {
                let due = self.retrace_ticks(retrace);
                self.swaps.push_back(PendingSwap { retrace, due });
                effect.reschedule = true;
            }
        }
    }

    fn rotate_buffers(&mut self) {
        let fbi = &mut self.fbi;
        if fbi.rgboffs[2] == NONE {
            fbi.frontbuf = 1 - fbi.frontbuf.min(1);
            fbi.backbuf = 1 - fbi.frontbuf;
        } else {
            fbi.frontbuf = (fbi.frontbuf + 1) % 3;
            fbi.backbuf = (fbi.frontbuf + 1) % 3;
        }
        self.display_dirty = true;
        self.swapped += 1;
    }

    /// Swaps still pending at `ticks`.
    pub fn pending_swaps(&self, ticks: u64) -> usize {
        self.swaps.iter().filter(|s| s.due > ticks).count()
    }

    /// When the last of the swaps pending at `ticks` is done, in PIT
    /// ticks: None if none is pending.
    pub fn swaps_done_at(&self, ticks: u64) -> Option<u64> {
        self.swaps.iter().map(|s| s.due).filter(|&due| due > ticks).max()
    }

    /// When the card next needs attention: its oldest pending swap's
    /// retrace, or the turn of a swap the frame rate cap holds back.
    pub fn next_event(&self) -> Option<u64> {
        let pending = self.swaps.front().map(|s| s.due);
        let deferred = self.deferred.map(|(_, due)| due);
        pending.into_iter().chain(deferred).min()
    }

    /// When the swap the frame rate cap holds back is due, if one is.
    pub fn deferred_swap(&self) -> Option<u64> {
        self.deferred.map(|(_, due)| due)
    }

    /// Make the swap the frame rate cap held back when its turn came, and
    /// retire the swaps whose retraces came.
    pub fn service(&mut self, now: Now) {
        self.service_into(now, &mut Effect::default());
    }

    /// `service`, with what the command FIFOs a swap held up ask for once
    /// they go on (a Banshee's next swap among the timer events) put in
    /// `effect`.
    fn service_into(&mut self, now: Now, effect: &mut Effect) {
        let mut released = false;
        if let Some((data, due)) = *self.deferred
            && due <= now.ticks
        {
            *self.deferred = None;
            let turn = crate::timer::mul_div_ceil(due, 1_000_000_000, PIT_HZ);
            self.swap_now(data, now, turn, effect);
            released = true;
        }
        let ticks = now.ticks;
        let mut retired = 0;
        while let Some(front) = self.swaps.front().copied() {
            if front.due > ticks {
                break;
            }
            self.swaps.pop_front();
            self.last_swap = front.retrace;
            self.fifo_writes = 0;
            retired += 1;
        }
        if self.banshee.is_some() {
            self.banshee_swaps_done(retired, released, now, effect);
        }
    }

    /// A write that goes through the FIFO: behind a pending swap it waits
    /// there, and a full FIFO stalls the CPU until the swap is done.
    fn fifo_write(&mut self, now: Now, effect: &mut Effect) {
        self.service_into(now, effect);
        let Some(front) = self.swaps.front() else { return };
        self.fifo_writes += 1;
        let capacity = if self.cmdfifo_on() {
            (self.cmdfifo.end.saturating_sub(self.cmdfifo.base) / 4).max(1)
        } else if self.fbi.fifo_size > 0 {
            self.fbi.fifo_size
        } else {
            64
        };
        if self.fifo_writes > capacity {
            effect.stall_to = Some(front.due);
        }
    }

    /// Whether the card's video is in the vertical retrace at `now`. Every
    /// chip's status register shows it in bit 6, which is clear during the
    /// retrace and set outside it.
    fn in_vretrace(&self, now: Now) -> bool {
        self.timing.status(now.ns) & 0x08 != 0
    }

    /// When, in nanoseconds, the vertical retrace next begins or ends after
    /// `now`: until then `in_vretrace` stays as it is.
    pub fn next_vretrace_change(&self, now: Now) -> u64 {
        self.timing.next_status_change(now.ns, 0x08)
    }

    /// The status register (`register_r`'s status case). Bit 6 is set
    /// outside the vertical retrace and clear during it, as the Voodoo
    /// and Voodoo2 specifications say. 3dfx's drivers read it that way:
    /// grSstVRetraceOn in the Voodoo2's glide2x.dll 2.56.00.0456 (driver
    /// 3.03.00) returns whether `status & 0x40` is 0, and so does the
    /// vertical blank test of its DirectDraw driver, 3dfx32v2.dll.
    fn status(&self, now: Now) -> u32 {
        let pending = self.pending_swaps(now.ticks) as u32;
        let mut result = 0x3F;
        if !self.in_vretrace(now) {
            result |= 1 << 6;
        }
        if pending > 0 {
            result |= 7 << 7;
        }
        result |= (self.fbi.frontbuf as u32) << 10;
        let free = if pending > 0 && self.fbi.fifo_size > 0 {
            self.fbi.fifo_size.saturating_sub(self.fifo_writes).min(0xFFFF)
        } else {
            0xFFFF
        };
        result |= free << 12;
        result |= pending.min(7) << 28;
        result
    }

    /// The scanline the card's video is on, for vRetrace.
    fn scanline(&self, now: Now) -> u32 {
        let frame = self.timing.frame_ns().max(1);
        ((now.ns % frame) / self.timing.line_ns.max(1) as u64) as u32
    }

    /// After a load: what is worked out from the registers.
    pub fn after_load(&mut self) {
        self.recompute_video_memory();
        self.fbi.yorigin = match &self.banshee {
            Some(b) => b.y_origin(),
            None => (self.reg[FBI_INIT3] >> 22) & 0x3FF,
        };
        let reg = self.reg.clone();
        for tmu in &mut self.tmu {
            tmu.rebuild(&reg[..]);
        }
        self.update_timing();
        self.palette_dirty = true;
        self.display_dirty = true;
        // The picture is drawn from the memory loaded, as it is.
        self.held = None;
        // The swaps' batches were the workers' before the load: each swap
        // still pending waits for all, and those queued later keep their
        // place beside `overlay_queue`.
        let pending = self.banshee.as_ref().map_or(0, |b| b.overlay_queue.len());
        self.swap_marks = std::iter::repeat_n(None, pending).collect();
        self.front_jobs = None;
        // The memory loaded is newer than anything on the GPU.
        self.gpu.get_mut().tracker.mark_all();
        self.gpu_behind.set(false);
        if crate::deterministic::active() {
            self.gpu_loaded();
        }
        if let Some(mirror) = self.mirror.get_mut() {
            mirror.invalidate();
            mirror.forget_textures();
        }
    }

    // --- The OpenGL renderer's recording ---

    /// Record the drawing for the OpenGL renderer, or stop.
    pub fn set_mirror(&mut self, on: bool) {
        if on != self.recording() {
            // What only the renderer has comes back before it goes, and
            // the card has no link to it from then on.
            if !on {
                self.set_gpu_link(None);
            }
            *self.mirror.get_mut() = on.then(|| Box::new(mirror::Mirror::new()));
            // `Mirror::others`, which the list goes by, starts over.
            self.replay_lose("other");
            self.release_backlog();
            self.update_tiles();
            // A renderer starting over has none of the picture.
            self.gpu.get_mut().tracker.mark_all();
            self.display_dirty = true;
        }
    }

    /// Whether the display wants the card's picture from its memory (the
    /// OpenGL renderer draws it otherwise): screenshots, recordings and
    /// overlays that mix with it.
    pub fn set_software_picture(&mut self, on: bool) {
        if on && !self.software_picture {
            self.display_dirty = true;
        }
        self.software_picture = on;
    }

    /// Whether the display draws the card's picture from its memory.
    pub fn picture_wanted(&self) -> bool {
        !self.recording() || self.software_picture
    }

    pub fn mirror_attached(&self) -> bool {
        self.recording()
    }

    /// What draws the card's 3D now: OpenGL while the card records its
    /// drawing for it, the card's own rasterizer otherwise.
    pub fn renderer(&self) -> Renderer {
        if self.recording() { Renderer::OpenGl } else { Renderer::Software }
    }

    /// Whether the card records its drawing for the OpenGL renderer.
    pub(crate) fn recording(&self) -> bool {
        self.mirror.borrow().is_some()
    }

    /// The buffers' layout the recording has.
    pub(crate) fn mirror_layout(&self) -> Option<mirror::LayoutKey> {
        self.mirror.borrow().as_ref()?.layout().copied()
    }

    /// Take the buffers' pixels for the recording if their layout changed
    /// since it last did, or it wants them.
    pub(crate) fn mirror_sync(&mut self) {
        let old = {
            let mirror = self.mirror.borrow();
            let Some(mirror) = mirror.as_ref() else {
                return;
            };
            let layout = mirror.layout();
            if self.banshee.is_some() && layout.is_some_and(|old| self.banshee_layout_is(old)) {
                return;
            }
            layout.copied()
        };
        let key = self.mirror_key(old.as_ref());
        if !self
            .mirror
            .get_mut()
            .as_ref()
            .is_some_and(|m| m.needs_snapshot(&key))
        {
            return;
        }
        self.flush();
        let size = self.fbi.ram.bytes() as u64;
        let clamp = |(start, end): (u64, u64)| (start.min(size) as u32, end.min(size) as u32);
        // The 3D engine drew into the buffers before without marking the
        // pages it changed, which the renderer's copy of the memory may
        // now be read or drawn into at: it gets them again.
        for (start, end) in old.iter().flat_map(|old| old.spans()).map(clamp) {
            self.gpu.get_mut().tracker.mark(start, end);
        }
        // The software renderer draws the buffers into the memory from
        // now on, where the GPU may have done a 2D operation. The
        // program reads none of it here: the hot bytes there don't stay
        // hot for it.
        for (start, end) in key.spans().map(clamp) {
            self.gpu_sync_cooling(start, end);
        }
        let snapshot = self.snapshot(&key);
        if let Some(mirror) = self.mirror.get_mut() {
            mirror.resync(snapshot, key);
        }
        // A program's write may now land on a pixel of theirs, which the
        // recording hears of (`mirror_memory`).
        self.gpu.get_mut().tracker.revoke_writes();
        // A Banshee's tiles follow the recording's buffers.
        self.update_tiles();
    }

    /// The layout the drawing is in now, `old` the one recorded last.
    fn mirror_key(&self, old: Option<&mirror::LayoutKey>) -> mirror::LayoutKey {
        if self.banshee.is_some() {
            return self.banshee_mirror_key(old);
        }
        let fbi = &self.fbi;
        let buffer = |offs: u32, stride| mirror::BufferKey::new(offs, stride, fbi.width);
        let mut color = [mirror::BufferKey::NONE; mirror::COLOR_BUFFERS];
        for (c, &offs) in color.iter_mut().zip(&fbi.rgboffs) {
            *c = buffer(offs, fbi.stride);
        }
        let aux = buffer(fbi.auxoffs, fbi.aux_stride);
        mirror::LayoutKey {
            width: fbi.width,
            ..mirror::LayoutKey::new(fbi.height, color, aux)
        }
    }

    /// The pixels of `key`'s buffers, each in a picture of the key's
    /// width: its columns past its own width are 0.
    fn snapshot(&self, key: &mirror::LayoutKey) -> mirror::Snapshot {
        let ram = &self.fbi.ram;
        let (width, height) = (key.width as usize, key.height as usize);
        let pixels = |b: &mirror::BufferKey| -> Vec<u16> {
            let (base, stride) = (b.at as usize / 2, b.stride);
            let own = (b.width as usize).min(width);
            let mut out = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = base + stride.row(y);
                out.extend((0..own).map(|x| {
                    let at = row + stride.col(x);
                    if at < ram.len() { ram.get(at) } else { 0 }
                }));
                out.resize((y + 1) * width, 0);
            }
            out
        };
        mirror::Snapshot {
            color: key.colors().map(pixels).collect(),
            aux: key.aux.is_some().then(|| pixels(&key.aux)),
            layout: key.layout(),
        }
    }

    /// The drawing recorded since the last frame, and what the card shows.
    pub fn take_mirror(&mut self) -> Option<mirror::Frame> {
        self.mirror_sync();
        let key = self.mirror_layout()?;
        let front = match &self.banshee {
            Some(_) => self.banshee_mirror_front(&key),
            None => {
                let front = self.fbi.rgboffs[self.fbi.frontbuf as usize];
                (front != NONE).then_some(front / 2)
            }
        };
        // The rows read back cool after a second or so of frames, whether
        // the card shows its picture or not.
        self.gpu_frame();
        let output = self.output();
        let scanout = if output && self.banshee.is_some() {
            self.banshee_scanout(&key)
        } else {
            None
        };
        let commands = self.mirror.get_mut().as_mut()?.take();
        Some(mirror::Frame {
            commands,
            front,
            output,
            width: key.width,
            height: key.height,
            clut: self.clut,
            scanout,
        })
    }

    /// Bytes `start..end` of the frame buffer were written other than
    /// through the 3D engine (the CPU through a Banshee's linear frame
    /// buffer, its 2D engine, a command FIFO): tell the recording the
    /// pixels of its buffers there, from memory, which has what the 3D
    /// engine drew before (the writers catch up first).
    pub(crate) fn mirror_memory(&mut self, start: u32, end: u32) {
        let Some(mirror) = self.mirror.get_mut() else {
            return;
        };
        // The renderer's copy of the memory gets the pages again.
        self.gpu.get_mut().tracker.mark(start, end);
        // The texture units read the same memory: what the recording
        // decoded from there is out of date.
        for tmu in &mut self.tmu {
            tmu.note_written(start, end);
        }
        // With no layout yet, the next snapshot reads the memory.
        let Some(pixels_wide) = mirror.layout().map(|key| key.width) else {
            return;
        };
        let ram = &self.fbi.ram;
        let word = |at: usize| if at < ram.len() { ram.get(at) } else { 0 };
        let by_word = |mirror: &mut mirror::Mirror| {
            let (mut at, end) = (start / 2, end.div_ceil(2));
            while at < end {
                let Some((dest, x, y, run)) = mirror.row_at(at) else {
                    at += 1;
                    continue;
                };
                let words = at..(at + run).min(end);
                at = words.end;
                let values = words.map(|at| word(at as usize));
                mirror.pixel_run(dest, (x, y), values, pixels_wide);
            }
        };
        if end.saturating_sub(start) <= 16 {
            by_word(mirror);
            return;
        }
        let Some(key) = mirror.layout().copied() else {
            return;
        };
        // The rows the bytes may touch, or the words themselves if they
        // are fewer: a tiled buffer's rows come in bands of 32, which a
        // burst into one tile would push whole.
        let rows = key.rows_in(start, end);
        let width = |dest| key.buffer(dest).map_or(0, |b| b.width);
        let pixels: u64 = rows
            .iter()
            .map(|&(dest, first, last)| (last - first) as u64 * width(dest) as u64)
            .sum();
        if (end - start).div_ceil(2) as u64 <= pixels {
            by_word(mirror);
            return;
        }
        for (dest, first, last) in rows {
            let Some(&buffer) = key.buffer(dest) else {
                continue;
            };
            let (base, stride) = (buffer.at / 2, buffer.stride);
            for y in first..last {
                let row = base as usize + stride.row(y as usize);
                for x in 0..buffer.width {
                    let value = word(row + stride.col(x as usize));
                    mirror.pixel(dest, x, y, value, key.width);
                }
            }
        }
    }

    /// Pixel `x` of buffer row `y` written through the frame buffer: tell
    /// the recording its colour in buffer `dest` (a word offset) and its
    /// auxiliary buffer's value, those written.
    pub(crate) fn mirror_pixel(&mut self, dest: usize, x: i32, y: i32, color: Option<u16>, aux: Option<u16>) {
        let Some(mirror) = self.mirror.get_mut() else { return };
        let fbi = &self.fbi;
        // The recorded buffers' size: on a Banshee the 3D engine reaches
        // further down than they go (`banshee_buffers`). Read through a
        // reference: the layout is large, and this runs for each pixel.
        let dest = Some(dest as u32);
        let (color_size, aux_size) = {
            let key = mirror.layout();
            let size = |buffer: Option<u32>| match key {
                Some(k) => (k.buffer(buffer).map_or(k.width, |b| b.width), k.height),
                None => (fbi.width, fbi.height),
            };
            (size(dest), size(None))
        };
        let inside = |(width, height): (u32, u32)| {
            x >= 0 && y >= 0 && (x as u32) < width && (y as u32) < height
        };
        if let Some(value) = color
            && inside(color_size)
        {
            mirror.pixel(dest, x as u32, y as u32, value, color_size.0);
        }
        if let Some(value) = aux
            && inside(aux_size)
        {
            mirror.pixel(None, x as u32, y as u32, value, aux_size.0);
        }
    }

    /// The same for a write through the pixel pipeline, whose results are
    /// in memory: the colour, and with `aux` the auxiliary buffer's value.
    pub(crate) fn mirror_written(&mut self, dest: usize, x: i32, y: i32, aux: bool) {
        if !self.recording() || x < 0 || y < 0 {
            return;
        }
        let fbi = &self.fbi;
        let word = |base: usize, stride: raster::Stride| {
            let at = base + stride.row(y as usize) + stride.col(x as usize);
            (at < fbi.ram.len()).then(|| fbi.ram.get(at))
        };
        let color = word(dest, fbi.stride);
        let aux = if aux && fbi.auxoffs != NONE {
            word(fbi.auxoffs as usize / 2, fbi.aux_stride)
        } else {
            None
        };
        self.mirror_pixel(dest, x, y, color, aux);
    }

    /// For the debugger: what the card is doing.
    pub fn describe(&self, now: Now) -> serde_json::Value {
        let init: Vec<String> =
            [FBI_INIT0, FBI_INIT1, FBI_INIT2, FBI_INIT3, FBI_INIT4].iter().map(|&r| format!("{:08X}", self.reg[r])).collect();
        let mut v = serde_json::json!({
            "model": self.board.model().name(),
            "board_mb": self.board.megabytes(),
            "base": format!("{:08X}", self.pci.bar),
            "clock": self.pci.clock_enabled,
            "output": self.output(),
            "width": self.fbi.width,
            "height": self.fbi.height,
            "hz": (self.refresh_hz() * 100.0).round() / 100.0,
            "front": self.fbi.frontbuf,
            "back": self.fbi.backbuf,
            "pending_swaps": self.pending_swaps(now.ticks),
            "fifo_writes": self.fifo_writes,
            "triangles": self.reg[FBI_TRIANGLES_OUT],
            "fbiInit": init,
            "init_enable": format!("{:08X}", self.pci.init_enable),
            "opengl": self.recording(),
            "held_jobs": self.backlog.borrow().len(),
            "pruned_jobs": self.backlog.borrow().pruned,
            "catch_ups": self.catch_ups.get(),
            "queue_full": self.pool.full_waits(),
            "gpu_reads": self.gpu_reads,
            "gpu_alpha": self.gpu_alpha(),
            "gpu_read_backs": self.gpu_read_backs.get(),
            "gpu_read_rows": self.gpu_rows.borrow().rows,
            "gpu_partial_reads": self.gpu_rows.borrow().partial,
            "gpu_read_rows_drawn": self.gpu_rows.borrow().drawn_rows,
            "gpu_read_rows_undrawn": self.gpu_rows.borrow().undrawn_rows,
            "gpu_only_jobs": self.gpu_only.get(),
            "released_jobs": self.backlog.borrow().released,
            "counters_read": self.counters_read.get(),
            "software_picture": self.picture_wanted(),
            "gpu_2d": self.banshee.is_some().then(|| self.gpu_describe()),
            "banshee": self.banshee.as_ref().map(|b| b.describe()),
            "banshee_3d": self.banshee.is_some().then(|| self.banshee_3d_describe()),
            "cmdfifo": self.cmdfifo_on().then(|| serde_json::json!({
                "base": format!("{:06X}", self.cmdfifo.base),
                "end": format!("{:06X}", self.cmdfifo.end),
                "read": format!("{:06X}", self.cmdfifo.read),
                "depth": self.cmdfifo.depth,
                "holes": self.cmdfifo.holes,
            })),
        });
        // What draws the card's 3D now (`renderer`), as the ToadForce's
        // status names its own.
        v["renderer"] = self.renderer().name().into();
        v["gpu_batches"] = self.gpu_batches().into();
        v["held_copies"] = self.held_copies.into();
        v["held_keeps"] = self.held_keeps.into();
        v["held_conversions"] = self.held_conversions.get().into();
        v["read_waits"] = self.read_waits.get().into();
        v["card_copies"] = self.card_copies.get().into();
        v["bus_writes"] = self.bus_writes.into();
        v["write_runs"] = self.runs.into();
        v["raster_states"] = self.raster_states.into();
        v["run_writes"] = self.run_writes.into();
        v["whole_triangles"] = self.whole_triangles.into();
        v["textures"] = self
            .mirror
            .borrow()
            .as_ref()
            .map_or(serde_json::Value::Null, |m| {
                let c = m.texture_counts();
                serde_json::json!({
                    "hashed": c.hashed,
                    "decoded": c.decoded,
                    "texels": c.texels,
                    "no_room": c.no_room,
                    "most_bytes": c.most_bytes,
                })
            });
        // Why jobs the renderer drew were drawn here too, and why it can't
        // have them alone, if it can't.
        v["software_jobs"] = self.gpu_too.describe();
        v["gpu_link_problem"] = self.gpu.borrow().link_problem().into();
        v["gpu_read_ms"] = self.gpu.borrow().read_ms().into();
        v["gpu_programs"] = self.gpu.borrow().programs();
        v["gpu_writes_ahead"] = self.gpu_writes_ahead.get().into();
        v["pixel_reads"] = self.replay.borrow().describe();
        v
    }
}

/// What the gamma table (clutData, 33 entries of RGB) makes of each 8-bit
/// value of red, green and blue: between two of its entries, as the card
/// interpolates (MAME's `screen_update`).
pub fn gamma_table(clut: &[u32; 33]) -> [[u8; 3]; 256] {
    let mut clut = *clut;
    // Some programs write 0 to the last entry and mean white.
    if clut[32] & 0xFF_FFFF == 0 && clut[31] & 0xFF_FFFF != 0 {
        clut[32] = 0x20FF_FFFF;
    }
    let comp = |y: usize, shift: u32| -> u8 {
        let lo = (clut[y >> 3] >> shift) & 0xFF;
        let hi = (clut[(y >> 3) + 1] >> shift) & 0xFF;
        ((lo * (8 - (y as u32 & 7)) + hi * (y as u32 & 7)) >> 3) as u8
    };
    std::array::from_fn(|y| [comp(y, 16), comp(y, 8), comp(y, 0)])
}

/// The gamma table at power-on: 5-bit values scaled to 8 bits, white at
/// the end.
fn default_clut() -> [u32; 33] {
    let mut clut = [0u32; 33];
    for (i, c) in clut.iter_mut().enumerate().take(32) {
        let v = ((i << 3) | (i >> 2)) as u32;
        *c = (i as u32) << 24 | v << 16 | v << 8 | v;
    }
    clut[32] = 0x20FF_FFFF;
    clut
}

/// The section a save state keeps the card in: its memory first, where
/// it stays in place for rewind's deltas.
impl State for Voodoo {
    fn save(&self, w: &mut Writer) {
        // Everything drawn before its memory is saved, the GPU's 2D
        // operations too.
        self.catch_up();
        self.gpu_sync_all();
        self.board.save(w);
        self.fbi.ram.save(w);
        for tmu in self.tmu.iter().filter(|t| !t.ram.same(&self.fbi.ram)) {
            tmu.ram.save(w);
        }
        self.reg[..].iter().for_each(|r| r.save(w));
        self.pci.save(w);
        self.dac.save(w);
        self.dac_read.save(w);
        self.fbi.save(w);
        for tmu in &self.tmu {
            tmu.save(w);
        }
        self.send_config.save(w);
        self.counted().save(w);
        self.clut.save(w);
        self.swaps.save(w);
        self.last_swap.save(w);
        self.fifo_writes.save(w);
        // Added later, at the end, where a state without them ends: the
        // swap the frame rate cap holds back.
        let (data, due) = self.deferred.unwrap_or_default();
        self.deferred.is_some().save(w);
        data.save(w);
        due.save(w);
        // Where the last capped swap's time was: the frame rate cap's own
        // section has it now (`Bus::frame_cap`).
        0u64.save(w);
        // Then a Voodoo2's own.
        self.cmdfifo.save(w);
        self.svert.save(w);
        self.sverts.save(w);
        self.blt.save(w);
        match &self.banshee {
            Some(b) => b.save(w),
            // Added later, at the end of a Voodoo Graphics' or Voodoo2's
            // state: the DAC's PLL registers.
            None => {
                self.pll.save(w);
                self.pll_high.save(w);
            }
        }
        // Added later, at the end: the order of the setup engine's slots.
        self.sslots_swapped.save(w);
    }

    fn load(&mut self, r: &mut Reader) -> Result<()> {
        self.flush();
        self.blt_queue_stale();
        let mut board = Board::default();
        board.load(r)?;
        if board != self.board {
            return Err(StateError::Mismatch(format!(
                "its 3dfx card is a {} with {} MB, this one a {} with {} MB",
                board.model().name(),
                board.megabytes(),
                self.board.model().name(),
                self.board.megabytes()
            )));
        }
        self.fbi.ram.load(r)?;
        let fb = self.fbi.ram.clone();
        for tmu in self.tmu.iter_mut().filter(|t| !t.ram.same(&fb)) {
            tmu.ram.load(r)?;
        }
        for reg in self.reg.iter_mut() {
            reg.load(r)?;
        }
        self.pci.load(r)?;
        self.dac.load(r)?;
        self.dac_read.load(r)?;
        self.fbi.load(r)?;
        for tmu in &mut self.tmu {
            tmu.load(r)?;
        }
        self.send_config.load(r)?;
        self.stats.load(r)?;
        self.pool.reset_stats();
        self.clut.load(r)?;
        self.swaps.load(r)?;
        self.last_swap.load(r)?;
        self.fifo_writes.load(r)?;
        let (mut deferred, mut data, mut due, mut capped_at) = (false, 0u32, 0u64, 0u64);
        if !r.is_empty() {
            deferred.load(r)?;
            data.load(r)?;
            due.load(r)?;
            capped_at.load(r)?;
        }
        // A state saved before the frame rate cap had a section of its
        // own has the card's last capped swap here, for the cap. A later
        // state's section comes after this one and replaces it.
        if capped_at != 0 {
            self.frame_cap.shown(capped_at);
        }
        *self.deferred = deferred.then_some((data, due));
        self.cmdfifo = Default::default();
        self.svert = Default::default();
        self.sverts = 0;
        self.blt = Default::default();
        if !r.is_empty() {
            self.cmdfifo.load(r)?;
            self.svert.load(r)?;
            self.sverts.load(r)?;
            self.blt.load(r)?;
        }
        if let Some(b) = &mut self.banshee {
            b.load(r)?;
            b.engine.after_load();
            b.dirty = true;
        }
        // A state from before the PLL was kept has the select pins
        // choosing the clock: the 60 Hz frame it was saved at.
        self.pll = [0; 16];
        self.pll_high = false;
        if self.banshee.is_none() && !r.is_empty() {
            self.pll.load(r)?;
            self.pll_high.load(r)?;
        }
        // A state from before the slots' order was kept has it guessed
        // from the setup mode and the vertex count: right for a strip or a
        // fan that began as one (`Voodoo::guess_slots_swapped`).
        self.sslots_swapped = self.guess_slots_swapped();
        if !r.is_empty() {
            self.sslots_swapped.load(r)?;
        }
        self.after_load();
        Ok(())
    }
}
