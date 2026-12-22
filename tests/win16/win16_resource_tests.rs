//! Win16 resources on the built-in Windows: what the 32-bit image of a
//! module's resources (src/win16/resource.rs), which USER's thunked
//! functions read, takes of the machine's memory, what a commit of
//! pages that fails leaves of it, and what KERNEL's SizeofResource
//! gives. The programs are made byte by byte (tests/common/win16).

use crate::win16;

use rust_dos::cpu::CpuModel;
use rust_dos::win32::shims::{Shim, Shims};
use rust_dos_ne as ne;
use win16::{CODE, Code, program, program_with_resources, run_in_memory};

/// KERNEL's and USER's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const FIND_RESOURCE: u16 = 60;
const LOAD_RESOURCE: u16 = 61;
const LOCK_RESOURCE: u16 = 62;
const FREE_RESOURCE: u16 = 63;
const GLOBAL_REALLOC: u16 = 16;
const GLOBAL_LOCK: u16 = 18;
const GLOBAL_UNLOCK: u16 = 19;
const GLOBAL_SIZE: u16 = 20;
const GLOBAL_FLAGS: u16 = 22;
const GLOBAL_FIX: u16 = 197;
const SIZEOF_RESOURCE: u16 = 65;
const LOAD_STRING: u16 = 176;

/// A program's exit code when it got what it asked for.
const OK: u8 = 0x2A;

/// The resource types.
const RT_STRING: u16 = 6;
const RT_RCDATA: u16 = 10;

fn require_equal(code: &mut Code, failure: u8) {
    code.emit(&[0x74, 0x06]) // je next
        .emit(&[0xB0, failure]) // mov al,failure
        .exit_al();
}

