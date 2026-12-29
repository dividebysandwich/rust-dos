//! The built-in Windows' shell: special folders made on first use, a
//! shell link saved through IShellLinkA and IPersistFile, a Program
//! Manager group made through DDEML as InstallShield makes one and
//! through raw DDE messages, a file copied by SHFileOperationA,
//! FindExecutableA following the registry's associations, Notepad
//! showing the file WinExec gives it, WinHelp opening a help file and
//! showing it over a caller that raises its own window, and ShellExecuteA
//! starting a DOS program and a PIF in a working folder, a program's
//! icons made by ExtractIconExA, and SHLWAPI's SHGetValueA expanding a
//! value. Each runs on the interpreter and on the dynamic recompiler.
//! The programs are PE files made with rust-dos-pe's builder, their code
//! assembled with iced.

use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, CpuState, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::win32::installed;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

use crate::win16;

const BASE: u32 = 0x40_0000;
const CORES: [CoreMode; 2] = [CoreMode::Normal, CoreMode::Dynamic];

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    /// The import address table slot of the function `index`.
    fn import(&self, index: usize) -> AsmMemoryOperand {
        dword_ptr(self.iat[index] as u64)
    }
}

/// A program importing `imports`, with `data` and the code `f` makes.
fn program(
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    program_with_resources(imports, data, &[], f)
}

/// `program` with the resources `resources`: each one's type, name and
/// data, in language 0.
fn program_with_resources(
    imports: &[(&str, &[&str])],
    data: &[u8],
    resources: &[(u16, u16, Vec<u8>)],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    for (kind, name, bytes) in resources {
        b.resource(*kind, *name, 0, bytes);
    }
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = imports
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

/// The folder of a test's drive C:.
fn scratch_path(name: &str) -> PathBuf {
    PathBuf::from("target/test_win32_shell").join(name)
}

/// A fresh folder for a test's drive C:, with `files` in it.
fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = scratch_path(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// A machine on `core` with the built-in Windows on and `program`
/// loaded from the shell as T.EXE, with `files` on drive C:.
fn machine(test: &str, core: CoreMode, files: &[(&str, Vec<u8>)]) -> Box<Cpu> {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.core = core;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Run the machine until the program ends.
fn run_to_exit(cpu: &mut Cpu) {
    for _ in 0..20_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(cpu);
            return;
        }
    }
    panic!("the program didn't end: {:?}", printed(cpu));
}

/// Run the machine until the program terminates, before the shell
/// reloads. Returns whether the Windows desktop was ever active.
fn run_to_terminate(cpu: &mut Cpu) -> bool {
    let mut saw_desktop = false;
    cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
    for _ in 0..2_000_000 {
        saw_desktop |= cpu.bus.video_mode == rust_dos::video::VideoMode::Vesa;
        if cpu.state == CpuState::RebootShell {
            return saw_desktop;
        }
        if cpu.bus.clock.icount >= cpu.bus.clock.batch_end() {
            cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        }
        cpu.step();
    }
    panic!("the program didn't end: {:?}", printed(cpu));
}

/// What the program printed, to standard output and error.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

/// Put `bytes` at `offset` of `data`.
fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    data[offset..offset + bytes.len()].copy_from_slice(bytes);
}

/// `text` as a zero-ended UTF-16 string.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(|c| c.to_le_bytes())
        .collect()
}

/// Call the import `slot` with `args`, pushed last first.
fn call(a: &mut CodeAssembler, slot: AsmMemoryOperand, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(slot)
}

/// Call method `index` of the interface whose pointer is at `at`, with
/// `args` after the interface.
fn call_method(a: &mut CodeAssembler, at: i32, index: i32, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.mov(eax, dword_ptr(at as u64))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * index))
}

/// Set bit `bit` of EBX when EAX is `value`.
fn check_eax(a: &mut CodeAssembler, value: i32, bit: u32) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.cmp(eax, value)?;
    a.jne(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

/// Set bit `bit` of EBX when EAX isn't 0.
fn check_nonzero(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.test(eax, eax)?;
    a.je(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

/// End the program with EBX as its exit code.
fn exit(a: &mut CodeAssembler, slot: AsmMemoryOperand) -> Result<(), IcedError> {
    a.push(ebx)?;
    a.call(slot)?;
    a.int3()
}

/// The host path of `path` (backslashes) on the test's drive C:,
/// whatever the case of its names on the host.
fn host_file(test: &str, path: &str) -> Option<PathBuf> {
    let mut at = scratch_path(test);
    for part in path.split('\\') {
        let entries = fs::read_dir(&at).ok()?;
        let found = entries
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?;
        at = found.path();
    }
    Some(at)
}

/// Programs is made with StartUp, the special folder inside it, and the
/// groups Windows Setup makes in it, whether a program asks for Programs
/// (Zoombinis' setup, through SHGetSpecialFolderLocation), for Start
/// Menu, which Programs is in, or for StartUp.
#[test]
fn a_special_folder_is_made_when_asked_for() {
    const CSIDL_PROGRAMS: i32 = 2;
    const CSIDL_STARTUP: i32 = 7;
    const CSIDL_STARTMENU: i32 = 0x0B;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("SHELL32.dll", &["SHGetSpecialFolderPathA"]),
    ];
    let asked = [
        (CSIDL_PROGRAMS, "folders"),
        (CSIDL_STARTUP, "folders_startup"),
        (CSIDL_STARTMENU, "folders_start_menu"),
    ];
    for (csidl, test) in asked {
        let code = program(imports, &[0; 0x110], |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[0, l.at(0), csidl, 1])?;
            check_nonzero(a, 0)?;
            exit(a, l.import(0))
        });
        for core in CORES {
            let mut cpu = machine(test, core, &[("T.EXE", code.clone())]);
            run_to_exit(&mut cpu);
            assert_eq!(cpu.errorlevel, 1, "{test} {core:?}: {}", printed(&cpu));
            let dir = host_file(test, "WINDOWS\\Start Menu\\Programs");
            assert!(dir.is_some_and(|d| d.is_dir()), "{test} {core:?}");
            for name in ["StartUp", "Accessories", "Online Services"] {
                let dir = host_file(test, &format!("WINDOWS\\Start Menu\\Programs\\{name}"));
                assert!(dir.is_some_and(|d| d.is_dir()), "{test} {core:?}: {name}");
            }
        }
    }
}

/// A setup that reads the path of Programs from Shell Folders and lists
/// the folders in it finds StartUp there, as on Windows, where Explorer
/// has made every special folder (Yoda Stories' InstallShield setup,
/// #3042), and the groups Windows Setup makes.
#[test]
fn a_special_folder_read_from_the_registry_has_the_folders_inside_it() {
    const HKEY_CURRENT_USER: i32 = 0x8000_0001u32 as i32;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("ADVAPI32.dll", &["RegOpenKeyA", "RegQueryValueExA"]),
    ];
    const KEY: u32 = 0x60;
    const SIZE: u32 = 0x64;
    const DATA: u32 = 0x100;
    let mut data = vec![0u8; 0x200];
    put(
        &mut data,
        0,
        b"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders\0",
    );
    put(&mut data, 0x50, b"Programs\0");
    put(&mut data, SIZE as usize, &0x100u32.to_le_bytes());
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[HKEY_CURRENT_USER, l.at(0), l.at(KEY)])?;
        check_eax(a, 0, 0)?;
        a.push(l.at(SIZE))?;
        a.push(l.at(DATA))?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(0x50))?;
        a.push(dword_ptr(l.at(KEY) as u64))?;
        a.call(l.import(2))?;
        check_eax(a, 0, 1)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let test = "folders_registry";
        let mut cpu = machine(test, core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 3, "{core:?}: {}", printed(&cpu));
        for name in ["StartUp", "Accessories", "Online Services"] {
            let dir = host_file(test, &format!("WINDOWS\\Start Menu\\Programs\\{name}"));
            assert!(dir.is_some_and(|d| d.is_dir()), "{core:?}: {name}");
        }
    }
}

/// A program that saves a link to C:\T.EXE as `link` through IShellLinkA
/// and IPersistFile, ending with errorlevel 0xF when every call worked.
fn shell_link_program(link: &str) -> Vec<u8> {
    // CLSID_ShellLink, IID_IShellLinkA and IID_IPersistFile.
    let guid = |d1: u32, d2: u16| -> Vec<u8> {
        let mut g = d1.to_le_bytes().to_vec();
        g.extend(d2.to_le_bytes());
        g.extend([0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
        g
    };
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &guid(0x0002_1401, 0));
    put(&mut data, 0x10, &guid(0x0002_14EE, 0));
    put(&mut data, 0x20, &guid(0x0000_010B, 0));
    // 0x30: the link, 0x34: its IPersistFile.
    put(&mut data, 0x40, b"C:\\T.EXE\0");
    put(&mut data, 0x60, &wide(link));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["CoInitialize", "CoCreateInstance"]),
    ];
    program(imports, &data, |a, l| {
        const CLSCTX_INPROC_SERVER: i32 = 1;
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[0])?;
        let args = [l.at(0), 0, CLSCTX_INPROC_SERVER, l.at(0x10), l.at(0x30)];
        call(a, l.import(2), &args)?;
        check_eax(a, 0, 0)?;
        // IShellLinkA::SetPath, QueryInterface, IPersistFile::Save.
        call_method(a, l.at(0x30), 20, &[l.at(0x40)])?;
        check_eax(a, 0, 1)?;
        call_method(a, l.at(0x30), 0, &[l.at(0x20), l.at(0x34)])?;
        check_eax(a, 0, 2)?;
        call_method(a, l.at(0x34), 6, &[l.at(0x60), 1])?;
        check_eax(a, 0, 3)?;
        exit(a, l.import(0))
    })
}

#[test]
fn a_shell_link_is_saved_through_ishelllink_and_ipersistfile() {
    let code = shell_link_program("C:\\T.LNK");
    for core in CORES {
        let mut cpu = machine("link", core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xF, "{core:?}: {}", printed(&cpu));
        let link = fs::read(host_file("link", "T.LNK").unwrap()).unwrap();
        assert_eq!(&link[..4], &[0x4C, 0, 0, 0], "{core:?}");
        let text = String::from_utf8_lossy(&link);
        assert!(text.contains("C:\\T.EXE"), "{core:?}: {text:?}");
        // Not in the Start Menu's Programs: no group for the Games page.
        assert!(cpu.bus.installed.added.is_empty(), "{core:?}");
    }
}

/// A link a setup saves through IShellLink in the Start Menu's Programs
/// adds its group, and the Games page lists it with its program.
#[test]
fn a_shell_link_saved_in_programs_is_listed() {
    let code = shell_link_program("C:\\WINDOWS\\Start Menu\\Programs\\Grp\\T.LNK");
    for core in CORES {
        let test = "link_programs";
        let mut cpu = machine(test, core, &[("T.EXE", code.clone())]);
        let group = scratch_path(test).join("WINDOWS/Start Menu/Programs/Grp");
        fs::create_dir_all(group).unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xF, "{core:?}: {}", printed(&cpu));
        assert_eq!(cpu.bus.installed.added, ["Grp"], "{core:?}");
        let groups = installed::list(&mut cpu);
        let grp = groups.iter().find(|g| g.name == "Grp");
        let grp = grp.unwrap_or_else(|| panic!("{core:?}: {groups:?}"));
        assert_eq!(grp.items.len(), 1, "{core:?}");
        assert_eq!(grp.items[0].path, "C:\\T.EXE", "{core:?}");
        assert!(grp.items[0].program, "{core:?}");
    }
}

