//! KERNEL's variable THHOOK, which TOOLHELP and programs read the global
//! heap's and the tasks' places from, and the selector table it points
//! to: a dword for each LDT entry, 0 where no global block starts. Macromedia
//! Director 5's 16-bit projector counts the table's used entries as it
//! sizes up memory, and goes on counting from there as it allocates and
//! frees blocks. Without THHOOK its count starts at 0 and wraps past 0
//! to 65535 as it frees blocks it took before, and from then on it
//! refuses blocks of 8 KB and more, saying "Not enough memory to load"
//! a cast (GeoSafari History, #3741).
//!
//! On Windows 98 SE (fixtures/probe-win16-thhook) THHOOK's first word is
//! the global heap's handle and its second the heap's selector, the
//! table is SelTableLen bytes (8000h, the LDT's 8192 entries) at
//! SelTableStart in that segment, and the entry of a global block's
//! selector is the offset of its arena there. Other selectors, those of
//! AllocSelector and DPMI function 0000h, have 0. Here the heap's segment
//! is a block of its own: a header of zeros, the table, and one arena of
//! zeros that every block's entry points to, since the built-in Windows
//! keeps its arenas elsewhere (`State::arena`). The entries follow
//! `State::arena` as global.rs adds and removes blocks. THHOOK's other
//! fields, the modules' and the tasks', stay 0 (#3786).

use super::{builtin, global, ldt};
use crate::cpu::Cpu;

/// THHOOK's size, its fields' places, and its place in KERNEL's table.
pub const SIZE: usize = 0x1C;
const H_GLOBAL_HEAP: u32 = 0x00;
const P_GLOBAL_HEAP: u32 = 0x02;
const SEL_TABLE_LEN: u32 = 0x16;
const SEL_TABLE_START: u32 = 0x18;

/// The heap segment's layout: the table after a header, and the arena
/// the used entries point to after the table.
const TABLE: u32 = 0x20;
const TABLE_LEN: u32 = crate::win32::system::LDT_ENTRIES * 4;
const ARENA: u32 = TABLE + TABLE_LEN;
const HEAP_SIZE: u32 = ARENA + 0x20;

/// THHOOK's linear address: in KERNEL's data segment, once KERNEL is
/// loaded.
fn address(cpu: &Cpu) -> Option<u32> {
    static OFFSET: std::sync::OnceLock<Option<(u16, u16)>> = std::sync::OnceLock::new();
    let (kernel, offset) = (*OFFSET.get_or_init(|| {
        let def = &super::kernel::MODULE;
        let i = def.apis.iter().position(|a| a.name == "THHOOK")?;
        Some((
            builtin::find("KERNEL")? as u16,
            builtin::data_offset(def, i),
        ))
    }))?;
    let m = cpu
        .bus
        .win32
        .win16
        .modules
        .iter()
        .find(|m| m.builtin == Some(kernel))?;
    let data = m.segments.get(1)?;
    Some(global::get(cpu, data.handle)?.base + offset as u32)
}

/// Make the heap's segment and fill THHOOK and the table, once KERNEL
/// (module `owner`) is loaded.
pub fn init(cpu: &mut Cpu, owner: u16) {
    let Some(at) = address(cpu) else {
        return;
    };
    let handle = global::alloc(cpu, global::GMEM_ZEROINIT, HEAP_SIZE, owner, false);
    if handle == 0 {
        return;
    }
    let sel = global::handle_to_sel(handle);
    super::write_16(cpu, at + H_GLOBAL_HEAP, handle);
    super::write_16(cpu, at + P_GLOBAL_HEAP, sel);
    super::write_16(cpu, at + SEL_TABLE_LEN, TABLE_LEN as u16);
    super::write_32(cpu, at + SEL_TABLE_START, TABLE);
    let blocks: Vec<u16> = cpu.bus.win32.win16.arena.keys().copied().collect();
    for index in blocks {
        note(cpu, index);
    }
}

/// The table's linear address, or None before KERNEL has made it. The
/// heap's block is fixed and lives as long as the Win16 process, whose
/// end resets `State` with the address, so it is found once and kept.
fn table(cpu: &mut Cpu) -> Option<u32> {
    let cached = cpu.bus.win32.win16.thhook_table;
    if cached != 0 {
        return Some(cached);
    }
    let at = address(cpu)?;
    let heap = super::read_16(cpu, at + P_GLOBAL_HEAP);
    if heap == 0 {
        return None;
    }
    let system = super::win16_ref(cpu)?.system;
    let table = ldt::base_of(ldt::read(cpu, system, heap)) + TABLE;
    cpu.bus.win32.win16.thhook_table = table;
    Some(table)
}

/// Keep the entry of the LDT's entry `index` in the table: the arena's
/// place while a global block starts there, else 0. global.rs calls it
/// each time it adds or removes a block; once the table is found, that
/// costs a look-up in `State::arena` and one write of the process's
/// memory.
pub fn note(cpu: &mut Cpu, index: u16) {
    let Some(table) = table(cpu) else {
        return;
    };
    let used = cpu.bus.win32.win16.arena.contains_key(&index);
    let entry = if used { ARENA } else { 0 };
    super::write_32(cpu, table + index as u32 * 4, entry);
}