/// A second load shares edited resource bytes until the last release.
/// After that, a non-discardable resource is read from the file again,
/// while a discardable one stays cached (Win98 SE in 86Box). NFL
/// Football edits a bitmap resource's compression field in memory.
#[test]
fn freeing_a_resource_releases_its_reference_and_preserves_the_cache_rules() {
    for (flags, after_release, locked_flags) in [(0x0C30u16, b'A', 0), (0x1030, b'X', 1)] {
        let mut code = Code::new();
        code.emit(&[0x57]) // push di: instance
            .push(0)
            .push(1)
            .push(0)
            .push(RT_RCDATA)
            .call("KERNEL", FIND_RESOURCE)
            .emit(&[0x8B, 0xF0]) // mov si,ax: HRSRC
            .emit(&[0x57, 0x56]) // push di; push si
            .call("KERNEL", LOAD_RESOURCE)
            .emit(&[0x8B, 0xD8, 0x53]) // mov bx,ax; push bx: HGLOBAL
            .call("KERNEL", LOCK_RESOURCE)
            .emit(&[0x8E, 0xC2]) // mov es,dx
            .emit(&[0x26, 0xC6, 0x06, 0, 0, b'X']) // mov byte es:[0],'X'
            .emit(&[0x53]) // push bx
            .call("KERNEL", GLOBAL_UNLOCK)
            .emit(&[0x57, 0x56]) // push di; push si
            .call("KERNEL", LOAD_RESOURCE)
            .emit(&[0x3B, 0xC3]); // cmp ax,bx
        require_equal(&mut code, 1);
        code.emit(&[0x53]) // push bx
            .call("KERNEL", FREE_RESOURCE)
            .emit(&[0x3B, 0xC3]); // cmp ax,bx
        require_equal(&mut code, 2);
        code.emit(&[0x53]) // push bx
            .call("KERNEL", LOCK_RESOURCE)
            .emit(&[0x8E, 0xC2]) // mov es,dx
            .emit(&[0x26, 0x80, 0x3E, 0, 0, b'X']); // cmp byte es:[0],'X'
        require_equal(&mut code, 3);
        code.emit(&[0x53]) // push bx
            .call("KERNEL", GLOBAL_FLAGS)
            .emit(&[0x3D, locked_flags, locked_flags]); // cmp ax, locked GlobalFlags
        require_equal(&mut code, 6);
        code.emit(&[0x53]) // push bx
            .call("KERNEL", GLOBAL_UNLOCK)
            .emit(&[0x53]) // push bx
            .call("KERNEL", FREE_RESOURCE)
            .emit(&[0x85, 0xC0]); // test ax,ax
        require_equal(&mut code, 4);
        code.emit(&[0x57, 0x56]) // push di; push si
            .call("KERNEL", LOAD_RESOURCE)
            .emit(&[0x8B, 0xD8, 0x53]) // mov bx,ax; push bx
            .call("KERNEL", LOCK_RESOURCE)
            .emit(&[0x8E, 0xC2]) // mov es,dx
            .emit(&[0x26, 0x80, 0x3E, 0, 0, after_release]); // cmp byte es:[0],value
        require_equal(&mut code, 5);
        if flags == 0x1030 {
            code.emit(&[0x53]) // push bx
                .call("KERNEL", GLOBAL_UNLOCK)
                .emit(&[0x53]) // push bx
                .push(0)
                .push(0)
                .push(2) // GMEM_MOVEABLE: discard
                .call("KERNEL", GLOBAL_REALLOC)
                .emit(&[0x3B, 0xC3]); // cmp ax,bx
            require_equal(&mut code, 7);
            code.emit(&[0x53]) // push bx
                .call("KERNEL", LOCK_RESOURCE)
                .emit(&[0x8E, 0xC2]) // mov es,dx
                .emit(&[0x26, 0x80, 0x3E, 0, 0, b'A']); // cmp byte es:[0],'A'
            require_equal(&mut code, 8);
        }
        code.emit(&[0xB0, OK]).exit_al();
        let mut exe = program_with_resources(
            &code,
            CODE,
            &[(ne::ResId::Int(RT_RCDATA), ne::ResId::Int(1), b"A")],
        );
        let parsed = ne::Module::parse(&exe).unwrap();
        // After the alignment shift, type record, offset and length.
        let at = parsed.ne + parsed.table_offsets[1] as usize + 2 + 8 + 4;
        exe[at..at + 2].copy_from_slice(&flags.to_le_bytes());
        let (exit, log) = win16::run("resource_final_release", exe);
        assert_eq!(exit, OK, "resource flags {flags:#06x}:\n{log}");
    }
}

/// A fresh discardable resource starts discarded (flags 0x4100, size 0)
/// until LockResource reads it in; GlobalLock returns NULL and GlobalFix
/// leaves its lock count at 0 (Win98 SE in 86Box).
#[test]
fn fresh_discardable_resource_defers_allocation_until_lock_resource() {
    let mut code = Code::new();
    code.emit(&[0x57]) // push di: instance
        .push(0)
        .push(1)
        .push(0)
        .push(RT_RCDATA)
        .call("KERNEL", FIND_RESOURCE)
        .emit(&[0x8B, 0xF0]) // mov si,ax: HRSRC
        .emit(&[0x57, 0x56]) // push di; push si
        .call("KERNEL", LOAD_RESOURCE)
        .emit(&[0x8B, 0xD8]) // mov bx,ax: HGLOBAL
        .emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_FLAGS)
        .emit(&[0x3D, 0x00, 0x41]); // cmp ax,0x4100
    require_equal(&mut code, 1);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_SIZE)
        .emit(&[0x0B, 0xC2]); // or ax,dx
    require_equal(&mut code, 2);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x0B, 0xC2]); // or ax,dx
    require_equal(&mut code, 3);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_FIX)
        .emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_FLAGS)
        .emit(&[0x3D, 0x00, 0x41]); // cmp ax,0x4100
    require_equal(&mut code, 4);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", LOCK_RESOURCE)
        .emit(&[0x8E, 0xC2]) // mov es,dx
        .emit(&[0x26, 0x80, 0x3E, 0, 0, b'A']); // cmp byte es:[0],'A'
    require_equal(&mut code, 5);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_FLAGS)
        .emit(&[0x3D, 0x01, 0x01]); // cmp ax,0x0101
    require_equal(&mut code, 6);
    code.emit(&[0xB0, OK]).exit_al();
    let mut exe = program_with_resources(
        &code,
        CODE,
        &[(ne::ResId::Int(RT_RCDATA), ne::ResId::Int(1), b"A")],
    );
    let parsed = ne::Module::parse(&exe).unwrap();
    let at = parsed.ne + parsed.table_offsets[1] as usize + 2 + 8 + 4;
    exe[at..at + 2].copy_from_slice(&0x1030u16.to_le_bytes());
    let (exit, log) = win16::run("resource_deferred_discardable", exe);
    assert_eq!(exit, OK, "{log}");
}