#[test]
fn program_manager_shows_the_shortcuts_it_makes_through_ddeml() {
    const APPCMD_CLIENTONLY: i32 = 0x10;
    const CP_WINANSI: i32 = 1004;
    const XTYP_EXECUTE: i32 = 0x4050;
    // The second item's program has a space in its path and no quotes;
    // the third's command line is in quotes as a whole, as The Magic
    // School Bus Explores the Solar System's setup adds its help.
    let command = b"[CreateGroup(Games)][AddItem(C:\\T.EXE,Test)]\
        [AddItem(C:\\SUB DIR\\G.EXE -x,Game)]\
        [AddItem(\"WINHELP.EXE C:\\T.HLP\",Help)]\0";
    let mut data = vec![0u8; 0x120];
    // 0x00: the instance, 0x04: the result.
    put(&mut data, 0x10, b"PROGMAN\0");
    put(&mut data, 0x20, command);
    put(&mut data, 0xA0, b"CabinetWClass\0");
    put(&mut data, 0xB0, b"Games\0");
    put(&mut data, 0xC0, b"SysListView32\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "USER32.dll",
            &[
                "DdeInitializeA",
                "DdeCreateStringHandleA",
                "DdeConnect",
                "DdeClientTransaction",
                "DdeDisconnect",
                "DdeUninitialize",
                "FindWindowA",
                "EnumChildWindows",
                "SendMessageA",
                "IsWindowVisible",
                "GetClassNameA",
            ],
        ),
        ("KERNEL32.dll", &["lstrcmpiA", "Sleep"]),
        ("USER32.dll", &["PeekMessageA", "DispatchMessageA"]),
    ];
    let code = program(imports, &data, |a, l| {
        // The DDE callback's address in EBP: it answers 0 to all.
        let mut start = a.create_label();
        a.call(start)?;
        a.xor(eax, eax)?;
        a.ret_1(32)?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        a.push(0)?;
        a.push(APPCMD_CLIENTONLY)?;
        a.push(ebp)?;
        a.push(l.at(0))?;
        a.call(l.import(1))?;
        check_eax(a, 0, 0)?;
        a.mov(esi, dword_ptr(l.at(0) as u64))?;
        a.push(CP_WINANSI)?;
        a.push(l.at(0x10))?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(edi, eax)?;
        // DdeConnect(instance, service, topic, context).
        a.push(0)?;
        a.push(edi)?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        check_nonzero(a, 1)?;
        a.mov(edi, eax)?;
        let len = command.len() as i32;
        a.push(l.at(4))?;
        a.push(1000)?;
        a.push(XTYP_EXECUTE)?;
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        a.push(len)?;
        a.push(l.at(0x20))?;
        a.call(l.import(4))?;
        check_nonzero(a, 2)?;
        // Let Explorer process its changes as the installer pumps
        // messages. The list can still have the previous item count
        // when DDE returns (fixtures/probe-progman-items).
        let mut pump = a.create_label();
        let mut idle = a.create_label();
        a.mov(ebp, 104)?;
        a.set_label(&mut pump)?;
        call(a, l.import(14), &[l.at(0x100), 0, 0, 0, 1])?;
        a.test(eax, eax)?;
        a.je(idle)?;
        call(a, l.import(15), &[l.at(0x100)])?;
        a.jmp(pump)?;
        a.set_label(&mut idle)?;
        call(a, l.import(13), &[50])?;
        a.dec(ebp)?;
        a.jnz(pump)?;
        call(a, l.import(7), &[l.at(0xA0), l.at(0xB0)])?;
        // Explorer can host the list inside its Web View.
        let mut enumerate = a.create_label();
        let mut next = a.create_label();
        a.push(0)?;
        a.call(enumerate)?;
        a.push(32)?;
        a.push(l.at(0xE0))?;
        a.push(dword_ptr(esp + 12))?;
        a.call(l.import(11))?;
        call(a, l.import(12), &[l.at(0xE0), l.at(0xC0)])?;
        a.test(eax, eax)?;
        a.jne(next)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(dword_ptr(l.at(0xD0) as u64), eax)?;
        a.set_label(&mut next)?;
        a.mov(eax, 1)?;
        a.ret_1(8)?;
        a.set_label(&mut enumerate)?;
        a.push(eax)?;
        a.call(l.import(8))?;
        a.mov(ebp, dword_ptr(l.at(0xD0) as u64))?;
        a.push(ebp)?;
        a.call(l.import(10))?;
        check_nonzero(a, 3)?;
        for (msg, bit) in [(0x1004, 4), (0x1002, 5)] {
            a.push(0)?;
            a.push(0)?;
            a.push(msg)?;
            a.push(ebp)?;
            a.call(l.import(9))?;
            if bit == 4 {
                check_eax(a, 3, bit)?; // LVM_GETITEMCOUNT
            } else {
                check_nonzero(a, bit)?; // LVM_GETIMAGELIST, LVSIL_NORMAL
            }
        }
        a.push(edi)?;
        a.call(l.import(5))?;
        a.push(esi)?;
        a.call(l.import(6))?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("progman", core, &[("T.EXE", code.clone())]);
        let dir = scratch_path("progman").join("SUB DIR");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("G.EXE"), b"x").unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 63, "{core:?}: {}", printed(&cpu));
        let item = "WINDOWS\\Start Menu\\Programs\\Games\\Test.lnk";
        let link = fs::read(host_file("progman", item).expect(item)).unwrap();
        assert_eq!(&link[..4], &[0x4C, 0, 0, 0], "{core:?}");
        // The program is the whole path, "-x" its argument.
        let item = "WINDOWS\\Start Menu\\Programs\\Games\\Game.lnk";
        let link = fs::read(host_file("progman", item).expect(item)).unwrap();
        let text = String::from_utf8_lossy(&link);
        assert!(text.contains("C:\\SUB DIR\\G.EXE"), "{core:?}: {text:?}");
        assert!(!text.contains("DIR\\G.EXE -x"), "{core:?}: {text:?}");
        // WinHelp in the Windows directory, the help file its argument.
        let item = "WINDOWS\\Start Menu\\Programs\\Games\\Help.lnk";
        let link = fs::read(host_file("progman", item).expect(item)).unwrap();
        let text = String::from_utf8_lossy(&link);
        assert!(text.contains("C:\\WINDOWS\\WINHELP.EXE\0"), "{core:?}: {text:?}");
        assert!(text.contains("\x08\0C:\\T.HLP"), "{core:?}: {text:?}");
        assert!(!text.contains("EXE C:"), "{core:?}: {text:?}");
        // The settings window's Games page lists the group the setup
        // made (win32::installed), read from the machine's C: and from
        // the folder of a C: that isn't mounted alike.
        assert_eq!(cpu.bus.installed.added, ["Games"], "{core:?}");
        let mounted = installed::list(&mut cpu);
        let folder = scratch_path("progman");
        let c = rust_dos::mount::MountSpec {
            drive: 2,
            path: folder.clone(),
            opts: Default::default(),
        };
        let remembered = installed::list_host(&mut cpu, &c, std::slice::from_ref(&c), "there");
        // A setup run while a profile played wrote to C:'s overlay: the
        // links are there, not in the folder.
        let empty = scratch_path("progman_empty");
        fs::create_dir_all(&empty).unwrap();
        let mut overlaid = c.clone();
        overlaid.path = empty;
        overlaid.opts.overlay = Some(folder.clone());
        let in_overlay = installed::list_host(
            &mut cpu,
            &overlaid,
            std::slice::from_ref(&overlaid),
            "there",
        );
        for groups in [&mounted, &remembered, &in_overlay] {
            let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
            assert_eq!(names, ["Games"], "{core:?}");
            let game = groups[0]
                .items
                .iter()
                .find(|i| i.title == "Game")
                .expect("Game");
            assert_eq!(game.path, "C:\\SUB DIR\\G.EXE", "{core:?}");
            assert_eq!(game.arguments, "-x", "{core:?}");
            assert!(game.program, "{core:?}");
            let help = groups[0]
                .items
                .iter()
                .find(|i| i.title == "Help")
                .expect("Help");
            assert_eq!(help.path, "C:\\WINDOWS\\WINHELP.EXE", "{core:?}");
            assert_eq!(help.arguments, "C:\\T.HLP", "{core:?}");
        }
        assert_eq!(mounted[0].place, "", "{core:?}");
        assert!(
            mounted[0].items.iter().all(|i| i.drives.is_empty()),
            "{core:?}"
        );
        assert_eq!(remembered[0].place, "there", "{core:?}");
        assert!(
            remembered[0].items.iter().all(|i| i.drives == [c.clone()]),
            "{core:?}"
        );
        // The setup has ended at the prompt: with `open_games_after_setup`
        // off its install is only remembered, once.
        let request = installed::take_request(&mut cpu, false, false);
        let games = vec!["Games".to_string()];
        assert_eq!(
            request,
            Some(installed::Request::Remember(games)),
            "{core:?}"
        );
        assert_eq!(
            installed::take_request(&mut cpu, false, false),
            None,
            "{core:?}"
        );
    }
}

/// Windows 98 SE at 640x480 (measured in 86Box): overlapped windows of
/// CW_USEDEFAULT cascade 22 pixels at a time, programs' and Explorer's
/// alike, each three quarters of the work area less a row of minimized
/// windows; the folder window Explorer opens for CreateGroup is 416x389
/// at the next place; ShowGroup brings an open group's window to the
/// foreground and shows it normally whatever its show command.
#[test]
fn program_manager_group_windows_cascade_as_explorer_places_them() {
    const APPCMD_CLIENTONLY: i32 = 0x10;
    const CP_WINANSI: i32 = 1004;
    const XTYP_EXECUTE: i32 = 0x4050;
    const WS_OVERLAPPEDWINDOW: i32 = 0x00CF_0000;
    const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
    let create = b"[CreateGroup(Games)]\0";
    let show = b"[ShowGroup(Games,7)]\0";
    // 0x00: the instance, 0x04: the result, 0x08: the conversation,
    // 0x40: a RECT, 0x50: the program's window, 0x54: the group's.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x10, b"PROGMAN\0");
    put(&mut data, 0x20, b"CabinetWClass\0");
    put(&mut data, 0x30, b"Plain\0");
    put(&mut data, 0x38, b"Games\0");
    put(&mut data, 0x60, create);
    put(&mut data, 0x80, show);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "USER32.dll",
            &[
                "DdeInitializeA",
                "DdeCreateStringHandleA",
                "DdeConnect",
                "DdeClientTransaction",
                "CreateWindowExA",
                "GetWindowRect",
                "FindWindowA",
                "SetForegroundWindow",
                "GetForegroundWindow",
                "IsIconic",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        let mut start = a.create_label();
        a.call(start)?;
        a.xor(eax, eax)?;
        a.ret_1(32)?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        // A window of the program's own: the cascade's first place.
        let window = [
            0,
            l.at(0x20),
            l.at(0x30),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            BASE as i32,
            0,
        ];
        call(a, l.import(5), &window)?;
        a.mov(dword_ptr(l.at(0x50) as u64), eax)?;
        a.push(l.at(0x40))?;
        a.push(dword_ptr(l.at(0x50) as u64))?;
        a.call(l.import(6))?;
        a.mov(eax, dword_ptr(l.at(0x40) as u64))?;
        check_eax(a, 22, 0)?;
        a.mov(eax, dword_ptr(l.at(0x4C) as u64))?;
        check_eax(a, 22 + 342, 1)?;
        // CreateGroup through DDEML.
        a.push(0)?;
        a.push(APPCMD_CLIENTONLY)?;
        a.push(ebp)?;
        a.push(l.at(0))?;
        a.call(l.import(1))?;
        a.mov(esi, dword_ptr(l.at(0) as u64))?;
        a.push(CP_WINANSI)?;
        a.push(l.at(0x10))?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(edi)?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        a.mov(dword_ptr(l.at(8) as u64), eax)?;
        for (offset, text) in [(0x60, &create[..]), (0x80, &show[..])] {
            if offset == 0x80 {
                // The program's window in front, then ShowGroup with
                // SW_SHOWMINNOACTIVE.
                a.push(dword_ptr(l.at(0x50) as u64))?;
                a.call(l.import(8))?;
            }
            a.push(l.at(4))?;
            a.push(1000)?;
            a.push(XTYP_EXECUTE)?;
            a.push(0)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(8) as u64))?;
            a.push(text.len() as i32)?;
            a.push(l.at(offset))?;
            a.call(l.import(4))?;
        }
        // The group's window: the cascade's second place, 416x389.
        call(a, l.import(7), &[l.at(0x20), l.at(0x38)])?;
        a.mov(dword_ptr(l.at(0x54) as u64), eax)?;
        a.push(l.at(0x40))?;
        a.push(eax)?;
        a.call(l.import(6))?;
        a.mov(eax, dword_ptr(l.at(0x40) as u64))?;
        check_eax(a, 44, 2)?;
        a.mov(eax, dword_ptr(l.at(0x48) as u64))?;
        check_eax(a, 44 + 416, 3)?;
        a.mov(eax, dword_ptr(l.at(0x4C) as u64))?;
        check_eax(a, 44 + 389, 4)?;
        // ShowGroup brought it to the foreground, not minimized.
        call(a, l.import(9), &[])?;
        a.cmp(eax, dword_ptr(l.at(0x54) as u64))?;
        let mut other = a.create_label();
        a.jne(other)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut other)?;
        a.push(dword_ptr(l.at(0x54) as u64))?;
        a.call(l.import(10))?;
        check_eax(a, 0, 6)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("progman_place", core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {}", printed(&cpu));
    }
}

/// Get messages until one is `msg`, dispatching the others.
fn wait_for_message(a: &mut CodeAssembler, l: &Layout, msg: i32) -> Result<(), IcedError> {
    // The MSG at 0x60 of the data; GetMessageA and DispatchMessageA.
    let mut top = a.create_label();
    let mut done = a.create_label();
    a.set_label(&mut top)?;
    call(a, l.import(11), &[l.at(0x60), 0, 0, 0])?;
    a.cmp(dword_ptr(l.at(0x64) as u64), msg)?;
    a.je(done)?;
    call(a, l.import(12), &[l.at(0x60)])?;
    a.jmp(top)?;
    a.set_label(&mut done)?;
    a.nop()
}

