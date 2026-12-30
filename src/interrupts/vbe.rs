//! The VESA BIOS Extensions, VBE 2.0: INT 10h AH=4Fh, and the video
//! BIOS's VBE data (strings, the mode list and the window function) in the
//! ROM at C000h. The card behind them is `video::vbe`.

use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::video::adapter::Adapter;
use crate::video::vbe::{LFB_BASE, MODE_NUMBER, Vbe, VbeMode, WINDOW_SIZE};
use crate::video::VideoMode;
use iced_x86::Register;

/// Where the VBE data is in the video BIOS segment C000h.
const ROM_SEGMENT: u16 = 0xC000;
const OEM_STRING: u16 = 0x0100;
const VENDOR_NAME: u16 = 0x0120;
const PRODUCT_NAME: u16 = 0x0130;
const PRODUCT_REVISION: u16 = 0x0140;
const MODE_LIST: u16 = 0x0180;
/// Where the list is when it has no room there, with the modes a user adds.
const LONG_MODE_LIST: u16 = 0x0600;
/// The window function modes point at (WinFuncPtr), for programs that
/// switch banks with a far call instead of INT 10h.
pub const WINDOW_FUNCTION: u16 = 0x01C0;
/// The protected-mode interface (function 0Ah).
pub const PM_TABLE: u16 = 0x0200;

const OEM: &[u8] = b"rust-dos VBE 2.0\0";
/// The S3's OEM string, as its BIOS (and DOSBox-X's) has it, for drivers
/// that look for the chip there.
const S3_OEM: &[u8] = b"S3 Incorporated. Trio64\0";
const S3_OEM_STRING: u16 = 0x0150;
/// A mach64's, as ATI's BIOSes have it.
const ATI_OEM: &[u8] = b"ATI MACH64\0";
const ATI_OEM_STRING: u16 = 0x0170;
const VENDOR: &[u8] = b"rust-dos\0";
const PRODUCT: &[u8] = b"rust-dos SVGA\0";
const REVISION: &[u8] = b"2.0\0";

/// VBE status in AX: supported (4Fh) and successful (AH=0), failed, or
/// not possible in the current mode.
pub(super) const SUCCESS: u16 = 0x004F;
pub(super) const FAILED: u16 = 0x014F;
pub(super) const INVALID_NOW: u16 = 0x024F;

fn rom(offset: u16) -> usize {
    ((ROM_SEGMENT as usize) << 4) + offset as usize
}

/// Write the VBE data into the video BIOS. The mode list depends on the
/// card, which `video::bios::install` writes (`install_mode_list`).
pub fn install_rom(bus: &mut Bus) {
    for (offset, text) in [
        (OEM_STRING, OEM),
        (S3_OEM_STRING, S3_OEM),
        (ATI_OEM_STRING, ATI_OEM),
        (VENDOR_NAME, VENDOR),
        (PRODUCT_NAME, PRODUCT),
        (PRODUCT_REVISION, REVISION),
    ] {
        bus.write_rom(rom(offset), text);
    }
    bus.write_rom(rom(WINDOW_FUNCTION), &[0xFE, 0x39, crate::bios::SERVICE_VBE_WINDOW, 0xCB]);
    bus.write_rom(rom(PM_TABLE), &pm_table(bus.most_mode_memory()));
    super::vbe_tseng::install_rom(bus);
}

/// Set Window in protected mode: bank DX of window BL (only A exists)
/// goes to the Super VGA's bank register, CRTC 6Ah.
#[rustfmt::skip]
const PM_SET_WINDOW: &[u8] = &[
    0x52,                   // push edx
    0x50,                   // push eax
    0xB0, 0x6A,             // mov al,6Ah
    0x88, 0xD4,             // mov ah,dl
    0x66, 0xBA, 0xD4, 0x03, // mov dx,3D4h
    0x66, 0xEF,             // out dx,ax      ; index, then data at 3D5h
    0x58,                   // pop eax
    0x5A,                   // pop edx
    0xC3,                   // ret
];

/// Set Window over more than the 256 banks (16 MB) that CRTC 6Ah counts:
/// 6Bh has the bank's bits from 8 on.
#[rustfmt::skip]
const PM_SET_WIDE_WINDOW: &[u8] = &[
    0x53,                   // push ebx
    0x52,                   // push edx
    0x50,                   // push eax
    0x89, 0xD3,             // mov ebx,edx
    0x66, 0xBA, 0xD4, 0x03, // mov dx,3D4h
    0xB0, 0x6A,             // mov al,6Ah
    0x88, 0xDC,             // mov ah,bl
    0x66, 0xEF,             // out dx,ax
    0xB0, 0x6B,             // mov al,6Bh
    0x88, 0xFC,             // mov ah,bh
    0x66, 0xEF,             // out dx,ax
    0x58,                   // pop eax
    0x5A,                   // pop edx
    0x5B,                   // pop ebx
    0xC3,                   // ret
];

