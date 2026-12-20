//! The time SetDIBits and CreateDIBitmap(CBM_INIT) take to convert a
//! DIB into a bitmap, as Windows 95 and 98 SE took it on period PCs
//! (fixtures/probe-gdi-upload). The built-in GDI converts on the host,
//! in no emulated time at all, and a game that draws each frame of an
//! animation by uploading it runs through the animation as fast as the
//! host can: Konami's NFL Football showed one frame of its helmet
//! animation of thirteen (#4236).
//!
//! The probe measured the conversion on each CPU family the emulator
//! has (a 486DX2-66, a Pentium 133, a Pentium MMX 233, a K6-2 300, a
//! Pentium Pro 200, Pentium IIs at 266, 350 and 450 MHz), and found its
//! time within a family to be in inverse proportion to the clock. So
//! the costs are in instructions: what the period CPU ran meanwhile, on
//! the probe's game-like loop. Charged as those instructions' time at
//! the emulated speed, an upload takes the share of a game's time it
//! took on the period PC at any `cycles` at or above the period CPU's
//! rate (`Costs::rate`). Below it, an upload takes the period PC's
//! time, as a blit does (`draw::stall_period`): Windows' code ran at
//! least that fast on any PC of the family, and at `cycles=auto`'s
//! starting 3000 the charge would otherwise make it 34 times slower
//! than a Pentium II's.
//!
//! A Win16 program's call takes the Win32 time less a saving fitted
//! per family (`Costs::win16`): a part for an image up to 64 KB or
//! past it, and a part each RLE run; its failing calls, and those into
//! a bitmap it can't convert into, have their own costs
//! (`Costs::failed16`, `Costs::refused16`). The first SetDIBits into a
//! new bitmap of the display's format, CreateDIBitmap(CBM_INIT)'s too,
//! takes longer, by the pixel (`Device::init`), and so does CBM_INIT of
//! a monochrome bitmap (`Device::init_mono`).
//!
//! Into a DIB section of 4 or 8 bits, the color table costs most: at
//! each call Windows looks every color of the DIB's up in the section's,
//! entry by entry, unless the two are the same (`TableWork`).

use super::bitmap::DibInfo;
use super::gdi;
use super::upload_costs::{COSTS, Costs, Device};
use crate::cpu::{Cpu, CpuModel};

const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;

/// The work RLE codes make: pixels of encoded runs, runs (with the
/// deltas, which cost as much), pixels and packets of absolute (literal)
/// runs, and line ends. A converter walks the codes this way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RleWork {
    pub pixels: u64,
    pub runs: u64,
    pub literal: u64,
    pub packets: u64,
    pub lines: u64,
}

impl RleWork {
    /// Pixels the codes set.
    pub fn drawn(&self) -> u64 {
        self.pixels + self.literal
    }
}

/// The work of the RLE8 codes `codes` (RLE4 with `four`) on the scan
/// lines `start` to `start + lines`, counted from the bottom.
pub fn rle_work(codes: &[u8], four: bool, start: u64, lines: u64) -> RleWork {
    let end = start + lines;
    let mut w = RleWork::default();
    let (mut i, mut y) = (0, 0u64);
    while i + 1 < codes.len() {
        let (n, v) = (codes[i], codes[i + 1]);
        i += 2;
        let inside = (start..end).contains(&y);
        if n > 0 {
            if inside {
                w.pixels += u64::from(n);
                w.runs += 1;
            }
            continue;
        }
        match v {
            0 => {
                if inside {
                    w.lines += 1;
                }
                y += 1;
            }
            1 => break,
            2 => {
                if i + 1 >= codes.len() {
                    break;
                }
                if inside {
                    w.runs += 1;
                }
                y += u64::from(codes[i + 1]);
                i += 2;
            }
            count => {
                if inside {
                    w.literal += u64::from(count);
                    w.packets += 1;
                }
                let bytes = if four {
                    usize::from(count).div_ceil(2)
                } else {
                    usize::from(count)
                };
                i += bytes.next_multiple_of(2);
            }
        }
    }
    w
}

/// What SetDIBits converts into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// A bitmap in the display's format: CreateCompatibleBitmap's, or
    /// CreateBitmap's of the display's depth.
    Display,
    /// A monochrome bitmap.
    Mono,
    /// A DIB section of so many bits a pixel.
    Section(u32),
    /// A bitmap of another depth than the display's and 1, which Windows
    /// 9x makes but can't convert into: SetDIBits fails on it.
    Other,
}