#[test]
fn program_manager_answers_raw_dde_messages() {
    const WM_DDE_INITIATE: i32 = 0x3E0;
    const WM_DDE_TERMINATE: i32 = 0x3E1;
    const WM_DDE_ACK: i32 = 0x3E4;
    const WM_DDE_DATA: i32 = 0x3E5;
    const WM_DDE_REQUEST: i32 = 0x3E6;
    const WM_DDE_EXECUTE: i32 = 0x3E8;
    const GMEM_DDESHARE_MOVEABLE: i32 = 0x2002;
    const CF_TEXT: i32 = 1;
    let command = b"[CreateGroup(Games)][AddItem(C:\\T.EXE,Test)][ShowGroup(Games,1)]\0";
    // 0x00: the window, 0x04: the server's, 0x08: the lParam of the
    // initiate's acknowledgement, 0x0C: the commands' block, 0x28 and
    // 0x2C: the values UnpackDDElParam gives, 0x60: a MSG, 0x80: an
    // atom's name.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x10, b"PROGMAN\0");
    put(&mut data, 0x18, b"Groups\0");
    put(&mut data, 0x20, b"DdeTest\0");
    // 0x30: the WNDCLASSA, its procedure and name put in by the code.
    put(&mut data, 0x30 + 16, &BASE.to_le_bytes());
    put(&mut data, 0xA0, command);
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "ExitProcess",
                "GlobalAddAtomA",
                "GlobalGetAtomNameA",
                "GlobalAlloc",
                "GlobalLock",
                "GlobalUnlock",
                "lstrcpyA",
            ],
        ),
        (
            "USER32.dll",
            &[
                "RegisterClassA",
                "CreateWindowExA",
                "SendMessageA",
                "PostMessageA",
                "GetMessageA",
                "DispatchMessageA",
                "UnpackDDElParam",
                "DefWindowProcA",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        // The window procedure, its address in EBP: it keeps the
        // server's window and lParam of a WM_DDE_ACK sent to it.
        let mut start = a.create_label();
        let mut default = a.create_label();
        a.call(start)?;
        a.cmp(dword_ptr(esp + 8), WM_DDE_ACK)?;
        a.jne(default)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(l.at(4) as u64), eax)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.mov(dword_ptr(l.at(8) as u64), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut default)?;
        a.jmp(l.import(14))?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0x10)])?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(l.at(0x34) as u64), ebp)?;
        a.mov(dword_ptr(l.at(0x54) as u64), l.at(0x20))?;
        call(a, l.import(7), &[l.at(0x30)])?;
        let window = [0, l.at(0x20), 0, 0, 0, 0, 0, 0, 0, 0, BASE as i32, 0];
        call(a, l.import(8), &window)?;
        a.mov(dword_ptr(l.at(0) as u64), eax)?;
        a.mov(edi, eax)?;
        // WM_DDE_INITIATE to all, for PROGMAN's application and topic.
        a.mov(eax, esi)?;
        a.shl(eax, 16)?;
        a.or(eax, esi)?;
        a.push(eax)?;
        a.push(edi)?;
        a.push(WM_DDE_INITIATE)?;
        a.push(0xFFFF)?;
        a.call(l.import(9))?;
        a.mov(eax, dword_ptr(l.at(4) as u64))?;
        check_nonzero(a, 0)?;
        // The acknowledgement's application atom is PROGMAN's.
        a.movzx(eax, word_ptr(l.at(8) as u64))?;
        a.push(16)?;
        a.push(l.at(0x80))?;
        a.push(eax)?;
        a.call(l.import(2))?;
        check_eax(a, 7, 1)?;
        // WM_DDE_EXECUTE with the commands in a global block.
        call(a, l.import(3), &[GMEM_DDESHARE_MOVEABLE, 0x60])?;
        a.mov(dword_ptr(l.at(0x0C) as u64), eax)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.push(l.at(0xA0))?;
        a.push(eax)?;
        a.call(l.import(6))?;
        a.push(dword_ptr(l.at(0x0C) as u64))?;
        a.call(l.import(5))?;
        a.push(dword_ptr(l.at(0x0C) as u64))?;
        a.push(edi)?;
        a.push(WM_DDE_EXECUTE)?;
        a.push(dword_ptr(l.at(4) as u64))?;
        a.call(l.import(10))?;
        wait_for_message(a, l, WM_DDE_ACK)?;
        // Acknowledged with DDE_FACK, the commands' block given back.
        a.push(l.at(0x2C))?;
        a.push(l.at(0x28))?;
        a.push(dword_ptr(l.at(0x6C) as u64))?;
        a.push(WM_DDE_ACK)?;
        a.call(l.import(13))?;
        a.mov(eax, dword_ptr(l.at(0x28) as u64))?;
        check_eax(a, 0x8000, 2)?;
        let mut other = a.create_label();
        a.mov(eax, dword_ptr(l.at(0x2C) as u64))?;
        a.cmp(eax, dword_ptr(l.at(0x0C) as u64))?;
        a.jne(other)?;
        a.or(ebx, 1 << 3)?;
        a.set_label(&mut other)?;
        // WM_DDE_REQUEST for the groups, answered with CF_TEXT data.
        call(a, l.import(1), &[l.at(0x18)])?;
        a.shl(eax, 16)?;
        a.or(eax, CF_TEXT)?;
        a.push(eax)?;
        a.push(edi)?;
        a.push(WM_DDE_REQUEST)?;
        a.push(dword_ptr(l.at(4) as u64))?;
        a.call(l.import(10))?;
        wait_for_message(a, l, WM_DDE_DATA)?;
        a.push(l.at(0x2C))?;
        a.push(l.at(0x28))?;
        a.push(dword_ptr(l.at(0x6C) as u64))?;
        a.push(WM_DDE_DATA)?;
        a.call(l.import(13))?;
        a.push(dword_ptr(l.at(0x28) as u64))?;
        a.call(l.import(4))?;
        a.movzx(eax, word_ptr(eax + 2))?;
        check_eax(a, CF_TEXT, 4)?;
        // WM_DDE_TERMINATE, answered with one.
        a.push(0)?;
        a.push(edi)?;
        a.push(WM_DDE_TERMINATE)?;
        a.push(dword_ptr(l.at(4) as u64))?;
        a.call(l.import(10))?;
        wait_for_message(a, l, WM_DDE_TERMINATE)?;
        a.or(ebx, 1 << 5)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("progman_raw", core, &[("T.EXE", code.clone())]);
        let saw_desktop = run_to_terminate(&mut cpu);
        assert!(
            saw_desktop,
            "{core:?}: program never entered the Windows desktop"
        );
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {}", printed(&cpu));
        assert_eq!(
            cpu.bus.video_mode,
            rust_dos::video::VideoMode::Text80x25Color,
            "{core:?}: video mode did not return to text mode"
        );
        let item = "WINDOWS\\Start Menu\\Programs\\Games\\Test.lnk";
        let link = fs::read(host_file("progman_raw", item).expect(item)).unwrap();
        assert_eq!(&link[..4], &[0x4C, 0, 0, 0], "{core:?}");
    }
}

#[test]
fn find_window_finds_program_manager() {
    let mut data = vec![0u8; 0x40];
    put(&mut data, 0x00, b"Progman\0");
    put(&mut data, 0x10, b"Program Manager\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("USER32.dll", &["FindWindowA"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        // By its class, before anything broadcast WM_DDE_INITIATE.
        call(a, l.import(1), &[l.at(0), 0])?;
        a.mov(esi, eax)?;
        check_nonzero(a, 0)?;
        // By its title, the same window.
        call(a, l.import(1), &[0, l.at(0x10)])?;
        let mut other = a.create_label();
        a.cmp(eax, esi)?;
        a.jne(other)?;
        a.or(ebx, 1 << 1)?;
        a.set_label(&mut other)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("progman_find", core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 3, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn progman_has_an_empty_desktop_icon_view() {
    let mut data = vec![0u8; 0x6C];
    put(&mut data, 0x00, b"Progman\0");
    put(&mut data, 0x10, b"Program Manager\0");
    put(&mut data, 0x20, b"SHELLDLL_DefView\0");
    put(&mut data, 0x38, b"SysListView32\0");
    put(&mut data, 0x50, b"SysHeader32\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "USER32.dll",
            &[
                "FindWindowA",
                "FindWindowExA",
                "SendMessageA",
                "EnumChildWindows",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        // The callback records whether enumeration reached the list.
        let mut start = a.create_label();
        let mut next = a.create_label();
        a.call(start)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.cmp(eax, dword_ptr(l.at(0x60) as u64))?;
        a.jne(next)?;
        a.mov(dword_ptr(l.at(0x64) as u64), 1)?;
        a.set_label(&mut next)?;
        a.mov(eax, 1)?;
        a.ret_1(8)?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0), l.at(0x10)])?;
        a.mov(dword_ptr(l.at(0x68) as u64), eax)?;
        check_nonzero(a, 0)?;
        a.push(0)?;
        a.push(l.at(0x20))?;
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        check_nonzero(a, 1)?;
        a.push(0)?;
        a.push(l.at(0x38))?;
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        check_nonzero(a, 2)?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(l.at(0x60) as u64), esi)?;
        // The built-in desktop doesn't display icons.
        a.push(0)?;
        a.push(0)?;
        a.push(0x1004)?; // LVM_GETITEMCOUNT
        a.push(esi)?;
        a.call(l.import(3))?;
        check_eax(a, 0, 3)?;
        a.push(0)?;
        a.push(l.at(0x50))?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        check_nonzero(a, 4)?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0x101f)?; // LVM_GETHEADER
        a.push(esi)?;
        a.call(l.import(3))?;
        let mut other = a.create_label();
        a.cmp(eax, edi)?;
        a.jne(other)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut other)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(dword_ptr(l.at(0x68) as u64))?;
        a.call(l.import(4))?;
        a.mov(eax, dword_ptr(l.at(0x64) as u64))?;
        check_eax(a, 1, 6)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("progman_icon_view", core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 127, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn shfileoperation_copies_a_file() {
    const FO_COPY: u8 = 2;
    const FOF_SILENT_NOCONFIRMATION: u16 = 0x14;
    let mut data = vec![0u8; 0x80];
    // SHFILEOPSTRUCTA (packed): hwnd, wFunc, pFrom, pTo, fFlags.
    data[4] = FO_COPY;
    put(&mut data, 16, &FOF_SILENT_NOCONFIRMATION.to_le_bytes());
    put(&mut data, 0x40, b"C:\\A.TXT\0\0");
    put(&mut data, 0x60, b"C:\\B.TXT\0\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("SHELL32.dll", &["SHFileOperationA"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.mov(dword_ptr(l.at(8) as u64), l.at(0x40))?;
        a.mov(dword_ptr(l.at(12) as u64), l.at(0x60))?;
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        check_eax(a, 0, 0)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("A.TXT", b"copied".to_vec())];
        let mut cpu = machine("fileop", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 1, "{core:?}: {}", printed(&cpu));
        let copy = fs::read(host_file("fileop", "B.TXT").unwrap()).unwrap();
        assert_eq!(copy, b"copied", "{core:?}");
    }
}

#[test]
fn findexecutable_follows_the_registry_association() {
    const HKEY_CLASSES_ROOT: i32 = 0x8000_0000_u32 as i32;
    const REG_SZ: i32 = 1;
    let mut data = vec![0u8; 0x200];
    put(&mut data, 0x00, b".tst\0");
    put(&mut data, 0x10, b"tstfile\0");
    put(&mut data, 0x20, b"tstfile\\shell\\open\\command\0");
    put(&mut data, 0x40, b"C:\\T.EXE \"%1\"\0");
    put(&mut data, 0x60, b"C:\\A.TST\0");
    // 0x100: the program FindExecutableA finds; 0x1F0: bytes written.
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        ("ADVAPI32.dll", &["RegSetValueA"]),
        ("SHELL32.dll", &["FindExecutableA"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(
            a,
            l.import(4),
            &[HKEY_CLASSES_ROOT, l.at(0), REG_SZ, l.at(0x10), 7],
        )?;
        call(
            a,
            l.import(4),
            &[HKEY_CLASSES_ROOT, l.at(0x20), REG_SZ, l.at(0x40), 13],
        )?;
        call(a, l.import(5), &[l.at(0x60), 0, l.at(0x100)])?;
        check_eax(a, 33, 0)?;
        call(a, l.import(3), &[l.at(0x100)])?;
        a.mov(esi, eax)?;
        call(a, l.import(1), &[-11])?;
        a.push(0)?;
        a.push(l.at(0x1F0))?;
        a.push(esi)?;
        a.push(l.at(0x100))?;
        a.push(eax)?;
        a.call(l.import(2))?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("A.TST", b"x".to_vec())];
        let mut cpu = machine("find", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 1, "{core:?}: {}", printed(&cpu));
        assert_eq!(printed(&cpu), "C:\\T.EXE", "{core:?}");
    }
}

/// The program that FindExecutableA finds for `file`, a file of that name
/// in C:, under each core: the core, what `T.EXE` prints, and its exit
/// code, 1 when the call returned 33.
fn found_program(test: &str, file: &str) -> Vec<(CoreMode, String, u8)> {
    let mut data = vec![0u8; 0x200];
    put(&mut data, 0x00, format!("C:\\{file}\0").as_bytes());
    // 0x100: the program FindExecutableA finds; 0x1F0: bytes written.
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        ("SHELL32.dll", &["FindExecutableA"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(4), &[l.at(0), 0, l.at(0x100)])?;
        check_eax(a, 33, 0)?;
        call(a, l.import(3), &[l.at(0x100)])?;
        a.mov(esi, eax)?;
        call(a, l.import(1), &[-11])?;
        a.push(0)?;
        a.push(l.at(0x1F0))?;
        a.push(esi)?;
        a.push(l.at(0x100))?;
        a.push(eax)?;
        a.call(l.import(2))?;
        exit(a, l.import(0))
    });
    CORES
        .into_iter()
        .map(|core| {
            let files = [("T.EXE", code.clone()), (file, b"x".to_vec())];
            let mut cpu = machine(test, core, &files);
            run_to_exit(&mut cpu);
            (core, printed(&cpu), cpu.errorlevel)
        })
        .collect()
}

/// A text file opens in Notepad, as the registry of a fresh Windows 98
/// has it, so a setup that ShellExecutes its readme starts Notepad.
#[test]
fn a_text_file_opens_in_notepad() {
    for (core, shown, errorlevel) in found_program("txtfile", "README.TXT") {
        assert_eq!(errorlevel, 1, "{core:?}: {shown}");
        assert_eq!(shown, "C:\\WINDOWS\\NOTEPAD.EXE", "{core:?}");
    }
}