/// Set Display Start in protected mode: DX:CX is the start in bytes over 4
/// (CRTC 0Dh, 0Ch and 69h). With BL=80h it returns once the vertical
/// retrace that shows it has begun.
#[rustfmt::skip]
const PM_SET_DISPLAY_START: &[u8] = &[
    0x50,                   // push eax
    0x53,                   // push ebx
    0x52,                   // push edx
    0x88, 0xD7,             // mov bh,dl
    0x66, 0xBA, 0xD4, 0x03, // mov dx,3D4h
    0xB0, 0x0D,             // mov al,0Dh
    0x88, 0xCC,             // mov ah,cl
    0x66, 0xEF,             // out dx,ax
    0xB0, 0x0C,             // mov al,0Ch
    0x88, 0xEC,             // mov ah,ch
    0x66, 0xEF,             // out dx,ax
    0xB0, 0x69,             // mov al,69h
    0x88, 0xFC,             // mov ah,bh
    0x66, 0xEF,             // out dx,ax
    0xF6, 0xC3, 0x80,       // test bl,80h
    0x74, 0x0E,             // jz done
    0x66, 0xBA, 0xDA, 0x03, // mov dx,3DAh
    0xEC,                   // wait1: in al,dx
    0xA8, 0x08,             // test al,8
    0x75, 0xFB,             // jnz wait1     ; out of any retrace
    0xEC,                   // wait2: in al,dx
    0xA8, 0x08,             // test al,8
    0x74, 0xFB,             // jz wait2      ; into the next
    0x5A,                   // done: pop edx
    0x5B,                   // pop ebx
    0x58,                   // pop eax
    0xC3,                   // ret
];

/// Set Primary Palette in protected mode: CX entries from DX on, from
/// ES:EDI as blue, green, red and padding.
#[rustfmt::skip]
pub(crate) const PM_SET_PALETTE: &[u8] = &[
    0x50,                   // push eax
    0x51,                   // push ecx
    0x52,                   // push edx
    0x57,                   // push edi
    0x88, 0xD0,             // mov al,dl
    0x66, 0xBA, 0xC8, 0x03, // mov dx,3C8h
    0xEE,                   // out dx,al
    0x66, 0x42,             // inc dx
    0x66, 0x85, 0xC9,       // test cx,cx
    0x74, 0x15,             // jz done
    0x26, 0x8A, 0x47, 0x02, // next: mov al,es:[edi+2]
    0xEE,                   // out dx,al
    0x26, 0x8A, 0x47, 0x01, // mov al,es:[edi+1]
    0xEE,                   // out dx,al
    0x26, 0x8A, 0x07,       // mov al,es:[edi]
    0xEE,                   // out dx,al
    0x83, 0xC7, 0x04,       // add edi,4
    0x66, 0x49,             // dec cx
    0x75, 0xEB,             // jnz next
    0x5F,                   // done: pop edi
    0x5A,                   // pop edx
    0x59,                   // pop ecx
    0x58,                   // pop eax
    0xC3,                   // ret
];

/// The ports the protected-mode code uses; no memory-mapped registers.
#[rustfmt::skip]
const PM_PORTS: &[u8] = &[0xD4, 0x03, 0xD5, 0x03, 0xDA, 0x03, 0xC8, 0x03, 0xC9, 0x03, 0xFF, 0xFF, 0xFF, 0xFF];

/// The table function 0Ah returns: the offsets of the three routines and
/// of the port list, then the list and the 32-bit code, each routine
/// ending in a near RET. `memory` is the most bytes of video memory that
/// banks reach in any mode: a program may ask for the routines before it
/// sets one, and keep a copy of them.
fn pm_table(memory: usize) -> Vec<u8> {
    let set_window = if memory / WINDOW_SIZE > 0x100 {
        PM_SET_WIDE_WINDOW
    } else {
        PM_SET_WINDOW
    };
    let mut table = vec![0u8; 8];
    let mut offsets = Vec::new();
    for part in [set_window, PM_SET_DISPLAY_START, PM_SET_PALETTE, PM_PORTS] {
        offsets.push(table.len() as u16);
        table.extend_from_slice(part);
    }
    for (i, offset) in offsets.into_iter().enumerate() {
        table[i * 2..i * 2 + 2].copy_from_slice(&offset.to_le_bytes());
    }
    table
}

