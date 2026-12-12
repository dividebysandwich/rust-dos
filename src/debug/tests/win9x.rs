//! A booted Windows 9x for the debugger (`/api/win9x`): its processes and
//! modules read from KERNEL32's structures, and breakpoints that stop one
//! process only. The machine here holds those structures as Windows 98
//! lays them out, written by the test, and code that runs at 401000h in
//! whichever process the test makes current.

use super::*;

const DIRECTORY: usize = 0x1_0000;
/// Where the page tables, then the pages, are given out from.
const TABLES: usize = 0x1_1000;
const PAGES: usize = 0x4_0000;

const KERNEL32: u32 = 0xBFF7_0000;
/// KERNEL32's data: the double words the code and the search find.
const DATA: u32 = KERNEL32 + 0x2000;
const CURRENT_VAR: u32 = DATA;
const OBFUSCATOR_VAR: u32 = DATA + 4;
/// A pointer to a list that isn't the process list, before the real one.
const DECOY_VAR: u32 = DATA + 8;
const PROCESSES_VAR: u32 = DATA + 0x10;
const MODULES_VAR: u32 = DATA + 0x20;
/// VWIN32's double word that holds the current PDB.
const CURRENT: u32 = 0xC003_0000;
const OBFUSCATOR: u32 = 0x7E8F_10F7;
const HEAP: u32 = 0x8100_0000;

/// The PDBs: KERNEL32's own process and two programs.
const KERNEL_PDB: u32 = HEAP + 0x100;
const GAME_PDB: u32 = HEAP + 0x200;
const OTHER_PDB: u32 = HEAP + 0x300;

/// The code both programs run, at `CODE`: two NOPs and a jump back.
const CODE: u32 = 0x40_1000;
const LOOP: [u8; 4] = [0x90, 0x90, 0xEB, 0xFC];

struct Guest {
    cpu: Box<Cpu>,
    next_table: usize,
    next_page: usize,
}

impl Guest {
    fn new() -> Guest {
        let mut cpu = Cpu::new(".".into());
        cpu.cr3 = DIRECTORY as u32;
        cpu.cr0 |= crate::cpu::CR0_PE | crate::cpu::CR0_PG;
        let mut g = Guest {
            cpu,
            next_table: TABLES,
            next_page: PAGES,
        };
        for page in (KERNEL32..KERNEL32 + 0x3000).step_by(0x1000) {
            g.map_new(page);
        }
        g.map_new(CURRENT);
        g.map_new(HEAP);
        g.map_new(HEAP + 0x1000);
        g.map_new(CODE);
        g
    }

    /// Map the linear page `lin` to the physical page `phys`.
    fn map(&mut self, lin: u32, phys: usize) {
        let pde_at = DIRECTORY + (lin as usize >> 22) * 4;
        let mut pde = self.cpu.bus.read_32(pde_at);
        if pde & 1 == 0 {
            pde = self.next_table as u32 | 7;
            self.next_table += 0x1000;
            self.cpu.bus.write_32(pde_at, pde);
        }
        let pte_at = (pde & !0xFFF) as usize + ((lin as usize >> 12) & 0x3FF) * 4;
        self.cpu.bus.write_32(pte_at, phys as u32 | 7);
        self.cpu.tlb.flush();
    }

    fn map_new(&mut self, lin: u32) -> usize {
        let phys = self.next_page;
        self.next_page += 0x1000;
        self.map(lin, phys);
        phys
    }

    fn phys(&self, lin: u32) -> usize {
        self.cpu.peek_translate(lin).expect("a mapped page") as usize
    }

    fn bytes(&mut self, lin: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            let p = self.phys(lin + i as u32);
            self.cpu.bus.write_8(p, b);
        }
    }

    fn d(&mut self, lin: u32, v: u32) {
        self.bytes(lin, &v.to_le_bytes());
    }

    fn w(&mut self, lin: u32, v: u16) {
        self.bytes(lin, &v.to_le_bytes());
    }

    fn string(&mut self, lin: u32, s: &str) {
        self.bytes(lin, s.as_bytes());
        self.bytes(lin + s.len() as u32, &[0]);
    }
}