/// The other documents Notepad and WordPad open on a fresh Windows 98 SE
/// and 95 (fixtures/probe-document-classes): the program is the one their
/// type's open command names, with the DOS names that WordPad's folder
/// has there.
#[test]
fn documents_open_in_wordpad_and_notepad() {
    let wordpad = "C:\\Progra~1\\Access~1\\WORDPAD.EXE";
    let notepad = "C:\\WINDOWS\\NOTEPAD.EXE";
    for (ext, program) in [
        ("RTF", wordpad),
        ("DOC", wordpad),
        ("WRI", wordpad),
        ("INI", notepad),
        ("INF", notepad),
    ] {
        let test = format!("{}file", ext.to_ascii_lowercase());
        for (core, shown, errorlevel) in found_program(&test, &format!("README.{ext}")) {
            assert_eq!(errorlevel, 1, "{core:?}: {ext}: {shown}");
            assert!(
                shown.eq_ignore_ascii_case(program),
                "{core:?}: {ext}: {shown}"
            );
        }
    }
}

/// ShellExecuteA of an RTF readme shows it in WordPad, as Metal Gear
/// Solid's setup does with its own before its last page (#4048). WordPad
/// is in C:\Program Files\Accessories, by its long and its DOS names.
#[test]
fn an_rtf_readme_opens_in_wordpad() {
    const WM_CLOSE: i32 = 0x10;
    let mut data = vec![0u8; 0x200];
    put(&mut data, 0x00, b"C:\\Read Me.rtf\0");
    put(
        &mut data,
        0x20,
        b"C:\\Program Files\\Accessories\\WORDPAD.EXE\0",
    );
    put(&mut data, 0x60, b"C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE\0");
    put(&mut data, 0xA0, b"WordPadClass\0");
    put(&mut data, 0xC0, b"Read Me - WordPad\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "GetFileAttributesA"]),
        ("USER32.dll", &["FindWindowA", "PostMessageA"]),
        ("SHELL32.dll", &["ShellExecuteA"]),
        ("KERNEL32.dll", &["Sleep"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0x20)])?;
        check_eax(a, 0x20, 0)?;
        call(a, l.import(1), &[l.at(0x60)])?;
        check_eax(a, 0x20, 1)?;
        call(a, l.import(4), &[0, 0, l.at(0), 0, 0, 1])?;
        check_eax(a, 33, 2)?;
        // Its window shows once WordPad runs, after the call returns.
        let mut wait = a.create_label();
        let mut found = a.create_label();
        a.mov(edi, 1000)?;
        a.set_label(&mut wait)?;
        call(a, l.import(5), &[10])?;
        call(a, l.import(2), &[l.at(0xA0), l.at(0xC0)])?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.jne(found)?;
        a.dec(edi)?;
        a.jne(wait)?;
        a.set_label(&mut found)?;
        check_nonzero(a, 3)?;
        // Close WordPad so the machine returns to DOS.
        a.push(0)?;
        a.push(0)?;
        a.push(WM_CLOSE)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        check_nonzero(a, 4)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let rtf = br"{\rtf1\ansi Hello\par there}".to_vec();
        let files = [("T.EXE", code.clone()), ("Read Me.rtf", rtf)];
        let mut cpu = machine("wordpad", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x1F, "{core:?}");
    }
}

/// WordPad is there for a program of another C:, mounted since the last
/// program ran, as a game profile mounts its own. With `builtin_windows=on`
/// its file stays shown between the two: that place doesn't pass for the
/// folder of the new C:, which the boot makes.
#[test]
fn wordpad_is_on_a_c_drive_mounted_between_programs() {
    let mut data = vec![0u8; 0x40];
    put(&mut data, 0x00, b"C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE\0");
    let imports: &[(&str, &[&str])] = &[("KERNEL32.dll", &["ExitProcess", "GetFileAttributesA"])];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        check_eax(a, 0x20, 0)?;
        exit(a, l.import(0))
    });
    let files = [("T.EXE", code)];
    let mut cpu = machine("wordpad-first-c", CoreMode::Normal, &files);
    run_to_exit(&mut cpu);
    assert_eq!(cpu.errorlevel, 1);
    let second = scratch("wordpad-second-c", &files);
    cpu.bus
        .disk
        .mount(2, &second, Default::default(), true)
        .unwrap();
    assert!(cpu.load_executable("T.EXE", None));
    run_to_exit(&mut cpu);
    assert_eq!(cpu.errorlevel, 1);
    assert!(host_file("wordpad-second-c", "Program Files\\Accessories").is_some());
}

/// What ShellExecuteExA and ShellExecuteA give for files they can't open,
/// with the last error, as on Windows 98 SE
/// (fixtures/probe-shell-execute-errors): a verb the type lacks, a type
/// without a key, a file that isn't there, a program that is none, a URL
/// of no scheme's, and a type whose program isn't there. For the last one
/// Windows' ShellExecuteA gives 1, with error 1223, once the box that asks
/// for the program is cancelled; no box shows here. The types of `.bmp`
/// and `.cab` and the scheme `mailto` open on Windows. This registry lacks
/// them, and 31 with 1155 is its own answer.
#[test]
fn shell_execute_failures_set_the_last_error() {
    const NO_UI: i32 = 0x400;
    /// SEE_MASK_FLAG_NO_UI and SEE_MASK_NOCLOSEPROCESS.
    const HANDLE: i32 = 0x440;
    const HKEY_CLASSES_ROOT: i32 = 0x8000_0000_u32 as i32;
    const REG_SZ: i32 = 1;
    let mut data = vec![0u8; 0x600];
    // A SHELLEXECUTEINFOA: cbSize 60; lpVerb and lpFile are set by the
    // code.
    put(&mut data, 0x00, &60u32.to_le_bytes());
    put(&mut data, 0x40, b".zz1\0");
    put(&mut data, 0x50, b"zz1file\0");
    put(&mut data, 0x60, b"frob\0");
    put(&mut data, 0x70, b".zz3\0");
    put(&mut data, 0x80, b"zz3file\0");
    put(&mut data, 0x90, b"zz3file\\shell\\open\\command\0");
    put(&mut data, 0xC0, b"C:\\GONE.EXE %1\0");
    // Each file and mask: hInstApp and the error of ShellExecuteExA, then
    // what ShellExecuteA returns and its error.
    let cases = [
        ("C:\\A.TXT", NO_UI, 31, 1155, 31, 1155),
        ("C:\\A.ZZ1", NO_UI, 5, 5, 31, 1155),
        ("C:\\A.ZZ1", HANDLE, 31, 1155, 31, 1155),
        ("C:\\A.BMP", NO_UI, 31, 1155, 31, 1155),
        ("C:\\A.CAB", NO_UI, 31, 1155, 31, 1155),
        ("C:\\GONE.TXT", NO_UI, 2, 2, 2, 2),
        ("C:\\BAD.EXE", NO_UI, 5, 5, 11, 11),
        ("C:\\BAD.EXE", HANDLE, 11, 11, 11, 11),
        ("zzqq:thing", HANDLE, 5, 5, 5, 5),
        ("mailto:a", NO_UI, 31, 1155, 31, 1155),
        ("C:\\A.ZZ3", NO_UI, 5, 5, 2, 2),
    ];
    for (i, case) in cases.iter().enumerate() {
        put(&mut data, 0x100 + 0x20 * i, case.0.as_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetLastError", "SetLastError"],
        ),
        ("SHELL32.dll", &["ShellExecuteExA", "ShellExecuteA"]),
        ("ADVAPI32.dll", &["RegSetValueA"]),
    ];
    for (i, &(name, mask, instance, ex_error, code, error)) in cases.iter().enumerate() {
        let program = program(imports, &data, |a, l| {
            let file = l.at(0x100 + 0x20 * i as u32);
            let verb = if i == 0 { l.at(0x60) } else { 0 };
            a.xor(ebx, ebx)?;
            let value = [HKEY_CLASSES_ROOT, l.at(0x40), REG_SZ, l.at(0x50), 7];
            call(a, l.import(5), &value)?;
            let value = [HKEY_CLASSES_ROOT, l.at(0x70), REG_SZ, l.at(0x80), 7];
            call(a, l.import(5), &value)?;
            let value = [HKEY_CLASSES_ROOT, l.at(0x90), REG_SZ, l.at(0xC0), 14];
            call(a, l.import(5), &value)?;
            a.mov(dword_ptr(l.at(0x04) as u64), mask)?;
            a.mov(dword_ptr(l.at(0x0C) as u64), verb)?;
            a.mov(dword_ptr(l.at(0x10) as u64), file)?;
            call(a, l.import(2), &[1234])?;
            call(a, l.import(3), &[l.at(0)])?;
            check_eax(a, 0, 0)?;
            call(a, l.import(1), &[])?;
            check_eax(a, ex_error, 1)?;
            a.mov(eax, dword_ptr(l.at(0x20) as u64))?;
            check_eax(a, instance, 2)?;
            call(a, l.import(2), &[1234])?;
            call(a, l.import(4), &[0, verb, file, 0, 0, 1])?;
            check_eax(a, code, 3)?;
            call(a, l.import(1), &[])?;
            check_eax(a, error, 4)?;
            exit(a, l.import(0))
        });
        // A PE file for the Alpha.
        let mut alpha = vec![0u8; 512];
        put(&mut alpha, 0, b"MZ");
        put(&mut alpha, 60, &64u32.to_le_bytes());
        put(&mut alpha, 64, b"PE\0\0\x84\x01");
        for core in CORES {
            let files = [
                ("T.EXE", program.clone()),
                ("A.TXT", b"x".to_vec()),
                ("A.ZZ1", b"x".to_vec()),
                ("A.CAB", b"x".to_vec()),
                ("A.ZZ3", b"x".to_vec()),
                ("A.BMP", b"x".to_vec()),
                ("BAD.EXE", alpha.clone()),
            ];
            let mut cpu = machine("shellerr", core, &files);
            run_to_exit(&mut cpu);
            assert_eq!(cpu.errorlevel, 0x1F, "{core:?}: {name} {mask:X}");
        }
    }
}

/// A help file opens in WinHelp: a fresh Windows 98 SE's registry has
/// `.hlp` as `hlpfile`, whose open command is
/// `C:\WINDOWS\winhlp32.exe %1`. The Sims' CD launcher ShellExecutes its
/// Technical Help, a `.hlp` file on the disc (#2822).
#[test]
fn a_help_file_opens_in_winhelp() {
    for (core, shown, errorlevel) in found_program("hlpfile", "HELP.HLP") {
        assert_eq!(errorlevel, 1, "{core:?}: {shown}");
        assert_eq!(shown, "C:\\WINDOWS\\winhlp32.exe", "{core:?}");
    }
}