/// FreeResource ignores an invalid selector whose LDT bit is clear even
/// when its index matches a live global block, while a valid ordinary
/// block handle is freed.
#[test]
fn free_resource_rejects_invalid_selector_and_frees_valid_ordinary_block() {
    let mut code = Code::new();
    code.push(2) // GMEM_MOVEABLE
        .push(0)
        .push(64)
        .call("KERNEL", GLOBAL_ALLOC)
        .emit(&[0x8B, 0xD8]) // mov bx,ax: HGLOBAL
        .emit(&[0x8B, 0xC3]) // mov ax,bx
        .emit(&[0x25, 0xFB, 0xFF]) // and ax,0xFFFB (clear LDT bit)
        .emit(&[0x50]) // push ax
        .call("KERNEL", FREE_RESOURCE)
        .emit(&[0x85, 0xC0]); // test ax,ax
    require_equal(&mut code, 1);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_SIZE)
        .emit(&[0x3D, 64, 0]); // cmp ax,64
    require_equal(&mut code, 2);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", FREE_RESOURCE)
        .emit(&[0x85, 0xC0]); // test ax,ax
    require_equal(&mut code, 3);
    code.emit(&[0x53]) // push bx
        .call("KERNEL", GLOBAL_SIZE)
        .emit(&[0x0B, 0xC2]); // or ax,dx
    require_equal(&mut code, 4);
    code.emit(&[0xB0, OK]).exit_al();
    let (exit, log) = win16::run("free_resource_invalid_selector", program(&code, CODE));
    assert_eq!(exit, OK, "{log}");
}

/// The string table with the strings 0 to 15: string 1 is "Hi".
fn strings() -> Vec<u8> {
    let mut block = vec![0, 2, b'H', b'i'];
    block.resize(18, 0);
    block
}

/// Ask GlobalAlloc for a fixed block of `size` bytes: AX is its handle,
/// 0 if there is none.
fn global_alloc(code: &mut Code, size: u32) -> &mut Code {
    code.push(0) // GMEM_FIXED
        .push((size >> 16) as u16)
        .push(size as u16)
        .call("KERNEL", GLOBAL_ALLOC)
}

/// Exit with `OK` if AX is a block's handle, else with 0.
fn exit_ok_if_block(code: &mut Code) {
    code.emit(&[
        0xF7, 0xD8, // neg ax
        0x19, 0xC0, // sbb ax,ax
        0x24, OK, // and al,OK: OK if there is a block
    ])
    .exit_al();
}