/// Write `bytes` to the caller's buffer at `addr`, through the page tables
/// of a Windows virtual machine.
fn write_bytes(bus: &mut Bus, addr: usize, bytes: &[u8]) {
    bus.guest_write_bytes(addr as u32, bytes);
}

/// INT 10h AH=4Fh.
pub fn handle(cpu: &mut Cpu) {
    // The ET4000's BIOS has VBE 1.2 of its own.
    if cpu.bus.vga.adapter.is_et4000() {
        return super::vbe_tseng::handle(cpu);
    }
    let es_di = cpu.get_physical_addr(cpu.es(), cpu.di());
    let status = match cpu.get_al() {
        // Waiting for the retrace: the call runs again, registers intact.
        0x07 => match display_start(cpu) {
            Some(status) => status,
            None => return,
        },
        0x00 => controller_info(cpu, es_di),
        0x01 => mode_info(cpu, cpu.cx(), es_di),
        0x02 => set_mode(cpu, cpu.bx()),
        0x03 => {
            // Under a ToadForce's own mode, the mode the BIOS set last:
            // the one that comes back when the card's mode ends.
            let vbe = match cpu.bus.toadforce_legacy() {
                Some(vga) => vga.vesa.map(|(number, ..)| (number, vga.lfb)),
                None => (cpu.bus.video_mode == VideoMode::Vesa)
                    .then_some(cpu.bus.vbe.mode)
                    .flatten()
                    .map(|mode| (mode.number, cpu.bus.vbe.lfb)),
            };
            let mode = match vbe {
                Some((number, lfb)) => number | if lfb { 0x4000 } else { 0 },
                None => cpu.bus.guest_read_8(0x0449) as u16,
            };
            cpu.set_bx(mode);
            SUCCESS
        }
        0x04 => save_restore_state(cpu),
        0x05 => window(cpu),
        0x06 => scan_line_length(cpu),
        0x08 => dac_width(cpu),
        0x09 => palette(cpu, es_di),
        // The protected-mode interface: ES:DI, CX bytes long. A mach64's
        // goes through its own ports, wherever they are now.
        0x0A if cpu.get_reg8(Register::BL) == 0 => {
            let table = if cpu.bus.mach64() {
                crate::mach64::bios::pm_table(cpu.bus.mach64.io_base())
            } else {
                pm_table(cpu.bus.most_mode_memory())
            };
            cpu.bus.write_rom(rom(PM_TABLE), &table);
            cpu.set_es(ROM_SEGMENT);
            cpu.set_di(PM_TABLE);
            cpu.set_cx(table.len() as u16);
            SUCCESS
        }
        // VBE/DDC, on a Voodoo3 with its monitor's EDID.
        0x15 if cpu.bus.banshee().is_some() => ddc(cpu, es_di),
        _ => FAILED,
    };
    cpu.set_ax(status);
}

/// Function 15h, VBE/DDC: BL=00h reports DDC2 transfers, which take
/// no time here; BL=01h reads EDID block DX (only block 0 exists) into
/// ES:DI.
fn ddc(cpu: &mut Cpu, addr: usize) -> u16 {
    match cpu.get_reg8(Register::BL) {
        0x00 => {
            cpu.set_bx(0x0002);
            SUCCESS
        }
        0x01 if cpu.dx() == 0 => {
            let edid = crate::voodoo::banshee::ddc::edid();
            write_bytes(&mut cpu.bus, addr, &edid);
            SUCCESS
        }
        _ => FAILED,
    }
}

/// The mode numbers of the BIOS of `adapter`, whose memory is `vbe`, ending
/// in FFFFh.
fn mode_list(vbe: &Vbe, adapter: Adapter) -> Vec<u8> {
    let mut list: Vec<u8> = vbe
        .listed(adapter)
        .flat_map(|m| m.number.to_le_bytes())
        .collect();
    list.extend([0xFF, 0xFF]);
    list
}

/// Where a mode list of `len` bytes is in the ROM.
fn list_offset(len: usize) -> u16 {
    if MODE_LIST as usize + len <= WINDOW_FUNCTION as usize {
        MODE_LIST
    } else {
        LONG_MODE_LIST
    }
}

/// Write the mode list of the BIOS of `adapter` into the ROM, where the
/// VbeInfoBlock of VBE 1.x callers points.
pub fn install_mode_list(bus: &mut Bus, adapter: Adapter) {
    let list = mode_list(&bus.vbe, adapter);
    bus.write_rom(rom(list_offset(list.len())), &list);
}