/// With no taskbar, SHAppBarMessage answers 0: no bar hides at any edge
/// of the screen (ABM_GETAUTOHIDEBAR, as Myth II asks at its start), the
/// taskbar has no place (ABM_GETTASKBARPOS) and a window can't register
/// as a bar (ABM_NEW). SHELL32 on a Windows 95 without Explorer's
/// taskbar answers the same, and so does Wine's when no appbar window
/// is there. The other messages (ABM_REMOVE, ABM_QUERYPOS, ABM_SETPOS,
/// ABM_GETSTATE, ABM_ACTIVATE, ABM_SETAUTOHIDEBAR and
/// ABM_WINDOWPOSCHANGED) answer 0 too, and none writes the APPBARDATA:
/// Wine's appbar test checks that the window and the rectangle a
/// program gives stay as they were. Each call takes its two arguments
/// off the stack.
#[test]
fn no_application_bar_without_a_taskbar() {
    const ABM_NEW: i32 = 0;
    const ABM_GETTASKBARPOS: i32 = 5;
    const ABM_GETAUTOHIDEBAR: i32 = 7;
    const OTHERS: [i32; 7] = [1, 2, 3, 4, 6, 8, 9];
    const UNSET: i32 = 0xCCCC_CCCCu32 as i32;
    // An APPBARDATA: cbSize 36, then the window, message, edge, rectangle
    // and lParam. The window and the rectangle are a pattern no answer
    // writes.
    let mut data = vec![0u8; 0x40];
    put(&mut data, 0x00, &36u32.to_le_bytes());
    put(&mut data, 0x04, &[0xCC; 4]);
    put(&mut data, 0x10, &[0xCC; 16]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("SHELL32.dll", &["SHAppBarMessage"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.mov(esi, esp)?;
        for edge in 0..4 {
            a.mov(dword_ptr(l.at(0x0C) as u64), edge)?;
            call(a, l.import(1), &[ABM_GETAUTOHIDEBAR, l.at(0)])?;
            check_eax(a, 0, edge as u32)?;
        }
        call(a, l.import(1), &[ABM_GETTASKBARPOS, l.at(0)])?;
        check_eax(a, 0, 4)?;
        call(a, l.import(1), &[ABM_NEW, l.at(0)])?;
        check_eax(a, 0, 5)?;
        // Bit 6: the other messages' answers, what is left of the
        // window and the rectangle after the pattern, and the stack, all
        // 0.
        a.xor(edi, edi)?;
        for message in OTHERS {
            call(a, l.import(1), &[message, l.at(0)])?;
            a.or(edi, eax)?;
        }
        for offset in [0x04, 0x10, 0x14, 0x18, 0x1C] {
            a.mov(eax, dword_ptr(l.at(offset) as u64))?;
            a.xor(eax, UNSET)?;
            a.or(edi, eax)?;
        }
        a.mov(eax, esp)?;
        a.sub(eax, esi)?;
        a.or(eax, edi)?;
        check_eax(a, 0, 6)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("appbar", core, &[("T.EXE", code.clone())]);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}");
    }
}

#[test]
fn notepad_shows_a_readme_that_winexec_opens() {
    check_readme_viewer(
        "notepad",
        "notepad.exe",
        "notepad C:\\README.TXT",
        "Notepad",
        "Readme - Notepad",
        ("README.TXT", b"Hello\r\nthere"),
        "Hello\r\nthere",
    );
}

/// A file of `size` bytes as the probe in fixtures/probe-notepad-large-file
/// makes them: 31 bytes that start with "Hello", then lines of `line`
/// bytes with their CR LF, or one line for 0.
fn probe_file(size: usize, line: usize) -> Vec<u8> {
    let mut text = format!("{:31}", "Hello, plain text").into_bytes();
    text.extend(
        (0..size - 31).map(|n| match line.checked_sub(n % line.max(1)) {
            Some(2) => b'\r',
            Some(1) => b'\n',
            _ => b'a',
        }),
    );
    text
}

/// Notepad opens the largest file that it opens on Windows 98 SE, which
/// is smaller the more lines it has: of one line, of lines of 48 letters
/// and of empty lines (fixtures/probe-notepad-large-file).
#[test]
fn notepad_opens_the_largest_file_it_can() {
    let files = [(64_394, 0), (59_778, 50), (22_626, 2)].map(|(s, l)| probe_file(s, l));
    for text in &files {
        let shown = String::from_utf8(text[..255].to_vec()).unwrap();
        check_readme_viewer(
            "notepad_largest",
            "notepad.exe",
            "notepad C:\\README.TXT",
            "Notepad",
            "Readme - Notepad",
            ("README.TXT", text),
            &shown,
        );
    }
}

/// Notepad doesn't open a file of one byte more: it asks, and Yes opens
/// the file in WordPad and No doesn't, with Notepad ended after both, as
/// on Windows 98 SE (fixtures/probe-notepad-large-file). Panzer
/// Commander's setup gives it a readme in Rich Text of 1.4 MB, whose RTF
/// code it showed (#4401). WordPad gets the name of the file that Notepad
/// found, with `.TXT` added to one typed without it.
#[test]
fn notepad_offers_wordpad_for_a_file_that_is_too_large() {
    const WM_COMMAND: i32 = 0x111;
    const WM_CLOSE: i32 = 0x10;
    let program_for = |name: &str, title: &str, answer: i32| {
        let mut data = vec![0u8; 0x200];
        put(&mut data, 0x00, format!("notepad.exe {name}").as_bytes());
        put(&mut data, 0x20, b"#32770\0");
        put(&mut data, 0x30, b"Error\0");
        put(&mut data, 0x40, b"Notepad\0");
        put(&mut data, 0x60, b"WordPadClass\0");
        put(&mut data, 0x80, title.as_bytes());
        let imports: &[(&str, &[&str])] = &[
            ("KERNEL32.dll", &["ExitProcess", "WinExec", "Sleep"]),
            (
                "USER32.dll",
                &[
                    "FindWindowA",
                    "PostMessageA",
                    "IsWindowVisible",
                    "GetDlgItem",
                    "GetWindowTextA",
                ],
            ),
        ];
        program(imports, &data, |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[l.at(0), 1])?;
            check_eax(a, 33, 0)?;
            // The question, over Notepad's window, which doesn't show.
            find_in_time(a, l.import(2), l.import(3), l.at(0x20), l.at(0x30))?;
            check_nonzero(a, 1)?;
            call(a, l.import(3), &[l.at(0x40), 0])?;
            check_nonzero(a, 2)?;
            a.push(eax)?;
            a.call(l.import(5))?;
            check_eax(a, 0, 3)?;
            a.push(0)?;
            a.push(answer)?;
            a.push(WM_COMMAND)?;
            a.push(esi)?;
            a.call(l.import(4))?;
            find_in_time(a, l.import(2), l.import(3), l.at(0x60), l.at(0x80))?;
            check_nonzero(a, 4)?;
            // The text without its RTF code, in WordPad's edit control.
            a.push(15)?;
            a.push(esi)?;
            a.call(l.import(6))?;
            a.push(0x80)?;
            a.push(l.at(0x100))?;
            a.push(eax)?;
            a.call(l.import(7))?;
            a.mov(eax, dword_ptr(l.at(0x100)))?;
            check_eax(a, i32::from_le_bytes(*b"Hell"), 6)?;
            // Close WordPad so the machine returns to DOS.
            a.push(0)?;
            a.push(0)?;
            a.push(WM_CLOSE)?;
            a.push(esi)?;
            a.call(l.import(4))?;
            call(a, l.import(2), &[500])?;
            call(a, l.import(3), &[l.at(0x40), 0])?;
            check_eax(a, 0, 5)?;
            exit(a, l.import(0))
        })
    };
    let mut rtf = br"{\rtf1\ansi Hello\par there".to_vec();
    rtf.resize(64_394, b' ');
    rtf.push(b'}');
    let lines = probe_file(22_627, 2);
    let cases = [
        ("C:\\README.TXT", "Readme - WordPad", 6, 0x50, &rtf),
        ("C:\\README", "Readme - WordPad", 6, 0x50, &rtf),
        ("C:\\README.TXT", "Readme - WordPad", 7, 0, &rtf),
        ("C:\\README.TXT", "Readme - WordPad", 6, 0x50, &lines),
    ];
    for (name, title, answer, wordpad, text) in cases {
        let code = program_for(name, title, answer);
        for core in CORES {
            let files = [("T.EXE", code.clone()), ("README.TXT", text.clone())];
            let mut cpu = machine("notepad-large", core, &files);
            run_to_exit(&mut cpu);
            assert_eq!(cpu.errorlevel, 0x2F | wordpad, "{core:?}: {name}, {answer}");
        }
    }
}

/// Wait up to 3 seconds for a window of the class and title at `class`
/// and `title`: ESI and EAX are its handle, or 0.
fn find_in_time(
    a: &mut CodeAssembler,
    sleep: AsmMemoryOperand,
    find: AsmMemoryOperand,
    class: i32,
    title: i32,
) -> Result<(), IcedError> {
    let mut wait = a.create_label();
    let mut found = a.create_label();
    a.mov(edi, 300)?;
    a.set_label(&mut wait)?;
    call(a, sleep, &[10])?;
    call(a, find, &[class, title])?;
    a.mov(esi, eax)?;
    a.test(eax, eax)?;
    a.jne(found)?;
    a.dec(edi)?;
    a.jne(wait)?;
    a.set_label(&mut found)?;
    Ok(())
}

#[test]
fn write_shows_an_rtf_readme_with_a_wri_extension() {
    check_readme_viewer(
        "write",
        "write.exe",
        r#"write.exe "C:\Read Me.wri""#,
        "WordPadClass",
        "Read Me - WordPad",
        (
            "Read Me.wri",
            br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\f0 Hello\par there}",
        ),
        "Hello\r\nthere",
    );
}

fn check_readme_viewer(
    test: &str,
    executable: &str,
    command: &str,
    class: &str,
    title: &str,
    (file, contents): (&str, &[u8]),
    expected: &str,
) {
    const WM_CLOSE: i32 = 0x10;
    let mut data = vec![0u8; 0x400];
    let path = format!("C:\\WINDOWS\\{}", executable.to_ascii_uppercase());
    put(&mut data, 0x00, path.as_bytes());
    put(&mut data, 0x20, executable.as_bytes());
    put(&mut data, 0x30, command.as_bytes());
    put(&mut data, 0x60, class.as_bytes());
    put(&mut data, 0x80, title.as_bytes());
    // 0x100: the path SearchPathA finds; 0x300: the edit control's
    // text; 0x3F0: bytes written.
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "ExitProcess",
                "GetFileAttributesA",
                "SearchPathA",
                "WinExec",
                "GetStdHandle",
                "WriteFile",
            ],
        ),
        (
            "USER32.dll",
            &[
                "FindWindowA",
                "GetDlgItem",
                "GetWindowTextA",
                "PostMessageA",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        // A file in the Windows directory.
        call(a, l.import(1), &[l.at(0)])?;
        check_eax(a, 0x20, 0)?;
        call(a, l.import(2), &[0, l.at(0x20), 0, 0x104, l.at(0x100), 0])?;
        check_eax(a, path.len() as i32, 1)?;
        // WinExec returns after the viewer makes its window and waits.
        call(a, l.import(3), &[l.at(0x30), 1])?;
        check_eax(a, 33, 2)?;
        call(a, l.import(6), &[l.at(0x60), l.at(0x80)])?;
        a.mov(esi, eax)?;
        check_nonzero(a, 3)?;
        // The built-in viewers share the edit control and its id.
        a.push(15)?;
        a.push(esi)?;
        a.call(l.import(7))?;
        a.mov(edi, eax)?;
        check_nonzero(a, 4)?;
        a.push(0x100)?;
        a.push(l.at(0x300))?;
        a.push(edi)?;
        a.call(l.import(8))?;
        a.mov(ebp, eax)?;
        call(a, l.import(4), &[-11])?;
        a.push(0)?;
        a.push(l.at(0x3F0))?;
        a.push(ebp)?;
        a.push(l.at(0x300))?;
        a.push(eax)?;
        a.call(l.import(5))?;
        // Close the viewer so the machine returns to DOS.
        a.push(0)?;
        a.push(0)?;
        a.push(WM_CLOSE)?;
        a.push(esi)?;
        a.call(l.import(9))?;
        check_nonzero(a, 5)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), (file, contents.to_vec())];
        let mut cpu = machine(test, core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}");
        assert_eq!(printed(&cpu), expected, "{core:?}");
    }
}

/// A Windows 3.1 help file with one topic, titled `title`: the header,
/// the directory, |SYSTEM and |TOPIC, uncompressed.
fn help_file(title: &str) -> Vec<u8> {
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    // An internal file: the space it has, the space it uses, a flag.
    let internal = |content: &[u8]| {
        let mut v = Vec::new();
        le32(&mut v, content.len() as u32);
        le32(&mut v, content.len() as u32);
        v.push(0);
        v.extend_from_slice(content);
        v
    };
    // |SYSTEM: Windows 3.1's (minor 21), flags 0 for no compression.
    let mut system = Vec::new();
    for x in [0x036C, 21, 1, 0, 0, 0] {
        le16(&mut system, x);
    }
    // |TOPIC: a block header, then the topic's header record (type 2):
    // its sizes, no next record, its text after 0x21, no browse links.
    let text = [title.as_bytes(), b"\0"].concat();
    let mut record = Vec::new();
    le32(&mut record, 0x21 + text.len() as u32);
    le32(&mut record, text.len() as u32);
    le32(&mut record, 0);
    le32(&mut record, 0xFFFF_FFFF);
    le32(&mut record, 0x21);
    record.push(2);
    le32(&mut record, 0);
    le32(&mut record, 0xFFFF_FFFF);
    le32(&mut record, 0xFFFF_FFFF);
    record.extend_from_slice(&text);
    let mut topic = vec![0u8; 12];
    topic.extend_from_slice(&record);
    topic.resize(0x1000, 0);
    let files = [("|SYSTEM", internal(&system)), ("|TOPIC", internal(&topic))];
    // The file: a 16-byte header, the internal files, the directory.
    let mut out = vec![0u8; 16];
    let mut entries = Vec::new();
    for (name, file) in &files {
        entries.extend_from_slice(name.as_bytes());
        entries.push(0);
        le32(&mut entries, out.len() as u32);
        out.extend_from_slice(file);
    }
    // The directory, a B+ tree of one level: its header, then page 0
    // with the entries and no next page.
    let page_size = 0x400u16;
    let mut tree = vec![0u8; 38];
    tree[0..2].copy_from_slice(&0x293Bu16.to_le_bytes());
    tree[4..6].copy_from_slice(&page_size.to_le_bytes());
    tree[32..34].copy_from_slice(&1u16.to_le_bytes());
    let mut page = vec![0u8; 8];
    page[2..4].copy_from_slice(&(files.len() as u16).to_le_bytes());
    page[6..8].copy_from_slice(&0xFFFFu16.to_le_bytes());
    page.extend_from_slice(&entries);
    page.resize(page_size as usize, 0);
    tree.extend_from_slice(&page);
    let directory = out.len() as u32;
    out.extend_from_slice(&internal(&tree));
    out[0..4].copy_from_slice(&0x0003_5F3Fu32.to_le_bytes());
    out[4..8].copy_from_slice(&directory.to_le_bytes());
    out
}

/// C:\WINDOWS\WINHELP.EXE, as a shortcut or the DOS prompt runs it with
/// a help file: the file opens in the help viewer, and closing the
/// viewer ends the program. With a file that isn't a help file it ends
/// at once, no viewer opened. WINHLP32.EXE is there too.
#[test]
fn winhelp_opens_the_help_file_its_command_line_names() {
    const WM_CLOSE: i32 = 0x10;
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\WINDOWS\\WINHLP32.EXE\0");
    put(&mut data, 0x20, b"winhelp C:\\T.EXE\0");
    put(&mut data, 0x40, b"winhelp C:\\T.HLP\0");
    put(&mut data, 0x60, b"MS_WINHELP\0");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetFileAttributesA", "WinExec"],
        ),
        ("USER32.dll", &["FindWindowA", "PostMessageA"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        check_eax(a, 0x20, 0)?;
        // Not a help file: WINHELP ends, with no window.
        call(a, l.import(2), &[l.at(0x20), 1])?;
        check_eax(a, 33, 1)?;
        call(a, l.import(3), &[l.at(0x60), 0])?;
        check_eax(a, 0, 2)?;
        // The help file: the viewer's window, until it is closed.
        call(a, l.import(2), &[l.at(0x40), 1])?;
        check_eax(a, 33, 3)?;
        call(a, l.import(3), &[l.at(0x60), 0])?;
        a.mov(esi, eax)?;
        check_nonzero(a, 4)?;
        a.push(0)?;
        a.push(0)?;
        a.push(WM_CLOSE)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("T.HLP", help_file("Test"))];
        let mut cpu = machine("winhelp", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x1F, "{core:?}: {}", printed(&cpu));
    }
}

