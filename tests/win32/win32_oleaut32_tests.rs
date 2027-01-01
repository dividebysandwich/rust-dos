//! OLEAUT32's functions that the Visual Basic 5 runtime looks up by
//! name when it starts: all of them are there, and the number parsing
//! its Val() does through VarParseNumFromStr and VarNumFromParseNum
//! gives the number. Each runs on the interpreter and on the dynamic
//! recompiler. The programs are PE files made with rust-dos-pe's
//! builder, their code assembled with iced. A program's exit code is 0,
//! or the number of the first check that failed.

use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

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

    /// The dword at byte `offset` of the data.
    fn var(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + offset) as u64)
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
    let mut b = Builder::exe(BASE);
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

/// Run `program` as C:\T.EXE on `core` with the built-in Windows, until
/// it ends: its exit code, and what it printed.
fn run(test: &str, core: CoreMode, program: &[u8]) -> (u8, String) {
    let base = PathBuf::from("target/test_win32_oleaut32").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.core = core;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    // The year of the date probe, for its texts without one.
    let now = chrono::NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
    cpu.bus.cmos.set_now(now.and_hms_opt(12, 0, 0).unwrap());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..20_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(&cpu);
            return (cpu.errorlevel, printed(&cpu));
        }
    }
    panic!("the program didn't end: {:?}", printed(&cpu));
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

/// Check `n` (from 1): unless EAX is `value`, EBX becomes `n` if no
/// check failed before.
fn expect_eax(a: &mut CodeAssembler, value: i32, n: i32) -> Result<(), IcedError> {
    let mut ok = a.create_label();
    a.cmp(eax, value)?;
    a.je(ok)?;
    a.test(ebx, ebx)?;
    a.jne(ok)?;
    a.mov(ebx, n)?;
    a.set_label(&mut ok)?;
    a.nop()
}

/// Check `n`: the dword `at` is `value`.
fn expect_var(
    a: &mut CodeAssembler,
    at: AsmMemoryOperand,
    value: i32,
    n: i32,
) -> Result<(), IcedError> {
    a.mov(eax, at)?;
    expect_eax(a, value, n)
}

/// End the program with EBX as its exit code.
fn exit(a: &mut CodeAssembler, slot: AsmMemoryOperand) -> Result<(), IcedError> {
    a.push(ebx)?;
    a.call(slot)?;
    a.int3()
}

/// The functions the Visual Basic 5 runtime (MSVBVM50.DLL) looks up in
/// OLEAUT32 at its start, in its order. It stops at the first that
/// isn't there, and later calls VarParseNumFromStr's pointer for Val()
/// without looking at it.
const VB5_LOOKUPS: [&str; 15] = [
    "DispCallFunc",
    "LoadTypeLibEx",
    "UnRegisterTypeLib",
    "CreateTypeLib2",
    "VarDateFromUdate",
    "VarUdateFromDate",
    "GetAltMonthNames",
    "VarNumFromParseNum",
    "VarParseNumFromStr",
    "VarDecFromR4",
    "VarDecFromR8",
    "VarDecFromDate",
    "VarDecFromI4",
    "VarDecFromCy",
    "VarR4FromDec",
];

/// GetProcAddress finds each of the names on OLEAUT32, as on Windows 98
/// SE, whose OLEAUT32.DLL exports them all.
#[test]
fn get_proc_address_finds_what_the_vb5_runtime_looks_up() {
    // 0x00: "OLEAUT32.DLL", then the names, 0x20 bytes each.
    let mut data = vec![0u8; 0x20 + 0x20 * VB5_LOOKUPS.len()];
    put(&mut data, 0, b"OLEAUT32.DLL\0");
    for (i, name) in VB5_LOOKUPS.iter().enumerate() {
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        put(&mut data, 0x20 + 0x20 * i, &bytes);
    }
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.dll",
        &["ExitProcess", "LoadLibraryA", "GetProcAddress"],
    )];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        a.mov(esi, eax)?;
        for i in 0..VB5_LOOKUPS.len() {
            a.push(l.at(0x20 + 0x20 * i as u32))?;
            a.push(esi)?;
            a.call(l.import(2))?;
            // Fails when EAX is 0.
            let mut ok = a.create_label();
            a.test(eax, eax)?;
            a.jne(ok)?;
            a.test(ebx, ebx)?;
            a.jne(ok)?;
            a.mov(ebx, i as i32 + 1)?;
            a.set_label(&mut ok)?;
            a.nop()?;
        }
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("lookups", core, &code);
        let missing = (code as usize).checked_sub(1).map(|i| VB5_LOOKUPS[i]);
        assert_eq!(code, 0, "{core:?}: {missing:?} is missing: {text}");
    }
}

/// Check `n`: the 16-bit word `at` is `value`.
fn expect_word(
    a: &mut CodeAssembler,
    at: AsmMemoryOperand,
    value: i32,
    n: i32,
) -> Result<(), IcedError> {
    a.movzx(eax, at)?;
    expect_eax(a, value, n)
}

/// The two dwords of the double `f`, low first.
fn halves(f: f64) -> (i32, i32) {
    let b = f.to_bits();
    (b as u32 as i32, (b >> 32) as u32 as i32)
}