/// A program with `data` bytes of resource data besides a string table,
/// which loads string 1 with LoadString if `load_string`, and then
/// allocates a fixed block of `alloc` bytes. Its exit code: `OK` if
/// LoadString gave "Hi" (or wasn't called) and the block was given, else
/// 0 (2 if LoadString failed).
fn loader(data: usize, load_string: bool, alloc: u32) -> Vec<u8> {
    let mut code = Code::new();
    if load_string {
        code.emit(&[0x57]) // push di: the instance
            .push(1)
            .emit(&[0x1E]) // push ds
            .push(0x10)
            .push(0x10)
            .call("USER", LOAD_STRING)
            .emit(&[
                0x83, 0xF8, 0x02, // cmp ax,2
                0x75, 0x08, // jne fail
                0x81, 0x3E, 0x10, 0x00, b'H', b'i', // cmp word [10h],"Hi"
            ])
            .emit(&[0x74, 0x06]) // je ok
            .emit(&[0xB0, 0x02]) // fail: mov al,2
            .exit_al();
    }
    global_alloc(&mut code, alloc); // ok:
    exit_ok_if_block(&mut code);
    let raw = vec![0x5A; data];
    let strings = strings();
    program_with_resources(
        &code,
        CODE,
        &[
            (ne::ResId::Int(RT_STRING), ne::ResId::Int(1), &strings),
            (ne::ResId::Int(RT_RCDATA), ne::ResId::Int(1), &raw),
        ],
    )
}

/// RAM of the machines the programs run on, in MB: little enough that
/// the resource data below is a large share of what is free.
const MEMORY_MB: usize = 6;
/// The resource data: nearly 1 MB, the most one resource of the test's
/// NE files can have.
const DATA: usize = 0xF_0000;
/// The steps the largest block is found in.
const STEP: u32 = 0x1_0000;
/// The largest block GlobalAlloc gives: 16 MB less 64 KB.
const MAX_ALLOC: u32 = 0xFF_0000;

/// What is free for a fixed block on the machine, in 64 KB steps: the
/// largest block a program without the large resource gets. Committed
/// memory includes the page file's, which `run_in_memory` makes twice the
/// machine's memory, so the search goes up to the largest block
/// GlobalAlloc gives, and the machine has to be small enough that its
/// memory runs out first. A
/// binary search, as a block that fits has every smaller one fit. The
/// runs go in the scratch directory `test`, one of the calling test's own.
fn largest_block(test: &str) -> u32 {
    let fits = |steps: u32| {
        let program = loader(0, false, steps * STEP);
        run_in_memory(test, program, MEMORY_MB).0 == OK
    };
    // `fits(low)` holds, unless low is 0; `fits(high)` doesn't.
    let (mut low, mut high) = (0, MAX_ALLOC / STEP + 1);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    assert!(low > 0, "no block can be allocated");
    assert!(
        low * STEP < MAX_ALLOC,
        "the machine's memory doesn't run out before GlobalAlloc's limit"
    );
    low * STEP
}

/// A string USER's LoadString reads from the module's 32-bit image of
/// resources leaves the module's other resources out of memory: as on
/// Windows, where a resource is read from the file when it is loaded,
/// they take no memory until something asks for them. The image held all
/// of them before, which is how Metal Marines' 28 MB sound DLL took the
/// memory of a 32 MB machine (issue 631).
#[test]
fn a_resource_image_takes_no_memory_for_data_nothing_asked_for() {
    let free = largest_block("resource_image_largest");
    assert!(
        free > DATA as u32,
        "the test needs more free memory than the resource's size"
    );
    let alloc = free - STEP;
    let (code, log) = run_in_memory(
        "resource_image_memory",
        loader(DATA, true, alloc),
        MEMORY_MB,
    );
    assert_eq!(
        code, OK,
        "LoadString and a block of {alloc:#X} bytes after it:\n{log}"
    );
}

/// A GlobalAlloc larger than what is free fails and leaves what is free
/// as it was: the heap's commit of the block's pages gives back those it
/// took before it ran out. It kept them before, so a block that fitted
/// before the failed one no longer did.
#[test]
fn a_global_alloc_that_fails_takes_no_memory() {
    let free = largest_block("resource_failed_alloc_largest");
    // One step past the largest block that fits: it fails for want of
    // memory, as it is within GlobalAlloc's limit.
    let (huge, alloc) = (free + STEP, free - STEP);
    let mut code = Code::new();
    global_alloc(&mut code, huge).emit(&[
        0x85, 0xC0, // test ax,ax
        0x74, 0x06, // jz next
        0xB0, 0x03, // mov al,3: the huge block was given
    ]);
    code.exit_al();
    global_alloc(&mut code, alloc); // next:
    exit_ok_if_block(&mut code);
    let exe = program(&code, CODE);
    let (code, log) = run_in_memory("resource_failed_alloc", exe, MEMORY_MB);
    assert_eq!(
        code, OK,
        "a block of {alloc:#X} bytes after one of {huge:#X} failed:\n{log}"
    );
}