/// What the color table of a DIB costs its conversion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableWork {
    /// Its colors aren't those of the conversion before (`new_table`).
    pub new: bool,
    /// They are those of the DIB section converted into, in their places.
    pub same: bool,
    /// The entries of the section's table compared with them: for each
    /// color, those up to the one equal to it, or all if none is.
    pub compares: u64,
}

impl TableWork {
    /// The colors `colors` of a DIB of `bpp` bits a pixel, for a DIB
    /// section of `into` bits and the table `section`.
    pub fn for_section(colors: &[u32], bpp: u32, section: &[u32], into: u32) -> TableWork {
        let compares = colors.iter().map(|c| {
            let at = section.iter().position(|s| s == c);
            at.map_or(section.len(), |i| i + 1) as u64
        });
        TableWork {
            new: false,
            same: bpp == into && !colors.is_empty() && colors == section,
            compares: compares.sum(),
        }
    }
}

/// The costs of `model`'s family. The 386 runs neither Windows 95 nor
/// 98 well enough to measure, and 86Box has no Pentium III: they take
/// those of the closest family measured, the 486 and the Pentium II,
/// whose core the Pentium III has (#4349).
fn costs(model: CpuModel) -> &'static Costs {
    let family = match model {
        CpuModel::I386 | CpuModel::I486 => 0,
        CpuModel::Pentium => 1,
        CpuModel::PentiumMmx => 2,
        CpuModel::K6_2 => 3,
        CpuModel::PentiumPro => 4,
        CpuModel::PentiumII | CpuModel::PentiumIII => 5,
    };
    &COSTS[family]
}

/// The display's costs at `bpp` bits a pixel.
fn display(costs: &Costs, bpp: u32) -> &Device {
    &costs.display[match bpp {
        ..=8 => 0,
        9..=16 => 1,
        17..=24 => 2,
        _ => 3,
    }]
}

/// The source formats of `Costs::other`'s rows: uncompressed of 1, 4, 8,
/// 16, 24 and 32 bits a pixel, RLE4, RLE8.
fn source(info: &DibInfo) -> usize {
    match (info.compression, info.bpp) {
        (BI_RLE4, _) => 6,
        (BI_RLE8, _) => 7,
        (_, 1) => 0,
        (_, 4) => 1,
        (_, 8) => 2,
        (_, 16) => 3,
        (_, 24) => 4,
        _ => 5,
    }
}

/// What a Win16 program's call with the DIB `info` takes less than a
/// Win32 one's: Win32's GDI hands the 16-bit one its image, at a higher
/// cost past 64 KB, where it takes more than one segment (the whole
/// image counts, also for a call of fewer lines), and the Pentium and
/// Pentium Pro walk RLE codes' `runs` faster for a Win16 program.
fn win16_saving(costs: &Costs, info: &DibInfo, runs: u64) -> f64 {
    // Uncompressed bits have the size their rows give, whatever
    // biSizeImage says.
    let rle = matches!(info.compression, BI_RLE8 | BI_RLE4);
    let size = if rle && info.image_size != 0 {
        u64::from(info.image_size)
    } else {
        info.stride() as u64 * info.abs_height() as u64
    };
    costs.win16[usize::from(size > 0x1_0000)] + costs.win16[2] * runs as f64
}