/// Function 00h: the VbeInfoBlock. Callers asking for VBE 2.0 (with "VBE2"
/// in the buffer) get 512 bytes with the mode list and the strings in the
/// buffer, where protected-mode programs can reach them; others get the
/// 256 bytes of VBE 1.x pointing into the ROM.
fn controller_info(cpu: &mut Cpu, addr: usize) -> u16 {
    let vbe2 = (0..4).map(|i| cpu.bus.guest_read_8((addr + i) as u32)).eq(*b"VBE2");
    let (seg, off) = (cpu.es(), cpu.di());
    let far = |offset: u16| (ROM_SEGMENT as u32) << 16 | offset as u32;
    let (oem, oem_string) = match *cpu.bus.vga.adapter {
        a if a.is_s3() => (S3_OEM, S3_OEM_STRING),
        a if a.is_mach64() => (ATI_OEM, ATI_OEM_STRING),
        _ => (OEM, OEM_STRING),
    };
    let mut block = vec![0u8; if vbe2 { 512 } else { 256 }];
    block[0..4].copy_from_slice(b"VESA");
    block[4..6].copy_from_slice(&0x0200u16.to_le_bytes());
    // Capabilities: the DAC can switch to 8 bits per color.
    block[10..14].copy_from_slice(&1u32.to_le_bytes());
    let list = mode_list(&cpu.bus.vbe, *cpu.bus.vga.adapter);
    let banks = (cpu.bus.vbe.total / WINDOW_SIZE) as u16;
    block[18..20].copy_from_slice(&banks.to_le_bytes());
    if vbe2 {
        // The mode list in the reserved area, the strings in OemData.
        let in_buffer = |at: usize| (seg as u32) << 16 | off.wrapping_add(at as u16) as u32;
        block[34..34 + list.len()].copy_from_slice(&list);
        block[14..18].copy_from_slice(&in_buffer(34).to_le_bytes());
        block[20..22].copy_from_slice(&0x0200u16.to_le_bytes());
        let mut at = 256;
        for (field, text) in [(6, oem), (22, VENDOR), (26, PRODUCT), (30, REVISION)] {
            block[at..at + text.len()].copy_from_slice(text);
            block[field..field + 4].copy_from_slice(&in_buffer(at).to_le_bytes());
            at += text.len();
        }
    } else {
        block[6..10].copy_from_slice(&far(oem_string).to_le_bytes());
        block[14..18].copy_from_slice(&far(list_offset(list.len())).to_le_bytes());
    }
    write_bytes(&mut cpu.bus, addr, &block);
    SUCCESS
}

/// The color masks of a direct color mode: size and position of red,
/// green, blue and the reserved bits.
pub(super) fn color_masks(bpp: u8) -> [u8; 8] {
    match bpp {
        15 => [5, 10, 5, 5, 5, 0, 1, 15],
        16 => [5, 11, 6, 5, 5, 0, 0, 0],
        24 => [8, 16, 8, 8, 8, 0, 0, 0],
        32 => [8, 16, 8, 8, 8, 0, 8, 24],
        _ => [0; 8],
    }
}