/// SizeofResource gives the length of the module's resource table even
/// for a resource that runs past the end of the file, as Windows 98
/// SE's does (fixtures/probe-ne-resource-eof). Mordor's UNWIP.EXE reads
/// its last resource, whose length in the table is rounded up past the
/// end of the file, with AccessResource and _lread of that size, and
/// said "Out of memory" when the size was 0.
#[test]
fn sizeof_resource_gives_the_table_length_past_the_end_of_the_file() {
    let mut code = Code::new();
    code.emit(&[0x57]) // push di: the instance
        .push(0)
        .push(1)
        .push(0)
        .push(RT_RCDATA)
        .call("KERNEL", FIND_RESOURCE)
        .emit(&[0x57, 0x50]) // push di, push ax
        .call("KERNEL", SIZEOF_RESOURCE);
    code.exit_al();
    let data = vec![0x5A; 0x60];
    let mut exe = program_with_resources(
        &code,
        CODE,
        &[(ne::ResId::Int(RT_RCDATA), ne::ResId::Int(1), &data)],
    );
    let parsed = ne::Module::parse(&exe).unwrap();
    let res = parsed
        .find_resource(&ne::ResId::Int(RT_RCDATA), &ne::ResId::Int(1))
        .unwrap();
    let (end, length) = ((res.offset + res.length) as usize, res.length);
    assert_eq!(end, exe.len(), "the resource is the file's last data");
    // The file ends 16 bytes into the resource.
    exe.truncate(res.offset as usize + 16);
    let (code, log) = win16::run("sizeof_resource_past_end", exe);
    assert_eq!(code, length as u8, "SizeofResource's low byte:\n{log}");
}

/// USER's GetTickCount.
const GET_TICK_COUNT: u16 = 13;

/// Where `timed_loads` keeps its count of loads left: an offset in DS.
const LEFT: u8 = 0x30;

/// A program that finds, loads, locks and frees its RCDATA resource 1
/// `times` times and ends with the milliseconds that took
/// (GetTickCount).
fn timed_loads(data: &[u8], flags: u16, times: u8) -> Vec<u8> {
    let mut code = Code::new();
    code.call("USER", GET_TICK_COUNT)
        .emit(&[0x50]) // push ax
        .emit(&[0xC7, 0x06, LEFT, 0, times, 0]); // mov word [LEFT],times
    let top = code.here();
    code.emit(&[0x57]) // push di: instance
        .push(0)
        .push(1)
        .push(0)
        .push(RT_RCDATA)
        .call("KERNEL", FIND_RESOURCE)
        .emit(&[0x8B, 0xF0]) // mov si,ax: HRSRC
        .emit(&[0x57, 0x56]) // push di; push si
        .call("KERNEL", LOAD_RESOURCE)
        .emit(&[0x8B, 0xD8, 0x53]) // mov bx,ax; push bx: HGLOBAL
        .call("KERNEL", LOCK_RESOURCE)
        .emit(&[0x53]) // push bx
        .call("KERNEL", FREE_RESOURCE)
        .emit(&[0xFF, 0x0E, LEFT, 0]); // dec word [LEFT]
    let back = i8::try_from(i32::from(top) - i32::from(code.here()) - 2).unwrap();
    code.emit(&[0x75, back as u8]) // jnz top
        .call("USER", GET_TICK_COUNT)
        .emit(&[0x59, 0x2B, 0xC1]) // pop cx; sub ax,cx
        .exit_al();
    let mut exe = program_with_resources(
        &code,
        CODE,
        &[(ne::ResId::Int(RT_RCDATA), ne::ResId::Int(1), data)],
    );
    let parsed = ne::Module::parse(&exe).unwrap();
    let at = parsed.ne + parsed.table_offsets[1] as usize + 2 + 8 + 4;
    exe[at..at + 2].copy_from_slice(&flags.to_le_bytes());
    exe
}