/// An image's headers at `base`: MZ, PE, the entry point's RVA and the
/// size. `kernel32` adds its export directory.
fn headers(g: &mut Guest, base: u32, entry: u32, size: u32) {
    g.bytes(base, b"MZ");
    g.d(base + 0x3C, 0x80);
    g.d(base + 0x80, 0x4550);
    g.d(base + 0x80 + 0x28, entry);
    g.d(base + 0x80 + 0x50, size);
}

/// KERNEL32: its export of GetCurrentProcessId and the code there, as
/// Windows 98 SE has it, and its data.
fn kernel32(g: &mut Guest) {
    headers(g, KERNEL32, 0x1100, 0x3000);
    g.d(KERNEL32 + 0x80 + 0x78, 0x200);
    let dir = KERNEL32 + 0x200;
    g.d(dir + 0x0C, 0x280);
    g.string(KERNEL32 + 0x280, "KERNEL32.dll");
    g.d(dir + 0x18, 1);
    g.d(dir + 0x1C, 0x2A0);
    g.d(dir + 0x20, 0x2B0);
    g.d(dir + 0x24, 0x2C0);
    g.d(KERNEL32 + 0x2A0, 0x1000);
    g.d(KERNEL32 + 0x2B0, 0x2D0);
    g.w(KERNEL32 + 0x2C0, 0);
    g.string(KERNEL32 + 0x2D0, "GetCurrentProcessId");
    // mov eax,[CURRENT_VAR]; push dword ptr [eax]; call 1010h; ret
    let code = KERNEL32 + 0x1000;
    let mut get = vec![0xA1];
    get.extend(CURRENT_VAR.to_le_bytes());
    get.extend([0xFF, 0x30, 0xE8]);
    get.extend((0x1010u32 - 0x100C).to_le_bytes());
    get.push(0xC3);
    g.bytes(code, &get);
    // mov eax,[OBFUSCATOR_VAR]
    let mut obfuscate = vec![0xA1];
    obfuscate.extend(OBFUSCATOR_VAR.to_le_bytes());
    g.bytes(code + 0x10, &obfuscate);
    g.d(CURRENT_VAR, CURRENT);
    g.d(OBFUSCATOR_VAR, OBFUSCATOR);
    g.d(PROCESSES_VAR, HEAP);
    g.d(MODULES_VAR, HEAP + 0xF00);
}

/// The process list, of `pdbs`, at the heap's start.
fn process_list(g: &mut Guest, pdbs: &[u32]) {
    let node = |i: usize| HEAP + 0x20 + 0x10 * i as u32;
    g.d(HEAP, if pdbs.is_empty() { 0 } else { node(0) });
    for (i, &pdb) in pdbs.iter().enumerate() {
        let next = if i + 1 < pdbs.len() { node(i + 1) } else { 0 };
        g.d(node(i), next);
        g.d(node(i) + 8, pdb);
    }
}

/// The module table: KERNEL32 (0), GAME.EXE (1) and OTHER.EXE (2).
fn modules(g: &mut Guest) {
    let table = HEAP + 0xF00;
    for (i, (name, base, entry, size)) in [
        ("KERNEL32.DLL", KERNEL32, 0x1100, 0x3000),
        ("GAME.EXE", 0x40_0000, 0x1000, 0x5000),
        ("OTHER.EXE", 0x40_0000, 0x1004, 0x2000),
    ]
    .into_iter()
    .enumerate()
    {
        let imte = HEAP + 0x1000 + 0x100 * i as u32;
        g.d(table + 4 * i as u32, imte);
        // A copy of the NT headers in the shared heap.
        let nt = imte + 0x40;
        g.d(nt, 0x4550);
        g.d(nt + 0x28, entry);
        g.d(nt + 0x50, size);
        g.d(imte + 4, nt);
        g.string(imte + 0xA0, &format!("C:\\GAMES\\{}", name));
        g.d(imte + 0x0C, imte + 0xA0);
        g.string(imte + 0xE0, name);
        g.d(imte + 0x10, imte + 0xE0);
        g.d(imte + 0x24, base);
    }
}