/// Function 01h: the ModeInfoBlock of mode CX, all 256 bytes of it, with
/// the fields VBE 2.0 doesn't define zeroed. The VBE 2.0 standard says
/// so ("Version 1.1 and later VBE will zero out all unused fields in the
/// Mode Information Block, always returning exactly 256 bytes"), and the
/// video BIOSes of the time do it: Cirrus's 5428 and 5436, S3's
/// Vision964, Trio64V+ and ViRGE, Tseng's ET4000/W32, ATI's mach64 and
/// Trident's 9440 change all 256 bytes of the caller's buffer, those
/// that report VBE 1.2 too. DOSBox and DOSBox-X write 256 bytes as well.
/// A program that gives a smaller buffer loses what follows it, on a
/// real PC too; `game_fixes` patches the ones known
/// (`whales-voyage-vesa-intro`).
fn mode_info(cpu: &mut Cpu, number: u16, addr: usize) -> u16 {
    let Some(mode) = cpu.bus.vbe.bios_mode(number, *cpu.bus.vga.adapter) else {
        return FAILED;
    };
    let mut block = [0u8; 256];
    // Supported, extended information, color, graphics, linear frame buffer.
    block[0..2].copy_from_slice(&0x009Bu16.to_le_bytes());
    block[2] = 0x07; // window A: there, readable, writable
    block[4..6].copy_from_slice(&((WINDOW_SIZE / 1024) as u16).to_le_bytes()); // granularity, KB
    block[6..8].copy_from_slice(&((WINDOW_SIZE / 1024) as u16).to_le_bytes()); // size, KB
    block[8..10].copy_from_slice(&0xA000u16.to_le_bytes());
    let window_function = (ROM_SEGMENT as u32) << 16 | WINDOW_FUNCTION as u32;
    block[12..16].copy_from_slice(&window_function.to_le_bytes());
    block[16..18].copy_from_slice(&(mode.pitch() as u16).to_le_bytes());
    block[18..20].copy_from_slice(&mode.width.to_le_bytes());
    block[20..22].copy_from_slice(&mode.height.to_le_bytes());
    block[22] = 8; // character cell
    block[23] = 16;
    block[24] = 1; // planes
    block[25] = mode.bpp;
    block[26] = 1; // banks
    block[27] = if mode.bpp == 8 { 4 } else { 6 }; // packed pixel or direct color
    let pages = cpu.bus.mode_memory(&mode) / mode.picture_bytes();
    block[29] = (pages - 1).min(255) as u8;
    block[30] = 1;
    block[31..39].copy_from_slice(&color_masks(mode.bpp));
    // The S3's frame buffer is where its registers put it for the mode
    // (`s3_program_mode`).
    // A ToadForce's is its BAR 1, wherever the system put that. While
    // the BAR decodes nothing the card has no linear frame buffer, and
    // the mode is reported without one.
    let base = if cpu.bus.toadforce() {
        *cpu.bus.vbe.lfb_base
    } else {
        Some(LFB_BASE as u32)
    };
    if base.is_none() {
        block[0] &= !0x80;
    }
    block[40..44].copy_from_slice(&base.unwrap_or(0).to_le_bytes());
    write_bytes(&mut cpu.bus, addr, &block);
    SUCCESS
}

/// Whether a ToadForce has no linear frame buffer to give a mode: its
/// BAR 1 decodes nothing (chapter 4 of `docs/toadforce-spec.md`).
fn no_frame_buffer(bus: &Bus) -> bool {
    bus.toadforce() && bus.vbe.lfb_base.is_none()
}

/// Whether a VBE mode's picture of `height` lines of `pitch` bytes from
/// `start` reaches past the video BIOS's memory on a ToadForce, whose
/// card memory goes on after it (chapter 4 of `docs/toadforce-spec.md`).
/// The other adapters have no memory there, and their display wraps.
fn past_bios_memory(bus: &Bus, start: u32, pitch: u32, height: u16) -> bool {
    bus.toadforce() && start as u64 + pitch as u64 * height as u64 > bus.vbe.memory as u64
}

/// Function 02h: set mode BX (bit 14 with the linear frame buffer, bit 15
/// keeping video memory). Standard modes go to AH=00h.
fn set_mode(cpu: &mut Cpu, bx: u16) -> u16 {
    let keep = bx & 0x8000 != 0;
    if bx & MODE_NUMBER < 0x100 {
        super::int10::set_mode(cpu, (bx & 0x7F) as u8 | if keep { 0x80 } else { 0 });
        return SUCCESS;
    }
    let Some(mode) = cpu.bus.vbe.bios_mode(bx, *cpu.bus.vga.adapter) else {
        let line = format!(
            "[BIOS] VESA mode {:03X}h isn't one of this BIOS's",
            bx & MODE_NUMBER
        );
        cpu.bus.log_string(&line);
        return FAILED;
    };
    let mode = &mode;
    if bx & 0x4000 != 0 && no_frame_buffer(&cpu.bus) {
        let line = format!(
            "[BIOS] VESA mode {:03X}h has no linear frame buffer: BAR 1 decodes nothing",
            bx & MODE_NUMBER
        );
        cpu.bus.log_string(&line);
        return FAILED;
    }
    enter_mode(&mut cpu.bus, mode, bx & 0x4000 != 0, keep);
    cpu.bus.banshee_mode_set();
    // BIOS data area: a mode byte of 68h-80h for the modes up to 118h, and
    // the text grid of 8x16 characters. The modes from 119h on share 7Fh
    // with 117h, which is rust-dos's own choice: counted on, their bytes
    // would have bit 7 set, and be those of standard modes without it.
    let mode_byte = match mode.number {
        0x119..0x180 => 0x7F,
        number => (number - 0x98) as u8,
    };
    cpu.bus.guest_write_8(0x0449, mode_byte);
    cpu.bus.guest_write_16(0x044A, mode.width / 8);
    cpu.bus.guest_write_8(0x0484, (mode.height / 16 - 1) as u8);
    cpu.bus.guest_write_16(0x0485, 16);
    cpu.bus.guest_write_8(0x0462, 0);
    SUCCESS
}