/// WinHelpA's viewer comes up a while after the call, in front of a
/// window its caller raised and activated after the call. Interstate
/// '76's setup (InstallShield 3) does that on its System Requirements
/// page: WinHelpA, one more pass of its message loop, then
/// SetWindowPos(HWND_TOP) and SetForegroundWindow on its own dialog.
/// On Windows 98 SE the help window still opens over the dialog and is
/// the active one, as WINHLP32, another program, has to start before it
/// shows it. The program does the same, takes its messages for a
/// second, and checks that the viewer's window is the foreground window
/// and the top one.
#[test]
fn winhelp_shows_its_window_over_a_caller_that_raises_itself() {
    const WS_OVERLAPPEDWINDOW_VISIBLE: i32 = 0x10CF_0000;
    const HELP_CONTENTS: i32 = 3;
    const SWP_NOSIZE_NOMOVE: i32 = 3;
    const PM_REMOVE: i32 = 1;
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\T.HLP\0");
    put(&mut data, 0x20, b"MS_WINHELP\0");
    put(&mut data, 0x40, b"STATIC\0");
    // The MSG is at 0x60.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "Sleep"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "WinHelpA",
                "SetWindowPos",
                "SetForegroundWindow",
                "PeekMessageA",
                "DispatchMessageA",
                "FindWindowA",
                "GetForegroundWindow",
                "GetTopWindow",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        // Take the messages waiting, dispatching each.
        let drain = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let mut top = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut top)?;
            call(a, l.import(6), &[l.at(0x60), 0, 0, 0, PM_REMOVE])?;
            a.test(eax, eax)?;
            a.je(done)?;
            call(a, l.import(7), &[l.at(0x60)])?;
            a.jmp(top)?;
            a.set_label(&mut done)?;
            a.nop()
        };
        a.xor(ebx, ebx)?;
        let style = WS_OVERLAPPEDWINDOW_VISIBLE;
        let window = [0, l.at(0x40), 0, style, 0, 0, 200, 100, 0, 0, 0, 0];
        call(a, l.import(2), &window)?;
        a.mov(esi, eax)?;
        check_nonzero(a, 0)?;
        for arg in [0, HELP_CONTENTS, l.at(0x00)] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(l.import(3))?;
        check_nonzero(a, 1)?;
        // One pass of the message loop, as the setup makes before it
        // raises its dialog.
        drain(a)?;
        // The caller raises and activates its window again.
        for arg in [SWP_NOSIZE_NOMOVE, 0, 0, 0, 0, 0] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(l.import(4))?;
        a.push(esi)?;
        a.call(l.import(5))?;
        // Then it takes its messages for a second.
        let mut wait = a.create_label();
        a.mov(edi, 100)?;
        a.set_label(&mut wait)?;
        a.nop()?;
        drain(a)?;
        call(a, l.import(1), &[10])?;
        a.dec(edi)?;
        a.jnz(wait)?;
        call(a, l.import(8), &[l.at(0x20), 0])?;
        a.mov(edi, eax)?;
        check_nonzero(a, 2)?;
        let mut not_foreground = a.create_label();
        a.call(l.import(9))?;
        a.cmp(eax, edi)?;
        a.jne(not_foreground)?;
        a.or(ebx, 1 << 3)?;
        a.set_label(&mut not_foreground)?;
        let mut not_top = a.create_label();
        call(a, l.import(10), &[0])?;
        a.cmp(eax, edi)?;
        a.jne(not_top)?;
        a.or(ebx, 1 << 4)?;
        a.set_label(&mut not_top)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("T.HLP", help_file("Test"))];
        let mut cpu = machine("winhelp_over_caller", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x1F, "{core:?}: {}", printed(&cpu));
    }
}

/// WinHelpA's viewer comes up although its caller never stops painting.
/// Hard Truck: Road to Victory's menu invalidates its window all the
/// time, so a WM_PAINT always waits in its queue. On Windows the viewer
/// is WINHLP32, another program, which shows its window whatever the
/// caller does. The program invalidates its window before each
/// PeekMessageA for about a second, and checks that every one gave a
/// message and that the viewer's window shows.
#[test]
fn winhelp_shows_its_window_while_the_caller_keeps_painting() {
    const WS_OVERLAPPEDWINDOW_VISIBLE: i32 = 0x10CF_0000;
    const HELP_CONTENTS: i32 = 3;
    const PM_REMOVE: i32 = 1;
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\T.HLP\0");
    put(&mut data, 0x20, b"MS_WINHELP\0");
    put(&mut data, 0x40, b"STATIC\0");
    // The MSG is at 0x60.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "Sleep"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "WinHelpA",
                "InvalidateRect",
                "PeekMessageA",
                "DispatchMessageA",
                "FindWindowA",
                "IsWindowVisible",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let style = WS_OVERLAPPEDWINDOW_VISIBLE;
        let window = [0, l.at(0x40), 0, style, 0, 0, 200, 100, 0, 0, 0, 0];
        call(a, l.import(2), &window)?;
        a.mov(esi, eax)?;
        check_nonzero(a, 0)?;
        for arg in [0, HELP_CONTENTS, l.at(0x00)] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(l.import(3))?;
        check_nonzero(a, 1)?;
        let mut next = a.create_label();
        let mut empty = a.create_label();
        let mut end = a.create_label();
        a.mov(edi, 200)?;
        a.set_label(&mut next)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        call(a, l.import(5), &[l.at(0x60), 0, 0, 0, PM_REMOVE])?;
        a.test(eax, eax)?;
        a.je(empty)?;
        call(a, l.import(6), &[l.at(0x60)])?;
        call(a, l.import(1), &[5])?;
        a.dec(edi)?;
        a.jnz(next)?;
        a.or(ebx, 1 << 2)?;
        a.jmp(end)?;
        a.set_label(&mut empty)?;
        a.nop()?;
        a.set_label(&mut end)?;
        call(a, l.import(7), &[l.at(0x20), 0])?;
        a.push(eax)?;
        a.call(l.import(8))?;
        check_nonzero(a, 3)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("T.HLP", help_file("Test"))];
        let mut cpu = machine("winhelp_painting_caller", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xF, "{core:?}: {}", printed(&cpu));
    }
}

/// A key pressed in the help viewer isn't an accelerator of the program
/// that opened it (#5262). BreakThru!'s message loop gives every message
/// to TranslateAccelerator, and its table has Alt+F4, so that closed the
/// game and not its help. On Windows the viewer is another program, whose
/// keys never come to the loop. The program gives the function a key for
/// the viewer's window, one for the topic in it and one for its own.
#[test]
fn keys_for_the_help_viewer_are_no_accelerators() {
    const WS_OVERLAPPEDWINDOW_VISIBLE: i32 = 0x10CF_0000;
    const HELP_CONTENTS: i32 = 3;
    const PM_REMOVE: i32 = 1;
    const GW_CHILD: i32 = 5;
    const VK_F5: i32 = 0x74;
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\T.HLP\0");
    put(&mut data, 0x20, b"MS_WINHELP\0");
    put(&mut data, 0x40, b"STATIC\0");
    // An ACCEL: FVIRTKEY, F5, command 7. The MSG is at 0x60.
    put(&mut data, 0x50, &[1, 0, VK_F5 as u8, 0, 7, 0]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "Sleep"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "WinHelpA",
                "PeekMessageA",
                "DispatchMessageA",
                "FindWindowA",
                "GetWindow",
                "CreateAcceleratorTableA",
                "TranslateAcceleratorA",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        const WM_KEYDOWN: i32 = 0x100;
        // TranslateAccelerator of F5 for the window in eax: esi is the
        // program's window, ebp the table.
        let translate = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(0x60)), eax)?;
            a.mov(dword_ptr(l.at(0x64)), WM_KEYDOWN)?;
            a.mov(dword_ptr(l.at(0x68)), VK_F5)?;
            a.push(l.at(0x60))?;
            a.push(ebp)?;
            a.push(esi)?;
            a.call(l.import(9))?;
            a.xor(eax, 1)
        };
        a.xor(ebx, ebx)?;
        let style = WS_OVERLAPPEDWINDOW_VISIBLE;
        let window = [0, l.at(0x40), 0, style, 0, 0, 200, 100, 0, 0, 0, 0];
        call(a, l.import(2), &window)?;
        a.mov(esi, eax)?;
        call(a, l.import(8), &[l.at(0x50), 1])?;
        a.mov(ebp, eax)?;
        check_nonzero(a, 0)?;
        for arg in [0, HELP_CONTENTS, l.at(0x00)] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(l.import(3))?;
        // Take the messages for a second: the viewer opens meanwhile.
        let mut wait = a.create_label();
        let mut none = a.create_label();
        a.mov(edi, 100)?;
        a.set_label(&mut wait)?;
        call(a, l.import(4), &[l.at(0x60), 0, 0, 0, PM_REMOVE])?;
        a.test(eax, eax)?;
        a.je(none)?;
        call(a, l.import(5), &[l.at(0x60)])?;
        a.set_label(&mut none)?;
        call(a, l.import(1), &[10])?;
        a.dec(edi)?;
        a.jnz(wait)?;
        call(a, l.import(6), &[l.at(0x20), 0])?;
        a.mov(edi, eax)?;
        check_nonzero(a, 1)?;
        a.mov(eax, edi)?;
        translate(a)?;
        check_nonzero(a, 2)?;
        a.push(GW_CHILD)?;
        a.push(edi)?;
        a.call(l.import(7))?;
        a.mov(edi, eax)?;
        check_nonzero(a, 3)?;
        a.mov(eax, edi)?;
        translate(a)?;
        check_nonzero(a, 4)?;
        a.mov(eax, esi)?;
        translate(a)?;
        a.xor(eax, 1)?;
        check_nonzero(a, 5)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("T.HLP", help_file("Test"))];
        let mut cpu = machine("winhelp_accelerators", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {}", printed(&cpu));
    }
}