/// A PDB at `pdb` for the EXE with MTE index `exe`, with MODREFs for the
/// EXE and KERNEL32, at `pdb` + 80h.
fn pdb(g: &mut Guest, pdb: u32, exe: u16, parent: u32) {
    g.bytes(pdb, &[6, 0]);
    g.w(pdb + 2, 1);
    g.d(pdb + 0x10, 0x103);
    g.d(pdb + 0x1C, 0xC14B_0000 + (pdb & 0xFFF));
    g.w(pdb + 0x2A, exe);
    g.w(pdb + 0x2C, 1);
    g.d(pdb + 0x48, parent);
    let (first, second) = (pdb + 0x80, pdb + 0xA0);
    g.d(pdb + 0x4C, first);
    g.d(first, if exe == 0 { 0 } else { second });
    g.w(first + 0x10, exe);
    g.d(first + 0x18, pdb);
    if exe != 0 {
        g.d(second, 0);
        g.w(second + 0x10, 0);
        g.d(second + 0x18, pdb);
    }
}

/// A Windows 98 with GAME.EXE and OTHER.EXE, OTHER current, running the
/// loop at 401000h.
fn windows98() -> (Guest, DebugHub) {
    let mut g = Guest::new();
    kernel32(&mut g);
    // A list of something else, which the search passes over.
    g.d(DECOY_VAR, HEAP + 0x800);
    g.d(HEAP + 0x800, HEAP + 0x810);
    g.d(HEAP + 0x818, HEAP + 0x1000);
    modules(&mut g);
    pdb(&mut g, KERNEL_PDB, 0, 0);
    pdb(&mut g, GAME_PDB, 1, KERNEL_PDB);
    pdb(&mut g, OTHER_PDB, 2, KERNEL_PDB);
    process_list(&mut g, &[KERNEL_PDB, GAME_PDB, OTHER_PDB]);
    g.d(CURRENT, OTHER_PDB);
    g.bytes(CODE, &LOOP);
    let cpu = &mut g.cpu;
    let mut cs = *cpu.seg_cache(crate::cpu::Seg::CS);
    cs = crate::cpu::SegCache::from_descriptor(cs.selector, 0, 0xFFFF_FFFF, 0xC09B);
    cpu.set_seg_cache(crate::cpu::Seg::CS, cs);
    cpu.set_eip(CODE);
    cpu.set_cpu_flags(cpu.get_cpu_flags() - crate::cpu::CpuFlags::IF);
    let hub = DebugHub::for_tests(&g.cpu);
    (g, hub)
}

fn id(pdb: u32) -> u32 {
    pdb ^ OBFUSCATOR
}

fn live_processes(reply: &Value) -> &[Value] {
    let processes = reply["processes"].as_array().unwrap();
    let identities: Vec<_> = processes
        .iter()
        .map(|p| (p["name"].as_str().unwrap(), p["id"].as_str().unwrap()))
        .collect();
    // PDBs 81000100h through 81000300h, XORed with 7E8F10F7h.
    assert_eq!(
        identities,
        [
            ("KERNEL32.DLL", "FF8F11F7"),
            ("GAME.EXE", "FF8F12F7"),
            ("OTHER.EXE", "FF8F13F7"),
        ]
    );
    processes
}

#[test]
fn the_processes_and_their_modules_come_from_kernel32s_structures() {
    let (mut g, mut hub) = windows98();
    let v = reply(&mut g.cpu, &mut hub, Cmd::Win9x).unwrap();
    assert_eq!(v["found"], true, "{}", v);
    assert_eq!(v["kernel32"], "BFF70000");
    assert_eq!(v["version"], "98");
    assert_eq!(v["current"], format!("{:08X}", id(OTHER_PDB)));
    let processes = live_processes(&v);
    let game = &processes[1];
    assert_eq!(game["id"], format!("{:08X}", id(GAME_PDB)));
    assert_eq!(game["pdb"], format!("{:08X}", GAME_PDB));
    assert_eq!(game["parent"], format!("{:08X}", id(KERNEL_PDB)));
    assert_eq!(game["path"], "C:\\GAMES\\GAME.EXE");
    assert_eq!(game["current"], false);
    assert_eq!(game["exit_code"], Value::Null);
    assert_eq!(
        game["modules"],
        json!([
            {"name": "GAME.EXE", "path": "C:\\GAMES\\GAME.EXE", "base": "00400000",
             "size": "00005000", "entry": "00401000"},
            {"name": "KERNEL32.DLL", "path": "C:\\GAMES\\KERNEL32.DLL", "base": "BFF70000",
             "size": "00003000", "entry": "BFF71100"},
        ])
    );
    assert_eq!(processes[2]["current"], true);
    // The module at an address, in the current process or a given one.
    let resolve = |g: &mut Guest, hub: &mut DebugHub, addr: &str, process: Option<u32>| {
        let process = process.map(|p| format!("{:08X}", id(p)));
        let cmd = Cmd::Win9xResolve {
            addr: addr.into(),
            process,
        };
        reply(&mut g.cpu, hub, cmd)
    };
    let r = resolve(&mut g, &mut hub, "lin:00401234", None).unwrap();
    assert_eq!(
        (&r["module"], &r["offset"]),
        (&json!("OTHER.EXE"), &json!("00001234"))
    );
    let r = resolve(&mut g, &mut hub, "lin:00404000", Some(GAME_PDB)).unwrap();
    assert_eq!(
        (&r["module"], &r["offset"]),
        (&json!("GAME.EXE"), &json!("00004000"))
    );
    let r = resolve(&mut g, &mut hub, "lin:00404000", None).unwrap();
    assert_eq!(r["module"], Value::Null, "OTHER.EXE is 2000h bytes");
    let r = resolve(&mut g, &mut hub, "kernel32+10", Some(GAME_PDB)).unwrap();
    assert_eq!(r["addr"], "BFF70010");
    assert_eq!(
        resolve(&mut g, &mut hub, "lin:0", Some(0x1234))
            .unwrap_err()
            .0,
        400
    );
}