/// The milliseconds `timed_loads` of 32 KB `times` times with `flags`
/// took on a `model` at `cycles`.
fn loads_ms(test: &str, model: CpuModel, flags: u16, cycles: u32, times: u8) -> u8 {
    sized_loads_ms(test, model, 0x8000, flags, cycles, times, Shims::NONE)
}

/// `loads_ms` of a resource of `size` bytes, the program given `shims`.
fn sized_loads_ms(
    test: &str,
    model: CpuModel,
    size: usize,
    flags: u16,
    cycles: u32,
    times: u8,
    shims: Shims,
) -> u8 {
    let exe = timed_loads(&vec![0x5A; size], flags, times);
    let (ms, log) = crate::win16::run_with(test, exe, |cpu, _| {
        cpu.model = model;
        cpu.bus.set_cycles_per_ms(cycles);
        cpu.bus.win32.shims = shims;
    });
    assert_ne!(ms, 0, "the loads took no time:\n{log}");
    ms
}

/// On Windows 98 SE a 486DX2-66 took 26 us to find the first resource
/// of a type by number, 468 us and 57.9 ns a byte to load a
/// non-discardable one, whose FreeResource frees it, so that each load
/// reads it from the module's file again, and 9.8 us to lock it
/// (fixtures/probe-win16-resource-time): ten loads of 32 KB take about
/// 24 ms at its speed. A discardable one stays in memory, where a load
/// took 40.7 us, and only the first lock reads it: rust-dos charges ten
/// about 3.1 ms (the probe's program's first discardable loads took
/// longer, #4716).
#[test]
fn a_486s_resource_loads_take_the_time_a_486_took() {
    let read = loads_ms("resource_time_read", CpuModel::I486, 0x0C30, 13_569, 10);
    assert!((23..=26).contains(&read), "{read} ms for ten reads");
    let cached = loads_ms("resource_time_cached", CpuModel::I486, 0x1030, 13_569, 10);
    assert!(
        (2..=5).contains(&cached),
        "{cached} ms for ten cached loads"
    );
    // At twice the speed, the instructions take half the time.
    let fast = loads_ms("resource_time_fast", CpuModel::I486, 0x0C30, 2 * 13_569, 10);
    assert!((11..=13).contains(&fast), "{fast} ms at twice the speed");
}

/// On Windows 98 SE a Pentium II 350 took 2.5 us to find the first
/// resource of a type by number, 48.8 us and 7.9 ns a byte to load a
/// non-discardable one and 1.1 us to lock it
/// (fixtures/probe-win16-resource-time): forty loads of 32 KB take
/// about 12.4 ms at its speed, #4248's 102,494 instructions a ms. Costs
/// turned into instructions at another family's rate, such as the
/// K6-2's 141,537, make them take about 17 ms.
#[test]
fn a_pentium_iis_resource_loads_take_the_time_a_pentium_ii_took() {
    let read = loads_ms("resource_time_p2", CpuModel::PentiumII, 0x0C30, 102_494, 40);
    assert!((11..=14).contains(&read), "{read} ms for forty reads");
}

/// Windows 3.1's resource costs (`Shim::Win31ResourceCosts`).
const WIN31: Shims = Shims::of(&[Shim::Win31ResourceCosts]);