/// The instructions converting the DIB `info` into `into` takes: its
/// scan lines `start` to `start + lines`, with `codes` for an RLE DIB.
/// `table` is its color table's work, `win16` for a Win16 program's call.
#[allow(clippy::too_many_arguments)]
pub fn instructions(
    model: CpuModel,
    screen_bpp: u32,
    into: Dest,
    info: &DibInfo,
    codes: &[u8],
    start: u32,
    lines: u32,
    table: TableWork,
    win16: bool,
) -> f64 {
    let costs = costs(model);
    let rle = matches!(info.compression, BI_RLE8 | BI_RLE4);
    let work = if rle {
        rle_work(
            codes,
            info.compression == BI_RLE4,
            start.into(),
            lines.into(),
        )
    } else {
        RleWork::default()
    };
    if win16 && into == Dest::Other {
        return costs.refused16[failed_kind(info)];
    }
    // Bits of more than 64 KB take their segments' time, also when fewer
    // of their lines are converted.
    let size = info.stride() as u64 * info.abs_height() as u64;
    let segments = if !rle && size > 0x1_0000 && into != Dest::Other {
        costs.segments[0] + costs.segments[1] * size.div_ceil(0x1_0000) as f64
    } else {
        0.0
    };
    let none = if lines == 0 && into != Dest::Other {
        costs.no_lines[failed_kind(info)]
    } else {
        0.0
    };
    let saved = if win16 {
        win16_saving(costs, info, work.runs)
    } else {
        0.0
    };
    // A Win16 program's 8-bit bits of more than 64 KB took longer into a
    // 24- or 32-bit DIB section than Win32's, 1.15 to 2.04 times in each
    // family (`y-*-w16-8.txt` in fixtures/probe-gdi-upload). Only one
    // size was timed, so whether that is a cost a pixel or one past 64
    // KB is open: it is charged a pixel past 64 KB alone.
    let wide = match into {
        Dest::Section(d @ (24 | 32)) if win16 && info.bpp == 8 && size > 0x1_0000 && !rle => {
            costs.win16_wide[usize::from(d == 32)] * f64::from(lines) * info.width.max(0) as f64
        }
        // RLE codes there took longer than Win32's less the saving too:
        // RLE4 into 24 bits 1.01 to 1.08 times Win32's time in each
        // family, RLE8 into 24 bits 1.00 to 1.06 and into 32 bits 1.02 to
        // 1.04, where RLE4 into 32 bits took 0.88 to 0.98 times it. Their
        // 1x1 cases saved as the others did. Only 416x158 of 28 runs a row
        // was timed: it is charged a pixel drawn (#4599).
        Dest::Section(d @ (24 | 32)) if win16 && rle => {
            let four = info.compression == BI_RLE4;
            costs.win16_rle[usize::from(!four)][usize::from(d == 32)] * work.drawn() as f64
        }
        _ => 0.0,
    };
    let call = win32_instructions(costs, screen_bpp, into, info, &work, lines, table);
    (call + segments + wide - none - saved).max(0.0)
}

/// `instructions` of a Win32 program's call, of the RLE codes' `work`.
fn win32_instructions(
    costs: &Costs,
    screen_bpp: u32,
    into: Dest,
    info: &DibInfo,
    work: &RleWork,
    lines: u32,
    table: TableWork,
) -> f64 {
    let rle = matches!(info.compression, BI_RLE8 | BI_RLE4);
    let pixels = if rle {
        work.drawn()
    } else {
        info.width.max(0) as u64 * u64::from(lines)
    } as f64;
    let entries = info.colors.len() as f64;
    match into {
        Dest::Display => {
            let d = display(costs, screen_bpp);
            let call = if rle {
                let t = if info.compression == BI_RLE4 {
                    &d.rle4
                } else {
                    &d.rle8
                };
                t[0] + t[1] * entries
                    + t[2] * work.lines as f64
                    + t[3] * work.pixels as f64
                    + t[4] * work.runs as f64
                    + t[5] * work.literal as f64
                    + t[6] * work.packets as f64
            } else {
                let [fixed, line, pixel] = d.rgb[source(info)];
                fixed + line * f64::from(lines) + pixel * pixels
            };
            let table = if table.new && info.bpp <= 8 {
                d.table[0] + d.table[1] * entries
            } else {
                0.0
            };
            call + table
        }
        Dest::Mono | Dest::Section(_) => {
            let row = match into {
                Dest::Mono => 0,
                Dest::Section(bpp) => match bpp {
                    1 => 1,
                    4 => 2,
                    8 => 3,
                    16 => 4,
                    24 => 5,
                    _ => 6,
                },
                _ => unreachable!(),
            };
            let [fixed, pixel] = costs.other[row][source(info)];
            // Windows compares the tables of two 8-bit DIBs first, and
            // looks nothing up if they are the same. Into any section of
            // the same table the pixels need no translation.
            let colors = match into {
                Dest::Section(8) if table.same => {
                    let [fixed, entry] = costs.same_table;
                    fixed + entry * entries
                }
                Dest::Section(4 | 8) => {
                    fixed + costs.entry[row] * entries + costs.compare * table.compares as f64
                }
                Dest::Mono if table.new => fixed + (costs.entry[row] + costs.mono_table) * entries,
                _ => fixed + costs.entry[row] * entries,
            };
            let pixel = if table.same && !rle {
                costs.same_pixel[source(info)]
            } else {
                pixel
            };
            colors + pixel * pixels
        }
        Dest::Other => costs.refused[source(info)],
    }
}