/// Switch the card to a VESA mode.
pub fn enter_mode(bus: &mut Bus, mode: &VbeMode, lfb: bool, keep: bool) {
    bus.log_string(&format!(
        "[BIOS] Switch to VESA mode {:03X}h ({}x{}, {} bits per pixel)",
        mode.number, mode.width, mode.height, mode.bpp
    ));
    // A ToadForce's own mode ends first.
    bus.toadforce_mode_set();
    // The clear writes card memory: what a ToadForce's host renderer
    // drew there is read back first, so that it doesn't come back over
    // the black, and its copies of those bytes are stale after it.
    bus.use_vesa_memory(bus.mode_memory(mode));
    let memory = bus.vbe.memory;
    if !keep {
        bus.toadforce_touch(0, memory);
    }
    bus.vbe.set_mode(mode, lfb, keep);
    if !keep {
        bus.toadforce_wrote(0, memory);
    }
    bus.video_mode = VideoMode::Vesa;
    // The VGA side runs as a 256-color mode, at the mode's own timing.
    bus.vga.set_video_mode(VideoMode::Vesa);
    bus.vga.set_fixed_timing(Some(mode.timing));
    bus.vga.mark_dirty_full();
    // The Offset register has the mode's line length, which a program
    // may read and change.
    bus.vbe_offset_follow();
    // An S3's own registers say the same, as its BIOS sets them; a
    // mach64's accelerator CRTC shows the mode.
    if bus.vga.adapter.is_s3() {
        bus.s3_program_mode(mode);
    }
    if bus.vga.adapter.is_mach64() {
        crate::mach64::bios::program_mode(bus, mode);
    }
    if bus.vga.adapter.is_verite() {
        bus.verite_program_mode(mode);
    }
    // A ToadForce counts the retraces of the mode's timing from here.
    bus.toadforce_retime();
    // The time of the mode's writes counts from here too: from the next
    // batch on, a run would depend on where its batches end.
    bus.refresh_video_cost();
}

/// Function 04h: the size of the state buffer (DL=0), and saving (DL=1)
/// or restoring (DL=2) the VBE state at ES:BX. It fits one 64-byte block.
fn save_restore_state(cpu: &mut Cpu) -> u16 {
    let addr = cpu.get_physical_addr(cpu.es(), cpu.bx());
    match cpu.get_reg8(Register::DL) {
        0x00 => cpu.set_bx(1),
        0x01 => {
            let vbe = &cpu.bus.vbe;
            let mode = vbe.mode.map_or(0, |m| m.number) | if vbe.lfb { 0x4000 } else { 0 };
            let (bank, pitch, start) = (vbe.bank, vbe.pitch, vbe.start);
            cpu.bus.guest_write_16((addr) as u32, mode);
            cpu.bus.guest_write_32((addr + 2) as u32, bank);
            cpu.bus.guest_write_32((addr + 6) as u32, pitch);
            cpu.bus.guest_write_32((addr + 10) as u32, start);
        }
        0x02 => {
            let mode = cpu.bus.guest_read_16((addr) as u32);
            let saved = cpu.bus.vbe.bios_mode(mode, *cpu.bus.vga.adapter);
            if let Some(m) = saved.filter(|_| mode != 0) {
                let m = &m;
                let pitch = cpu.bus.guest_read_32((addr + 6) as u32);
                let start = cpu.bus.guest_read_32((addr + 10) as u32);
                // A block the BIOS didn't save, with a picture outside
                // its memory, or one that asks for a linear frame buffer
                // while a ToadForce's BAR 1 decodes nothing, which
                // function 02h refuses too: nothing of it is restored.
                let lfb = mode & 0x4000 != 0;
                let outside = past_bios_memory(&cpu.bus, start, pitch, m.height);
                if outside || (lfb && no_frame_buffer(&cpu.bus)) {
                    return FAILED;
                }
                if cpu.bus.vbe.mode != Some(*m) {
                    enter_mode(&mut cpu.bus, m, lfb, true);
                }
                let banks = (cpu.bus.vbe.memory / WINDOW_SIZE) as u32;
                cpu.bus.vbe.bank = cpu.bus.guest_read_32((addr + 2) as u32) % banks;
                cpu.bus.vbe.pitch = pitch;
                cpu.bus.vbe_offset_follow();
                cpu.bus.vbe.start = start;
                cpu.bus.note_display_start();
                cpu.bus.vga.mark_dirty_full();
            }
        }
        _ => return FAILED,
    }
    SUCCESS
}