/// A program in DirectDraw's exclusive full-screen mode opens its help
/// file, as Outpost 2's Online Manual and F1 do (#3220). On Windows 98
/// SE the viewer is WINHLP32, another program: the game's window gets
/// WM_ACTIVATEAPP when the viewer's window takes the activation, and
/// DirectDraw gives the screen back to the desktop and minimizes the
/// game's window, so the viewer shows
/// (`fixtures/probe-ddraw-deactivate`). The program makes a visible
/// popup window, a full-screen popup that it owns and a popup that the
/// second owns, as Outpost 2 does, takes exclusive mode on the first,
/// sets 640x480 at 16 bits, calls WinHelpA and takes its messages for a
/// second: the viewer's window is the foreground one, the program's is
/// minimized, and the owned popups are hidden, as Windows hides the
/// windows a window owns, and those they own, as it is minimized. Then
/// it closes the viewer, restores its window with ShowWindow(SW_RESTORE)
/// and takes its messages again, as a player who clicks the game's
/// button: the window isn't minimized any more, and the owned popups are
/// visible again.
#[test]
fn a_help_window_takes_the_screen_from_exclusive_mode() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000u32 as i32;
    const HELP_CONTENTS: i32 = 3;
    const PM_REMOVE: i32 = 1;
    const WM_CLOSE: i32 = 0x10;
    const SW_RESTORE: i32 = 9;
    const DDSCL_EXCLUSIVE_FULLSCREEN: i32 = 0x11;
    const SET_COOPERATIVE_LEVEL: i32 = 20;
    const SET_DISPLAY_MODE: i32 = 21;
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\T.HLP\0");
    put(&mut data, 0x20, b"MS_WINHELP\0");
    put(&mut data, 0x40, b"STATIC\0");
    // The MSG is at 0x60, the IDirectDraw pointer at 0x80.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "Sleep"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "WinHelpA",
                "PeekMessageA",
                "DispatchMessageA",
                "FindWindowA",
                "GetForegroundWindow",
                "IsIconic",
                "PostMessageA",
                "ShowWindow",
                "IsWindowVisible",
            ],
        ),
        ("DDRAW.dll", &["DirectDrawCreate"]),
    ];
    let code = program(imports, &data, |a, l| {
        // A second of taking the messages and dispatching each.
        let pump = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let mut wait = a.create_label();
            let mut done = a.create_label();
            a.mov(edi, 100)?;
            a.set_label(&mut wait)?;
            call(a, l.import(4), &[l.at(0x60), 0, 0, 0, PM_REMOVE])?;
            a.test(eax, eax)?;
            a.je(done)?;
            call(a, l.import(5), &[l.at(0x60)])?;
            a.jmp(wait)?;
            a.set_label(&mut done)?;
            call(a, l.import(1), &[10])?;
            a.dec(edi)?;
            a.jnz(wait)
        };
        a.xor(ebx, ebx)?;
        let window = [0, l.at(0x40), 0, WS_POPUP_VISIBLE, 0, 0, 640, 480, 0, 0, 0, 0];
        call(a, l.import(2), &window)?;
        a.mov(esi, eax)?;
        check_nonzero(a, 0)?;
        // The owned popup, then the popup it owns, kept on the stack.
        for owner_at_esp in [false, true] {
            for arg in [0, 0, 0] {
                a.push(arg)?;
            }
            if owner_at_esp {
                // The pushes above moved the first popup's handle down.
                a.push(dword_ptr(esp + 12))?;
            } else {
                a.push(esi)?;
            }
            for arg in [480, 640, 0, 0, WS_POPUP_VISIBLE, 0, l.at(0x40), 0] {
                a.push(arg)?;
            }
            a.call(l.import(2))?;
            a.push(eax)?;
        }
        // Bit 6 or 7 is cleared when an owned popup is visible, or not,
        // when it shouldn't be.
        let owned_visible = |a: &mut CodeAssembler, expect: bool, bit: u32| {
            for at in [0, 4] {
                let mut ok = a.create_label();
                a.mov(eax, dword_ptr(esp + at))?;
                a.push(eax)?;
                a.call(l.import(11))?;
                a.test(eax, eax)?;
                if expect {
                    a.jnz(ok)?;
                } else {
                    a.jz(ok)?;
                }
                a.and(ebx, !(1i32 << bit))?;
                a.set_label(&mut ok)?;
                a.nop()?;
            }
            Ok::<(), IcedError>(())
        };
        call(a, l.import(12), &[0, l.at(0x80), 0])?;
        check_eax(a, 0, 1)?;
        a.push(DDSCL_EXCLUSIVE_FULLSCREEN)?;
        a.push(esi)?;
        call_method(a, l.at(0x80), SET_COOPERATIVE_LEVEL, &[])?;
        check_eax(a, 0, 2)?;
        call_method(a, l.at(0x80), SET_DISPLAY_MODE, &[640, 480, 16])?;
        check_eax(a, 0, 3)?;
        for arg in [0, HELP_CONTENTS, l.at(0x00)] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(l.import(3))?;
        check_nonzero(a, 4)?;
        pump(a)?;
        call(a, l.import(6), &[l.at(0x20), 0])?;
        a.mov(ebp, eax)?;
        let mut not_foreground = a.create_label();
        a.call(l.import(7))?;
        a.test(eax, eax)?;
        a.je(not_foreground)?;
        a.cmp(eax, ebp)?;
        a.jne(not_foreground)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut not_foreground)?;
        a.push(esi)?;
        a.call(l.import(8))?;
        check_nonzero(a, 6)?;
        owned_visible(a, false, 6)?;
        // The viewer closed, the window restored.
        for arg in [0, 0, WM_CLOSE] {
            a.push(arg)?;
        }
        a.push(ebp)?;
        a.call(l.import(9))?;
        pump(a)?;
        a.push(SW_RESTORE)?;
        a.push(esi)?;
        a.call(l.import(10))?;
        pump(a)?;
        a.push(esi)?;
        a.call(l.import(8))?;
        check_eax(a, 0, 7)?;
        owned_visible(a, true, 7)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("T.HLP", help_file("Test"))];
        let mut cpu = machine("winhelp_exclusive", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// ShellExecuteA of a DOS program with a working folder (lpDirectory,
/// which is what a shell link's working folder becomes): Windows 98
/// starts the program in that folder. The built-in Windows starts the
/// DOS program once ShellExecuteA has returned, when ShellExecuteA has
/// changed back to its caller's folder, so the folder has to go with
/// the program. The second case is a PIF with no working folder of its
/// own, as the ones Z (1996)'s setup makes, which names its program
/// without a folder or an extension: it starts in the link's folder.
/// The program writes MARK.TXT in its current folder with its command
/// tail (`win16::dos_folder_marker`).
#[test]
fn shellexecute_starts_a_dos_program_in_its_working_folder() {
    let cases: [(&str, &str, &str, &str, &str); 2] = [
        ("dos_folder", "C:\\SUB\\MARK.COM", "X", "C:\\SUB", " X"),
        ("pif_folder", "C:\\GAME\\Z.PIF", "", "C:\\GAME", " /E"),
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("SHELL32.dll", &["ShellExecuteA"]),
    ];
    for (test, file, parameters, directory, tail) in cases {
        // The file at 0, the parameters at 0x40, the folder at 0x80.
        let mut data = vec![0u8; 0xC0];
        put(&mut data, 0x00, file.as_bytes());
        put(&mut data, 0x40, parameters.as_bytes());
        put(&mut data, 0x80, directory.as_bytes());
        let code = program(imports, &data, |a, l| {
            a.xor(ebx, ebx)?;
            let parameters_at = if parameters.is_empty() { 0 } else { l.at(0x40) };
            let args = [0, 0, l.at(0), parameters_at, l.at(0x80), 1];
            call(a, l.import(1), &args)?;
            let mut skip = a.create_label();
            a.cmp(eax, 32)?;
            a.jbe(skip)?;
            a.or(ebx, 1)?;
            a.set_label(&mut skip)?;
            exit(a, l.import(0))
        });
        let folder = &directory[3..];
        for core in CORES {
            let base = scratch(test, &[("T.EXE", code.clone())]);
            let dir = base.join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("MARK.COM"), win16::dos_folder_marker()).unwrap();
            fs::write(dir.join("Z.PIF"), win16::pif("MARK", "", "", "/E")).unwrap();
            let mut cpu = Cpu::new(base.clone());
            cpu.core = core;
            cpu.bus.win32.enabled = true;
            cpu.host_console = Some(HostConsole::default());
            cpu.load_shell();
            assert!(cpu.load_executable("T.EXE", None));
            run_to_exit(&mut cpu);
            assert_eq!(cpu.errorlevel, 1, "{test} {core:?}: {}", printed(&cpu));
            let written = fs::read(dir.join("MARK.TXT")).ok();
            let tail = Some(tail.as_bytes());
            assert_eq!(written.as_deref(), tail, "{test} {core:?}");
            assert!(!base.join("MARK.TXT").exists(), "{test} {core:?}");
        }
    }
}

/// Push the dword at `at`.
fn push_at(a: &mut CodeAssembler, at: i32) -> Result<(), IcedError> {
    a.push(dword_ptr(at as u64))
}

/// Call method `index` of the interface whose pointer is at `at`, after
/// its arguments are pushed.
fn call_pushed(a: &mut CodeAssembler, at: i32, index: i32) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(at as u64))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * index))
}

/// The shell's namespace from SHGetDesktopFolder, walked as Diablo's
/// installer walks it to fill its tree of folders: the desktop's first
/// folder is My Computer, which CompareIDs finds the same as
/// CSIDL_DRIVES's list, with the attributes of a folder above the file
/// system's; bound to, My Computer has drive C:, whose name for parsing
/// is "C:\"; C: has the folder SUB, a folder of the file system, and
/// ParseDisplayName names the same folder. A bit each in the exit code.
#[test]
fn the_desktop_folder_leads_through_my_computer_to_the_disk() {
    const SHCONTF_FOLDERS: i32 = 0x20;
    const SHGDN_FORPARSING: i32 = 0x8000;
    const CSIDL_DRIVES: i32 = 0x11;
    const ATTRS: i32 = 0xF000_0000u32 as i32;
    // IShellFolder's methods.
    const ENUM_OBJECTS: i32 = 4;
    const BIND_TO_OBJECT: i32 = 5;
    const COMPARE_IDS: i32 = 7;
    const GET_ATTRIBUTES_OF: i32 = 9;
    const GET_DISPLAY_NAME_OF: i32 = 11;
    const PARSE_DISPLAY_NAME: i32 = 3;
    // IEnumIDList::Next.
    const NEXT: i32 = 3;
    // 0x00 the desktop, 0x04 an enumerator, 0x08 an item, 0x0C the
    // count fetched, 0x10 CSIDL_DRIVES's list, 0x14 My Computer, 0x18
    // a drive's item, 0x1C drive C:, 0x20 attributes, 0x24 a list
    // parsed, 0x30 IID_IShellFolder, 0x40 a STRRET, 0x150 "C:\SUB".
    let mut data = vec![0u8; 0x180];
    let mut iid = 0x0002_14E6u32.to_le_bytes().to_vec();
    iid.extend([0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    put(&mut data, 0x30, &iid);
    put(&mut data, 0x150, &wide("C:\\SUB"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "SHELL32.dll",
            &["SHGetDesktopFolder", "SHGetSpecialFolderLocation"],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        // The first folder of `folder` into `item`.
        let first = |a: &mut CodeAssembler, folder: u32, item: u32| -> Result<(), IcedError> {
            call_method(
                a,
                l.at(folder),
                ENUM_OBJECTS,
                &[0, SHCONTF_FOLDERS, l.at(4)],
            )?;
            call_method(a, l.at(4), NEXT, &[1, l.at(item), l.at(0xC)])
        };
        // The attributes of the item at `item` of `folder` in EAX.
        let attributes = |a: &mut CodeAssembler, folder: u32, item: u32| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(0x20) as u64), ATTRS)?;
            call_method(
                a,
                l.at(folder),
                GET_ATTRIBUTES_OF,
                &[1, l.at(item), l.at(0x20)],
            )?;
            a.mov(eax, dword_ptr(l.at(0x20) as u64))
        };
        // Bind `folder`'s item at `item` into `out`.
        let bind =
            |a: &mut CodeAssembler, folder: u32, item: u32, out: u32| -> Result<(), IcedError> {
                a.push(l.at(out))?;
                a.push(l.at(0x30))?;
                a.push(0)?;
                push_at(a, l.at(item))?;
                call_pushed(a, l.at(folder), BIND_TO_OBJECT)
            };
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        first(a, 0, 8)?;
        check_eax(a, 0, 0)?;
        call(a, l.import(2), &[0, CSIDL_DRIVES, l.at(0x10)])?;
        push_at(a, l.at(0x10))?;
        push_at(a, l.at(8))?;
        a.push(0)?;
        call_pushed(a, l.at(0), COMPARE_IDS)?;
        check_eax(a, 0, 1)?;
        attributes(a, 0, 8)?;
        check_eax(a, 0xB000_0000u32 as i32, 2)?;
        bind(a, 0, 8, 0x14)?;
        // My Computer's first drive, C:.
        first(a, 0x14, 0x18)?;
        a.push(l.at(0x40))?;
        a.push(SHGDN_FORPARSING)?;
        push_at(a, l.at(0x18))?;
        call_pushed(a, l.at(0x14), GET_DISPLAY_NAME_OF)?;
        // A STRRET_CSTR of "C:\".
        a.mov(eax, dword_ptr(l.at(0x40) as u64))?;
        a.xor(eax, 2)?;
        a.mov(ecx, dword_ptr(l.at(0x44) as u64))?;
        a.xor(ecx, 0x005C_3A43)?;
        a.or(eax, ecx)?;
        check_eax(a, 0, 3)?;
        bind(a, 0x14, 0x18, 0x1C)?;
        // C:'s first folder, SUB.
        first(a, 0x1C, 8)?;
        attributes(a, 0x1C, 8)?;
        a.and(eax, 0x7000_0000)?;
        check_eax(a, 0x7000_0000, 4)?;
        // "C:\SUB" from the desktop, the same as the drive's and the
        // item's lists.
        let args = [0, 0, l.at(0x150), 0, l.at(0x24), 0];
        call_method(a, l.at(0), PARSE_DISPLAY_NAME, &args)?;
        check_eax(a, 0, 5)?;
        a.push(l.at(0x40))?;
        a.push(SHGDN_FORPARSING)?;
        push_at(a, l.at(0x24))?;
        call_pushed(a, l.at(0), GET_DISPLAY_NAME_OF)?;
        // "C:\SUB": "SUB" and its 0 from the string's fourth byte.
        a.mov(eax, dword_ptr(l.at(0x47) as u64))?;
        check_eax(a, 0x0042_5553, 6)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("desktop_folder", core, &[("T.EXE", code.clone())]);
        fs::create_dir_all(scratch_path("desktop_folder").join("SUB")).unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {}", printed(&cpu));
    }
}

/// A 1-bit icon image of `size` by `size`, as an RT_ICON resource has
/// it: its BITMAPINFOHEADER (the height doubled for the AND mask), two
/// colors, and the XOR and AND bits.
fn icon_image(size: u32) -> Vec<u8> {
    let mut b = Vec::new();
    for v in [40, size, size * 2] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&[1, 0, 1, 0]);
    b.extend_from_slice(&[0; 24]);
    b.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
    let stride = (size as usize).div_ceil(32) * 4;
    b.resize(b.len() + 2 * stride * size as usize, 0);
    b
}

/// An icon group's directory (GRPICONDIR) naming the images `images`:
/// each one's size and number.
fn icon_group(images: &[(u8, u16, usize)]) -> Vec<u8> {
    let mut b = vec![0, 0, 1, 0, images.len() as u8, 0];
    for &(size, id, len) in images {
        b.extend_from_slice(&[size, size, 2, 0, 1, 0, 1, 0]);
        b.extend_from_slice(&(len as u32).to_le_bytes());
        b.extend_from_slice(&id.to_le_bytes());
    }
    b
}

