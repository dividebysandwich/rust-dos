//! CStringList, whose nodes hold a CString each in CPtrList's layout. See
//! fixtures/probe-mfc42-string-list for the Windows 98 SE observations.

use super::{
    Cpu, DROPPED_OBJECT_TABLE, add_node, address, assign, empty, get, index, msvcrt, put, release,
    remove_all, state, stubs,
};

/// The variable with the class's table: its runtime class and destructor.
const TABLE: usize = 62;
pub(super) const TABLE_SIZE: u32 = 8;

const HEAD: u32 = 4;
const COUNT: u32 = 12;
const BLOCK_SIZE: u32 = 24;
const SIZE: u32 = 28;
/// A node's CString, after the links to the next and previous node.
const TEXT: u32 = 8;

fn init(cpu: &mut Cpu, list: u32, block: u32) {
    let table = stubs::var_address(index(), TABLE);
    let class = address(cpu, "StringListClass");
    let delete = address(cpu, "DeleteCStringList");
    put(cpu, table, class);
    put(cpu, table + 4, delete);
    put(cpu, list, table);
    cpu.bus.guest_fill(list.wrapping_add(HEAD), 20, 0);
    put(cpu, list.wrapping_add(BLOCK_SIZE), block);
}

/// CStringList(block): the nodes that it allocates at once.
pub(super) fn construct(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let list = cpu.ecx();
    init(cpu, list, args[0]);
    Some(list)
}

/// The list that the runtime class makes.
pub(super) fn create(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let list = msvcrt::heap_alloc(cpu, SIZE)?;
    init(cpu, list, 10);
    Some(list)
}

/// AddTail(text) copies the text, and returns its position.
pub(super) fn add_tail(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Before the node is made: if the text's page isn't there, the call runs
    // again, and would add another.
    let text = match args[0] {
        0 => Vec::new(),
        at => msvcrt::cstr(cpu, at)?,
    };
    let node = add_node(cpu, false)?;
    if node != 0 {
        let string = node.wrapping_add(TEXT);
        let nil = empty(cpu);
        put(cpu, string, nil);
        assign(cpu, string, &text)?;
    }
    Some(node)
}

pub(super) fn clear(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let list = cpu.ecx();
    let mut node = get(cpu, list.wrapping_add(HEAD));
    for _ in 0..get(cpu, list.wrapping_add(COUNT)) {
        if node == 0 {
            break;
        }
        release(cpu, node.wrapping_add(TEXT));
        node = get(cpu, node);
    }
    remove_all(cpu, &[])
}

pub(super) fn destroy(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    clear(cpu, &[])?;
    put(cpu, cpu.ecx(), state() + DROPPED_OBJECT_TABLE);
    Some(0)
}

/// The destructor in the table, with 1 to free the object too.
pub(super) fn delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let list = cpu.ecx();
    destroy(cpu, &[])?;
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, list);
    }
    Some(list)
}