/// SysReAllocStringLen without a text keeps the string's own, as Windows 98
/// SE does (fixtures/probe-bstr-realloc, "Len, NULL, 4" and "Len, NULL,
/// 12"). It gave a string of zeros: the Visual Basic 5 runtime shortens an
/// environment variable's value so, and the setup of UnrealEdFix4 then
/// asked for the free space of a drive without a letter (#4356).
/// SysReAllocString leaves no string ("String, NULL").
#[test]
fn a_string_reallocated_without_a_text_keeps_its_own() {
    // 0x00: "ABCDEFGH", 0x20: the BSTR.
    let mut data = vec![0u8; 0x24];
    put(&mut data, 0, &wide("ABCDEFGH"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "SysAllocString",
                "SysReAllocStringLen",
                "SysStringLen",
                "SysReAllocString",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0)])?;
        a.mov(l.var(0x20), eax)?;
        // Shorter, then longer than it was.
        for (n, len) in [(1, 4), (10, 12)] {
            call(a, l.import(2), &[l.at(0x20), 0, len])?;
            expect_eax(a, 1, n)?;
            a.push(l.var(0x20))?;
            a.call(l.import(3))?;
            expect_eax(a, len, n + 1)?;
            a.mov(esi, l.var(0x20))?;
            a.mov(eax, dword_ptr(esi))?;
            expect_eax(a, 0x0042_0041, n + 2)?;
            a.mov(eax, dword_ptr(esi + 4))?;
            expect_eax(a, 0x0044_0043, n + 3)?;
            expect_word(a, word_ptr(esi + 2 * len), 0, n + 4)?;
        }
        call(a, l.import(4), &[l.at(0x20), 0])?;
        expect_eax(a, 1, 20)?;
        a.mov(eax, l.var(0x20))?;
        expect_eax(a, 0, 21)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("realloc", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// VarDateFromStr, and VariantChangeTypeEx from a text to a date, give what
/// Windows 98 SE gives for the probe's texts, and VarDateFromStr takes the
/// locales that both have. The rows of Japanese, which that Windows didn't
/// have, are left out. The function was missing: the setup of UnrealEdFix4
/// stopped at it (#4356).
#[test]
fn dates_read_from_texts_match_windows_98_se() {
    let results = include_str!("../../fixtures/probe-oleaut32-date/results-win98se-86box.txt");
    let rows: Vec<&str> = results
        .lines()
        .filter(|l| l.starts_with("date ") || l.starts_with("var "))
        .collect();
    let hex = |s: &str| u64::from_str_radix(s, 16).unwrap();
    // 0x00: the date, 0x10 and 0x20: VARIANTs, 0x40: the texts, 0x80 each.
    let mut data = vec![0u8; 0x40];
    let mut checks = Vec::new();
    let (mut at, mut lcid) = (0, 0);
    for row in rows {
        let fields: Vec<&str> = row.split_ascii_whitespace().collect();
        let date = fields[0] == "date";
        if date {
            let text = row.split_once(" <").unwrap().1.strip_suffix('>').unwrap();
            at = data.len() as u32;
            data.resize(data.len() + 0x80, 0);
            put(&mut data, at as usize, &wide(text));
            lcid = hex(fields[2]) as i32;
        }
        if lcid == 0x411 {
            continue;
        }
        let (flags, hr, bits) = if date {
            (hex(fields[3]) as i32, hex(fields[4]) as i32, hex(fields[5]))
        } else {
            (0, hex(fields[3]) as i32, hex(fields[4]))
        };
        checks.push((row, date, at, lcid, flags, hr, bits));
    }
    assert_eq!(checks.len(), 162);
    // "5/6/1996" in the locales Windows had, but Hindi (0439h), which
    // rust-dos doesn't have, and in 1234h, which isn't one.
    let at = data.len() as u32;
    data.extend(wide("5/6/1996"));
    for row in results.lines().filter(|l| l.starts_with("locale ")) {
        let fields: Vec<&str> = row.split_ascii_whitespace().collect();
        let (lcid, hr) = (hex(fields[1]) as i32, hex(fields[2]) as i32);
        if lcid != 0x1234 && (row.ends_with("installed 0") || lcid == 0x439) {
            continue;
        }
        let bits = match hr {
            0 => fields[3].parse::<f64>().unwrap().to_bits(),
            _ => 0x2222_2222_1111_1111,
        };
        checks.push((row, true, at, lcid, 0, hr, bits));
    }
    assert_eq!(checks.len(), 181);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &["VarDateFromStr", "SysAllocString", "VariantChangeTypeEx"],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (n, &(_, date, at, lcid, flags, hr, bits)) in checks.iter().enumerate() {
            let n = n as i32 + 1;
            let to = if date {
                a.mov(l.var(0), 0x1111_1111)?;
                a.mov(l.var(4), 0x2222_2222)?;
                call(a, l.import(1), &[l.at(at), lcid, flags, l.at(0)])?;
                0
            } else {
                for offset in (0x10..0x30).step_by(4) {
                    a.mov(l.var(offset), 0)?;
                }
                a.mov(l.var(0x10), 8)?; // VT_BSTR
                call(a, l.import(2), &[l.at(at)])?;
                a.mov(l.var(0x18), eax)?;
                call(a, l.import(3), &[l.at(0x20), l.at(0x10), lcid, 0, 7])?;
                0x28
            };
            expect_eax(a, hr, n)?;
            expect_var(a, l.var(to), bits as u32 as i32, n)?;
            expect_var(a, l.var(to + 4), (bits >> 32) as i32, n)?;
        }
        exit(a, l.import(0))
    });
    for core in CORES {
        let (exit, text) = run("dates", core, &code);
        let row = checks.get(usize::from(exit).wrapping_sub(1)).map(|c| c.0);
        assert_eq!(exit, 0, "{core:?}: {row:?} differs: {text}");
    }
}