/// Function 05h, and the window function: BH=0 sets window BL (only
/// window A, 0) to position DX, in 64 KB units; BH=1 returns it in DX.
fn window(cpu: &mut Cpu) -> u16 {
    if cpu.get_reg8(Register::BL) != 0 {
        return FAILED;
    }
    match cpu.get_reg8(Register::BH) {
        0x00 => {
            let bank = cpu.dx() as usize;
            if bank >= cpu.bus.vbe.memory / WINDOW_SIZE {
                return FAILED;
            }
            cpu.bus.vbe.bank = bank as u32;
            if cpu.bus.mach64() {
                cpu.bus.mach64_set_bank(bank as u32);
            }
            cpu.bus.verite_set_bank(bank as u32);
        }
        0x01 => cpu.set_dx(cpu.bus.vbe.bank as u16),
        _ => return FAILED,
    }
    SUCCESS
}

/// The window function modes point at, called with a far call.
pub fn window_call(cpu: &mut Cpu) {
    let status = if cpu.bus.vga.adapter.is_et4000() { super::vbe_tseng::window(cpu) } else { window(cpu) };
    cpu.set_ax(status);
}

/// The VBE mode on the screen, whose line length and display start
/// functions 06h and 07h change. None in a standard mode, and under a
/// ToadForce's own mode: the screen is the card's then, laid out by its
/// `MODE` registers, and the BIOS has no picture to move until a mode
/// set brings the VGA's back.
fn vbe_mode_shown(cpu: &Cpu) -> Option<VbeMode> {
    let bus = &cpu.bus;
    bus.vbe
        .mode
        .filter(|_| bus.video_mode == VideoMode::Vesa && !bus.toadforce_shows())
}

/// Function 06h: set the scan line length in pixels (BL=0) or bytes
/// (BL=2), get it (BL=1) or the maximum (BL=3). Returns the bytes per
/// line in BX, pixels in CX and the scan lines that fit in DX.
fn scan_line_length(cpu: &mut Cpu) -> u16 {
    let Some(mode) = vbe_mode_shown(cpu) else {
        return INVALID_NOW;
    };
    let bytes_per_pixel = mode.bytes_per_pixel() as u32;
    let memory = cpu.bus.vbe.memory as u32;
    let pitch = match cpu.get_reg8(Register::BL) {
        0x00 => cpu.cx() as u32 * bytes_per_pixel,
        0x01 => cpu.bus.vbe.pitch,
        0x02 => cpu.cx() as u32,
        0x03 => {
            // In the steps of 8 bytes lengths are set in.
            let max = (memory / mode.height as u32).min(0xFFFF) / 8 * 8;
            cpu.set_bx(max as u16);
            cpu.set_cx((max / bytes_per_pixel) as u16);
            cpu.set_dx(mode.height);
            return SUCCESS;
        }
        _ => return FAILED,
    };
    if matches!(cpu.get_reg8(Register::BL), 0x00 | 0x02) {
        // Whole pixels, in steps of 8 bytes, and a screen that fits.
        let pitch = pitch.div_ceil(8) * 8;
        let pitch = pitch.div_ceil(bytes_per_pixel) * bytes_per_pixel;
        let fits = pitch as u64 * mode.height as u64 <= memory as u64;
        if pitch < mode.width as u32 * bytes_per_pixel || !fits || pitch > 0xFFFF {
            return INVALID_NOW;
        }
        // From the display start as it is, too.
        if past_bios_memory(&cpu.bus, cpu.bus.vbe.start, pitch, mode.height) {
            return INVALID_NOW;
        }
        cpu.bus.vbe.pitch = pitch;
        cpu.bus.vbe_offset_follow();
        cpu.bus.vga.mark_dirty_full();
        cpu.bus.verite_crtc_follow();
        // A mach64's CRTC has the pitch in units of 8 pixels.
        if cpu.bus.mach64.native {
            use crate::mach64::regs::CRTC_OFF_PITCH;
            let pixels = (pitch / bytes_per_pixel).div_ceil(8);
            let off_pitch = cpu.bus.mach64.reg(CRTC_OFF_PITCH) & 0xF_FFFF;
            cpu.bus.mach64_write(CRTC_OFF_PITCH, off_pitch | pixels << 22, u32::MAX);
        }
    }
    let pitch = cpu.bus.vbe.pitch;
    cpu.set_bx(pitch as u16);
    cpu.set_cx((pitch / bytes_per_pixel) as u16);
    cpu.set_dx(cpu.bus.vbe.max_lines().min(0xFFFF) as u16);
    SUCCESS
}