/// ExtractIconExA counts a program's icon groups with index -1, and
/// makes the large and small icons of each one it is asked for, from
/// the group's 32 by 32 and 16 by 16 images; a negative index names a
/// group by its number, and one icon asked for in both arrays counts
/// two. ExtractIconA gives the large icon, and 1 for a file that isn't a
/// program or an icon file, of which ExtractIconExA makes none and
/// ExtractIconA counts none. A file that isn't there has no icons.
#[test]
fn extracticonex_makes_a_programs_icons() {
    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    let (big, small) = (icon_image(32), icon_image(16));
    let resources = [
        (RT_ICON, 1, big.clone()),
        (RT_ICON, 2, small.clone()),
        (RT_ICON, 3, big.clone()),
        (
            RT_GROUP_ICON,
            7,
            icon_group(&[(32, 1, big.len()), (16, 2, small.len())]),
        ),
        (RT_GROUP_ICON, 9, icon_group(&[(32, 3, big.len())])),
    ];
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"C:\\T.EXE\0");
    put(&mut data, 0x10, b"C:\\A.TXT\0");
    put(&mut data, 0x20, b"C:\\NONE.EXE\0");
    // 0x40: two large icons, 0x48: two small ones, 0x50: one more large
    // icon and one more small one, 0x60: an ICONINFO, 0x80: a BITMAP.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("SHELL32.dll", &["ExtractIconExA", "ExtractIconA"]),
        ("USER32.dll", &["GetIconInfo"]),
        ("GDI32.dll", &["GetObjectA"]),
    ];
    let code = program_with_resources(imports, &data, &resources, |a, l| {
        let (file, text, none) = (l.at(0), l.at(0x10), l.at(0x20));
        let (large, small, more) = (l.at(0x40), l.at(0x48), l.at(0x50));
        let (info, bitmap) = (l.at(0x60), l.at(0x80));
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[file, -1, 0, 0, 0])?;
        check_eax(a, 2, 0)?;
        call(a, l.import(1), &[file, 0, large, small, 2])?;
        check_eax(a, 2, 1)?;
        // Bit 2: all four icons were made.
        let mut skip = a.create_label();
        for at in [large, large + 4, small, small + 4] {
            a.cmp(dword_ptr(at as u64), 0)?;
            a.je(skip)?;
        }
        a.or(ebx, 1 << 2)?;
        a.set_label(&mut skip)?;
        a.nop()?;
        // Bit 3: group 9, by its number, and one icon asked for in both
        // arrays, which counts both handles.
        let mut skip = a.create_label();
        call(a, l.import(1), &[file, -9, more, 0, 1])?;
        a.cmp(eax, 1)?;
        a.jne(skip)?;
        a.cmp(dword_ptr(more as u64), 0)?;
        a.je(skip)?;
        call(a, l.import(1), &[file, 1, more, more + 4, 1])?;
        a.cmp(eax, 2)?;
        a.jne(skip)?;
        a.or(ebx, 1 << 3)?;
        a.set_label(&mut skip)?;
        a.nop()?;
        call(a, l.import(2), &[0, file, 1])?;
        check_nonzero(a, 4)?;
        // Bit 5: a text file.
        let mut skip = a.create_label();
        call(a, l.import(2), &[0, text, 0])?;
        a.cmp(eax, 1)?;
        a.jne(skip)?;
        call(a, l.import(1), &[text, 0, more, 0, 1])?;
        a.test(eax, eax)?;
        a.jne(skip)?;
        call(a, l.import(2), &[0, text, -1])?;
        a.test(eax, eax)?;
        a.jne(skip)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut skip)?;
        a.nop()?;
        call(a, l.import(1), &[none, -1, 0, 0, 0])?;
        check_eax(a, 0, 6)?;
        // Bit 7: the large icon is 32 pixels wide, the small one 16, as
        // their masks are.
        let mut skip = a.create_label();
        for (at, width) in [(large, 32), (small, 16)] {
            a.push(info)?;
            a.push(dword_ptr(at as u64))?;
            a.call(l.import(3))?;
            a.test(eax, eax)?;
            a.je(skip)?;
            // GetObjectA(mask, 24, bitmap): the mask is ICONINFO's
            // fourth field.
            a.push(bitmap)?;
            a.push(24)?;
            a.push(dword_ptr((info + 12) as u64))?;
            a.call(l.import(4))?;
            a.cmp(dword_ptr((bitmap + 4) as u64), width)?;
            a.jne(skip)?;
        }
        a.or(ebx, 1 << 7)?;
        a.set_label(&mut skip)?;
        a.nop()?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let files = [("T.EXE", code.clone()), ("A.TXT", b"text".to_vec())];
        let mut cpu = machine("extract_icon", core, &files);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// SHGetValueA gives a REG_EXPAND_SZ value expanded, as REG_SZ, and
/// ExpandEnvironmentStringsA writes the pieces that fit into a buffer
/// too small for the whole expansion. Flying Heroes' patch 1.10 imports
/// SHGetValueA, and didn't start without it. The results are Windows 98
/// SE's (`fixtures/probe-shgetvalue`): "%WINDIR%\x" gives
/// "C:\WINDOWS\x" and 13 in 64 bytes; in 12 bytes, "C:\WINDOWS" and 11,
/// still with ERROR_SUCCESS, over the rest of the string as it was;
/// and ExpandEnvironmentStringsA in 12 bytes writes "C:\WINDOWS" with
/// its zero and returns 13. A REG_SZ "abc" in 16 bytes gets a zero
/// after its own, outside the size of 4, and the default value of a
/// key that has none is an empty string, with that zero too.
/// "%WINDIR%" in 9 bytes, where only a cut "C:\WINDOWS" fits, gives ""
/// and 1, the zero over the string's "%". RegQueryValueExA gives that
/// default value as an empty REG_SZ too, without the second zero, and
/// RegCloseKey of a handle that isn't one gives ERROR_BADKEY. Read
/// into 0 bytes, the default value gives ERROR_SUCCESS and the size 1,
/// and nothing is written.
#[test]
fn sh_get_value_expands_a_value_into_the_room_it_has() {
    const HKEY_CURRENT_USER: i32 = 0x8000_0001u32 as i32;
    const REG_SZ: i32 = 1;
    const REG_EXPAND_SZ: i32 = 2;
    const STD_OUTPUT_HANDLE: i32 = -11;
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "ExitProcess",
                "ExpandEnvironmentStringsA",
                "GetStdHandle",
                "WriteFile",
            ],
        ),
        (
            "ADVAPI32.dll",
            &[
                "RegCloseKey",
                "RegCreateKeyA",
                "RegQueryValueExA",
                "RegSetValueExA",
            ],
        ),
        ("SHLWAPI.dll", &["SHGetValueA"]),
    ];
    // The data: the subkey, the values' names and their strings, then
    // what each call gives, which the program writes to standard output.
    const SUB: u32 = 0x00;
    const NAME: u32 = 0x20;
    const SZ_NAME: u32 = 0x24;
    const SZ_TEXT: u32 = 0x28;
    const RAW: u32 = 0x30;
    const KEY: u32 = 0x40;
    const WRITTEN: u32 = 0x44;
    const WIN_NAME: u32 = 0x2C;
    const WIN_TEXT: u32 = 0x48;
    const OUT: u32 = 0x60;
    // Each SHGetValueA call: result, type, size and buffer.
    const WIDE: u32 = OUT; // 64 bytes of room
    const NARROW: u32 = OUT + 0x60; // 12 bytes of room
    const EXPAND: u32 = OUT + 0x90; // ExpandEnvironmentStringsA's
    const SZ: u32 = OUT + 0xA0; // the REG_SZ value, 16 bytes of room
    const DEFAULT: u32 = OUT + 0xC0; // the default value, 16 bytes
    const WIN: u32 = OUT + 0xE0; // "%WINDIR%", 9 bytes of room
    const QUERY: u32 = OUT + 0x100; // RegQueryValueExA's default value
    const CLOSE: u32 = OUT + 0x120; // RegCloseKey of a handle that isn't one
    const NO_ROOM: u32 = OUT + 0x130; // the default value, 0 bytes of room
    const LEN: u32 = 0x150;
    let mut data = vec![b'x'; (OUT + LEN) as usize];
    put(&mut data, SUB as usize, b"Software\\SHGVTest\0");
    put(&mut data, NAME as usize, b"e\0");
    put(&mut data, SZ_NAME as usize, b"s\0");
    put(&mut data, SZ_TEXT as usize, b"abc\0");
    put(&mut data, RAW as usize, b"%WINDIR%\\x\0");
    put(&mut data, WIN_NAME as usize, b"w\0");
    put(&mut data, WIN_TEXT as usize, b"%WINDIR%\0");
    put(&mut data, (WIDE + 8) as usize, &64u32.to_le_bytes());
    put(&mut data, (NARROW + 8) as usize, &12u32.to_le_bytes());
    put(&mut data, (SZ + 8) as usize, &16u32.to_le_bytes());
    put(&mut data, (DEFAULT + 8) as usize, &16u32.to_le_bytes());
    put(&mut data, (WIN + 8) as usize, &9u32.to_le_bytes());
    put(&mut data, (QUERY + 8) as usize, &16u32.to_le_bytes());
    put(&mut data, (NO_ROOM + 8) as usize, &0u32.to_le_bytes());
    let code = program(imports, &data, |a, l| {
        call(a, l.import(5), &[HKEY_CURRENT_USER, l.at(SUB), l.at(KEY)])?;
        let values = [
            (NAME, REG_EXPAND_SZ, RAW, 11),
            (SZ_NAME, REG_SZ, SZ_TEXT, 4),
            (WIN_NAME, REG_EXPAND_SZ, WIN_TEXT, 9),
        ];
        for (name, kind, text, len) in values {
            a.push(len)?;
            a.push(l.at(text))?;
            a.push(kind)?;
            a.push(0)?;
            a.push(l.at(name))?;
            a.push(dword_ptr(l.at(KEY) as u64))?;
            a.call(l.import(7))?;
        }
        let gets = [
            (WIDE, l.at(NAME)),
            (NARROW, l.at(NAME)),
            (SZ, l.at(SZ_NAME)),
            (DEFAULT, 0),
            (WIN, l.at(WIN_NAME)),
            (NO_ROOM, 0),
        ];
        for (at, name) in gets {
            let args = [
                HKEY_CURRENT_USER,
                l.at(SUB),
                name,
                l.at(at + 4),
                l.at(at + 12),
                l.at(at + 8),
            ];
            call(a, l.import(8), &args)?;
            a.mov(dword_ptr(l.at(at) as u64), eax)?;
        }
        a.push(l.at(QUERY + 8))?;
        a.push(l.at(QUERY + 12))?;
        a.push(l.at(QUERY + 4))?;
        a.push(0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(KEY) as u64))?;
        a.call(l.import(6))?;
        a.mov(dword_ptr(l.at(QUERY) as u64), eax)?;
        call(a, l.import(4), &[0x1234])?;
        a.mov(dword_ptr(l.at(CLOSE) as u64), eax)?;
        call(a, l.import(1), &[l.at(RAW), l.at(EXPAND + 4), 12])?;
        a.mov(dword_ptr(l.at(EXPAND) as u64), eax)?;
        call(a, l.import(2), &[STD_OUTPUT_HANDLE])?;
        a.push(0)?;
        a.push(l.at(WRITTEN))?;
        a.push(LEN as i32)?;
        a.push(l.at(OUT))?;
        a.push(eax)?;
        a.call(l.import(3))?;
        a.xor(ebx, ebx)?;
        exit(a, l.import(0))
    });
    // Result, type, size and the first bytes of the buffer.
    let call_at = |out: &[u8], at: u32, bytes: usize| {
        let at = (at - OUT) as usize;
        let word = |i: usize| u32::from_le_bytes(out[at + i..at + i + 4].try_into().unwrap());
        (
            word(0),
            word(4),
            word(8),
            out[at + 12..at + 12 + bytes].to_vec(),
        )
    };
    for core in CORES {
        let mut cpu = machine("sh_get_value", core, &[("T.EXE", code.clone())]);
        // SHLWAPI is a DLL of Windows 98, and these are its results.
        cpu.bus.win32.version = rust_dos::config::WindowsVersion::Win98Se;
        run_to_exit(&mut cpu);
        let out = cpu.host_console.as_ref().unwrap().stdout.clone();
        assert_eq!(out.len(), LEN as usize, "{core:?}: {}", printed(&cpu));
        assert_eq!(
            call_at(&out, WIDE, 14),
            (0, 1, 13, b"C:\\WINDOWS\\x\0x".to_vec()),
            "{core:?}: 64 bytes"
        );
        assert_eq!(
            call_at(&out, NARROW, 12),
            (0, 1, 11, b"C:\\WINDOWS\0x".to_vec()),
            "{core:?}: 12 bytes"
        );
        assert_eq!(
            call_at(&out, SZ, 6),
            (0, 1, 4, b"abc\0\0x".to_vec()),
            "{core:?}: REG_SZ"
        );
        assert_eq!(
            call_at(&out, DEFAULT, 3),
            (0, 1, 1, b"\0\0x".to_vec()),
            "{core:?}: no default value"
        );
        assert_eq!(
            call_at(&out, WIN, 11),
            (0, 1, 1, b"\0WINDIR%\0xx".to_vec()),
            "{core:?}: %WINDIR% in 9 bytes"
        );
        assert_eq!(
            call_at(&out, QUERY, 2),
            (0, 1, 1, b"\0x".to_vec()),
            "{core:?}: RegQueryValueExA of no default value"
        );
        assert_eq!(
            call_at(&out, NO_ROOM, 2),
            (0, 1, 1, b"xx".to_vec()),
            "{core:?}: no default value in 0 bytes"
        );
        let at = (CLOSE - OUT) as usize;
        assert_eq!(&out[at..at + 4], &1010u32.to_le_bytes(), "{core:?}");
        let at = (EXPAND - OUT) as usize;
        assert_eq!(&out[at..at + 4], &13u32.to_le_bytes(), "{core:?}");
        assert_eq!(&out[at + 4..at + 16], b"C:\\WINDOWS\0x", "{core:?}");
    }
}