#[test]
fn without_windows_9x_there_is_nothing_and_no_process_breakpoint() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let v = reply(&mut cpu, &mut hub, Cmd::Win9x).unwrap();
    assert_eq!(v["found"], false);
    assert!(v["error"].as_str().unwrap().contains("paging"), "{}", v);
    let add = Cmd::AddBreakpoint {
        addr: "lin:00401000@FFFEE7A7".into(),
        once: false,
    };
    assert_eq!(reply(&mut cpu, &mut hub, add).unwrap_err().0, 400);
}

/// Run until the machine stops, at most `frames` frames: the stop's
/// breakpoint, if it stopped.
fn run_to_stop(g: &mut Guest, hub: &mut DebugHub, frames: usize) -> Option<String> {
    let before = entries_of(hub, "paused").len();
    run(&mut g.cpu, hub, frames);
    let stops = entries_of(hub, "paused");
    stops
        .get(before)
        .map(|s| s["breakpoint"].as_str().unwrap_or("").to_string())
}

#[test]
fn a_process_breakpoint_stops_only_its_process_wherever_its_page_is() {
    let (mut g, mut hub) = windows98();
    let at = format!("lin:{:08X}@{:08X}", CODE + 1, id(GAME_PDB));
    let set = Cmd::AddBreakpoint {
        addr: at.clone(),
        once: false,
    };
    let listed = reply(&mut g.cpu, &mut hub, set).unwrap();
    assert_eq!(listed["breakpoints"], json!([at]));
    // OTHER.EXE runs the same code at the same address: no stop.
    assert_eq!(run_to_stop(&mut g, &mut hub, 3), None);
    // GAME.EXE is current: it stops there.
    g.d(CURRENT, GAME_PDB);
    assert_eq!(
        run_to_stop(&mut g, &mut hub, 3).as_deref(),
        Some(at.as_str())
    );
    assert_eq!(g.cpu.eip(), CODE + 1);
    // The page goes out and comes back at another physical page.
    let old = g.phys(CODE);
    g.map_new(CODE);
    g.bytes(CODE, &LOOP);
    assert_ne!(g.phys(CODE), old);
    reply(
        &mut g.cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: None,
        },
    )
    .unwrap();
    assert_eq!(
        run_to_stop(&mut g, &mut hub, 3).as_deref(),
        Some(at.as_str())
    );
    // By a module and an offset, and removed by its listed name.
    let by_module = format!("GAME+1000@{:08X}", id(GAME_PDB));
    let set = Cmd::AddBreakpoint {
        addr: by_module,
        once: false,
    };
    let listed = reply(&mut g.cpu, &mut hub, set).unwrap();
    let both = [format!("lin:{:08X}@{:08X}", CODE, id(GAME_PDB)), at.clone()];
    assert_eq!(listed["breakpoints"], json!(both));
    let listed = reply(
        &mut g.cpu,
        &mut hub,
        Cmd::RemoveBreakpoint(Some(both[0].clone())),
    )
    .unwrap();
    assert_eq!(listed["breakpoints"], json!([at]));
    // A physical address has no process.
    let phys = Cmd::AddBreakpoint {
        addr: format!("1000@{:08X}", id(GAME_PDB)),
        once: false,
    };
    assert_eq!(reply(&mut g.cpu, &mut hub, phys).unwrap_err().0, 400);
}