/// On Windows for Workgroups 3.11 the 486DX2-66 took 7.14 ms and 65.0
/// ns a byte to load a non-discardable resource of 8,100 bytes or more
/// again after its FreeResource, 11.4 us to find the first resource of
/// a type by number and 3.5 us to lock it
/// (fixtures/probe-win16-resource-time, `res16-486-trio64-8-wfw311.txt`):
/// ten loads of 32 KB take about 93 ms at its speed with the shim, where
/// Windows 98 SE's costs make them take 24. One of up to 4,200 bytes took
/// 356 us and 33.5 ns a byte there, less than on Windows 98 SE: ten of
/// 4,000 bytes take about 5 ms with the shim and 7.4 without.
#[test]
fn windows_3_1_s_resource_loads_take_the_time_they_took_there() {
    let (m, cycles) = (CpuModel::I486, 13_569);
    let large = sized_loads_ms("resource_win31_large", m, 0x8000, 0x0C30, cycles, 10, WIN31);
    assert!(
        (90..=96).contains(&large),
        "{large} ms for ten reads of 32 KB"
    );
    let plain = sized_loads_ms(
        "resource_98_large",
        m,
        0x8000,
        0x0C30,
        cycles,
        10,
        Shims::NONE,
    );
    assert!(
        (23..=26).contains(&plain),
        "{plain} ms for ten reads without the shim"
    );
    let small = sized_loads_ms("resource_win31_small", m, 4000, 0x0C30, cycles, 10, WIN31);
    assert!(
        (4..=6).contains(&small),
        "{small} ms for ten reads of 4,000 bytes"
    );
    let plain = sized_loads_ms(
        "resource_98_small",
        m,
        4000,
        0x0C30,
        cycles,
        10,
        Shims::NONE,
    );
    assert!(
        (7..=8).contains(&plain),
        "{plain} ms for ten reads of 4,000 bytes"
    );
}

/// On the Pentium II 350, Windows for Workgroups 3.11 took 604 us and
/// 9.7 ns a byte to read a non-discardable resource of 8,100 bytes or
/// more (`res16-pii350-trio64-8-wfw311.txt`), so forty loads of 32 KB
/// take about 37 ms at its speed (102,494 instructions a ms), where
/// Windows 98 SE's costs make them take 12.4.
#[test]
fn a_pentium_ii_takes_windows_3_1_s_resource_loads_as_measured_on_one() {
    let (m, cycles) = (CpuModel::PentiumII, 102_494);
    let read = sized_loads_ms("resource_win31_p2", m, 0x8000, 0x0C30, cycles, 40, WIN31);
    assert!((35..=39).contains(&read), "{read} ms for forty reads");
}

/// A PRELOAD resource is in memory from the module's start: its first
/// load took 0 ms on Windows 98 SE and WfW 3.11 alike, where the same
/// bitmap without PRELOAD took 1 to 9 ms (`first_P10K`, `first_N10L`).
/// Once freed it is read again as any other: two loads of 32 KB with
/// the shim take one read's time, about 9.3 ms, and ten take nine.
/// Without the shim the first load is a read, as on main.
#[test]
fn a_preload_resource_s_first_load_reads_nothing() {
    let (m, cycles) = (CpuModel::I486, 13_569);
    let two = sized_loads_ms("resource_preload_two", m, 0x8000, 0x0C70, cycles, 2, WIN31);
    assert!((8..=10).contains(&two), "{two} ms for two loads");
    let plain = sized_loads_ms("resource_plain_two", m, 0x8000, 0x0C30, cycles, 2, WIN31);
    assert!((17..=20).contains(&plain), "{plain} ms without PRELOAD");
    let ten = sized_loads_ms("resource_preload_ten", m, 0x8000, 0x0C70, cycles, 10, WIN31);
    assert!((81..=87).contains(&ten), "{ten} ms for ten loads");
    // Windows 98's costs still read it the first time (#4737).
    let none = Shims::NONE;
    let p98 = sized_loads_ms("resource_preload_98", m, 0x8000, 0x0C70, cycles, 2, none);
    let n98 = sized_loads_ms("resource_plain_98", m, 0x8000, 0x0C30, cycles, 2, none);
    assert_eq!(p98, n98, "two loads without the shim, with PRELOAD and without");
}