/// The instructions a SetDIBits of the DIB `info` takes that fails on
/// its scan range or the bitmap's size, or for 16-bit `lines` past
/// 0x7FFF sets nothing; `win16` for a Win16 program's call. The probe
/// timed 8-bit bits, 24-bit bits and RLE8 codes, of 0x8000 and 0xFFFF
/// lines; the others take the time of their kind, and the counts between
/// that of 0x8000.
pub fn failed_instructions(model: CpuModel, info: &DibInfo, lines: u16, win16: bool) -> f64 {
    let kind = failed_kind(info);
    let costs = costs(model);
    let table = if win16 {
        &costs.failed16[..]
    } else {
        &costs.failed[..]
    };
    let row = match lines {
        ..=0x7FFF => 0,
        // RLE codes get this far only into 1 bit, where the probe timed
        // 0x8000 lines alone.
        0xFFFF if kind != 2 => 2,
        _ => 1,
    };
    table[row.min(table.len() - 1)][kind]
}

/// What a SetDIBits of 0xFFFF lines of RLE codes takes over one of the
/// line it sets.
pub fn past_end_instructions(model: CpuModel, into: Dest) -> f64 {
    costs(model).past_end[usize::from(matches!(into, Dest::Section(_)))]
}

/// The column of `Costs::failed` and `Costs::refused16` of the DIB
/// `info`: bits of up to 8 bits a pixel, of more, or RLE codes.
fn failed_kind(info: &DibInfo) -> usize {
    match info.compression {
        BI_RLE8 | BI_RLE4 => 2,
        _ if info.bpp <= 8 => 0,
        _ => 1,
    }
}

/// The extra the first SetDIBits into a new bitmap of the display's
/// format takes over one into a bitmap drawn into before, for a bitmap
/// of `pixels` pixels. CreateDIBitmap(CBM_INIT) takes as long as
/// CreateCompatibleBitmap and SetDIBits into the new bitmap, and both
/// take this longer than with a SetDIBits into a used one
/// (fixtures/probe-gdi-upload: `x-` against `load-`). One of fewer lines
/// takes their share, and one into a monochrome bitmap nothing
/// (`first-`). It depends on the desktop's depth.
pub fn first_write_instructions(model: CpuModel, screen_bpp: u32, pixels: u64) -> f64 {
    let [fixed, pixel] = display(costs(model), screen_bpp).init;
    fixed + pixel * pixels as f64
}

/// The extra CreateDIBitmap(CBM_INIT) of a monochrome bitmap of `pixels`
/// pixels takes over making it and a SetDIBits into it. It isn't the
/// first write's: it grows with the desktop's depth, which the size of
/// the monochrome bitmap doesn't, and without CBM_INIT the call takes as
/// long as making a bitmap of the display's format
/// (fixtures/probe-gdi-upload: `m-` against `x-`). So Windows seems to
/// go through one. A Win16 program's takes as long.
pub fn mono_init_instructions(model: CpuModel, screen_bpp: u32, pixels: u64) -> f64 {
    let [fixed, pixel] = display(costs(model), screen_bpp).init_mono;
    fixed + pixel * pixels as f64
}

/// What a new color table of `entries` colors takes a conversion into a
/// bitmap of the display's format at `screen_bpp` bits a pixel
/// (`Device::table`): Windows 98's for a table that Windows 3.1's
/// CreateDIBitmap matches (`shims::win31::dib_costs`).
pub fn table_instructions(model: CpuModel, screen_bpp: u32, entries: usize) -> f64 {
    let d = display(costs(model), screen_bpp);
    d.table[0] + d.table[1] * entries as f64
}

/// Whether `colors` differ from those of the last conversion into one of
/// GDI's own bitmaps, which they become: converting through a new color
/// table makes GDI build its translation again. A monochrome bitmap's
/// conversion takes the display's translation's place, a DIB section's
/// doesn't (fixtures/probe-gdi-upload, `table_` of `p-`).
pub fn new_table(cpu: &mut Cpu, colors: &[u32]) -> bool {
    let kept = &mut *gdi(cpu).upload_colors;
    if kept.as_deref() == Some(colors) {
        return false;
    }
    *kept = Some(colors.to_vec());
    true
}

/// Let the time of `instructions` of the period CPU's pass: at the
/// emulated speed, as many instructions' time, and no more than the
/// period CPU took (`Costs::rate`).
pub fn take(cpu: &mut Cpu, instructions: f64) {
    let rate = costs(cpu.model).rate;
    let cycles = f64::from(cpu.bus.clock.cycles_per_ms()).max(rate);
    let ns = (instructions.max(0.0) * 1_000_000.0 / cycles).round() as u64;
    cpu.bus.stall_charged(ns);
}