/// Val() of the Visual Basic 5 runtime: VarParseNumFromStr with the
/// NUMPARSE it fills (30 digits of room, dwInFlags 954h) and
/// LOCALE_NOUSEROVERRIDE as the flags, then VarNumFromParseNum with
/// VT_I2, VT_I4, VT_R8, VT_CY and VT_DECIMAL allowed, or VT_I4 alone for
/// a hexadecimal number.
#[test]
fn val_parses_numbers_as_the_vb5_runtime_asks() {
    // 0x00: "12.5", 0x10: "&HFF", 0x20: the NUMPARSE, 0x40: the digits,
    // 0x60: the VARIANT.
    let mut data = vec![0u8; 0x80];
    put(&mut data, 0, &wide("12.5"));
    put(&mut data, 0x10, &wide("&HFF"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &["VarParseNumFromStr", "VarNumFromParseNum"],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, value: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, value, n),
                None => expect_eax(a, value, n),
            }
        };
        for (text, bits, vt, lo, hi) in [(0, 0x406C, 5, 0, 0x4029_0000), (0x10, 8, 3, 0xFF, 0)] {
            a.mov(l.var(0x20), 30)?;
            a.mov(l.var(0x24), 0x954)?;
            call(
                a,
                l.import(1),
                &[
                    l.at(text),
                    0x409,
                    0x8000_0000_u32 as i32,
                    l.at(0x20),
                    l.at(0x40),
                ],
            )?;
            check(a, None, 0)?;
            if text == 0 {
                // Three digits, a decimal point, 4 characters, 10^-1.
                check(a, Some(l.var(0x20)), 3)?;
                check(a, Some(l.var(0x28)), 0x100)?;
                check(a, Some(l.var(0x2C)), 4)?;
                check(a, Some(l.var(0x30)), 0)?;
                check(a, Some(l.var(0x34)), -1)?;
                a.mov(eax, l.var(0x40))?;
                a.and(eax, 0xFF_FFFF)?;
                check(a, None, 0x05_0201)?;
            } else {
                // Two hexadecimal digits.
                check(a, Some(l.var(0x20)), 2)?;
                check(a, Some(l.var(0x28)), 0x40)?;
                check(a, Some(l.var(0x30)), 4)?;
                a.movzx(eax, word_ptr((l.data + 0x40) as u64))?;
                check(a, None, 0x0F0F)?;
            }
            call(a, l.import(2), &[l.at(0x20), l.at(0x40), bits, l.at(0x60)])?;
            check(a, None, 0)?;
            a.movzx(eax, word_ptr((l.data + 0x60) as u64))?;
            check(a, None, vt)?;
            check(a, Some(l.var(0x68)), lo)?;
            check(a, Some(l.var(0x6C)), hi)?;
        }
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("val", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// DispCallFunc calls the program's functions, stdcall and cdecl, and a
/// method through an object's vtable, with the arguments its VARIANTs
/// hold, and puts what they return in the result: EAX for VT_I4, the
/// FPU's top for VT_R8.
#[test]
fn disp_call_func_calls_the_programs_functions() {
    // 0x00, 0x10, 0x20: the arguments' VARIANTs; 0x30: their VARTYPEs;
    // 0x40: pointers to them; 0x50: the result; 0x60: an object whose
    // vtable starts 8 bytes before its method 2 at 0x68, its field at
    // 0x64; 0x74 and 0x78: the functions' addresses.
    let mut data = vec![0u8; 0x80];
    // VT_I4 7, VT_I2 8, VT_UI1 9.
    put(&mut data, 0, &[3, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0]);
    put(&mut data, 0x10, &[2, 0, 0, 0, 0, 0, 0, 0, 8, 0]);
    put(&mut data, 0x20, &[17, 0, 0, 0, 0, 0, 0, 0, 9]);
    put(&mut data, 0x30, &[3, 0, 2, 0, 17, 0]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLEAUT32.dll", &["DispCallFunc"]),
    ];
    let code = program(imports, &data, |a, l| {
        // Each function is skipped by a call over it, whose return
        // address is the function's: 32-bit code can't take a label's
        // address with LEA. They go to 0x74 (add), 0x78 (twice) and
        // 0x68 (method).
        let mut over = a.create_label();
        a.call(over)?;
        // LONG __stdcall add(LONG a, SHORT b, BYTE c): a*100 + b*10 + c.
        a.mov(eax, dword_ptr(esp + 4))?;
        a.imul_3(eax, eax, 100)?;
        a.movsx(ecx, word_ptr(esp + 8))?;
        a.imul_3(ecx, ecx, 10)?;
        a.add(eax, ecx)?;
        a.movzx(ecx, byte_ptr(esp + 12))?;
        a.add(eax, ecx)?;
        a.ret_1(12)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(l.var(0x74), eax)?;
        let mut over = a.create_label();
        a.call(over)?;
        // double __cdecl twice(double): its argument doubled.
        a.fld(qword_ptr(esp + 4))?;
        a.fadd_2(st0, st0)?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(l.var(0x78), eax)?;
        let mut over = a.create_label();
        a.call(over)?;
        // LONG __stdcall method(this, LONG a): the object's field + a.
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax + 4))?;
        a.add(eax, dword_ptr(esp + 8))?;
        a.ret_1(8)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(l.var(0x68), eax)?;

        a.xor(ebx, ebx)?;
        for i in 0..3 {
            a.mov(l.var(0x40 + 4 * i), l.at(0x10 * i))?;
        }
        // add(7, 8, 9), stdcall (CC_STDCALL 4), VT_I4.
        a.mov(eax, l.var(0x74))?;
        a.push(l.at(0x50))?;
        a.push(l.at(0x40))?;
        a.push(l.at(0x30))?;
        a.push(3)?;
        a.push(3)?;
        a.push(4)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(l.import(1))?;
        expect_eax(a, 0, 1)?;
        expect_word(a, word_ptr((l.data + 0x50) as u64), 3, 2)?;
        expect_var(a, l.var(0x58), 789, 3)?;
        // twice(1.5), cdecl (CC_CDECL 1), VT_R8: 3.0.
        let (lo, hi) = halves(1.5);
        a.mov(l.var(0), 5)?;
        a.mov(l.var(8), lo)?;
        a.mov(l.var(12), hi)?;
        a.mov(word_ptr((l.data + 0x30) as u64), 5)?;
        a.mov(eax, l.var(0x78))?;
        a.push(l.at(0x50))?;
        a.push(l.at(0x40))?;
        a.push(l.at(0x30))?;
        a.push(1)?;
        a.push(5)?;
        a.push(1)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(l.import(1))?;
        expect_eax(a, 0, 4)?;
        expect_word(a, word_ptr((l.data + 0x50) as u64), 5, 5)?;
        let (lo, hi) = halves(3.0);
        expect_var(a, l.var(0x58), lo, 6)?;
        expect_var(a, l.var(0x5C), hi, 7)?;
        // method 2 of the object at 0x60, with VT_I4 5: 1000 + 5.
        a.mov(l.var(0), 3)?;
        a.mov(l.var(8), 5)?;
        a.mov(word_ptr((l.data + 0x30) as u64), 3)?;
        a.mov(l.var(0x60), l.at(0x68 - 8))?;
        a.mov(l.var(0x64), 1000)?;
        call(
            a,
            l.import(1),
            &[l.at(0x60), 8, 4, 3, 1, l.at(0x30), l.at(0x40), l.at(0x50)],
        )?;
        expect_eax(a, 0, 8)?;
        expect_var(a, l.var(0x58), 1005, 9)?;
        // A convention it doesn't make: E_INVALIDARG.
        call(a, l.import(1), &[0, 0, 2, 3, 0, 0, 0, l.at(0x50)])?;
        expect_eax(a, 0x8007_0057_u32 as i32, 10)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("dispcall", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// The UDATE, DECIMAL and month name functions take their arguments as
/// Windows does: a DATE and a double as two dwords on the stack, a
/// single as one.
#[test]
fn udate_decimal_and_month_name_functions() {
    // 0x00: a UDATE, 0x20: a DATE, 0x30: a DECIMAL, 0x40: a single,
    // 0x50: the table of month names.
    let data = vec![0u8; 0x60];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "VarUdateFromDate",
                "VarDateFromUdate",
                "VarDecFromR8",
                "VarR4FromDec",
                "VarDecFromI4",
                "GetAltMonthNames",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        // 1 January 2000, 12:00: a Saturday, day 1 of the year.
        let (lo, hi) = halves(36526.5);
        call(a, l.import(1), &[lo, hi, 0, l.at(0)])?;
        expect_eax(a, 0, 1)?;
        expect_word(a, word_ptr(l.data as u64), 2000, 2)?;
        expect_word(a, word_ptr((l.data + 4) as u64), 6, 3)?;
        expect_word(a, word_ptr((l.data + 8) as u64), 12, 4)?;
        expect_word(a, word_ptr((l.data + 16) as u64), 1, 5)?;
        call(a, l.import(2), &[l.at(0), 0, l.at(0x20)])?;
        expect_eax(a, 0, 6)?;
        expect_var(a, l.var(0x20), lo, 7)?;
        expect_var(a, l.var(0x24), hi, 8)?;
        // 1.5: 15, scale 1.
        let (lo, hi) = halves(1.5);
        call(a, l.import(3), &[lo, hi, l.at(0x30)])?;
        expect_eax(a, 0, 9)?;
        expect_var(a, l.var(0x30), 0x0001_0000, 10)?;
        expect_var(a, l.var(0x38), 15, 11)?;
        call(a, l.import(4), &[l.at(0x30), l.at(0x40)])?;
        expect_eax(a, 0, 12)?;
        expect_var(a, l.var(0x40), 1.5f32.to_bits() as i32, 13)?;
        // -1: 1, negative.
        call(a, l.import(5), &[-1, l.at(0x30)])?;
        expect_eax(a, 0, 14)?;
        expect_var(a, l.var(0x30), 0x8000_0000_u32 as i32, 15)?;
        expect_var(a, l.var(0x38), 1, 16)?;
        // English (United States) has no other names; Polish has.
        a.mov(l.var(0x50), 1)?;
        call(a, l.import(6), &[0x409, l.at(0x50)])?;
        expect_eax(a, 0, 17)?;
        expect_var(a, l.var(0x50), 0, 18)?;
        call(a, l.import(6), &[0x415, l.at(0x50)])?;
        expect_eax(a, 0, 19)?;
        a.mov(eax, l.var(0x50))?;
        a.mov(eax, dword_ptr(eax))?;
        a.movzx(eax, word_ptr(eax))?;
        expect_eax(a, 's' as i32, 20)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("udate", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// The 16 bytes of a GUID.
fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Vec<u8> {
    let mut bytes = d1.to_le_bytes().to_vec();
    bytes.extend(d2.to_le_bytes());
    bytes.extend(d3.to_le_bytes());
    bytes.extend(d4);
    bytes
}

/// Call method `index` of the object whose pointer is the dword `at`,
/// with `args` after the object, pushed last first.
fn method(
    a: &mut CodeAssembler,
    at: AsmMemoryOperand,
    index: i32,
    args: &[i32],
) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.mov(ecx, at)?;
    a.push(ecx)?;
    a.mov(eax, dword_ptr(ecx))?;
    a.call(dword_ptr(eax + 4 * index))
}

/// CoCreateInstance makes OLE's standard picture and font (StdPicture
/// and StdFont) in the in-process server context, as Windows 98 SE's
/// OLEAUT32 does (fixtures/probe-std-objects): a picture of no type yet
/// (PICTYPE_UNINITIALIZED, -1) and an 8.25 point font; with
/// CLSCTX_INPROC_HANDLER alone, REGDB_E_CLASSNOTREG. OleLoadFromStream
/// makes a picture from what Visual Basic's runtime keeps in a form, the
/// CLSID and then a BMP file after an "lt" header: a bitmap 2 by 1
/// pixels, 53 by 26 HIMETRIC units at 96 DPI, with the stream after it.
/// CoGetClassObject gives the font's class object, and OLEAUT32's
/// DllGetClassObject the picture's.
#[test]
fn co_create_instance_makes_the_standard_picture_and_font() {
    const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154_u32 as i32;
    let ole = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    // 0x00: CLSID_StdPicture, 0x10: CLSID_StdFont, 0x20: IID_IPicture,
    // 0x30: IID_IFont, 0x40: IID_IClassFactory, 0x50: the object, 0x54:
    // the stream, 0x58: a value, 0x60: the new position, 0x80: the
    // stream's data.
    let mut data = vec![0u8; 0x100];
    let std = [0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51];
    let picture = guid(0x0BE3_5204, 0x8F91, 0x11CE, std);
    put(&mut data, 0, &picture);
    put(&mut data, 0x10, &guid(0x0BE3_5203, 0x8F91, 0x11CE, std));
    let ab = [0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB];
    put(&mut data, 0x20, &guid(0x7BF8_0980, 0xBF32, 0x101A, ab));
    let ba = [0x8B, 0xBA, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB];
    put(&mut data, 0x30, &guid(0xBEF6_E002, 0xA874, 0x101A, ba));
    put(&mut data, 0x40, &guid(1, 0, 0, ole));
    // A BMP file of 2 by 1 pixels at 24 bits, a red and a green.
    let mut bmp = b"BM".to_vec();
    bmp.extend(62u32.to_le_bytes());
    bmp.extend([0, 0, 0, 0]);
    bmp.extend(54u32.to_le_bytes());
    for v in [40u32, 2, 1] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend([1, 0, 24, 0]);
    for v in [0u32, 8, 0, 0, 0, 0] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend([0, 0, 0xFF, 0, 0xFF, 0, 0, 0]);
    let mut stream = picture.clone();
    stream.extend(b"lt\0\0");
    stream.extend((bmp.len() as u32).to_le_bytes());
    stream.extend(&bmp);
    let stream_len = stream.len() as i32;
    put(&mut data, 0x80, &stream);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CoCreateInstance",
                "CreateStreamOnHGlobal",
                "OleLoadFromStream",
                "CoGetClassObject",
            ],
        ),
        ("OLEAUT32.dll", &["DllGetClassObject"]),
    ];
    let code = program(imports, &data, |a, l| {
        // IUnknown's Release; IPicture's get_Type and get_Width; IFont's
        // get_Size; IStream's Write and Seek.
        const RELEASE: i32 = 2;
        const GET_TYPE: i32 = 5;
        const GET_WIDTH: i32 = 6;
        const GET_SIZE: i32 = 5;
        const WRITE: i32 = 4;
        const SEEK: i32 = 5;
        let (object, value) = (l.var(0x50), l.var(0x58));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        call(a, l.import(1), &[0])?;
        check(a, None, 0)?;
        // A new picture, of no type yet.
        call(a, l.import(2), &[l.at(0), 0, 1, l.at(0x20), l.at(0x50)])?;
        check(a, None, 0)?;
        a.mov(value, 0)?;
        method(a, object, GET_TYPE, &[l.at(0x58)])?;
        check(a, None, 0)?;
        check(a, Some(value), 0xFFFF)?;
        method(a, object, RELEASE, &[])?;
        // Not as an in-process handler.
        call(a, l.import(2), &[l.at(0), 0, 2, l.at(0x20), l.at(0x50)])?;
        check(a, None, REGDB_E_CLASSNOTREG)?;
        check(a, Some(object), 0)?;
        // A new font, of 8.25 points.
        call(a, l.import(2), &[l.at(0x10), 0, 1, l.at(0x30), l.at(0x50)])?;
        check(a, None, 0)?;
        a.mov(value, 0)?;
        method(a, object, GET_SIZE, &[l.at(0x58)])?;
        check(a, None, 0)?;
        check(a, Some(value), 82500)?;
        method(a, object, RELEASE, &[])?;
        // A picture loaded from a stream.
        call(a, l.import(3), &[0, 1, l.at(0x54)])?;
        check(a, None, 0)?;
        method(a, l.var(0x54), WRITE, &[l.at(0x80), stream_len, 0])?;
        check(a, None, 0)?;
        method(a, l.var(0x54), SEEK, &[0, 0, 0, 0])?;
        check(a, None, 0)?;
        a.push(l.at(0x50))?;
        a.push(l.at(0x20))?;
        a.push(l.var(0x54))?;
        a.call(l.import(4))?;
        check(a, None, 0)?;
        a.mov(value, 0)?;
        method(a, object, GET_TYPE, &[l.at(0x58)])?;
        check(a, Some(value), 1)?;
        method(a, object, GET_WIDTH, &[l.at(0x58)])?;
        check(a, Some(value), 53)?;
        method(a, object, RELEASE, &[])?;
        method(a, l.var(0x54), SEEK, &[0, 0, 1, l.at(0x60)])?;
        check(a, Some(l.var(0x60)), stream_len)?;
        method(a, l.var(0x54), RELEASE, &[])?;
        // The font's class object.
        call(a, l.import(5), &[l.at(0x10), 1, 0, l.at(0x40), l.at(0x50)])?;
        check(a, None, 0)?;
        method(a, object, RELEASE, &[])?;
        // The picture's, from OLEAUT32's DllGetClassObject.
        a.mov(object, 0)?;
        call(a, l.import(6), &[l.at(0), l.at(0x40), l.at(0x50)])?;
        check(a, None, 0)?;
        method(a, object, RELEASE, &[])?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("std_objects", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// OleLoadPicture fails a BMP file of RLE8 codes whose biSizeImage is
/// 0 with CTL_E_INVALIDPICTURE and gives no picture, as Windows 98 SE's
/// OLEAUT32 does, though LoadImage's LR_LOADFROMFILE loads such a file
/// (fixtures/probe-rle-size-zero).
#[test]
fn ole_load_picture_fails_rle8_codes_of_no_size() {
    // 0x00: IID_IPicture, 0x50: the object, 0x54: the stream, 0x80: the
    // stream's data.
    let mut data = vec![0u8; 0x100];
    let ab = [0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB];
    put(&mut data, 0, &guid(0x7BF8_0980, 0xBF32, 0x101A, ab));
    // A BMP file of 4 by 2 pixels in RLE8 codes, black and white.
    let codes = [2, 1, 2, 0, 0, 0, 4, 1, 0, 1];
    let mut bmp = b"BM".to_vec();
    bmp.extend((62 + codes.len() as u32).to_le_bytes());
    bmp.extend([0, 0, 0, 0]);
    bmp.extend(62u32.to_le_bytes());
    for v in [40u32, 4, 2, 1 | 8 << 16, 1, 0, 0, 0, 2, 0] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend([0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0]);
    bmp.extend(codes);
    let bmp_len = bmp.len() as i32;
    put(&mut data, 0x80, &bmp);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["CreateStreamOnHGlobal"]),
        ("OLEAUT32.dll", &["OleLoadPicture"]),
    ];
    let code = program(imports, &data, |a, l| {
        // IUnknown's Release; IStream's Write and Seek.
        const RELEASE: i32 = 2;
        const WRITE: i32 = 4;
        const SEEK: i32 = 5;
        let (object, stream) = (l.var(0x50), l.var(0x54));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        call(a, l.import(1), &[0, 1, l.at(0x54)])?;
        check(a, None, 0)?;
        method(a, stream, WRITE, &[l.at(0x80), bmp_len, 0])?;
        check(a, None, 0)?;
        method(a, stream, SEEK, &[0, 0, 0, 0])?;
        check(a, None, 0)?;
        // OleLoadPicture(stream, size, runmode, iid, out).
        a.push(l.at(0x50))?;
        a.push(l.at(0))?;
        a.push(0)?;
        a.push(bmp_len)?;
        a.push(stream)?;
        a.call(l.import(2))?;
        check(a, None, 0x800A_01E1_u32 as i32)?;
        check(a, Some(object), 0)?;
        method(a, stream, RELEASE, &[])?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("rle8_no_size", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// CreateBindCtx's IBindCtx as Windows 98 SE has it
/// (fixtures/probe-bind-context): a new context's options and how the
/// sizes of a caller's limit what is copied, parameters under names
/// whose case counts, and a reference held for each parameter and bound
/// object until it is replaced, revoked or the context goes. The objects
/// are contexts too, whose AddRef gives their references.
#[test]
fn a_bind_context_keeps_options_parameters_and_bound_objects() {
    const E_FAIL: i32 = 0x8000_4005_u32 as i32;
    const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
    const E_NOTIMPL: i32 = 0x8000_4001_u32 as i32;
    const MK_E_NOTBOUND: i32 = 0x8004_01E9_u32 as i32;
    const ADD_REF: i32 = 1;
    const RELEASE: i32 = 2;
    const REGISTER_BOUND: i32 = 3;
    const REVOKE_BOUND: i32 = 4;
    const RELEASE_BOUND: i32 = 5;
    const SET_OPTIONS: i32 = 6;
    const GET_OPTIONS: i32 = 7;
    const REGISTER_PARAM: i32 = 9;
    const GET_PARAM: i32 = 10;
    const ENUM_PARAM: i32 = 11;
    const REVOKE_PARAM: i32 = 12;
    // 0x00: the context, 0x04 and 0x08: the objects, 0x0C: a result,
    // 0x10 and 0x20: names, 0x40: options.
    let mut data = vec![0u8; 0x80];
    put(&mut data, 0x10, &wide("One"));
    put(&mut data, 0x20, &wide("one"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["CreateBindCtx"]),
    ];
    let code = program(imports, &data, |a, l| {
        let (context, first, second, out) = (l.var(0), l.var(4), l.var(8), l.var(0xC));
        let (one, lower, options) = (l.at(0x10), l.at(0x20), l.at(0x40));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        // The method `index` of the context with an object, after `args`.
        let with = |a: &mut CodeAssembler, index: i32, object: i32, args: &[i32]| {
            a.push(dword_ptr(object as u64))?;
            method(a, context, index, args)
        };
        call(a, l.import(1), &[1, l.at(0)])?;
        check(a, None, E_INVALIDARG)?;
        call(a, l.import(1), &[0, 0])?;
        check(a, None, E_INVALIDARG)?;
        for at in [0, 4, 8] {
            call(a, l.import(1), &[0, l.at(at)])?;
            check(a, None, 0)?;
        }

        // 32 bytes at most, and as many as both sides have.
        a.mov(l.var(0x40), 36)?;
        a.mov(l.var(0x60), -1)?;
        method(a, context, GET_OPTIONS, &[options])?;
        check(a, None, 0)?;
        for (i, v) in [32, 0, 2, 0, 0, 0x15, 0x409, 0, -1].into_iter().enumerate() {
            check(a, Some(l.var(0x40 + 4 * i as u32)), v)?;
        }
        a.mov(l.var(0x40), 16)?;
        a.mov(l.var(0x44), 7)?;
        method(a, context, SET_OPTIONS, &[options])?;
        check(a, None, 0)?;
        a.mov(l.var(0x40), 32)?;
        a.mov(l.var(0x44), -1)?;
        a.mov(l.var(0x50), -1)?;
        method(a, context, GET_OPTIONS, &[options])?;
        check(a, Some(l.var(0x40)), 16)?;
        check(a, Some(l.var(0x44)), 7)?;
        check(a, Some(l.var(0x50)), -1)?;
        a.mov(l.var(0x40), 64)?;
        method(a, context, SET_OPTIONS, &[options])?;
        check(a, None, E_INVALIDARG)?;

        // A parameter, one that takes its place, and another case.
        a.mov(out, -1)?;
        method(a, context, GET_PARAM, &[one, l.at(0xC)])?;
        check(a, None, E_FAIL)?;
        check(a, Some(out), 0)?;
        with(a, REGISTER_PARAM, l.at(4), &[one])?;
        check(a, None, 0)?;
        method(a, context, GET_PARAM, &[lower, l.at(0xC)])?;
        check(a, None, E_FAIL)?;
        method(a, context, GET_PARAM, &[one, l.at(0xC)])?;
        check(a, None, 0)?;
        a.mov(eax, out)?;
        a.sub(eax, first)?;
        check(a, None, 0)?;
        // The test's own, the parameter's and GetObjectParam's.
        method(a, first, RELEASE, &[])?;
        check(a, None, 2)?;
        with(a, REGISTER_PARAM, l.at(8), &[one])?;
        check(a, None, 0)?;
        method(a, first, ADD_REF, &[])?;
        check(a, None, 2)?;
        method(a, context, ENUM_PARAM, &[l.at(0xC)])?;
        check(a, None, E_NOTIMPL)?;
        method(a, context, REVOKE_PARAM, &[lower])?;
        check(a, None, E_FAIL)?;
        method(a, context, REVOKE_PARAM, &[one])?;
        check(a, None, 0)?;
        method(a, second, ADD_REF, &[])?;
        check(a, None, 2)?;

        // Bound objects, twice the same.
        with(a, REGISTER_BOUND, l.at(4), &[])?;
        with(a, REGISTER_BOUND, l.at(4), &[])?;
        check(a, None, 0)?;
        with(a, REVOKE_BOUND, l.at(4), &[])?;
        check(a, None, 0)?;
        with(a, REVOKE_BOUND, l.at(8), &[])?;
        check(a, None, MK_E_NOTBOUND)?;
        method(a, first, ADD_REF, &[])?;
        check(a, None, 4)?;
        method(a, context, RELEASE_BOUND, &[])?;
        check(a, None, 0)?;
        method(a, first, RELEASE, &[])?;
        check(a, None, 2)?;

        // The last release lets go of both kinds.
        with(a, REGISTER_BOUND, l.at(4), &[])?;
        with(a, REGISTER_PARAM, l.at(8), &[one])?;
        method(a, context, RELEASE, &[])?;
        check(a, None, 0)?;
        method(a, first, RELEASE, &[])?;
        check(a, None, 1)?;
        method(a, second, RELEASE, &[])?;
        check(a, None, 1)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("bind_context", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// OleLockRunning, OleIsRunning and OleSetContainedObject call the
/// object's IRunnableObject and give its answer. Without that interface
/// they do nothing, and the object counts as running
/// (fixtures/probe-bind-context). Windows Media Player 6.4's control calls
/// OleLockRunning as LEGO Creator: Knights' Kingdom shows its opening
/// film. The program's object answers with the method's place and its
/// arguments.
#[test]
fn the_ole_helpers_call_an_objects_irunnableobject() {
    const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
    // 0x00: a bind context, 0x04: the object, with its vtable's address,
    // 0x10: the vtable, 0x40: the references released.
    let data = vec![0u8; 0x80];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "CreateBindCtx",
                "OleLockRunning",
                "OleIsRunning",
                "OleSetContainedObject",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        // Each CALL pushes the address of the method that follows it.
        for slot in [0, 2, 5, 6, 7] {
            let mut after = a.create_label();
            a.call(after)?;
            match slot {
                // QueryInterface gives the object itself.
                0 => {
                    a.mov(ecx, dword_ptr(esp + 12))?;
                    a.mov(edx, dword_ptr(esp + 4))?;
                    a.mov(dword_ptr(ecx), edx)?;
                    a.xor(eax, eax)?;
                    a.ret_1(12)?;
                }
                // Release.
                2 => {
                    a.inc(l.var(0x40))?;
                    a.xor(eax, eax)?;
                    a.ret_1(4)?;
                }
                // IsRunning.
                5 => {
                    a.mov(eax, 0x500)?;
                    a.ret_1(4)?;
                }
                // LockRunning.
                6 => {
                    a.mov(eax, dword_ptr(esp + 8))?;
                    a.shl(eax, 4)?;
                    a.add(eax, dword_ptr(esp + 12))?;
                    a.add(eax, 0x600)?;
                    a.ret_1(12)?;
                }
                // SetContainedObject.
                _ => {
                    a.mov(eax, dword_ptr(esp + 8))?;
                    a.add(eax, 0x700)?;
                    a.ret_1(8)?;
                }
            }
            a.set_label(&mut after)?;
            a.pop(l.var(0x10 + 4 * slot))?;
        }
        a.mov(l.var(4), l.at(0x10))?;
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, v: i32| {
            n += 1;
            expect_eax(a, v, n)
        };
        let object = l.at(4);
        call(a, l.import(2), &[object, 5, 7])?;
        check(a, 0x657)?;
        call(a, l.import(3), &[object])?;
        check(a, 0x500)?;
        call(a, l.import(4), &[object, 1])?;
        check(a, 0x701)?;
        a.mov(eax, l.var(0x40))?;
        check(a, 3)?;

        // No object, and one without the interface.
        call(a, l.import(2), &[0, 1, 0])?;
        check(a, E_INVALIDARG)?;
        call(a, l.import(3), &[0])?;
        check(a, 0)?;
        call(a, l.import(4), &[0, 1])?;
        check(a, E_INVALIDARG)?;
        call(a, l.import(1), &[0, l.at(0)])?;
        for (import, args, want) in [(2, vec![1, 0], 0), (3, vec![], 1), (4, vec![1], 0)] {
            for &arg in args.iter().rev() {
                a.push(arg)?;
            }
            a.push(l.var(0))?;
            a.call(l.import(import))?;
            check(a, want)?;
        }
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("runnable_object", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// CreateDataAdviseHolder as Windows 98 SE has it
/// (fixtures/probe-ole-data): cookies that count up while a freed slot is
/// used again, a reference for each sink until Unadvise or the holder's
/// last Release, and an enumerator that gives each sink with a reference
/// of its own. The sinks are bind contexts, whose AddRef gives their
/// references; nothing is sent to them.
#[test]
fn a_data_advise_holder_keeps_sinks_and_enumerates_them() {
    const DV_E_FORMATETC: i32 = 0x8004_0068_u32 as i32;
    const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
    const OLE_E_NOCONNECTION: i32 = 0x8004_0004_u32 as i32;
    const ADD_REF: i32 = 1;
    const RELEASE: i32 = 2;
    const ADVISE: i32 = 3;
    const UNADVISE: i32 = 4;
    const ENUM: i32 = 5;
    const SEND: i32 = 6;
    const NEXT: i32 = 3;
    const SKIP: i32 = 4;
    const RESET: i32 = 5;
    // 0x00: the holder, 0x04 and 0x08: the sinks, 0x0C: a cookie, 0x10:
    // the enumerator, 0x14: a count, 0x20: a FORMATETC (CF_TEXT, no
    // device, DVASPECT_CONTENT, all of it, TYMED_HGLOBAL), 0x40 and 0x60:
    // STATDATAs.
    let mut data = vec![0u8; 0x80];
    for (i, v) in [1u32, 0, 1, u32::MAX, 1].into_iter().enumerate() {
        put(&mut data, 0x20 + 4 * i, &v.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["CreateDataAdviseHolder", "CreateBindCtx"]),
    ];
    let code = program(imports, &data, |a, l| {
        let (holder, first, second, cookie) = (l.var(0), l.var(4), l.var(8), l.var(0xC));
        let (enumerator, count) = (l.var(0x10), l.var(0x14));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        // Advise(NULL, format, flags, the sink at `sink`, &cookie).
        let advise = |a: &mut CodeAssembler, format: i32, flags: i32, sink: u32| {
            a.push(l.at(0xC))?;
            a.push(l.var(sink))?;
            method(a, holder, ADVISE, &[0, format, flags])
        };
        call(a, l.import(1), &[0])?;
        check(a, None, E_INVALIDARG)?;
        call(a, l.import(1), &[l.at(0)])?;
        check(a, None, 0)?;
        for at in [4, 8] {
            call(a, l.import(2), &[0, l.at(at)])?;
            check(a, None, 0)?;
        }
        method(a, holder, UNADVISE, &[1])?;
        check(a, None, OLE_E_NOCONNECTION)?;
        method(a, holder, UNADVISE, &[0])?;
        check(a, None, 0)?;
        advise(a, 0, 0, 4)?;
        check(a, None, DV_E_FORMATETC)?;
        advise(a, l.at(0x20), 0, 0x14)?;
        check(a, None, E_INVALIDARG)?;
        method(a, holder, SEND, &[0, 0, 0])?;
        check(a, None, E_INVALIDARG)?;

        advise(a, l.at(0x20), 0, 4)?;
        check(a, None, 0)?;
        check(a, Some(cookie), 1)?;
        advise(a, l.at(0x20), 1, 8)?;
        check(a, Some(cookie), 2)?;
        method(a, first, ADD_REF, &[])?;
        check(a, None, 3)?;
        method(a, holder, UNADVISE, &[1])?;
        check(a, None, 0)?;
        method(a, holder, UNADVISE, &[1])?;
        check(a, None, OLE_E_NOCONNECTION)?;
        method(a, first, RELEASE, &[])?;
        check(a, None, 1)?;
        // The freed slot, which comes first, with a new cookie.
        advise(a, l.at(0x20), 4, 4)?;
        check(a, Some(cookie), 3)?;

        method(a, holder, ENUM, &[l.at(0x10)])?;
        check(a, None, 0)?;
        method(a, enumerator, NEXT, &[2, l.at(0x40), l.at(0x14)])?;
        check(a, None, 0)?;
        check(a, Some(count), 2)?;
        for (at, v) in [
            (0x40, 1),
            (0x48, 1),
            (0x4C, -1),
            (0x50, 1),
            (0x54, 4),
            (0x5C, 3),
        ] {
            check(a, Some(l.var(at)), v)?;
        }
        for (at, v) in [(0x74, 1), (0x7C, 2)] {
            check(a, Some(l.var(at)), v)?;
        }
        a.mov(eax, l.var(0x58))?;
        a.sub(eax, first)?;
        check(a, None, 0)?;
        // The test's own, the holder's and Next's.
        method(a, first, RELEASE, &[])?;
        check(a, None, 2)?;
        method(a, second, RELEASE, &[])?;
        check(a, None, 2)?;
        method(a, enumerator, NEXT, &[1, l.at(0x40), l.at(0x14)])?;
        check(a, None, 1)?;
        check(a, Some(count), 0)?;
        method(a, enumerator, RESET, &[])?;
        method(a, enumerator, SKIP, &[1])?;
        check(a, None, 0)?;
        method(a, enumerator, SKIP, &[9])?;
        check(a, None, 1)?;
        method(a, enumerator, RELEASE, &[])?;
        check(a, None, 0)?;
        method(a, holder, RELEASE, &[])?;
        check(a, None, 0)?;
        method(a, first, RELEASE, &[])?;
        check(a, None, 0)?;
        method(a, second, RELEASE, &[])?;
        check(a, None, 0)?;
        a.push(ebx)?;
        a.call(l.import(0))
    });
    for core in CORES {
        let (code, text) = run("data_advise_holder", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// Advise with ADVF_PRIMEFIRST and SendOnDataChange get the data from the
/// data object and call the sink with it, and a change sent with
/// ADVF_DATAONSTOP isn't for a sink advised without it, as on Windows 98
/// SE (fixtures/probe-ole-data). A sink that the data object's GetData
/// takes out of the holder isn't called after: the holder has released
/// it, so it may be gone.
#[test]
fn a_data_advise_holder_sends_a_change_to_the_sinks_it_has() {
    const RELEASE: i32 = 2;
    const ADVISE: i32 = 3;
    const UNADVISE: i32 = 4;
    const SEND: i32 = 6;
    const NO_DATA: i32 = 1;
    const PRIME_FIRST: i32 = 2;
    const DATA_ON_STOP: i32 = 0x40;
    // 0x00: the holder, 0x04: the data object and 0x08: the sink, each its
    // vtable's address, 0x0C: a cookie, 0x10 and 0x20: the two vtables,
    // 0x30: the calls of GetData, 0x34: those of OnDataChange, 0x38: the
    // type of the last medium it got, 0x3C: the sink's references, 0x40:
    // the cookie that GetData unadvises, 0x50: a FORMATETC (CF_TEXT, no
    // device, DVASPECT_CONTENT, all of it, TYMED_HGLOBAL).
    let mut data = vec![0u8; 0x80];
    for (i, v) in [1u32, 0, 1, u32::MAX, 1].into_iter().enumerate() {
        put(&mut data, 0x50 + 4 * i, &v.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["CreateDataAdviseHolder"]),
    ];
    let code = program(imports, &data, |a, l| {
        let holder = l.var(0);
        // Each CALL pushes the address of the method that follows it. The
        // holder calls no others with one sink.
        for slot in [0x1C, 0x24, 0x28, 0x2C] {
            let mut after = a.create_label();
            a.call(after)?;
            match slot {
                // GetData gives a medium of TYMED_HGLOBAL with no handle,
                // and unadvises the cookie at 0x40, which does nothing
                // while that is 0.
                0x1C => {
                    a.mov(ecx, dword_ptr(esp + 12))?;
                    a.mov(dword_ptr(ecx), 1)?;
                    a.inc(l.var(0x30))?;
                    a.push(l.var(0x40))?;
                    method(a, holder, UNADVISE, &[])?;
                    a.xor(eax, eax)?;
                    a.ret_1(12)?;
                }
                // The sink's AddRef.
                0x24 => {
                    a.inc(l.var(0x3C))?;
                    a.mov(eax, l.var(0x3C))?;
                    a.ret_1(4)?;
                }
                // Release.
                0x28 => {
                    a.dec(l.var(0x3C))?;
                    a.mov(eax, l.var(0x3C))?;
                    a.ret_1(4)?;
                }
                // OnDataChange.
                _ => {
                    a.mov(ecx, dword_ptr(esp + 12))?;
                    a.mov(ecx, dword_ptr(ecx))?;
                    a.mov(l.var(0x38), ecx)?;
                    a.inc(l.var(0x34))?;
                    a.ret_1(12)?;
                }
            }
            a.set_label(&mut after)?;
            a.pop(l.var(slot))?;
        }
        a.mov(l.var(4), l.at(0x10))?;
        a.mov(l.var(8), l.at(0x20))?;
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        call(a, l.import(1), &[l.at(0)])?;
        check(a, None, 0)?;
        method(
            a,
            holder,
            ADVISE,
            &[l.at(4), l.at(0x50), PRIME_FIRST, l.at(8), l.at(0xC)],
        )?;
        check(a, None, 0)?;
        for (at, v) in [(0xC, 1), (0x30, 1), (0x34, 1), (0x38, 1), (0x3C, 1)] {
            check(a, Some(l.var(at)), v)?;
        }
        for flags in [0, DATA_ON_STOP] {
            method(a, holder, SEND, &[l.at(4), 0, flags])?;
            check(a, None, 0)?;
        }
        for (at, v) in [(0x30, 2), (0x34, 2)] {
            check(a, Some(l.var(at)), v)?;
        }

        // Two sinks with the same FORMATETC share the data of one GetData.
        // One with ADVF_NODATA and ADVF_DATAONSTOP is called without the
        // data, and with it for a change sent with the latter.
        let advise = [l.at(4), l.at(0x50), 0, l.at(8), l.at(0xC)];
        method(a, holder, ADVISE, &advise)?;
        method(a, holder, SEND, &[l.at(4), 0, 0])?;
        for (at, v) in [(0xC, 2), (0x30, 3), (0x34, 4)] {
            check(a, Some(l.var(at)), v)?;
        }
        method(a, holder, UNADVISE, &[2])?;
        let advise = [l.at(4), l.at(0x50), NO_DATA | DATA_ON_STOP, l.at(8), l.at(0xC)];
        method(a, holder, ADVISE, &advise)?;
        method(a, holder, SEND, &[l.at(4), 0, 0])?;
        for (at, v) in [(0x30, 4), (0x34, 6), (0x38, 0)] {
            check(a, Some(l.var(at)), v)?;
        }
        method(a, holder, SEND, &[l.at(4), 0, DATA_ON_STOP])?;
        for (at, v) in [(0x30, 5), (0x34, 7), (0x38, 1)] {
            check(a, Some(l.var(at)), v)?;
        }
        method(a, holder, UNADVISE, &[3])?;

        // GetData unadvises the sink, which then gets no call.
        a.mov(l.var(0x40), 1)?;
        method(a, holder, SEND, &[l.at(4), 0, 0])?;
        check(a, None, 0)?;
        for (at, v) in [(0x30, 6), (0x34, 7), (0x3C, 0)] {
            check(a, Some(l.var(at)), v)?;
        }
        method(a, holder, RELEASE, &[])?;
        check(a, None, 0)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let (code, text) = run("data_advise_send", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// OleRegGetUserType and OleRegEnumVerbs read a class's names and verbs
/// from the registry as Windows 98 SE does (fixtures/probe-ole-data): the
/// class's own name where the form asked for has none, and the verbs in
/// the order of their numbers. The registry's text is in the ANSI code
/// page, where 99h is the trademark sign.
#[test]
fn a_classs_user_types_and_verbs_come_from_the_registry() {
    const CLASSES: i32 = 0x8000_0000_u32 as i32;
    const NOT_REGISTERED: i32 = 0x8004_0154_u32 as i32;
    const NO_NAME: i32 = 0x8004_0153_u32 as i32;
    const NO_VERBS: i32 = 0x8004_0180_u32 as i32;
    const RELEASE: i32 = 2;
    const NEXT: i32 = 3;
    const KEYS: [(&str, &[u8]); 5] = [
        ("", b"Full name"),
        ("\\AuxUserType\\3", b"\x99 Application"),
        ("\\Verb\\1", b"&\x99 Open,0,2"),
        ("\\Verb\\-3", b"Hide,1"),
        ("\\Verb\\0\\Under", b"a verb without a value"),
    ];
    // 0x00: a result, 0x04: a count, 0x10: the class, 0x20: OLEVERBs, and
    // from 0x80 the keys and their values.
    let mut data = vec![0u8; 0x400];
    let class = [
        0xB1, 0xE4, 0x1D, 0x5A, 0x2C, 0x7D, 0x7E, 0x4B, 0x91, 0x33, 0, 1, 2, 3, 4, 5,
    ];
    put(&mut data, 0x10, &class);
    for (i, (key, value)) in KEYS.iter().enumerate() {
        let key = format!("CLSID\\{{5A1DE4B1-7D2C-4B7E-9133-000102030405}}{key}\0");
        put(&mut data, 0x80 + 0x80 * i, key.as_bytes());
        put(&mut data, 0xE0 + 0x80 * i, value);
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["OleRegGetUserType", "OleRegEnumVerbs"]),
        ("ADVAPI32.dll", &["RegSetValueA"]),
    ];
    let code = program(imports, &data, |a, l| {
        let (out, count) = (l.var(0), l.var(4));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        let set = |a: &mut CodeAssembler, i: usize| {
            let at = 0x80 + 0x80 * i as u32;
            let size = KEYS[i].1.len() as i32;
            call(
                a,
                l.import(3),
                &[CLASSES, l.at(at), 1, l.at(at + 0x60), size],
            )
        };
        // The first two units of the string at `out`.
        let units = |a: &mut CodeAssembler, at: AsmMemoryOperand| {
            a.mov(eax, at)?;
            a.mov(eax, dword_ptr(eax))
        };
        let two = |text: &str| {
            let units: Vec<i32> = text.encode_utf16().map(i32::from).collect();
            units[0] | units[1] << 16
        };
        call(a, l.import(1), &[l.at(0x10), 1, l.at(0)])?;
        check(a, None, NOT_REGISTERED)?;
        call(a, l.import(2), &[l.at(0x10), l.at(0)])?;
        check(a, None, NOT_REGISTERED)?;
        set(a, 1)?;
        check(a, None, 0)?;
        call(a, l.import(1), &[l.at(0x10), 1, l.at(0)])?;
        check(a, None, NO_NAME)?;
        check(a, Some(out), 0)?;
        call(a, l.import(1), &[l.at(0x10), 2, l.at(0)])?;
        check(a, None, 0)?;
        set(a, 0)?;
        for (form, text) in [(1, "Fu"), (2, "Fu"), (3, "\u{2122} "), (0, "Fu")] {
            call(a, l.import(1), &[l.at(0x10), form, l.at(0)])?;
            check(a, None, 0)?;
            units(a, out)?;
            check(a, None, two(text))?;
        }
        call(a, l.import(2), &[l.at(0x10), l.at(0)])?;
        check(a, None, NO_VERBS)?;
        check(a, Some(out), 0)?;
        set(a, 2)?;
        set(a, 3)?;
        set(a, 4)?;
        call(a, l.import(2), &[l.at(0x10), l.at(0)])?;
        check(a, None, 0)?;
        method(a, out, NEXT, &[4, l.at(0x20), l.at(4)])?;
        check(a, None, 1)?;
        check(a, Some(count), 3)?;
        for (at, v) in [
            (0x20, -3),
            (0x28, 1),
            (0x2C, 2),
            (0x30, 0),
            (0x38, 0),
            (0x3C, 2),
            (0x40, 1),
            (0x48, 0),
            (0x4C, 2),
        ] {
            check(a, Some(l.var(at)), v)?;
        }
        units(a, l.var(0x24))?;
        check(a, None, two("Hi"))?;
        units(a, l.var(0x44))?;
        check(a, None, two("&\u{2122}"))?;
        // A new enumerator has two references on Windows 98 SE.
        method(a, out, RELEASE, &[])?;
        check(a, None, 1)?;
        a.push(ebx)?;
        a.call(l.import(0))
    });
    for core in CORES {
        let (code, text) = run("ole_reg_verbs", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}

/// WriteFmtUserTypeStg names an object's type and clipboard format in a
/// storage, and ReadFmtUserTypeStg gives them back; a storage without
/// them fails as Windows 98 SE's does (fixtures/probe-ole-data).
/// OleDuplicateData copies global memory, as a moveable block unless its
/// flags say otherwise.
#[test]
fn a_storage_keeps_a_user_type_and_global_data_is_duplicated() {
    const NOT_FOUND: i32 = 0x8003_0002_u32 as i32;
    // STGM_CREATE, READWRITE, SHARE_EXCLUSIVE and DELETEONRELEASE.
    const MODE: i32 = 0x0400_1012;
    // 0x00: the storage, 0x04: a format, 0x08: a name, 0x0C: a block,
    // 0x10: the name to write, 0x40: a registered format's name.
    let mut data = vec![0u8; 0x80];
    put(&mut data, 0x10, &wide("A user type"));
    put(&mut data, 0x40, b"OleData Test Format");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GlobalAlloc", "GlobalLock"],
        ),
        (
            "OLE32.dll",
            &[
                "StgCreateDocfile",
                "WriteFmtUserTypeStg",
                "ReadFmtUserTypeStg",
                "OleDuplicateData",
            ],
        ),
        ("USER32.dll", &["RegisterClipboardFormatA"]),
    ];
    let code = program(imports, &data, |a, l| {
        let (storage, format, name, block) = (l.var(0), l.var(4), l.var(8), l.var(0xC));
        a.xor(ebx, ebx)?;
        let mut n = 0;
        let mut check = |a: &mut CodeAssembler, at: Option<AsmMemoryOperand>, v: i32| {
            n += 1;
            match at {
                Some(at) => expect_var(a, at, v, n),
                None => expect_eax(a, v, n),
            }
        };
        let read = |a: &mut CodeAssembler| {
            a.push(l.at(8))?;
            a.push(l.at(4))?;
            a.push(storage)?;
            a.call(l.import(5))
        };
        call(a, l.import(3), &[0, MODE, 0, l.at(0)])?;
        check(a, None, 0)?;
        a.mov(format, 0x7777)?;
        a.mov(name, -1)?;
        read(a)?;
        check(a, None, NOT_FOUND)?;
        check(a, Some(format), 0)?;
        check(a, Some(name), 0)?;
        call(a, l.import(7), &[l.at(0x40)])?;
        a.mov(esi, eax)?;
        a.push(l.at(0x10))?;
        a.push(esi)?;
        a.push(storage)?;
        a.call(l.import(4))?;
        check(a, None, 0)?;
        read(a)?;
        check(a, None, 0)?;
        a.mov(eax, format)?;
        a.sub(eax, esi)?;
        check(a, None, 0)?;
        a.mov(eax, name)?;
        a.mov(eax, dword_ptr(eax + 14))?;
        check(a, None, i32::from(b'y') << 16 | i32::from(b't'))?;

        // A fixed block's handle is its address.
        call(a, l.import(1), &[0, 8])?;
        a.mov(block, eax)?;
        a.mov(dword_ptr(eax), 0x1234_5678)?;
        for (flags, fixed) in [(0, 0), (0x40, 1)] {
            a.push(flags)?;
            a.push(1)?;
            a.push(block)?;
            a.call(l.import(6))?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.call(l.import(2))?;
            a.cmp(eax, esi)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            check(a, None, fixed)?;
        }
        a.mov(eax, dword_ptr(esi))?;
        check(a, None, 0x1234_5678)?;
        call(a, l.import(6), &[0, 1, 0])?;
        check(a, None, 0)?;
        a.push(ebx)?;
        a.call(l.import(0))
    });
    for core in CORES {
        let (code, text) = run("ole_user_type", core, &code);
        assert_eq!(code, 0, "{core:?}: check {code} failed: {text}");
    }
}