/// Function 07h: set the display start to pixel CX of scan line DX
/// (BL=0, or BL=80h at the next vertical retrace), or get it (BL=1).
/// None while it waits for the retrace.
fn display_start(cpu: &mut Cpu) -> Option<u16> {
    let Some(mode) = vbe_mode_shown(cpu) else {
        return Some(INVALID_NOW);
    };
    let bytes_per_pixel = mode.bytes_per_pixel() as u32;
    let pitch = cpu.bus.vbe.pitch.max(1);
    match cpu.get_reg8(Register::BL) {
        bl @ (0x00 | 0x80) => {
            let start = cpu.dx() as u32 * pitch + cpu.cx() as u32 * bytes_per_pixel;
            if start as usize + pitch as usize * mode.height as usize > cpu.bus.vbe.memory {
                return Some(FAILED);
            }
            cpu.bus.vbe.start = start;
            cpu.bus.note_display_start();
            cpu.bus.verite_crtc_follow();
            // A mach64's CRTC has the start in units of 8 bytes.
            if cpu.bus.mach64.native {
                use crate::mach64::regs::CRTC_OFF_PITCH;
                let pitch = cpu.bus.mach64.reg(CRTC_OFF_PITCH) & 0xFFC0_0000;
                cpu.bus.mach64_write(CRTC_OFF_PITCH, pitch | start >> 3, u32::MAX);
            }
            if bl == 0x80 && !wait_for_retrace(cpu) {
                return None;
            }
            cpu.bios_wait_until = None;
        }
        0x01 => {
            let start = cpu.bus.vbe.start;
            cpu.set_reg8(Register::BH, 0);
            cpu.set_cx((start % pitch / bytes_per_pixel) as u16);
            cpu.set_dx((start / pitch) as u16);
        }
        _ => return Some(FAILED),
    }
    Some(SUCCESS)
}

/// Wait in emulated time for the next vertical retrace to begin: true once
/// it has; until then the call is retried, as the BIOS's waits are.
pub(super) fn wait_for_retrace(cpu: &mut Cpu) -> bool {
    let now = cpu.bus.clock.now_ticks();
    let until = *cpu.bios_wait_until.get_or_insert_with(|| {
        let now_ns = cpu.bus.clock.now_ns();
        let at = cpu.bus.vga.timing().next_retrace(now_ns);
        (at as u128 * crate::timer::PIT_HZ as u128 / 1_000_000_000) as u64 + 1
    });
    if now >= until {
        cpu.bios_wait_until = None;
        cpu.bus.sync_display();
        return true;
    }
    cpu.hle_wait();
    let clock = &mut cpu.bus.clock;
    clock.due_by(clock.icount_at(until));
    false
}

/// Function 08h: set the DAC to BH bits per color (6 or 8; BL=0) or get
/// the width (BL=1). BH returns the width.
fn dac_width(cpu: &mut Cpu) -> u16 {
    match cpu.get_reg8(Register::BL) {
        0x00 => {
            let wide = cpu.get_reg8(Register::BH) >= 8;
            if cpu.bus.vga.dac_8bit != wide {
                cpu.bus.vga.dac_8bit = wide;
                cpu.bus.vga.mark_dirty_full();
            }
        }
        0x01 => {}
        _ => return FAILED,
    }
    cpu.set_reg8(Register::BH, if cpu.bus.vga.dac_8bit { 8 } else { 6 });
    SUCCESS
}

/// Function 09h: set (BL=0, or 80h at the retrace) or get (BL=1) CX
/// palette entries from DX on, 4 bytes each at ES:DI: blue, green, red and
/// a padding byte.
fn palette(cpu: &mut Cpu, addr: usize) -> u16 {
    let start = cpu.dx() as usize;
    let count = (cpu.cx() as usize).min(256usize.saturating_sub(start));
    let mask = cpu.bus.vga.dac_value_mask();
    match cpu.get_reg8(Register::BL) {
        0x00 | 0x80 => {
            for i in 0..count {
                let entry = addr + i * 4;
                let (b, g, r) = (cpu.bus.guest_read_8((entry) as u32), cpu.bus.guest_read_8((entry + 1) as u32), cpu.bus.guest_read_8((entry + 2) as u32));
                let at = (start + i) * 3;
                cpu.bus.vga.palette[at..at + 3].copy_from_slice(&[r & mask, g & mask, b & mask]);
            }
            cpu.bus.vga.mark_dirty_full();
        }
        0x01 => {
            for i in 0..count {
                let at = (start + i) * 3;
                let (r, g, b) = (cpu.bus.vga.palette[at], cpu.bus.vga.palette[at + 1], cpu.bus.vga.palette[at + 2]);
                write_bytes(&mut cpu.bus, addr + i * 4, &[b, g, r, 0]);
            }
        }
        _ => return FAILED,
    }
    SUCCESS
}