#[test]
fn a_process_breakpoint_goes_when_its_process_ends() {
    let (mut g, mut hub) = windows98();
    let at = format!("lin:{:08X}@{:08X}", CODE + 1, id(GAME_PDB));
    reply(
        &mut g.cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: at.clone(),
            once: false,
        },
    )
    .unwrap();
    process_list(&mut g, &[KERNEL_PDB, OTHER_PDB]);
    run(&mut g.cpu, &mut hub, 1);
    let listed = reply(&mut g.cpu, &mut hub, Cmd::ListBreakpoints).unwrap();
    assert_eq!(listed["breakpoints"], json!([]));
    let removed = entries_of(&hub, "breakpoint_removed");
    assert_eq!(removed[0]["addr"], at);
    assert_eq!(removed[0]["process_ended"], true);
}

#[test]
fn a_process_breakpoint_marks_the_listing_of_its_process_only() {
    let (mut g, mut hub) = windows98();
    let at = format!("lin:{:08X}@{:08X}", CODE + 1, id(GAME_PDB));
    let set = Cmd::AddBreakpoint {
        addr: at,
        once: false,
    };
    reply(&mut g.cpu, &mut hub, set).unwrap();
    let marked = |g: &mut Guest, hub: &mut DebugHub| {
        let disasm = Cmd::Disasm {
            addr: Some(format!("lin:{:08X}", CODE)),
            count: 2,
            bits: None,
        };
        let v = reply(&mut g.cpu, hub, disasm).unwrap();
        let rows = v["rows"].as_array().unwrap().clone();
        rows.iter().map(|r| r["breakpoint"] == true).collect::<Vec<_>>()
    };
    // OTHER.EXE is current: the code at 401001h is its own.
    assert_eq!(marked(&mut g, &mut hub), [false, false]);
    g.d(CURRENT, GAME_PDB);
    assert_eq!(marked(&mut g, &mut hub), [false, true]);
}

#[test]
fn a_parent_that_ended_does_not_hide_the_process_list() {
    let (mut g, mut hub) = windows98();
    // OTHER.EXE's parent quit, and its freed database still reads as
    // one; the process list no longer has it.
    let ended = HEAP + 0x400;
    pdb(&mut g, ended, 1, KERNEL_PDB);
    g.d(OTHER_PDB + 0x48, ended);
    let v = reply(&mut g.cpu, &mut hub, Cmd::Win9x).unwrap();
    assert_eq!(v["found"], true, "{}", v);
    live_processes(&v);
}

#[test]
fn a_search_that_fails_keeps_what_was_found() {
    let (mut g, mut hub) = windows98();
    let at = format!("lin:{:08X}@{:08X}", CODE + 1, id(GAME_PDB));
    let set = Cmd::AddBreakpoint {
        addr: at.clone(),
        once: false,
    };
    reply(&mut g.cpu, &mut hub, set).unwrap();
    // A request while paging is off finds no Windows 9x.
    g.cpu.cr0 &= !crate::cpu::CR0_PG;
    let v = reply(&mut g.cpu, &mut hub, Cmd::Win9x).unwrap();
    assert_eq!(v["found"], false, "{}", v);
    g.cpu.cr0 |= crate::cpu::CR0_PG;
    g.d(CURRENT, GAME_PDB);
    assert_eq!(
        run_to_stop(&mut g, &mut hub, 3).as_deref(),
        Some(at.as_str())
    );
}

#[test]
fn a_constant_near_4_gb_in_kernel32_is_passed_over() {
    let (mut g, mut hub) = windows98();
    // The scan for the module table tries every double word of the
    // image, FFFFFFFCh (-4) before the table's among them.
    g.d(DATA + 0x18, 0xFFFF_FFFC);
    let v = reply(&mut g.cpu, &mut hub, Cmd::Win9x).unwrap();
    assert_eq!(v["found"], true, "{}", v);
    live_processes(&v);
}
