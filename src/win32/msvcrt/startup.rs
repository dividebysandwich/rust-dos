//! The program's start and end, and the rest of the runtime around it:
//! the arguments and environment, `_initterm`, the `atexit` functions
//! and `exit`, structured exception handling for `__try` (`_except_
//! handler3` and the unwinds), C++ exceptions, setjmp and longjmp,
//! signals, threads, the heap functions and the locale.

use super::*;
use crate::win32::stubs::stub_address;
use crate::win32::{object, seh};

const EOF: u32 = u32::MAX;

/// The system locale's name as `setlocale` gives it,
/// "English_United States.1252", and the names that pick it: the
/// language and the country, the language, and the code page.
fn native_locale(cpu: &Cpu) -> (Vec<u8>, [Vec<u8>; 3]) {
    let l = crate::win32::nls::current(cpu);
    let both = format!("{}_{}", l.info.language, l.info.country);
    let page = format!(".{}", l.ansi);
    let names = [
        both.clone().into_bytes(),
        l.info.language.as_bytes().to_vec(),
        page.clone().into_bytes(),
    ];
    (format!("{both}{page}").into_bytes(), names)
}

// Arguments and the environment.

/// The arguments of the command line `line`, as MSVCRT splits it: the
/// program's name up to its closing quote or a blank; the others at
/// blanks outside quotes, with 2n backslashes and a quote n backslashes
/// and a quote that opens or closes, 2n+1 and a quote n and a quote, and
/// two quotes within quotes one.
pub fn split_command_line(line: &[u8]) -> Vec<Vec<u8>> {
    split_quoted(line).into_iter().map(|(arg, _)| arg).collect()
}

/// The same, each argument with whether its wildcards stay as they are:
/// the program's name's, and those of an argument that starts with a
/// quote.
fn split_quoted(line: &[u8]) -> Vec<(Vec<u8>, bool)> {
    let mut args = Vec::new();
    let mut i = 0;
    let blank = |b: u8| b == b' ' || b == b'\t';
    // The program's name.
    let mut name = Vec::new();
    if line.first() == Some(&b'"') {
        i = 1;
        while i < line.len() && line[i] != b'"' {
            name.push(line[i]);
            i += 1;
        }
        if i < line.len() {
            i += 1;
        }
    } else {
        while i < line.len() && !blank(line[i]) {
            name.push(line[i]);
            i += 1;
        }
    }
    args.push((name, true));
    loop {
        while i < line.len() && blank(line[i]) {
            i += 1;
        }
        if i >= line.len() {
            break;
        }
        let mut arg = Vec::new();
        let mut quoted = false;
        let literal = line[i] == b'"';
        while i < line.len() && (quoted || !blank(line[i])) {
            let mut slashes = 0;
            while i < line.len() && line[i] == b'\\' {
                slashes += 1;
                i += 1;
            }
            if i < line.len() && line[i] == b'"' {
                arg.extend(std::iter::repeat_n(b'\\', slashes / 2));
                if slashes % 2 == 1 {
                    arg.push(b'"');
                } else if quoted && line.get(i + 1) == Some(&b'"') {
                    arg.push(b'"');
                    i += 1;
                } else {
                    quoted = !quoted;
                }
                i += 1;
            } else {
                arg.extend(std::iter::repeat_n(b'\\', slashes));
                if i < line.len() && (quoted || !blank(line[i])) {
                    arg.push(line[i]);
                    i += 1;
                }
            }
        }
        args.push((arg, literal));
    }
    args
}

/// The strings of the NULL-ended array at `at`, with their addresses.
fn string_array(cpu: &mut Cpu, at: u32) -> Option<Vec<(u32, Vec<u8>)>> {
    let mut out = Vec::new();
    if at == 0 {
        return Some(out);
    }
    for i in 0.. {
        let s = read32(cpu, at + 4 * i)?;
        if s == 0 {
            break;
        }
        out.push((s, cstr(cpu, s)?));
    }
    Some(out)
}

/// Where the value of `name` is in `_environ`, and the value.
fn find_variable(cpu: &mut Cpu, name: &[u8]) -> Option<Option<(u32, Vec<u8>)>> {
    let environ = read32(cpu, var_at(V_ENVIRON))?;
    for (at, s) in string_array(cpu, environ)? {
        if s.len() > name.len()
            && s[name.len()] == b'='
            && s[..name.len()].eq_ignore_ascii_case(name)
        {
            let value = s[name.len() + 1..].to_vec();
            return Some(Some((at + name.len() as u32 + 1, value)));
        }
    }
    Some(None)
}

/// The value of the variable `name` in the C runtime's environment.
pub fn getenv_value(cpu: &mut Cpu, name: &str) -> Option<String> {
    let (_, value) = find_variable(cpu, name.as_bytes())??;
    Some(crate::dosstr::from_bytes(&value))
}

/// getenv(name): the value in `_environ`'s string, or NULL.
pub fn getenv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    Some(find_variable(cpu, &name)?.map_or(0, |(at, _)| at))
}

/// Whether `s` ("NAME=value"), a string of `_wenviron`, is the variable
/// `name`'s, in any case.
fn is_wide_variable(s: &[u16], name: &[u16]) -> bool {
    let same = |(a, b): (&u16, &u16)| match (u8::try_from(*a), u8::try_from(*b)) {
        (Ok(a), Ok(b)) => a.eq_ignore_ascii_case(&b),
        _ => a == b,
    };
    s.get(name.len()) == Some(&u16::from(b'=')) && s.iter().zip(name).all(same)
}

/// The strings of `_wenviron`, with their addresses.
fn wide_environment(cpu: &mut Cpu) -> Option<Vec<(u32, Vec<u16>)>> {
    let environ = read32(cpu, var_at(V_WENVIRON))?;
    let mut out = Vec::new();
    for i in 0.. {
        let at = read32(cpu, environ + 4 * i)?;
        if at == 0 {
            break;
        }
        out.push((at, wstr(cpu, at)?));
    }
    Some(out)
}

/// _wgetenv(name): the value in `_wenviron`'s string, or NULL, also when
/// there is no memory for `_wenviron`.
pub fn wgetenv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = wstr(cpu, args[0])?;
    if make_wide(cpu).is_none() {
        return Some(0);
    }
    let found = wide_environment(cpu)?
        .into_iter()
        .find(|(_, s)| is_wide_variable(s, &name));
    Some(found.map_or(0, |(at, _)| at + 2 * (name.len() as u32 + 1)))
}

/// _wputenv(L"NAME=value"): the text as it is in `_wenviron`, which the
/// first call makes, and in the system's code page in `_environ`. The two
/// differ in a character that the code page lacks ("_environ, _wenviron"
/// in Microsoft's C runtime reference). The process's own environment
/// stays as it was: SetEnvironmentVariableW is a stub on Windows 98 SE
/// (WMOVE.EXE of fixtures/probe-msvcrt-wide-files).
pub fn wputenv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let wide = wstr(cpu, args[0])?;
    if make_wide(cpu).is_none() {
        return Some(EOF);
    }
    let text = crate::win32::nls::ansi(cpu).encode(&wide);
    let answer = set_variable(cpu, &text, &wide)?;
    if answer == 0 {
        crate::win32::set_last_error(cpu, super::io::ERROR_CALL_NOT_IMPLEMENTED);
    }
    Some(answer)
}

/// _putenv("NAME=value"): in the process's environment too, as
/// SetEnvironmentVariableA changes it.
pub fn putenv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = cstr(cpu, args[0])?;
    let wide = crate::win32::nls::ansi(cpu).decode(&text);
    let answer = set_variable(cpu, &text, &wide)?;
    if answer == 0
        && let Some(eq) = text.iter().position(|&b| b == b'=')
    {
        let name = crate::dosstr::from_bytes(&text[..eq]);
        let value = crate::dosstr::from_bytes(&text[eq + 1..]);
        let environment = &mut super::super::process(cpu).environment;
        let prefix = format!("{}=", name.to_ascii_uppercase());
        environment.retain(|s| !s.to_ascii_uppercase().starts_with(&prefix));
        if !value.is_empty() {
            environment.push(format!("{}={}", name, value));
        }
    }
    Some(answer)
}

/// A new array for `_wenviron` with the variable of `text` ("NAME=value")
/// set, or with no value removed. The other strings stay where they are.
/// None when there is no memory for it.
fn wide_environment_with(cpu: &mut Cpu, text: &[u16]) -> Option<u32> {
    let eq = text.iter().position(|&c| c == u16::from(b'='))?;
    let mut strings: Vec<u32> = wide_environment(cpu)?
        .into_iter()
        .filter(|(_, s)| !is_wide_variable(s, &text[..eq]))
        .map(|(at, _)| at)
        .collect();
    if eq + 1 < text.len() {
        let copy = heap_alloc(cpu, 2 * text.len() as u32 + 2)?;
        put_wstr(cpu, copy, text)?;
        strings.push(copy);
    }
    strings.push(0);
    let array = heap_alloc(cpu, 4 * strings.len() as u32)?;
    let words: Vec<u8> = strings.iter().flat_map(|w| w.to_le_bytes()).collect();
    put(cpu, array, &words)?;
    Some(array)
}

/// Set the variable of `text` ("NAME=value"), or with no value remove it,
/// in `_environ`, and in `_wenviron` once that is made, as `wide` has it.
/// 0, or -1.
fn set_variable(cpu: &mut Cpu, text: &[u8], wide: &[u16]) -> Option<u32> {
    let Some(eq) = text.iter().position(|&b| b == b'=') else {
        return Some(EOF);
    };
    if eq == 0 {
        return Some(EOF);
    }
    let name = &text[..eq];
    let value = &text[eq + 1..];
    let environ = read32(cpu, var_at(V_ENVIRON))?;
    let mut strings: Vec<u32> = string_array(cpu, environ)?
        .into_iter()
        .filter(|(_, s)| {
            !(s.len() > name.len()
                && s[name.len()] == b'='
                && s[..name.len()].eq_ignore_ascii_case(name))
        })
        .map(|(at, _)| at)
        .collect();
    if !value.is_empty() {
        let Some(copy) = heap_alloc(cpu, text.len() as u32 + 1) else {
            return Some(EOF);
        };
        put_cstr(cpu, copy, text)?;
        strings.push(copy);
    }
    let Some(array) = heap_alloc(cpu, 4 * (strings.len() as u32 + 1)) else {
        return Some(EOF);
    };
    strings.push(0);
    let words: Vec<u8> = strings.iter().flat_map(|w| w.to_le_bytes()).collect();
    put(cpu, array, &words)?;
    if read32(cpu, var_at(V_WARGV))? != 0 {
        let Some(wide) = wide_environment_with(cpu, wide) else {
            return Some(EOF);
        };
        write32(cpu, var_at(V_WENVIRON), wide)?;
    }
    write32(cpu, var_at(V_ENVIRON), array)?;
    Some(0)
}

/// A copy of `s` in UTF-16, from the system's code page, as
/// GetCommandLineW and GetEnvironmentStringsW have the text.
fn wide_copy(cpu: &mut Cpu, s: &[u8]) -> Option<u32> {
    let w = crate::win32::nls::ansi(cpu).decode(s);
    let at = heap_alloc(cpu, 2 * w.len() as u32 + 2)?;
    put_wstr(cpu, at, &w)?;
    Some(at)
}

/// A NULL-ended array of `strings`, copied with `wide_copy`.
fn wide_array(cpu: &mut Cpu, strings: &[Vec<u8>]) -> Option<u32> {
    let array = heap_alloc(cpu, 4 * (strings.len() as u32 + 1))?;
    for (i, s) in strings.iter().enumerate() {
        let copy = wide_copy(cpu, s)?;
        write32(cpu, array + 4 * i as u32, copy)?;
    }
    write32(cpu, array + 4 * strings.len() as u32, 0)?;
    Some(array)
}

/// The wide copies of the arguments, environment, command line and
/// path, made the first time a wide function asks. The arguments keep
/// their wildcards: FindFirstFileW is a stub on Windows 98 SE
/// (fixtures/probe-kernel32-stubs).
fn make_wide(cpu: &mut Cpu) -> Option<()> {
    if read32(cpu, var_at(V_WARGV))? != 0 {
        return Some(());
    }
    let line = read32(cpu, var_at(V_ACMDLN))?;
    let line = cstr(cpu, line)?;
    let wargv = wide_array(cpu, &split_command_line(&line))?;
    let environ = read32(cpu, var_at(V_ENVIRON))?;
    let environ: Vec<_> = string_array(cpu, environ)?
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    let wenviron = wide_array(cpu, &environ)?;
    let wline = wide_copy(cpu, &line)?;
    let path = read32(cpu, var_at(V_PGMPTR))?;
    let path = cstr(cpu, path)?;
    let wpath = wide_copy(cpu, &path)?;
    write32(cpu, var_at(V_WARGV), wargv)?;
    write32(cpu, var_at(V_WENVIRON), wenviron)?;
    write32(cpu, var_at(V_WINITENV), wenviron)?;
    write32(cpu, var_at(V_WCMDLN), wline)?;
    write32(cpu, var_at(V_WPGMPTR), wpath)
}

/// Set `__argc` and `__argv` from the command line `_acmdln` points to,
/// which the program may have changed. With `wildcards`, as setargv.obj
/// asks for, the files that an argument's * and ? find take its place:
/// sorted by name without regard to case, directories and hidden files
/// too, each after the argument's own path. One that finds nothing stays,
/// and so does one that starts with a quote. The search leaves its last
/// error (fixtures/probe-crtdll-startup, which has no log of the one after
/// a search that finds nothing: here it is FindFirstFileA's).
fn set_arguments(cpu: &mut Cpu, wildcards: bool) -> Option<()> {
    let line = read32(cpu, var_at(V_ACMDLN))?;
    let line = cstr(cpu, line)?;
    let mut args = Vec::new();
    for (arg, literal) in split_quoted(&line) {
        if !wildcards || literal || !arg.iter().any(|b| matches!(b, b'*' | b'?')) {
            args.push(arg);
            continue;
        }
        let spec = crate::dosstr::from_bytes(&arg);
        let found = crate::win32::kernel32::files::find_spec(cpu, &spec);
        cpu.bus.log_listing_notes();
        let (found, error) = match found {
            Ok(found) if found.is_empty() => (found, super::io::ERROR_FILE_NOT_FOUND),
            Ok(found) => (found, super::io::ERROR_NO_MORE_FILES),
            Err(error) => (Vec::new(), error),
        };
        crate::win32::set_last_error(cpu, error);
        let mut names: Vec<String> = found
            .into_iter()
            .map(|e| e.name)
            .filter(|name| name != "." && name != "..")
            .collect();
        if names.is_empty() {
            args.push(arg);
            continue;
        }
        names.sort_by_key(|name| name.to_ascii_lowercase());
        let path = arg
            .iter()
            .rposition(|b| matches!(b, b'\\' | b'/' | b':'))
            .map_or(0, |i| i + 1);
        for name in names {
            args.push([&arg[..path], &crate::dosstr::to_bytes(&name)].concat());
        }
    }
    write32(cpu, var_at(V_ARGC), args.len() as u32)?;
    // The array of the start, or of the last call, serves the same ones.
    let old = read32(cpu, var_at(V_ARGV))?;
    if string_array(cpu, old)?.iter().map(|(_, s)| s).eq(&args) {
        return Some(());
    }
    // Without the memory for them the arguments stay as they were.
    let size = args.iter().map(|a| a.len() as u32 + 1).sum::<u32>();
    let table = 4 * (args.len() as u32 + 1);
    let Some(array) = heap_alloc(cpu, table + size) else {
        let argc = string_array(cpu, old)?.len() as u32;
        return write32(cpu, var_at(V_ARGC), argc);
    };
    let mut copy = array + table;
    for (i, arg) in args.iter().enumerate() {
        put_cstr(cpu, copy, arg)?;
        write32(cpu, array + 4 * i as u32, copy)?;
        copy += arg.len() as u32 + 1;
    }
    write32(cpu, array + 4 * args.len() as u32, 0)?;
    write32(cpu, var_at(V_ARGV), array)
}

/// __getmainargs(&argc, &argv, &env, wildcards, &startinfo): 0.
pub fn getmainargs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_arguments(cpu, args[3] != 0)?;
    let argc = read32(cpu, var_at(V_ARGC))?;
    let argv = read32(cpu, var_at(V_ARGV))?;
    let environ = read32(cpu, var_at(V_ENVIRON))?;
    write32(cpu, args[0], argc)?;
    write32(cpu, args[1], argv)?;
    write32(cpu, args[2], environ)?;
    if args[4] != 0 {
        let mode = read32(cpu, args[4])?;
        set_state(cpu, S_NEW_MODE, mode);
    }
    Some(0)
}

/// CRTDLL's __GetMainArgs(&argc, &argv, &env, wildcards), which has no
/// result: EAX holds `env`.
pub fn crtdll_get_main_args(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[argc, argv, env, wildcards] = args else {
        unreachable!()
    };
    getmainargs(cpu, &[argc, argv, env, wildcards, 0])?;
    Some(env)
}

/// __wgetmainargs: the same, wide, and without wildcards.
pub fn wgetmainargs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if make_wide(cpu).is_none() {
        if cpu.bus.guest_faulted() {
            return None;
        }
        return Some(EOF);
    }
    let argv = read32(cpu, var_at(V_WARGV))?;
    let mut argc = 0;
    while read32(cpu, argv + 4 * argc)? != 0 {
        argc += 1;
    }
    write32(cpu, var_at(V_ARGC), argc)?;
    let environ = read32(cpu, var_at(V_WENVIRON))?;
    write32(cpu, args[0], argc)?;
    write32(cpu, args[1], argv)?;
    write32(cpu, args[2], environ)?;
    Some(0)
}

/// __set_app_type(type): 1 console, 2 GUI.
pub fn set_app_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_state(cpu, S_APP_TYPE, args[0]);
    Some(0)
}

/// The __p_ functions: the address of a variable.
macro_rules! pointers {
    ($($name:ident => $var:expr),* $(,)?) => {
        $(
            pub fn $name(_: &mut Cpu, _: &[u32]) -> Option<u32> {
                Some(var_at($var))
            }
        )*
    };
}

pointers! {
    p_argc => V_ARGC,
    p_argv => V_ARGV,
    p_environ => V_ENVIRON,
    p_initenv => V_INITENV,
    p_acmdln => V_ACMDLN,
    p_pgmptr => V_PGMPTR,
    p_fmode => V_FMODE,
    p_commode => V_COMMODE,
    p_pctype => V_PCTYPE,
    p_pwctype => V_PWCTYPE,
    p_mb_cur_max => V_MB_CUR_MAX,
    p_mbctype => V_MBCTYPE,
    p_osver => V_OSVER,
    p_winver => V_WINVER,
    p_winmajor => V_WINMAJOR,
    p_winminor => V_WINMINOR,
    p_timezone => V_TIMEZONE,
    p_daylight => V_DAYLIGHT,
    p_tzname => V_TZNAME,
    p_mbcasemap => V_MBCASEMAP,
}

/// The wide ones make the wide copies first.
macro_rules! wide_pointers {
    ($($name:ident => $var:expr),* $(,)?) => {
        $(
            pub fn $name(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
                let _ = make_wide(cpu);
                Some(var_at($var))
            }
        )*
    };
}

wide_pointers! {
    p_wargv => V_WARGV,
    p_wenviron => V_WENVIRON,
    p_winitenv => V_WINITENV,
    p_wcmdln => V_WCMDLN,
    p_wpgmptr => V_WPGMPTR,
}

/// _errno(), __doserrno() and __fpecode(): the thread's.
pub fn errno(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(thread_field(cpu, T_ERRNO).unwrap_or(0))
}

pub fn doserrno(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(thread_field(cpu, T_DOSERRNO).unwrap_or(0))
}

pub fn fpecode(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(thread_field(cpu, T_FPECODE).unwrap_or(0))
}

// _initterm, atexit and exit.

/// _initterm(begin, end): each function in the table that isn't NULL.
/// The call's data: the next entry and the end.
pub fn initterm(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let resume = call::here(cpu);
    initterm_step(cpu, resume, args[0], args[1]);
    None
}

fn initterm_step(cpu: &mut Cpu, resume: (u32, u32), mut at: u32, end: u32) {
    while at < end {
        let f = cpu.bus.guest_read_32(at);
        if cpu.bus.guest_faulted() {
            break;
        }
        at += 4;
        if f != 0 && call_program(cpu, f, &[], C_INITTERM, resume, &[at, end]) {
            return;
        }
    }
    call::finish(cpu, resume, 0);
}

pub fn initterm_returned(cpu: &mut Cpu, _: u32, call: Call) {
    let &[at, end] = call.data.as_slice() else {
        return;
    };
    initterm_step(cpu, call.resume, at, end);
}

/// _onexit(f): `f` runs at exit, after those added after it. `f`, or
/// NULL when there is no room.
pub fn onexit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let count = state(cpu, S_ATEXIT_COUNT);
    let room = state(cpu, S_ATEXIT_ROOM);
    let mut table = state(cpu, S_ATEXIT);
    if count == room {
        let room = (room * 2).max(32);
        let grown = if table == 0 {
            heap_alloc(cpu, 4 * room)
        } else {
            heap_realloc(cpu, table, 4 * room)
        };
        let Some(grown) = grown else {
            return Some(0);
        };
        table = grown;
        set_state(cpu, S_ATEXIT, table);
        set_state(cpu, S_ATEXIT_ROOM, room);
    }
    write32(cpu, table + 4 * count, args[0])?;
    set_state(cpu, S_ATEXIT_COUNT, count + 1);
    Some(args[0])
}

/// atexit(f): 0, or -1.
pub fn atexit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if onexit(cpu, args)? == 0 { EOF } else { 0 })
}

/// __dllonexit(f, &begin, &end): `f` added to a DLL's own table.
pub fn dllonexit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[f, begin_at, end_at] = args else {
        unreachable!()
    };
    let begin = read32(cpu, begin_at)?;
    let end = read32(cpu, end_at)?;
    let count = if begin == 0 {
        0
    } else {
        end.saturating_sub(begin) / 4
    };
    let table = if begin == 0 {
        heap_alloc(cpu, 4 * (count + 1))
    } else {
        heap_realloc(cpu, begin, 4 * (count + 1))
    };
    let Some(table) = table else {
        return Some(0);
    };
    write32(cpu, table + 4 * count, f)?;
    write32(cpu, begin_at, table)?;
    write32(cpu, end_at, table + 4 * (count + 1))?;
    Some(f)
}

/// What happens when the atexit functions have run.
const AFTER_EXIT: u32 = 0;
const AFTER_CEXIT: u32 = 1;

/// Run the atexit functions, the last added first, then flush the
/// streams and end the process (`AFTER_EXIT`) or return (`AFTER_CEXIT`).
/// The call's data: what happens after, and the exit code.
fn run_atexit(cpu: &mut Cpu, resume: (u32, u32), after: u32, code: u32) {
    let count = state(cpu, S_ATEXIT_COUNT);
    if count > 0 {
        set_state(cpu, S_ATEXIT_COUNT, count - 1);
        let table = state(cpu, S_ATEXIT);
        let f = cpu.bus.guest_read_32(table + 4 * (count - 1));
        if f != 0 && call_program(cpu, f, &[], C_ATEXIT, resume, &[after, code]) {
            return;
        }
        run_atexit(cpu, resume, after, code);
        return;
    }
    let _ = super::stdio::flush_all(cpu);
    if after == AFTER_EXIT {
        end_process(cpu, code);
    } else {
        call::finish(cpu, resume, 0);
    }
}

pub fn atexit_returned(cpu: &mut Cpu, _: u32, call: Call) {
    let &[after, code] = call.data.as_slice() else {
        return;
    };
    run_atexit(cpu, call.resume, after, code);
}

fn end_process(cpu: &mut Cpu, code: u32) {
    let _ = kernel32(cpu, "ExitProcess", &[code]);
}

/// exit(code): the atexit functions, the streams flushed, the end.
pub fn exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if state(cpu, S_EXITING) != 0 {
        // exit from an atexit function: the end, at once.
        end_process(cpu, args[0]);
        return None;
    }
    set_state(cpu, S_EXITING, 1);
    let resume = call::here(cpu);
    run_atexit(cpu, resume, AFTER_EXIT, args[0]);
    None
}

/// _cexit(): exit's work, then back to the caller.
pub fn cexit(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_state(cpu, S_EXITING, 1);
    let resume = call::here(cpu);
    run_atexit(cpu, resume, AFTER_CEXIT, 0);
    None
}

/// _c_exit(): nothing to do, as the streams are left as they are.
pub fn c_exit(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// _exit(code): the end, without the atexit functions or flushing.
pub fn exit_now(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    end_process(cpu, args[0]);
    None
}

/// _amsg_exit(number): "runtime error R60nn" and the end, with 255,
/// through the function `_aexit_rtn` points to. If a program's function
/// returns, so does _amsg_exit, which no probe has shown.
pub fn amsg_exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = format!("\r\nruntime error R60{:02}\r\n", args[0] % 100);
    let _ = super::stdio::flush_all(cpu);
    super::io::write_fd(cpu, 2, text.as_bytes());
    let exit = read32(cpu, var_at(V_AEXIT_RTN))?;
    if exit != super::cxx::api_address("_exit") {
        let resume = call::here(cpu);
        if call_program(cpu, exit, &[255], C_SIGNAL, resume, &[0, 0]) {
            return None;
        }
    }
    end_process(cpu, 255);
    None
}

/// abort(): SIGABRT's handler if there is one, then "abnormal program
/// termination" and the end, with 3.
pub fn abort(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let handler = state(cpu, S_SIGNALS + 4 * SIGABRT);
    if handler > SIG_IGN {
        set_state(cpu, S_SIGNALS + 4 * SIGABRT, SIG_DFL);
        let resume = call::here(cpu);
        if call_program(cpu, handler, &[SIGABRT], C_SIGNAL, resume, &[0, 1]) {
            return None;
        }
    }
    abnormal_end(cpu);
    None
}

fn abnormal_end(cpu: &mut Cpu) {
    super::io::write_fd(cpu, 2, b"\r\nabnormal program termination\r\n");
    end_process(cpu, 3);
}

/// _purecall(): a pure virtual function was called.
pub fn purecall(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    amsg_exit(cpu, &[25])
}

/// __setusermatherr(f): the program's _matherr, which nothing here calls.
pub fn setusermatherr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_state(cpu, S_MATHERR, args[0]);
    Some(0)
}

/// _set_error_mode(mode): the mode before; 3 asks.
pub fn set_error_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = state(cpu, S_ERROR_MODE);
    match args[0] {
        0..=2 => set_state(cpu, S_ERROR_MODE, args[0]),
        3 => {}
        _ => return Some(EOF),
    }
    Some(old)
}

// Signals.

const SIGINT: u32 = 2;
const SIGILL: u32 = 4;
const SIGFPE: u32 = 8;
const SIGSEGV: u32 = 11;
const SIGTERM: u32 = 15;
const SIGBREAK: u32 = 21;
const SIGABRT: u32 = 22;
const SIG_DFL: u32 = 0;
const SIG_IGN: u32 = 1;
/// SIGFPE's code for raise.
const FPE_EXPLICITGEN: u32 = 0x8C;

fn valid_signal(sig: u32) -> bool {
    matches!(
        sig,
        SIGINT | SIGILL | SIGFPE | SIGSEGV | SIGTERM | SIGBREAK | SIGABRT
    )
}

/// signal(sig, handler): the handler before, or SIG_ERR (-1).
pub fn signal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (sig, handler) = (args[0], args[1]);
    if !valid_signal(sig) || handler == 2 || handler == 3 || handler == 4 {
        set_errno(cpu, EINVAL);
        return Some(EOF);
    }
    let old = state(cpu, S_SIGNALS + 4 * sig);
    set_state(cpu, S_SIGNALS + 4 * sig, handler);
    Some(old)
}

/// raise(sig): its handler called, made SIG_DFL first; with SIG_DFL the
/// end, with 3. 0, or -1 for a signal that isn't one.
pub fn raise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sig = args[0];
    if !valid_signal(sig) {
        return Some(EOF);
    }
    let handler = state(cpu, S_SIGNALS + 4 * sig);
    match handler {
        SIG_IGN => Some(0),
        SIG_DFL => {
            if sig == SIGABRT {
                abnormal_end(cpu);
            } else {
                end_process(cpu, 3);
            }
            None
        }
        _ => {
            set_state(cpu, S_SIGNALS + 4 * sig, SIG_DFL);
            let resume = call::here(cpu);
            let call_args: &[u32] = if sig == SIGFPE {
                &[sig, FPE_EXPLICITGEN]
            } else {
                &[sig]
            };
            if call_program(cpu, handler, call_args, C_SIGNAL, resume, &[0, 0]) {
                None
            } else {
                Some(EOF)
            }
        }
    }
}

/// A signal handler returned: the value to return, and whether the
/// process ends now (abort's).
pub fn signal_returned(cpu: &mut Cpu, _: u32, call: Call) {
    let &[value, end] = call.data.as_slice() else {
        return;
    };
    if end != 0 {
        abnormal_end(cpu);
        return;
    }
    call::finish(cpu, call.resume, value);
}

/// The signal an exception is, for _XcptFilter.
fn signal_of(code: u32) -> Option<u32> {
    match code {
        0xC000_0005 => Some(SIGSEGV),
        0xC000_001D | 0xC000_0096 => Some(SIGILL),
        0xC000_008D..=0xC000_0093 | 0xC000_02B4 | 0xC000_02B5 => Some(SIGFPE),
        _ => None,
    }
}

/// _XcptFilter(code, pointers): the filter around main. An exception
/// with a signal handler calls it and goes on (-1); SIG_IGN goes on; the
/// rest go to UnhandledExceptionFilter.
pub fn xcpt_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (code, pointers) = (args[0], args[1]);
    let handler = signal_of(code).map(|sig| (sig, state(cpu, S_SIGNALS + 4 * sig)));
    match handler {
        Some((_, SIG_IGN)) => Some(EOF),
        Some((sig, handler)) if handler != SIG_DFL => {
            set_state(cpu, S_SIGNALS + 4 * sig, SIG_DFL);
            let resume = call::here(cpu);
            let call_args: &[u32] = if sig == SIGFPE {
                let fpe = match code {
                    0xC000_008D => 0x82,
                    0xC000_008E => 0x83,
                    0xC000_008F => 0x86,
                    0xC000_0090 => 0x81,
                    0xC000_0091 => 0x84,
                    0xC000_0092 => 0x8A,
                    0xC000_0093 => 0x85,
                    _ => 0x8C,
                };
                if let Some(at) = thread_field(cpu, T_FPECODE) {
                    cpu.bus.guest_write_32(at, fpe);
                }
                &[sig, fpe]
            } else {
                &[sig]
            };
            if call_program(cpu, handler, call_args, C_SIGNAL, resume, &[EOF, 0]) {
                None
            } else {
                Some(0)
            }
        }
        _ => kernel32(cpu, "UnhandledExceptionFilter", &[pointers]),
    }
}

// Structured exception handling: _except_handler3, and _except_handler2
// of the code older compilers made.
//
// The frame a function with __try makes for _except_handler3, at
// EBP - 10h, as `frame`:
//   frame - 8   the stack pointer of the function's body
//   frame - 4   EXCEPTION_POINTERS of the exception, for the filters
//   frame + 0   the next frame
//   frame + 4   the handler (_except_handler3)
//   frame + 8   the scope table: 12 bytes for each __try (the enclosing
//               level, the filter or 0 for __finally, the handler)
//   frame + 12  the level the function is in, -1 outside every __try
//
// The one for _except_handler2, at EBP - 38h in DirectX 1's DXSETUP.EXE,
// has the first four fields too, and then:
//   frame + 16  the function's EBP, which its filters and blocks get
//   frame + 20  EXCEPTION_POINTERS of the exception, for the filters
// The function's own code keeps its stack pointer (at EBP - 10h) and loads
// it at the start of a handler. Both handlers run the same search and the
// same unwinding (fixtures/probe-crtdll-startup, on Windows 98 SE).

const UNWINDING: u32 = 0x06;
const TRYLEVEL_NONE: u32 = u32::MAX;
const CONTINUE_SEARCH: u32 = 1;
const CONTINUE_EXECUTION: u32 = 0;

/// What a local unwind does when its `__finally` blocks have run.
const M_RETURN: u32 = 0;
const M_HANDLER: u32 = 1;
const M_LONGJMP: u32 = 2;
/// After RtlUnwind for _global_unwind2: return, with no local unwind.
const M_GLOBAL: u32 = 3;
/// After RtlUnwind for longjmp: the jump buffer's own unwind, then the
/// jump (`unwind_setjmp_frame`).
const M_LONGJMP_GLOBAL: u32 = 4;

/// The registers a handler keeps for its caller.
fn saved_registers(cpu: &Cpu) -> [u32; 4] {
    [cpu.ebx(), cpu.esi(), cpu.edi(), cpu.ebp()]
}

fn restore_registers(cpu: &mut Cpu, regs: &[u32]) {
    cpu.set_ebx(regs[0]);
    cpu.set_esi(regs[1]);
    cpu.set_edi(regs[2]);
    cpu.set_ebp(regs[3]);
}

/// _except_handler3(record, frame, context, dispatcher).
pub fn except_handler3(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let frame = args[1];
    except_handler(cpu, args, frame.wrapping_add(0x10), frame.wrapping_sub(4), 0)
}

/// _except_handler2(record, frame, context, dispatcher), for the older
/// frame.
pub fn except_handler2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let frame = args[1];
    let ebp = read32(cpu, frame.wrapping_add(16))?;
    except_handler(cpu, args, ebp, frame.wrapping_add(20), OLDER)
}

/// What both handlers do, for a function whose EBP is `ebp` and whose
/// filters find the EXCEPTION_POINTERS through the word at `shown`. `kind`
/// is `OLDER` for the older frame.
fn except_handler(cpu: &mut Cpu, args: &[u32], ebp: u32, shown: u32, kind: u32) -> Option<u32> {
    let &[record, frame, ctx, _] = args else {
        unreachable!()
    };
    let flags = read32(cpu, record + 4)?;
    let level = read32(cpu, frame + 12)?;
    read32(cpu, frame + 8)?;
    let resume = call::here(cpu);
    let regs = saved_registers(cpu);
    if flags & UNWINDING != 0 {
        // Unwinding: the frame's __finally blocks, then on.
        let mut d = vec![M_RETURN, frame, TRYLEVEL_NONE, CONTINUE_SEARCH];
        d.extend(regs);
        d.push(ebp);
        local_unwind(cpu, resume, d);
        return None;
    }
    let pointers = cpu.esp().wrapping_sub(8);
    if !cpu.bus.guest_probe(pointers.wrapping_sub(64), 72, true) {
        return None;
    }
    write32(cpu, pointers, record)?;
    write32(cpu, pointers + 4, ctx)?;
    write32(cpu, shown, pointers)?;
    cpu.set_esp(pointers);
    let mut d = vec![record, frame, ctx, level];
    d.extend(regs);
    d.extend([ebp, kind]);
    search(cpu, resume, d);
    None
}

/// The EBP of the function whose frame is d[1], for its filters and
/// blocks: d[8], or in the save state of a build that knew only
/// _except_handler3's frames, 10h after the frame.
fn function_ebp(d: &[u32]) -> u32 {
    d.get(8).copied().unwrap_or(d[1].wrapping_add(0x10))
}

/// d[9] for a frame of _except_handler2's.
const OLDER: u32 = 1;

/// The most levels a search or an unwind goes through: a scope table whose
/// levels go round would never end.
const MAX_LEVELS: usize = 0x1_0000;

/// Call the filter of the level d[3], or of an enclosing one; with none
/// left, return ContinueSearch. `d`: the record, frame, context, level,
/// the caller's registers, the function's EBP and the frame's kind.
fn search(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    let frame = d[1];
    let scope = cpu.bus.guest_read_32(frame + 8);
    for _ in 0..MAX_LEVELS {
        if d[3] == TRYLEVEL_NONE {
            break;
        }
        let entry = scope.wrapping_add(d[3].wrapping_mul(12));
        let filter = cpu.bus.guest_read_32(entry + 4);
        if cpu.bus.guest_faulted() {
            break;
        }
        if filter != 0 {
            cpu.set_ebp(function_ebp(&d));
            if call_program(cpu, filter, &[], C_FILTER, resume, &d) {
                return;
            }
            break;
        }
        d[3] = cpu.bus.guest_read_32(entry);
    }
    restore_registers(cpu, &d[4..8]);
    call::finish(cpu, resume, CONTINUE_SEARCH);
}

/// A filter returned: its handler runs (1), the program goes on where the
/// exception was (-1), or the search goes on (0).
pub fn filter_returned(cpu: &mut Cpu, value: u32, call: Call) {
    let mut d = call.data;
    if d.len() < 8 {
        return;
    }
    let (record, frame, level) = (d[0], d[1], d[3]);
    let _ = record;
    match value as i32 {
        v if v > 0 => {
            // Unwind the frames above this one, then this one's levels
            // within the __try, then the handler.
            let mut u = vec![M_HANDLER, frame, level, 0];
            u.extend_from_slice(&d[4..8]);
            u.extend([function_ebp(&d), d.get(9).copied().unwrap_or(0)]);
            if !global_unwind(cpu, frame, call.resume, &u) {
                restore_registers(cpu, &d[4..8]);
                call::finish(cpu, call.resume, CONTINUE_SEARCH);
            }
        }
        v if v < 0 => {
            restore_registers(cpu, &d[4..8]);
            call::finish(cpu, call.resume, CONTINUE_EXECUTION);
        }
        _ => {
            let scope = cpu.bus.guest_read_32(frame + 8);
            d[3] = cpu.bus.guest_read_32(scope.wrapping_add(12 * level));
            search(cpu, call.resume, d);
        }
    }
}

/// The address of KERNEL32's RtlUnwind.
fn rtl_unwind_address(cpu: &Cpu) -> u32 {
    super::super::kernel32::address_of(cpu, "RtlUnwind")
}

/// RtlUnwind(frame) called, the frames above `frame` unwound; then
/// `rtl_unwound` with `d`.
fn global_unwind(cpu: &mut Cpu, frame: u32, resume: (u32, u32), d: &[u32]) -> bool {
    call_program(
        cpu,
        rtl_unwind_address(cpu),
        &[frame, 0, 0, 0],
        C_UNWOUND,
        resume,
        d,
    )
}

pub fn rtl_unwound(cpu: &mut Cpu, _: u32, call: Call) {
    let d = call.data;
    match d.first() {
        Some(&M_GLOBAL) => {
            restore_registers(cpu, &d[4..8]);
            call::finish(cpu, call.resume, 0);
        }
        Some(&M_LONGJMP_GLOBAL) => unwind_setjmp_frame(cpu, call.resume, d[3], d[4]),
        _ => local_unwind(cpu, call.resume, d),
    }
}

/// Run the `__finally` blocks of the frame d[1] from its level down to
/// the level d[2], then do what d[0] says (`M_RETURN` and the others).
/// `d`: the mode, the frame, the level, a value, four more words, the
/// function's EBP and, for M_HANDLER, the frame's kind.
fn local_unwind(cpu: &mut Cpu, resume: (u32, u32), d: Vec<u32>) {
    let frame = d[1];
    let stop = d[2];
    for _ in 0..MAX_LEVELS {
        let level = cpu.bus.guest_read_32(frame + 12);
        let scope = cpu.bus.guest_read_32(frame + 8);
        if cpu.bus.guest_faulted() || level == stop || level == TRYLEVEL_NONE {
            break;
        }
        let entry = scope.wrapping_add(12 * level);
        let prev = cpu.bus.guest_read_32(entry);
        let filter = cpu.bus.guest_read_32(entry + 4);
        let handler = cpu.bus.guest_read_32(entry + 8);
        if cpu.bus.guest_faulted() {
            break;
        }
        cpu.bus.guest_write_32(frame + 12, prev);
        if filter == 0 {
            cpu.set_ebp(function_ebp(&d));
            let depth = state(cpu, S_ABNORMAL);
            set_state(cpu, S_ABNORMAL, depth + 1);
            if call_program(cpu, handler, &[], C_FINALLY, resume, &d) {
                return;
            }
            set_state(cpu, S_ABNORMAL, depth);
        }
    }
    unwound(cpu, resume, &d);
}

pub fn finally_returned(cpu: &mut Cpu, _: u32, call: Call) {
    let depth = state(cpu, S_ABNORMAL);
    set_state(cpu, S_ABNORMAL, depth.saturating_sub(1));
    local_unwind(cpu, call.resume, call.data);
}

/// The local unwind is done.
fn unwound(cpu: &mut Cpu, resume: (u32, u32), d: &[u32]) {
    let frame = d[1];
    match d[0] {
        M_HANDLER => {
            // The handler of level d[2], in the function's frame, with
            // the level its enclosing one.
            let scope = cpu.bus.guest_read_32(frame + 8);
            let entry = scope.wrapping_add(12 * d[2]);
            let prev = cpu.bus.guest_read_32(entry);
            let handler = cpu.bus.guest_read_32(entry + 8);
            cpu.bus.guest_write_32(frame + 12, prev);
            restore_registers(cpu, &d[4..8]);
            cpu.set_ebp(function_ebp(d));
            if d.get(9) == Some(&OLDER) {
                // The handler starts on the stack as the unwinding left
                // it, and loads the function's stack pointer itself. The
                // calls made above the frame won't return.
                call::unwound_to(cpu, frame);
            } else {
                let esp = cpu.bus.guest_read_32(frame.wrapping_sub(8));
                cpu.set_esp(esp);
                call::unwound_to(cpu, esp);
            }
            cpu.set_eip(handler);
        }
        M_LONGJMP => long_jump(cpu, d[3], d[4]),
        _ => {
            restore_registers(cpu, &d[4..8]);
            call::finish(cpu, resume, d[3]);
        }
    }
}

/// _local_unwind2(frame, level): the frame's __finally blocks down to
/// `level`, for a return or goto out of a __try. The blocks get the
/// caller's EBP, so it serves both kinds of frame.
pub fn local_unwind2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ebp = cpu.ebp();
    unwind_for(cpu, args[0], args[1], ebp)
}

/// Run the `__finally` blocks of `frame` down to `level` with the
/// function's EBP `ebp`, then return.
fn unwind_for(cpu: &mut Cpu, frame: u32, level: u32, ebp: u32) -> Option<u32> {
    read32(cpu, frame + 12)?;
    let resume = call::here(cpu);
    let mut d = vec![M_RETURN, frame, level, 0];
    d.extend(saved_registers(cpu));
    d.push(ebp);
    local_unwind(cpu, resume, d);
    None
}

/// _global_unwind2(frame): RtlUnwind to `frame`.
pub fn global_unwind2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let resume = call::here(cpu);
    let mut d = vec![M_GLOBAL, args[0], 0, 0];
    d.extend(saved_registers(cpu));
    if global_unwind(cpu, args[0], resume, &d) {
        None
    } else {
        Some(0)
    }
}

/// _abnormal_termination(): whether the __finally block running runs for
/// an unwind.
pub fn abnormal_termination(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some((state(cpu, S_ABNORMAL) != 0) as u32)
}

// setjmp and longjmp, on the documented `_JUMP_BUFFER`: EBP, EBX, EDI,
// ESI, ESP, EIP, the exception frame (Registration), its level
// (TryLevel), a cookie, the unwind function and six words of data for
// it. The design is Wine's (dlls/msvcrt/except_i386.c): _setjmp3 marks
// the buffer with the cookie and keeps the unwind function the compiler
// passes, and longjmp unwinds the frames above setjmp's with RtlUnwind,
// then setjmp's own frame: through the buffer's unwind function where
// it has the cookie, through its __finally blocks where it doesn't.
// The fields and the order of the unwinding are those the probe saw
// MSVCRT.DLL 6.00.8337 give.

const JMP_REGISTRATION: u32 = 24;
const JMP_TRYLEVEL: u32 = 28;
const JMP_COOKIE: u32 = 32;
const JMP_UNWIND: u32 = 36;
const JMP_UNWIND_DATA: u32 = 40;
/// The unwind data's words.
const JMP_UNWIND_WORDS: u32 = 6;
/// "VC20", the cookie of a buffer _setjmp3 filled.
const JMP_MAGIC: u32 = 0x5643_3230;

/// The running thread's first exception frame.
fn exception_list(cpu: &mut Cpu) -> u32 {
    let tib = super::super::process(cpu)
        .current_thread()
        .map_or(0, |t| t.tib);
    cpu.bus.guest_read_32(tib)
}

/// Whether `frame` is an exception frame, and not the end of the list.
fn is_frame(frame: u32) -> bool {
    frame != 0 && frame != u32::MAX
}

/// Save the registers as they will be when the call returns, and the
/// thread's first exception frame. That frame's level, or -1 without one.
fn save_jump(cpu: &mut Cpu, buffer: u32) -> Option<u32> {
    let esp = cpu.esp();
    let eip = read32(cpu, esp)?;
    let registration = exception_list(cpu);
    let words = [
        cpu.ebp(),
        cpu.ebx(),
        cpu.edi(),
        cpu.esi(),
        esp + 4,
        eip,
        registration,
    ];
    let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    put(cpu, buffer, &raw)?;
    if is_frame(registration) {
        read32(cpu, registration + 12)
    } else {
        Some(TRYLEVEL_NONE)
    }
}

/// _setjmp(buffer): 0. The buffer gets the registers, the frame and its
/// level, and nothing after them.
pub fn setjmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let level = save_jump(cpu, args[0])?;
    write32(cpu, args[0] + JMP_TRYLEVEL, level)?;
    Some(0)
}

/// _setjmp3(buffer, count, unwind function, level, data...): 0. Of the
/// `count` words after `count`, the first is the unwind function, the
/// second the level, and up to six more the function's data; the fields
/// they don't give keep what they had, but for the function, which is 0
/// then, and the level, which is the frame's. With a count of 1 MSVCRT 6
/// reads the level from 0Ch bytes into the unwind function; compilers
/// pass no such count, and this takes the frame's level, as Wine does.
/// Called outside every exception frame, it takes none of the words, as
/// Wine does: no function, level -1 and the data as it was.
pub fn setjmp3(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[buffer, count] = args else {
        unreachable!()
    };
    let frame_level = save_jump(cpu, buffer)?;
    let words = varargs(cpu, 2);
    let given = if is_frame(exception_list(cpu)) {
        count.min(2 + JMP_UNWIND_WORDS)
    } else {
        0
    };
    let mut extra = Vec::with_capacity(given as usize);
    for i in 0..given {
        extra.push(read32(cpu, words + 4 * i)?);
    }
    write32(cpu, buffer + JMP_COOKIE, JMP_MAGIC)?;
    let unwind = extra.first().copied().unwrap_or(0);
    let level = extra.get(1).copied().unwrap_or(frame_level);
    write32(cpu, buffer + JMP_UNWIND, unwind)?;
    write32(cpu, buffer + JMP_TRYLEVEL, level)?;
    for (i, &word) in extra.iter().skip(2).enumerate() {
        write32(cpu, buffer + JMP_UNWIND_DATA + 4 * i as u32, word)?;
    }
    Some(0)
}

/// longjmp(buffer, value): back to setjmp's return, which returns
/// `value` (1 for 0), the frames since setjmp unwound first.
pub fn longjmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let buffer = args[0];
    let value = if args[1] == 0 { 1 } else { args[1] };
    let registration = read32(cpu, buffer + JMP_REGISTRATION)?;
    let resume = call::here(cpu);
    if registration == 0 {
        long_jump(cpu, buffer, value);
        return None;
    }
    if registration != exception_list(cpu) {
        // The frames above setjmp's go first, all of them where setjmp
        // was called outside every frame (-1), as Wine and MSVCRT 6 do;
        // `rtl_unwound` goes on with `unwind_setjmp_frame`.
        let d = [M_LONGJMP_GLOBAL, registration, 0, buffer, value, 0, 0, 0];
        if global_unwind(cpu, registration, resume, &d) {
            return None;
        }
    }
    unwind_setjmp_frame(cpu, resume, buffer, value);
    None
}

/// The frames above setjmp's are gone: unwind setjmp's own down to the
/// level it was at, then jump.
fn unwind_setjmp_frame(cpu: &mut Cpu, resume: (u32, u32), buffer: u32, value: u32) {
    let registration = cpu.bus.guest_read_32(buffer + JMP_REGISTRATION);
    let level = cpu.bus.guest_read_32(buffer + JMP_TRYLEVEL);
    let marked = cpu.bus.guest_read_32(buffer + JMP_COOKIE) == JMP_MAGIC;
    let unwind = cpu.bus.guest_read_32(buffer + JMP_UNWIND);
    if cpu.bus.guest_faulted() || !is_frame(registration) {
        long_jump(cpu, buffer, value);
        return;
    }
    if !marked {
        // A buffer of _setjmp's: the frame's __finally blocks, then the
        // jump (`unwound`'s M_LONGJMP), with the EBP setjmp saved.
        let ebp = cpu.bus.guest_read_32(buffer);
        let d = vec![
            M_LONGJMP,
            registration,
            level,
            buffer,
            value,
            0,
            0,
            0,
            ebp,
        ];
        local_unwind(cpu, resume, d);
    } else if unwind == 0
        || !call_program(cpu, unwind, &[buffer], C_LONGJMP, resume, &[buffer, value])
    {
        long_jump(cpu, buffer, value);
    }
}

/// The buffer's unwind function returned: the jump.
pub fn longjmp_unwound(cpu: &mut Cpu, _: u32, call: Call) {
    if let [buffer, value] = call.data[..] {
        long_jump(cpu, buffer, value);
    }
}

/// _seh_longjmp_unwind(buffer): the unwind function for a frame of
/// _except_handler3's. It runs the frame's __finally blocks down to the
/// buffer's level, as `_local_unwind2` does. It takes its argument off
/// the stack.
pub fn seh_longjmp_unwind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let registration = read32(cpu, args[0] + JMP_REGISTRATION)?;
    let level = read32(cpu, args[0] + JMP_TRYLEVEL)?;
    let ebp = read32(cpu, args[0])?;
    unwind_for(cpu, registration, level, ebp)
}

/// Back to setjmp's return with the registers it saved.
fn long_jump(cpu: &mut Cpu, buffer: u32, value: u32) {
    let mut words = [0u32; 6];
    for (i, word) in words.iter_mut().enumerate() {
        *word = cpu.bus.guest_read_32(buffer + 4 * i as u32);
    }
    if cpu.bus.guest_faulted() {
        return;
    }
    let [ebp, ebx, edi, esi, esp, eip] = words;
    cpu.set_ebp(ebp);
    cpu.set_ebx(ebx);
    cpu.set_edi(edi);
    cpu.set_esi(esi);
    cpu.set_esp(esp);
    call::unwound_to(cpu, esp);
    cpu.set_eip(eip);
    cpu.set_eax(value);
}

// C++ exceptions, as MSVC lays them out for x86.
//
// A function with try blocks or objects to destroy makes, at EBP - 0Ch,
// as `frame`:
//   frame - 4   the stack pointer of the function's body
//   frame + 0   the next frame
//   frame + 4   its handler: a thunk that loads the function's FuncInfo
//               into EAX and jumps to __CxxFrameHandler
//   frame + 8   its state: which of its objects live, which try it is in
// FuncInfo: a magic number, the count of states, the unwind map (8 bytes
// a state: the state before it and the code that destroys its object),
// the count of try blocks and their map (20 bytes each: the lowest and
// highest state of the try, the highest of its catches, the count of
// catches and where their handlers are). A handler (16 bytes): its
// adjectives, the type it catches (none for "..."), where its object
// goes from EBP, and its code, which returns where the function goes on.
// The ThrowInfo of a throw: its attributes, the object's destructor,
// and the types it can be caught as (28 bytes each: properties, type,
// how to adjust the pointer, size and copy constructor).

/// _EH_prolog, with the handler of a function's frame in EAX: the frame
/// above, made for the function that called it, which code built with
/// Visual C++ 6 calls in place of `push ebp; mov ebp, esp` and the
/// pushes of the frame. It puts the caller's EBP where its own return
/// address was and points EBP there, so [EBP + 4] is the caller's return
/// address as after `push ebp; mov ebp, esp`. Below EBP go the state
/// (-1), the handler and the previous fs:[0]; fs:[0] and ESP point at
/// that frame, at EBP - 0Ch, and EAX holds the return address. The other
/// registers keep their values. It returns with ESP and EBP changed, so
/// it is x86 code (`Conv::Code`). The instructions are Wine's
/// (dlls/msvcrt/except_i386.c, LGPL-2.1+, Copyright 2000 Jon Griffiths,
/// 2002 Alexandre Julliard, 2005 Juan Lang). Windows' MSVCRT.DLL (Windows
/// 98 SE's 6.00.8397, Visual C++ 6's 6.00.8337) has ten, loading fs:[0]
/// through EAX before it pushes it; both leave the same registers and
/// stack.
pub const EH_PROLOG: &[u8] = &[
    0x6A, 0xFF, //                               push -1 (the state)
    0x50, //                                     push eax (the handler)
    0x64, 0xFF, 0x35, 0x00, 0x00, 0x00, 0x00, // push dword fs:[0]
    0x64, 0x89, 0x25, 0x00, 0x00, 0x00, 0x00, // mov fs:[0], esp
    0x8B, 0x44, 0x24, 0x0C, //                   mov eax, [esp+0Ch]
    0x89, 0x6C, 0x24, 0x0C, //                   mov [esp+0Ch], ebp
    0x8D, 0x6C, 0x24, 0x0C, //                   lea ebp, [esp+0Ch]
    0x50, //                                     push eax
    0xC3, //                                     ret
];

/// In the tested Windows 98 SE cases, MSVCRT.DLL's `_chkesp`
/// (6.00.8397.0, ordinal 176) returned with registers, ESP and arithmetic
/// flags unchanged when ZF was set. With ZF clear it raised
/// EXCEPTION_BREAKPOINT with EIP at the breakpoint, ESP 24 bytes below
/// the return address, and EBP 4 bytes below it. The recorded arithmetic
/// flags had PF from the parity of that EBP's low byte and the other
/// arithmetic flags clear.
///
/// The probe found the caller's EDI, ESI, EBX, EDX, EAX and EBP in the
/// frame. With the tested handler and filter continuing, only edits to
/// ECX and arithmetic flags reached the caller. EBP retained its original
/// value in these cases. See fixtures/probe-msvcrt-chkesp.
///
/// This implementation pops the six saved registers, including EBP,
/// from the frame and raises the breakpoint in the program's own x86
/// context (`Conv::Code`).
pub const CHKESP: &[u8] = &[
    0x75, 0x01, //                   jnz the frame
    0xC3, //                         ret
    0x55, //                         push ebp
    0x8B, 0xEC, //                   mov ebp, esp
    0x85, 0xED, //                   test ebp, ebp
    0x50, 0x52, 0x53, 0x56, 0x57, // push eax, edx, ebx, esi, edi
    0xCC, //                         int3
    0x5F, 0x5E, 0x5B, 0x5A, 0x58, // pop edi, esi, ebx, edx, eax
    0x5D, //                         pop ebp
    0xC3, //                         ret
];

pub(super) const CXX_EXCEPTION: u32 = 0xE06D_7363;
pub(super) const CXX_MAGIC: u32 = 0x1993_0520;
/// FuncInfo's magic numbers: MSVC 6's and the two later ones, which add
/// fields after those read here. MSVCRT.DLL of Windows 98 knows only the
/// first and calls terminate() for the others.
const CXX_MAGICS: std::ops::RangeInclusive<u32> = CXX_MAGIC..=0x1993_0522;

/// A handler's adjectives, a catchable type's properties and a throw's
/// attributes.
const HT_CONST: u32 = 0x01;
const HT_VOLATILE: u32 = 0x02;
const HT_REFERENCE: u32 = 0x08;
const CT_SIMPLE: u32 = 0x01;
const CT_BY_REFERENCE: u32 = 0x02;
const CT_VIRTUAL_BASE: u32 = 0x04;
const TI_CONST: u32 = 0x01;
const TI_VOLATILE: u32 = 0x02;

/// At most this many entries of a table are read.
const MAX_ENTRIES: u32 = 0x1000;

/// What `cxx_returned` does next, by the first word of its data.
/// X_RETURN: an unwind's objects destroyed, then ContinueSearch.
const X_RETURN: u32 = 0;
/// The catch's object copied: RtlUnwind.
const X_COPIED: u32 = 1;
/// The frames above unwound: this one's objects in the try destroyed.
const X_GLOBAL: u32 = 2;
/// An object of the frame destroyed: the next, then the catch block.
const X_LOCAL: u32 = 3;
/// The catch block returned: the exception's object destroyed.
const X_CAUGHT: u32 = 4;
/// The object destroyed: on after the try.
const X_DESTROYED: u32 = 5;
/// The thread's translator returned: look for a catch (...).
const X_TRANSLATED: u32 = 6;
/// The exception the translator threw, which nothing here catches, is
/// destroyed: the translator's frames unwind.
const X_DROPPED: u32 = 7;
/// The translator's frames unwound: on with the search for the fault.
const X_LEFT_TRANSLATOR: u32 = 8;
/// A `throw;` left the catch block of the frame `d[D_CATCH_GUARD]`: the
/// search that found that catch goes on.
const X_RETHROWN: u32 = 9;
/// The object of a catch block an exception left is destroyed.
const X_ABANDONED: u32 = 10;
/// The terminate handler returned: abort().
const X_TERMINATED: u32 = 11;
/// The unexpected handler returned: terminate().
const X_UNEXPECTED: u32 = 12;

/// The places in `cxx_returned`'s data: the step, the frame, its
/// FuncInfo, the state to unwind to, the try block and the handler that
/// catches, the exception's object, ThrowInfo and code, where the
/// function goes on, the caller's registers, the thread's exception
/// from before the catch, and the function's saved ESP from before it
/// (a try in the catch block saves the block's own there).
const D_FRAME: usize = 1;
const D_INFO: usize = 2;
const D_TARGET: usize = 3;
const D_TRY: usize = 4;
const D_HANDLER: usize = 5;
const D_OBJECT: usize = 6;
const D_THROW: usize = 7;
const D_CODE: usize = 8;
const D_GO_ON: usize = 9;
const D_REGS: usize = 10;
const D_OUTER: usize = 14;
const D_ESP: usize = 16;
/// The search: the record the handler was called with, the record and
/// context it is for, which differ after a `throw;`, the catch depth and
/// the frame's state, and the try blocks left, as MSVCRT's FindHandler
/// has them.
const D_RAW: usize = 17;
const D_RECORD: usize = 18;
const D_CONTEXT: usize = 19;
const D_DEPTH: usize = 20;
const D_STATE: usize = 21;
const D_NEXT: usize = 22;
const D_END: usize = 23;
/// The frame RtlUnwind stops at if not the function's: the guard of the
/// catch block the search started in.
const D_MARKER: usize = 24;
/// The guard frame of the translator whose exception this is, if any.
const D_TRANSLATOR: usize = 25;
/// The guard frame of the catch block this search runs for, if any.
const D_CATCH_GUARD: usize = 26;
/// Where the handler returns to, for a search that survives its stub.
const D_RESUME: usize = 27;
const D_LEN: usize = 29;

/// The guard frame around a call of the translator, on the stack: the
/// next frame and the handler, whether RtlUnwind passed the guard, then
/// the search that called the translator.
const G_NEXT: u32 = 0;
const G_UNWOUND: u32 = 8;
const G_SEARCH: u32 = 12;
const GUARD_SIZE: u32 = G_SEARCH + 4 * D_LEN as u32;
/// EXCEPTION_POINTERS, which go below the guard.
const POINTERS_SIZE: u32 = 8;
/// What a call of RtlUnwind pushes: four arguments and the return address.
const RTL_UNWIND_CALL: u32 = 20;

/// The guard frame around a catch block, on the stack: the next frame and
/// the handler, then the search that found the catch. MSVCRT has two
/// frames here, `_CallCatchBlock`'s __try and its guard, and this one does
/// the work of both, the guard's first.
const K_SEARCH: u32 = 8;
const CATCH_GUARD_SIZE: u32 = K_SEARCH + 4 * D_LEN as u32;

/// Write the search `d` at `at`.
fn store_search(cpu: &mut Cpu, at: u32, d: &[u32]) -> Option<()> {
    for (i, &word) in d.iter().enumerate() {
        write32(cpu, at + 4 * i as u32, word)?;
    }
    Some(())
}

/// The search written at `at`.
fn load_search(cpu: &mut Cpu, at: u32) -> Vec<u32> {
    (0..D_LEN as u32)
        .map(|i| cpu.bus.guest_read_32(at + 4 * i))
        .collect()
}

/// __CxxFrameHandler(record, frame, context, dispatcher), with the
/// function's FuncInfo in EAX: a catch of the function's that takes the
/// exception runs, after the frames above are unwound, and the function
/// goes on after it; otherwise ContinueSearch. Unwinding, the frame's
/// objects are destroyed. A catch (...) takes exceptions other than C++
/// ones too, as with MSVC 6. For one of those, in a function with a try
/// block, the thread's translator runs first, whatever state the function
/// is in: once for this frame, and once for the guard of each of its
/// catch blocks the exception is in.
pub fn cxx_frame_handler(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[record, frame, context, _] = args else {
        unreachable!()
    };
    let mut d = vec![0; D_LEN];
    d[D_FRAME] = frame;
    d[D_INFO] = cpu.eax();
    d[D_RAW] = record;
    d[D_RECORD] = record;
    d[D_CONTEXT] = context;
    frame_handler(cpu, d)
}

/// MSVCRT's __InternalCxxFrameHandler, for the frame, FuncInfo, record
/// and catch depth in `d`.
fn frame_handler(cpu: &mut Cpu, mut d: Vec<u32>) -> Option<u32> {
    let info = d[D_INFO];
    let record = d[D_RECORD];
    // A table that isn't one is terminate(), in an unwind too.
    let magic = read32(cpu, info)?;
    if !CXX_MAGICS.contains(&magic) {
        return terminate(cpu, &[]);
    }
    let code = read32(cpu, record)?;
    let flags = read32(cpu, record + 4)?;
    let resume = call::here(cpu);
    d[D_CODE] = code;
    d[D_RESUME] = resume.0;
    d[D_RESUME + 1] = resume.1;
    d[D_REGS..D_OUTER].copy_from_slice(&saved_registers(cpu));
    if flags & UNWINDING != 0 {
        d[0] = X_RETURN;
        d[D_TARGET] = TRYLEVEL_NONE;
        cxx_unwind(cpu, resume, d);
        return None;
    }
    // With no try block, nothing happens in this function.
    if read32(cpu, info + 12)? == 0 {
        return Some(CONTINUE_SEARCH);
    }
    // Built with /EHs, the function handles C++ exceptions only (FuncInfo's
    // EHFlags, in MSVC 8's and later): neither the translator nor its
    // catch (...) sees another.
    let foreign = thrown(cpu, record)?.is_none() && !rethrow(cpu, record)?;
    if foreign && magic >= 0x1993_0522 && read32(cpu, info + 32)? & 1 != 0 {
        return Some(CONTINUE_SEARCH);
    }
    find_handler(cpu, resume, d)
}

/// MSVCRT's FindHandler: on towards the catch that takes the exception,
/// or `end_search`. For a `throw;` the search is for the exception the
/// running catch block took, with its record and context.
fn find_handler(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) -> Option<u32> {
    let state = read32(cpu, d[D_FRAME] + 8)? as i32;
    let states = read32(cpu, d[D_INFO] + 4)? as i32;
    if state < -1 || state >= states {
        return terminate(cpu, &[]);
    }
    d[D_STATE] = state as u32;
    if rethrow(cpu, d[D_RECORD])? {
        let at = thread_field(cpu, T_CXX)?;
        let current = read32(cpu, at)?;
        if current == 0 {
            end_search(cpu, resume, d);
            return None;
        }
        d[D_RECORD] = current;
        d[D_CONTEXT] = read32(cpu, at + 4)?;
        if !cpu.bus.guest_probe(current, 1, false) || rethrow(cpu, current)? {
            return terminate(cpu, &[]);
        }
        d[D_CODE] = read32(cpu, current)?;
    }
    let found = thrown(cpu, d[D_RECORD])?;
    let Some(range) = try_range(cpu, d[D_INFO], d[D_DEPTH], state)? else {
        return terminate(cpu, &[]);
    };
    (d[D_NEXT], d[D_END]) = range;
    match found {
        Some((object, throw)) => {
            d[D_OBJECT] = object;
            d[D_THROW] = throw;
        }
        // In a translator's guard, an exception that isn't C++.
        None if d[D_TRANSLATOR] != 0 => return terminate(cpu, &[]),
        None => {
            let at = thread_field(cpu, T_SE_TRANSLATOR);
            let translator = at.map_or(Some(0), |at| read32(cpu, at))?;
            d[0] = X_TRANSLATED;
            if translator != 0 && translate(cpu, translator, resume, &d)? {
                return None;
            }
        }
    }
    if !search_tries(cpu, resume, d.clone())? {
        end_search(cpu, resume, d);
    }
    None
}

/// The search of the frame found no catch, or none that kept the
/// exception. In a translator's guard its exception is destroyed and the
/// translator is left. In a catch block's guard a `throw;` leaves the
/// block. Otherwise the handler returns ContinueSearch.
fn end_search(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    if d[D_TRANSLATOR] != 0 {
        d[0] = X_DROPPED;
        let destructor = match d[D_THROW] {
            0 => 0,
            throw => cpu.bus.guest_read_32(throw + 4),
        };
        cpu.set_ecx(d[D_OBJECT]);
        if destructor == 0 || !call_program(cpu, destructor, &[], C_CXX, resume, &d) {
            unwind_translator(cpu, resume, d);
        }
        return;
    }
    if d[D_CATCH_GUARD] != 0 && rethrow(cpu, d[D_RAW]) == Some(true) {
        d[0] = X_RETHROWN;
        let args = [d[D_CATCH_GUARD], 0, 0, 0];
        if !call_program(cpu, rtl_unwind_address(cpu), &args, C_CXX, resume, &d) {
            super::super::fatal(cpu, "a C++ exception, and its stack is gone", None);
        }
        return;
    }
    restore_registers(cpu, &d[D_REGS..D_OUTER]);
    call::finish(cpu, resume, CONTINUE_SEARCH);
}

/// Call the translator for the exception of the search `d`, which reach
/// it on the stack, inside a guard frame as MSVCRT's _CallSETranslator
/// makes: `translator_guard` deals with what the translator raises.
/// False, with nothing changed, if the stack isn't there.
fn translate(cpu: &mut Cpu, translator: u32, resume: (u32, u32), d: &[u32]) -> Option<bool> {
    let at = cpu.esp().wrapping_sub(POINTERS_SIZE + GUARD_SIZE);
    // Room for the call's arguments and return address too.
    let bottom = at.wrapping_sub(12);
    let size = POINTERS_SIZE + GUARD_SIZE + 12;
    if !cpu.bus.guest_probe(bottom, size as usize, true) {
        return Some(false);
    }
    let guard = at + POINTERS_SIZE;
    write32(cpu, at, d[D_RECORD])?;
    write32(cpu, at + 4, d[D_CONTEXT])?;
    let next = seh::handlers(cpu);
    write32(cpu, guard + G_NEXT, next)?;
    write32(cpu, guard + 4, own_handler("__TranslatorGuardHandler"))?;
    write32(cpu, guard + G_UNWOUND, 0)?;
    store_search(cpu, guard + G_SEARCH, d)?;
    cpu.set_esp(at);
    seh::set_handlers(cpu, guard);
    let args = [d[D_CODE], at];
    Some(call_program(cpu, translator, &args, C_CXX, resume, d))
}

/// Where the function of this DLL called `name` is.
fn own_handler(name: &str) -> u32 {
    let index = super::DLL
        .apis
        .iter()
        .position(|api| api.name == name)
        .expect("MSVCRT has its guard handlers");
    stub_address(dll_index(), index)
}

/// The handler of the frame around a translator, which the search for an
/// exception the translator raised gets to first. A C++ exception is
/// looked for in the function the translator runs for, at its catch
/// depth, and no further: a catch there takes it, and with none it is
/// destroyed, the translator's frames unwind and the search for the fault
/// ends in this frame, with no catch (...) of that depth taking the
/// fault. Anything else ends the program: terminate().
pub fn translator_guard(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[record, guard, context, _] = args else {
        unreachable!()
    };
    if read32(cpu, record + 4)? & UNWINDING != 0 {
        write32(cpu, guard + G_UNWOUND, 1)?;
        return Some(CONTINUE_SEARCH);
    }
    // RtlUnwind's call needs this stack, and the destructor's smaller one
    // part of it. A missing page runs this stub again from here; after the
    // search there is no stub left to run again.
    let bottom = cpu.esp().wrapping_sub(RTL_UNWIND_CALL);
    if !cpu.bus.guest_probe(bottom, RTL_UNWIND_CALL as usize, true) {
        return None;
    }
    let outer = load_search(cpu, guard + G_SEARCH);
    let mut d = vec![0; D_LEN];
    d[D_FRAME] = outer[D_FRAME];
    d[D_INFO] = outer[D_INFO];
    d[D_DEPTH] = outer[D_DEPTH];
    d[D_MARKER] = outer[D_MARKER];
    d[D_RAW] = record;
    d[D_RECORD] = record;
    d[D_CONTEXT] = context;
    d[D_TRANSLATOR] = guard;
    frame_handler(cpu, d)
}

/// RtlUnwind to the guard frame `d[D_TRANSLATOR]`, unless that was done,
/// then back to the search that called the translator. `translator_guard`
/// made sure of the stack.
fn unwind_translator(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    let guard = d[D_TRANSLATOR];
    if cpu.bus.guest_read_32(guard + G_UNWOUND) != 0 {
        leave_translator(cpu, guard);
        return;
    }
    d[0] = X_LEFT_TRANSLATOR;
    let args = [guard, 0, 0, 0];
    if !call_program(cpu, rtl_unwind_address(cpu), &args, C_CXX, resume, &d) {
        super::super::fatal(cpu, "a C++ exception, and its stack is gone", None);
    }
}

/// The translator's frames are gone: the frame it ran for has no catch
/// left for the exception it was called for.
fn leave_translator(cpu: &mut Cpu, guard: u32) {
    let next = cpu.bus.guest_read_32(guard + G_NEXT);
    let d = load_search(cpu, guard + G_SEARCH);
    let resume = (d[D_RESUME], d[D_RESUME + 1]);
    seh::set_handlers(cpu, next);
    call::unwound_to(cpu, resume.1);
    cpu.set_esp(resume.1);
    end_search(cpu, resume, d);
}

/// _set_se_translator(function): the thread's translator of exceptions
/// other than C++ ones; returns the one before it.
pub fn set_se_translator(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = thread_field(cpu, T_SE_TRANSLATOR)?;
    let old = read32(cpu, at)?;
    write32(cpu, at, args[0])?;
    Some(old)
}

/// set_terminate(function): the thread's terminate handler; returns the
/// one before it.
pub fn set_terminate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = thread_field(cpu, T_TERMINATE)?;
    let old = read32(cpu, at)?;
    write32(cpu, at, args[0])?;
    Some(old)
}

/// set_unexpected(function): the thread's unexpected handler; returns the
/// one before it.
pub fn set_unexpected(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = thread_field(cpu, T_UNEXPECTED)?;
    let old = read32(cpu, at)?;
    write32(cpu, at, args[0])?;
    Some(old)
}

/// terminate(): the thread's terminate handler, inside a frame that makes
/// anything it raises the end of the program, then abort().
pub fn terminate(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let at = thread_field(cpu, T_TERMINATE)?;
    let handler = read32(cpu, at)?;
    if handler == 0 {
        return abort(cpu, &[]);
    }
    let at = cpu.esp().wrapping_sub(8);
    let next = seh::handlers(cpu);
    write32(cpu, at, next)?;
    write32(cpu, at + 4, own_handler("__TerminateGuardHandler"))?;
    cpu.set_esp(at);
    seh::set_handlers(cpu, at);
    let resume = call::here(cpu);
    let mut d = vec![0; D_LEN];
    d[0] = X_TERMINATED;
    if call_program(cpu, handler, &[], C_CXX, resume, &d) {
        return None;
    }
    abort(cpu, &[])
}

/// The handler of the frame `terminate` puts around its handler.
pub fn terminate_guard(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if read32(cpu, args[0] + 4)? & UNWINDING != 0 {
        return Some(CONTINUE_SEARCH);
    }
    abort(cpu, &[])
}

/// unexpected(): the thread's unexpected handler, if it has one, then
/// terminate().
pub fn unexpected(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let at = thread_field(cpu, T_UNEXPECTED)?;
    let handler = read32(cpu, at)?;
    let resume = call::here(cpu);
    let mut d = vec![0; D_LEN];
    d[0] = X_UNEXPECTED;
    if handler != 0 && call_program(cpu, handler, &[], C_CXX, resume, &d) {
        return None;
    }
    terminate(cpu, &[])
}

/// Where `cxx_unhandled_filter` is.
pub fn cxx_unhandled_filter_address() -> u32 {
    own_handler("__CxxUnhandledExceptionFilter")
}

/// The filter MSVCRT.DLL sets when it loads, in place of the one there
/// was: terminate() for a C++ exception nothing took. For any other
/// exception, a record with the C++ code but not its three parameters
/// and magic number among them, it calls the filter that was there
/// before it loaded, if there was one, and returns what that returns,
/// as Windows 98 SE's does (fixtures/probe-msvcrt-filter, `crtuef2.c`'s
/// step 4). With none it returns 0, and the process ends as it does with
/// no filter.
pub fn cxx_unhandled_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let record = read32(cpu, args[0])?;
    if read32(cpu, record)? == CXX_EXCEPTION
        && read32(cpu, record + 16)? == 3
        && read32(cpu, record + 20)? == CXX_MAGIC
    {
        return terminate(cpu, &[]);
    }
    let previous = read32(cpu, state_at(S_PREV_FILTER))?;
    if previous != 0 {
        let resume = call::here(cpu);
        if call_program(cpu, previous, &[args[0]], C_PREV_FILTER, resume, &[]) {
            return None;
        }
    }
    Some(0)
}

/// The filter there was before MSVCRT.DLL loaded returned `value`, which
/// MSVCRT's filter returns.
pub fn previous_filter_returned(cpu: &mut Cpu, value: u32, call: Call) {
    call::finish(cpu, call.resume, value);
}

/// Whether the record at `record` is a `throw;`: a C++ exception with no
/// ThrowInfo.
fn rethrow(cpu: &mut Cpu, record: u32) -> Option<bool> {
    Some(
        read32(cpu, record)? == CXX_EXCEPTION
            && read32(cpu, record + 16)? == 3
            && read32(cpu, record + 20)? == CXX_MAGIC
            && read32(cpu, record + 28)? == 0,
    )
}

/// The object and ThrowInfo of a C++ exception, None for another and for
/// a `throw;`. A record with code E06D7363h and another shape counts as
/// another.
fn thrown(cpu: &mut Cpu, record: u32) -> Option<Option<(u32, u32)>> {
    if read32(cpu, record)? != CXX_EXCEPTION || read32(cpu, record + 16)? != 3 {
        return Some(None);
    }
    if read32(cpu, record + 20)? != CXX_MAGIC {
        return Some(None);
    }
    let throw = read32(cpu, record + 28)?;
    Some((throw != 0).then_some((read32(cpu, record + 24)?, throw)))
}

/// The try blocks of the function, first and past the last, at catch
/// depth `depth` in `state`, as MSVCRT's GetRangeOfTrysToCheck counts
/// them. The map has inner try blocks first, so each try whose catch block
/// `state` is in divides it: the tries after the last of those are the
/// ones around all those catches (depth 0), those before it and after the
/// one before are in its catch block (depth 1), and so on. None if the
/// table has no such range, which is terminate().
fn try_range(cpu: &mut Cpu, info: u32, depth: u32, state: i32) -> Option<Option<(u32, u32)>> {
    let tries = read32(cpu, info + 12)?;
    let map = read32(cpu, info + 16)?;
    let (mut at, mut end, mut last) = (tries, tries, tries);
    let mut left = depth as i32;
    while left >= 0 {
        if at == u32::MAX {
            return Some(None);
        }
        at = at.wrapping_sub(1);
        let entry = map.wrapping_add(20u32.wrapping_mul(at));
        let divides = at == u32::MAX
            || (read32(cpu, entry + 4)? as i32) < state && state <= read32(cpu, entry + 8)? as i32;
        if divides {
            left -= 1;
            end = last;
            last = at;
        }
    }
    let start = at.wrapping_add(1);
    Some((end <= tries && start <= end).then_some((start, end)))
}

/// Go through the try blocks left in the search for one the frame's state
/// is in with a catch that takes the exception, and on towards it. False
/// if there is none.
fn search_tries(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) -> Option<bool> {
    let map = read32(cpu, d[D_INFO] + 16)?;
    let state = d[D_STATE] as i32;
    let throw = d[D_THROW];
    let mut types = Vec::new();
    if throw != 0 {
        let list = read32(cpu, throw + 12)?;
        let n = read32(cpu, list)?.min(MAX_ENTRIES);
        for i in 0..n {
            types.push(read32(cpu, list + 4 + 4 * i)?);
        }
    }
    for i in d[D_NEXT]..d[D_END].min(MAX_ENTRIES) {
        let entry = map.wrapping_add(20 * i);
        let low = read32(cpu, entry)? as i32;
        let high = read32(cpu, entry + 4)? as i32;
        if !(low..=high).contains(&state) {
            continue;
        }
        let catches = read32(cpu, entry + 12)?.min(MAX_ENTRIES);
        let handlers = read32(cpu, entry + 16)?;
        for c in 0..catches {
            let handler = handlers.wrapping_add(16 * c);
            // For an exception other than C++ only the try's last handler
            // counts, which is a catch (...) if the try has one.
            if throw == 0 {
                if c + 1 == catches && catches_all(cpu, handler)? {
                    d[D_NEXT] = i + 1;
                    return take_exception(cpu, resume, d, entry, handler, None);
                }
                continue;
            }
            for &catchable in &types {
                if type_matches(cpu, handler, catchable, throw)? {
                    d[D_NEXT] = i + 1;
                    let catchable = Some(catchable);
                    return take_exception(cpu, resume, d, entry, handler, catchable);
                }
            }
        }
    }
    Some(false)
}

/// Go on towards the catch at `handler` of the try at `entry`.
fn take_exception(
    cpu: &mut Cpu,
    resume: (u32, u32),
    mut d: Vec<u32>,
    entry: u32,
    handler: u32,
    catchable: Option<u32>,
) -> Option<bool> {
    d[D_TRY] = entry;
    d[D_HANDLER] = handler;
    d[D_TARGET] = read32(cpu, entry)?;
    if !catch_object(cpu, resume, &mut d, catchable)? {
        unwind_above(cpu, resume, d);
    }
    Some(true)
}

/// The name of the type whose descriptor is at `at`.
fn type_name(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    cstr_n(cpu, at.wrapping_add(8), 0x400)
}

/// Whether the handler at `handler` is a catch (...).
fn catches_all(cpu: &mut Cpu, handler: u32) -> Option<bool> {
    let ty = read32(cpu, handler + 4)?;
    Some(ty == 0 || type_name(cpu, ty)?.is_empty())
}

/// Whether the handler at `handler` takes the type at `catchable` of
/// the throw whose ThrowInfo is at `throw`: the same type, by reference
/// if it can only be caught so, with the throw's const and volatile.
fn type_matches(cpu: &mut Cpu, handler: u32, catchable: u32, throw: u32) -> Option<bool> {
    if catches_all(cpu, handler)? {
        return Some(true);
    }
    let adjectives = read32(cpu, handler)?;
    let ty = read32(cpu, handler + 4)?;
    let properties = read32(cpu, catchable)?;
    let caught = read32(cpu, catchable + 4)?;
    if ty != caught && type_name(cpu, ty)? != type_name(cpu, caught)? {
        return Some(false);
    }
    let attributes = read32(cpu, throw)?;
    Some(
        (properties & CT_BY_REFERENCE == 0 || adjectives & HT_REFERENCE != 0)
            && (attributes & TI_CONST == 0 || adjectives & HT_CONST != 0)
            && (attributes & TI_VOLATILE == 0 || adjectives & HT_VOLATILE != 0),
    )
}

/// `object` as the type at `catchable`: moved by the type's offset in
/// it, and through the virtual base table where it is a virtual base.
fn adjust(cpu: &mut Cpu, object: u32, catchable: u32) -> Option<u32> {
    let member = read32(cpu, catchable + 8)?;
    let base = read32(cpu, catchable + 12)? as i32;
    let mut at = object.wrapping_add(member);
    if base >= 0 {
        let table = read32(cpu, object.wrapping_add(base as u32))?;
        let entry = read32(cpu, catchable + 16)?;
        let offset = read32(cpu, table.wrapping_add(entry))?;
        at = at.wrapping_add(offset).wrapping_add(base as u32);
    }
    Some(at)
}

/// Copy `len` bytes from `from` to `to`.
fn copy_bytes(cpu: &mut Cpu, from: u32, to: u32, len: u32) -> Option<()> {
    let data = bytes(cpu, from, len.min(0x1_0000))?;
    put(cpu, to, &data)
}

/// Put the exception's object where the catch has its variable: a
/// reference to it, a copy of its bytes, or one its copy constructor
/// makes. True when the constructor was called, which goes on in
/// `cxx_returned`.
fn catch_object(
    cpu: &mut Cpu,
    resume: (u32, u32),
    d: &mut [u32],
    catchable: Option<u32>,
) -> Option<bool> {
    let handler = d[D_HANDLER];
    let Some(catchable) = catchable else {
        return Some(false);
    };
    let adjectives = read32(cpu, handler)?;
    let place = read32(cpu, handler + 8)?;
    if catches_all(cpu, handler)? || place == 0 {
        return Some(false);
    }
    let to = d[D_FRAME].wrapping_add(12).wrapping_add(place);
    let object = d[D_OBJECT];
    let properties = read32(cpu, catchable)?;
    let size = read32(cpu, catchable + 20)?;
    if adjectives & HT_REFERENCE != 0 {
        let at = adjust(cpu, object, catchable)?;
        write32(cpu, to, at)?;
    } else if properties & CT_SIMPLE != 0 {
        copy_bytes(cpu, object, to, size)?;
        if size == 4 {
            let pointer = read32(cpu, to)?;
            if pointer != 0 {
                let at = adjust(cpu, pointer, catchable)?;
                write32(cpu, to, at)?;
            }
        }
    } else {
        let from = adjust(cpu, object, catchable)?;
        let copy = read32(cpu, catchable + 24)?;
        if copy == 0 {
            copy_bytes(cpu, from, to, size)?;
        } else {
            let args: &[u32] = if properties & CT_VIRTUAL_BASE != 0 {
                &[from, 1]
            } else {
                &[from]
            };
            d[0] = X_COPIED;
            cpu.set_ecx(to);
            return Some(call_program(cpu, copy, args, C_CXX, resume, d));
        }
    }
    Some(false)
}

/// __CxxLongjmpUnwind(buffer): the unwind function C++ code passes
/// _setjmp3, with the function's FuncInfo as the first word of data. As
/// in Wine, it destroys the objects of the frame setjmp was called in
/// that were made after setjmp: those of the states from the frame's
/// state now down to the buffer's level, by the frame's unwind map, as
/// an exception's unwind destroys them. It takes its argument off the
/// stack.
pub fn cxx_longjmp_unwind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let frame = read32(cpu, args[0] + JMP_REGISTRATION)?;
    let state = read32(cpu, args[0] + JMP_TRYLEVEL)?;
    let info = read32(cpu, args[0] + JMP_UNWIND_DATA)?;
    let resume = call::here(cpu);
    // A step of `cxx_returned` that returns when the objects are gone.
    let mut d = vec![0; D_LEN];
    d[0] = X_RETURN;
    (d[D_FRAME], d[D_INFO], d[D_TARGET]) = (frame, info, state);
    (d[D_RESUME], d[D_RESUME + 1]) = resume;
    d[D_REGS..D_OUTER].copy_from_slice(&saved_registers(cpu));
    cxx_unwind(cpu, resume, d);
    None
}

/// RtlUnwind to the frame that catches or the guard the search started
/// in, then the function's objects in the try.
fn unwind_above(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    d[0] = X_GLOBAL;
    let target = if d[D_MARKER] != 0 {
        d[D_MARKER]
    } else {
        d[D_FRAME]
    };
    if !call_program(
        cpu,
        rtl_unwind_address(cpu),
        &[target, 0, 0, 0],
        C_CXX,
        resume,
        &d,
    ) {
        super::super::fatal(cpu, "a C++ exception, and its stack is gone", None);
    }
}

/// Destroy the frame's objects from its state down to d[D_TARGET], each
/// with the code its state's entry of the unwind map has, then return
/// ContinueSearch (X_RETURN) or call the catch block. A state outside the
/// map is terminate().
fn cxx_unwind(cpu: &mut Cpu, resume: (u32, u32), d: Vec<u32>) {
    let (frame, info) = (d[D_FRAME], d[D_INFO]);
    let target = d[D_TARGET] as i32;
    let states = cpu.bus.guest_read_32(info + 4) as i32;
    let map = cpu.bus.guest_read_32(info + 8);
    for _ in 0..MAX_ENTRIES {
        let state = cpu.bus.guest_read_32(frame + 8) as i32;
        if cpu.bus.guest_faulted() || state == target || states == 0 {
            break;
        }
        if state < 0 || state >= states {
            terminate(cpu, &[]);
            return;
        }
        let entry = map.wrapping_add((state as u32).wrapping_mul(8));
        let before = cpu.bus.guest_read_32(entry);
        let action = cpu.bus.guest_read_32(entry + 4);
        if cpu.bus.guest_faulted() {
            break;
        }
        cpu.bus.guest_write_32(frame + 8, before);
        if action != 0 {
            cpu.set_ebp(frame + 12);
            if call_program(cpu, action, &[], C_CXX, resume, &d) {
                return;
            }
            break;
        }
    }
    if d[0] == X_RETURN {
        restore_registers(cpu, &d[D_REGS..D_OUTER]);
        call::finish(cpu, resume, CONTINUE_SEARCH);
    } else {
        call_catch(cpu, resume, d);
    }
}

/// Call the catch block, in the state after its try, inside a guard
/// frame, with the thread's exception this one for a `throw;` in it.
fn call_catch(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    let frame = d[D_FRAME];
    let high = cpu.bus.guest_read_32(d[D_TRY] + 4);
    let block = cpu.bus.guest_read_32(d[D_HANDLER] + 12);
    cpu.bus.guest_write_32(frame + 8, high.wrapping_add(1));
    d[D_ESP] = cpu.bus.guest_read_32(frame.wrapping_sub(4));
    if let Some(at) = thread_field(cpu, T_CXX) {
        d[D_OUTER] = cpu.bus.guest_read_32(at);
        d[D_OUTER + 1] = cpu.bus.guest_read_32(at + 4);
        cpu.bus.guest_write_32(at, d[D_RECORD]);
        cpu.bus.guest_write_32(at + 4, d[D_CONTEXT]);
    }
    d[0] = X_CAUGHT;
    cpu.set_ebp(frame + 12);
    let guard = cpu.esp().wrapping_sub(CATCH_GUARD_SIZE);
    let there = cpu.bus.guest_probe(guard, CATCH_GUARD_SIZE as usize, true);
    let next = seh::handlers(cpu);
    let handler = own_handler("__CatchGuardHandler");
    if there {
        cpu.bus.guest_write_32(guard, next);
        cpu.bus.guest_write_32(guard + 4, handler);
        store_search(cpu, guard + K_SEARCH, &d);
        cpu.set_esp(guard);
        seh::set_handlers(cpu, guard);
    }
    if !there || cpu.bus.guest_faulted() || !call_program(cpu, block, &[], C_CXX, resume, &d) {
        super::super::fatal(cpu, "a C++ exception, and its catch block is gone", None);
    }
}

/// The handler of the frame around a catch block. For an exception raised
/// in the block it looks at the try blocks in the catch block, one catch
/// depth in, with the translator's call that belongs to them, then a
/// `throw;` leaves the block and the search that found its catch goes on.
/// An unwind ends the block as its return does.
pub fn catch_guard(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[record, guard, context, _] = args else {
        unreachable!()
    };
    let outer = load_search(cpu, guard + K_SEARCH);
    if read32(cpu, record + 4)? & UNWINDING != 0 {
        leave_catch(cpu, &outer);
        let resume = call::here(cpu);
        let mut d = vec![0; D_LEN];
        d[0] = X_ABANDONED;
        d[D_REGS..D_OUTER].copy_from_slice(&saved_registers(cpu));
        let destructor = match outer[D_THROW] {
            0 => 0,
            throw => read32(cpu, throw + 4)?,
        };
        cpu.set_ecx(outer[D_OBJECT]);
        if destructor != 0 && call_program(cpu, destructor, &[], C_CXX, resume, &d) {
            return None;
        }
        restore_registers(cpu, &d[D_REGS..D_OUTER]);
        return Some(CONTINUE_SEARCH);
    }
    let mut d = vec![0; D_LEN];
    d[D_FRAME] = outer[D_FRAME];
    d[D_INFO] = outer[D_INFO];
    d[D_DEPTH] = outer[D_DEPTH] + 1;
    d[D_MARKER] = guard;
    d[D_CATCH_GUARD] = guard;
    d[D_RAW] = record;
    d[D_RECORD] = record;
    d[D_CONTEXT] = context;
    frame_handler(cpu, d)
}

/// What the end of a catch block restores: the function's saved ESP and
/// the thread's exception from before the catch.
fn leave_catch(cpu: &mut Cpu, d: &[u32]) {
    cpu.bus.guest_write_32(d[D_FRAME].wrapping_sub(4), d[D_ESP]);
    if let Some(at) = thread_field(cpu, T_CXX) {
        cpu.bus.guest_write_32(at, d[D_OUTER]);
        cpu.bus.guest_write_32(at + 4, d[D_OUTER + 1]);
    }
}

/// The catch block returned where the function goes on: the exception's
/// object destroyed, by its destructor where it has one.
fn destroy_object(cpu: &mut Cpu, resume: (u32, u32), mut d: Vec<u32>) {
    leave_catch(cpu, &d);
    d[0] = X_DESTROYED;
    if d[D_THROW] != 0 {
        let destructor = cpu.bus.guest_read_32(d[D_THROW] + 4);
        if !cpu.bus.guest_faulted() && destructor != 0 {
            cpu.set_ecx(d[D_OBJECT]);
            if call_program(cpu, destructor, &[], C_CXX, resume, &d) {
                return;
            }
        }
    }
    go_on(cpu, &d);
}

/// On in the function after its try, with its stack and frame.
fn go_on(cpu: &mut Cpu, d: &[u32]) {
    let frame = d[D_FRAME];
    let esp = d[D_ESP];
    let head = if d[D_MARKER] != 0 { d[D_MARKER] } else { frame };
    let tib = super::super::process(cpu)
        .current_thread()
        .map_or(0, |t| t.tib);
    cpu.bus.guest_write_32(tib, head);
    if let Some(thread) = super::super::process(cpu).current_thread_mut() {
        thread.fault.clear();
    }
    cpu.set_ebp(frame + 12);
    cpu.set_esp(esp);
    call::unwound_to(cpu, esp);
    cpu.set_eip(d[D_GO_ON]);
}

/// A `throw;` left the catch block of the guard `guard`, whose search goes
/// on where the catch was found, for the exception it was for: with the
/// next try block, then ContinueSearch for it, so that outer frames see
/// that exception's record. The block's object lives on with it.
fn left_by_rethrow(cpu: &mut Cpu, guard: u32) {
    let next = cpu.bus.guest_read_32(guard);
    let d = load_search(cpu, guard + K_SEARCH);
    leave_catch(cpu, &d);
    let resume = (d[D_RESUME], d[D_RESUME + 1]);
    seh::set_handlers(cpu, next);
    call::unwound_to(cpu, resume.1);
    cpu.set_esp(resume.1);
    if search_tries(cpu, resume, d.clone()) != Some(true) {
        end_search(cpu, resume, d);
    }
}

/// A call `cxx_frame_handler` made returned: its next step.
pub fn cxx_returned(cpu: &mut Cpu, value: u32, call: Call) {
    let mut d = call.data;
    if d.len() != D_LEN {
        return;
    }
    match d[0] {
        X_COPIED => unwind_above(cpu, call.resume, d),
        X_GLOBAL => {
            d[0] = X_LOCAL;
            cxx_unwind(cpu, call.resume, d);
        }
        X_CAUGHT => {
            d[D_GO_ON] = value;
            destroy_object(cpu, call.resume, d);
        }
        X_DESTROYED => go_on(cpu, &d),
        X_TRANSLATED => {
            let next = cpu.bus.guest_read_32(call.esp + POINTERS_SIZE + G_NEXT);
            seh::set_handlers(cpu, next);
            cpu.set_esp(call.resume.1);
            if search_tries(cpu, call.resume, d.clone()) != Some(true) {
                end_search(cpu, call.resume, d);
            }
        }
        X_DROPPED => unwind_translator(cpu, call.resume, d),
        X_LEFT_TRANSLATOR => leave_translator(cpu, d[D_TRANSLATOR]),
        X_RETHROWN => left_by_rethrow(cpu, d[D_CATCH_GUARD]),
        X_ABANDONED => {
            restore_registers(cpu, &d[D_REGS..D_OUTER]);
            call::finish(cpu, call.resume, CONTINUE_SEARCH);
        }
        X_TERMINATED => {
            abort(cpu, &[]);
        }
        X_UNEXPECTED => {
            terminate(cpu, &[]);
        }
        _ => cxx_unwind(cpu, call.resume, d),
    }
}

/// _CxxThrowException(object, type): the C++ exception, E06D7363h. With
/// no type it is a `throw;`, which `find_handler` looks up.
pub fn cxx_throw_exception(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let params = [CXX_MAGIC, args[0], args[1]];
    seh::raise_from_call(cpu, 2, CXX_EXCEPTION, 1, &params)
}

/// Functions with nothing to do: _lock, _unlock.
pub fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

// Threads.

/// _beginthread(start, stack, argument): a thread running start(arg);
/// its handle, or -1.
pub fn beginthread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = thread_field(cpu, T_SCRATCH)?;
    let handle = crate::win32::kernel32::create_crt_thread(
        cpu,
        &[0, args[1], args[0], args[2], 0, id],
    )?;
    if handle == 0 {
        set_errno(cpu, EAGAIN);
        return Some(EOF);
    }
    Some(handle)
}

/// _beginthreadex(security, stack, start, argument, flags, &id): its
/// handle, or 0.
pub fn beginthreadex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = if args[5] != 0 {
        args[5]
    } else {
        thread_field(cpu, T_SCRATCH)?
    };
    let handle = crate::win32::kernel32::create_crt_thread(
        cpu,
        &[args[0], args[1], args[2], args[3], args[4], id],
    )?;
    if handle == 0 {
        set_errno(cpu, EAGAIN);
    }
    Some(handle)
}

/// _endthread() and _endthreadex(code).
pub fn endthread(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    kernel32(cpu, "ExitThread", &[0]);
    None
}

pub fn endthreadex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kernel32(cpu, "ExitThread", &[args[0]]);
    None
}

/// _getpid(), __threadid(), __threadhandle().
pub fn getpid(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::super::process(cpu).id)
}

pub fn threadid(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(thread_id(cpu))
}

pub fn threadhandle(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0xFFFF_FFFE)
}

/// _sleep(ms).
pub fn sleep(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kernel32(cpu, "Sleep", &[args[0]])
}

/// system(command): no command interpreter runs from here; only whether
/// there is one (for NULL) is answered.
pub fn system(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(1);
    }
    set_errno(cpu, ENOENT);
    Some(EOF)
}

/// _spawn's modes.
const P_WAIT: u32 = 0;
const P_DETACH: u32 = 4;
const P_NOWAIT: u32 = 1;
const P_OVERLAY: u32 = 2;

/// WaitForSingleObject's wait without end.
const INFINITE: u32 = 0xFFFF_FFFF;

/// The strings of the NULL-ended list of pointers at `at`.
fn string_list(cpu: &mut Cpu, mut at: u32) -> Option<Vec<String>> {
    let mut list = Vec::new();
    loop {
        let s = read32(cpu, at)?;
        if s == 0 {
            return Some(list);
        }
        list.push(crate::dosstr::from_bytes(&cstr(cpu, s)?));
        at = at.wrapping_add(4);
    }
}

/// The C runtime's block of the descriptors a child inherits, which
/// goes in lpReserved2: their count, their flags, their handles. Those
/// opened with O_NOINHERIT are left out.
fn inherit_block(cpu: &mut Cpu) -> Vec<u8> {
    let fds: Vec<(u8, u32)> = io::descriptors(cpu)
        .into_iter()
        .map(|(handle, flags)| match flags {
            f if f & io::FOPEN != 0 && f & io::FNOINHERIT == 0 => (flags as u8, handle),
            _ => (0, u32::MAX),
        })
        .collect();
    let count = fds
        .iter()
        .rposition(|&(flags, _)| flags != 0)
        .map_or(0, |i| i + 1);
    let mut block = (count as u32).to_le_bytes().to_vec();
    block.extend(fds[..count].iter().map(|&(flags, _)| flags));
    block.extend(
        fds[..count]
            .iter()
            .flat_map(|&(_, handle)| handle.to_le_bytes()),
    );
    block
}

/// The full path of the program `name` for the _spawn and _exec
/// functions: from the current directory, a name without an extension
/// with ".COM", ".EXE", ".BAT" and ".CMD" in turn. A batch file then
/// starts only if argv[0] has its extension (kernel32/process.rs,
/// `spawn_in`), and a .CMD never does. A drive without a path in front of
/// the name isn't taken. Those
/// with a p in their name (`on_path`) look in PATH's directories next for
/// a name without a path. None of them looks in the running program's
/// directory or the system's (fixtures/probe-application-name, Windows 98
/// SE's MSVCRT.DLL). Windows 98 SE's own PATH has the Windows directory
/// (fixtures/probe-win98-environment) and the built-in DOS's doesn't, so
/// that comes after PATH's: "_spawnlp" of NOTEPAD.EXE starts it there.
fn find_program(cpu: &mut Cpu, name: &str, on_path: bool) -> Option<String> {
    use super::super::kernel32::files;
    let file = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    let has_path = file.len() != name.len();
    if name.len() == file.len() + 2 && name.as_bytes()[1] == b':' {
        return None;
    }
    let extensions: &[&str] = if file.contains('.') {
        &[""]
    } else {
        &[".COM", ".EXE", ".BAT", ".CMD"]
    };
    let mut directories = vec![files::current_directory(cpu)];
    if on_path && !has_path {
        let path = files::expand(cpu, "%PATH%");
        directories.extend(path.split(';').filter(|d| !d.is_empty()).map(str::to_string));
        directories.push(super::super::loader::WINDOWS_DIR.to_string());
    }
    directories.chunks(1).find_map(|directory| {
        extensions
            .iter()
            .find_map(|e| files::search_in(cpu, directory, &format!("{name}{e}")))
    })
}

/// Start the program `path`, looked for on PATH too if `on_path`
/// (`find_program`), with the arguments `argv`, joined by spaces
/// as MSVCRT joins them, and the environment `envp` (NULL for the
/// running one's), as `mode` says: _P_WAIT waits for it and gives its
/// exit code, _P_NOWAIT gives its process handle, _P_OVERLAY ends this
/// process; the others start it and give 0. -1, errno set, when it
/// can't start.
fn spawn(
    cpu: &mut Cpu,
    mode: u32,
    path: u32,
    argv: u32,
    envp: u32,
    on_path: bool,
) -> Option<u32> {
    let path = crate::dosstr::from_bytes(&cstr(cpu, path)?);
    let line = string_list(cpu, argv)?.join(" ");
    let environment = match envp {
        0 => None,
        at => Some(string_list(cpu, at)?),
    };
    if mode > 4 {
        set_errno(cpu, EINVAL);
        return Some(EOF);
    }
    let Some(path) = find_program(cpu, &path, on_path) else {
        set_doserrno(cpu, 2);
        set_errno(cpu, ENOENT);
        return Some(EOF);
    };
    let size = super::super::kernel32::STARTUPINFO_SIZE;
    let mut startup = vec![0u8; size as usize];
    startup[..4].copy_from_slice(&size.to_le_bytes());
    startup.extend(inherit_block(cpu));
    // A program that _P_DETACH starts has no console of the caller's.
    let flags = if mode == P_DETACH {
        super::super::kernel32::DETACHED_PROCESS
    } else {
        0
    };
    let started = super::super::kernel32::spawn(
        cpu,
        Some(&path),
        Some(&line),
        environment,
        true,
        flags,
        startup,
    );
    let [process, thread, _, _] = match started {
        Ok(info) => info,
        Err(code) => {
            set_doserrno(cpu, code);
            let errno = match code {
                193 => ENOEXEC,
                8 => ENOMEM,
                _ => ENOENT,
            };
            set_errno(cpu, errno);
            return Some(EOF);
        }
    };
    object::close(cpu, thread);
    match mode {
        P_WAIT => {
            // KERNEL32's wait, as the program would call it, which lets
            // the child run; `spawned` goes on when it is done.
            let wait = kernel32_stub(cpu, "WaitForSingleObject")?;
            let resume = call::here(cpu);
            if call_program(
                cpu,
                wait,
                &[process, INFINITE],
                C_SPAWNED,
                resume,
                &[process],
            ) {
                return None;
            }
            object::close(cpu, process);
            set_errno(cpu, ENOMEM);
            Some(EOF)
        }
        P_NOWAIT => Some(process),
        P_OVERLAY => {
            object::close(cpu, process);
            let _ = super::stdio::flush_all(cpu);
            exit_now(cpu, &[0])
        }
        _ => {
            object::close(cpu, process);
            Some(0)
        }
    }
}

/// The child _P_WAIT waited for ended: its exit code.
pub fn spawned(cpu: &mut Cpu, _: u32, call: Call) {
    let &[process] = call.data.as_slice() else {
        return;
    };
    let code = match object::kind_of(cpu, process) {
        Some(object::Kind::Process { exit_code, .. }) => exit_code.unwrap_or(0),
        _ => 0,
    };
    object::close(cpu, process);
    call::finish(cpu, call.resume, code);
}

/// _spawnv(mode, path, argv).
pub fn spawnv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    spawn(cpu, args[0], args[1], args[2], 0, false)
}

/// _spawnvp(mode, name, argv): _spawnv, which looks in PATH too.
pub fn spawnvp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    spawn(cpu, args[0], args[1], args[2], 0, true)
}

/// _spawnve(mode, path, argv, envp).
pub fn spawnve(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    spawn(cpu, args[0], args[1], args[2], args[3], false)
}

/// _spawnl(mode, path, arg0, ..., NULL).
pub fn spawnl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let argv = varargs(cpu, 2);
    spawn(cpu, args[0], args[1], argv, 0, false)
}

/// _spawnlp(mode, name, arg0, ..., NULL): _spawnl, which looks in PATH
/// too.
pub fn spawnlp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let argv = varargs(cpu, 2);
    spawn(cpu, args[0], args[1], argv, 0, true)
}

/// _execv(path, argv): the program in this one's place.
pub fn execv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    spawn(cpu, P_OVERLAY, args[0], args[1], 0, false)
}

/// _execvp(name, argv): _execv, which looks in PATH too.
pub fn execvp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    spawn(cpu, P_OVERLAY, args[0], args[1], 0, true)
}

/// _execl(path, arg0, ..., NULL).
pub fn execl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let argv = varargs(cpu, 1);
    spawn(cpu, P_OVERLAY, args[0], argv, 0, false)
}

/// _execlp(name, arg0, ..., NULL): _execl, which looks in PATH too.
pub fn execlp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let argv = varargs(cpu, 1);
    spawn(cpu, P_OVERLAY, args[0], argv, 0, true)
}

// The heap.

/// malloc(size): a block, or NULL with errno ENOMEM.
pub fn malloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] > 0xFFFF_FFE0 {
        set_errno(cpu, ENOMEM);
        return Some(0);
    }
    match heap_alloc(cpu, args[0].max(1)) {
        Some(at) => Some(at),
        None => {
            set_errno(cpu, ENOMEM);
            Some(0)
        }
    }
}

/// calloc(count, size): zeroed.
pub fn calloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(size) = args[0].checked_mul(args[1]) else {
        set_errno(cpu, ENOMEM);
        return Some(0);
    };
    let at = malloc(cpu, &[size])?;
    if at != 0 {
        cpu.bus.guest_fill(at, size as usize, 0);
    }
    Some(at)
}

/// free(block).
pub fn free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] != 0 {
        heap_free(cpu, args[0]);
    }
    Some(0)
}

/// realloc(block, size): NULL makes one, 0 frees it.
pub fn realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return malloc(cpu, &[args[1]]);
    }
    if args[1] == 0 {
        heap_free(cpu, args[0]);
        return Some(0);
    }
    if heap_size(cpu, args[0]).is_none() {
        return Some(0);
    }
    match heap_realloc(cpu, args[0], args[1]) {
        Some(at) => Some(at),
        None if cpu.bus.guest_faulted() => None,
        None => {
            set_errno(cpu, ENOMEM);
            Some(0)
        }
    }
}

/// _msize(block): its size, -1 if it isn't one.
pub fn msize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(heap_size(cpu, args[0]).unwrap_or(EOF))
}

/// _expand(block, size): made `size` bytes long where it is, or NULL.
pub fn expand(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    heap_size(cpu, args[0])?;
    let (at, size) = (args[0], args[1]);
    Some(if heap_resize(cpu, at, size) { at } else { 0 })
}

/// _heapchk() and _heapset(): _HEAPOK. _heapmin(): 0.
pub fn heapchk(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(-2i32 as u32)
}

/// _heapwalk(entry): no walking the heap; _HEAPEND.
pub fn heapwalk(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(-5i32 as u32)
}

/// _set_new_handler(f) and _query_new_handler(): the handler, which
/// nothing calls, as allocation fails only when memory is gone.
pub fn set_new_handler(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = state(cpu, S_NEW_HANDLER);
    set_state(cpu, S_NEW_HANDLER, args[0]);
    Some(old)
}

pub fn query_new_handler(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(state(cpu, S_NEW_HANDLER))
}

/// _set_new_mode(mode) and _query_new_mode().
pub fn set_new_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = state(cpu, S_NEW_MODE);
    set_state(cpu, S_NEW_MODE, args[0]);
    Some(old)
}

pub fn query_new_mode(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(state(cpu, S_NEW_MODE))
}

/// _callnewh(size): no handler is called; 0.
pub fn callnewh(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

// The locale: "C", or the system's by name, whose tables are the same.

/// setlocale's categories: all of them, and the characters'.
const LC_ALL: u32 = 0;
const LC_CTYPE: u32 = 2;

/// setlocale(category, name): the locale's name, or NULL for one there
/// isn't.
pub fn setlocale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] > 5 {
        return Some(0);
    }
    let (native_name, names) = native_locale(cpu);
    put_cstr(cpu, state_at(S_LOCALE_C), b"C")?;
    put_cstr(cpu, state_at(S_LOCALE_NATIVE), &native_name)?;
    if args[1] != 0 {
        let name = cstr(cpu, args[1])?;
        let native = name.is_empty()
            || name.eq_ignore_ascii_case(&native_name)
            || names.iter().any(|n| name.eq_ignore_ascii_case(n));
        let locale = if native {
            1
        } else if name == b"C" {
            0
        } else {
            return Some(0);
        };
        set_state(cpu, S_LOCALE, locale);
        // LC_ALL and LC_CTYPE set the characters' conversions and
        // __lc_codepage, the locale's code page (0 for "C"); the other
        // categories leave them, as after the common setlocale(LC_ALL, "")
        // and setlocale(LC_NUMERIC, "C").
        if args[0] == LC_ALL || args[0] == LC_CTYPE {
            set_state(cpu, S_CTYPE, locale);
            let cp = match locale {
                0 => None,
                _ => Some(crate::win32::nls::ansi(cpu)),
            };
            let page = cp.map_or(0, crate::win32::nls::CodePage::number);
            write32(cpu, var_at(V_LC_CODEPAGE), page)?;
            super::update_ctype_for_locale(cpu, cp)?;
        }
    }
    Some(if state(cpu, S_LOCALE) == 0 {
        state_at(S_LOCALE_C)
    } else {
        state_at(S_LOCALE_NATIVE)
    })
}

/// localeconv(): the "C" locale's lconv.
pub fn localeconv(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let text = state_at(S_LCONV_TEXT);
    put(cpu, text, b".\0\0")?;
    let at = state_at(S_LCONV);
    for i in 0..10 {
        write32(cpu, at + 4 * i, if i == 0 { text } else { text + 2 })?;
    }
    put(cpu, at + 40, &[0x7F; 8])?;
    Some(at)
}

/// __lconv_init(): 0.
pub fn lconv_init(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// ___lc_codepage_func(), ___lc_handle_func(), ___mb_cur_max_func().
pub fn lc_codepage(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    read32(cpu, var_at(V_LC_CODEPAGE))
}

pub fn mb_cur_max(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    read32(cpu, var_at(V_MB_CUR_MAX))
}

/// __unDName and friends: no names demangled.
pub fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// _setmaxstdio(count): the streams there can be, at most 2048 as
/// MSVCRT 6 allows; past the 512 there are, fopen fails with EMFILE.
pub fn setmaxstdio(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if (20..=2048).contains(&args[0]) {
        args[0]
    } else {
        EOF
    })
}

pub fn getmaxstdio(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(MAX_STREAMS)
}

/// _assert(expression, file, line): an assertion failed. It is said on
/// standard error, and the program aborts as with abort.
pub fn assert(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let expression = cstr(cpu, args[0]).unwrap_or_default();
    let file = cstr(cpu, args[1]).unwrap_or_default();
    let mut message = b"Assertion failed: ".to_vec();
    message.extend_from_slice(&expression);
    message.extend_from_slice(b", file ");
    message.extend_from_slice(&file);
    message.extend_from_slice(format!(", line {}\r\n", args[2]).as_bytes());
    super::io::write_fd(cpu, 2, &message);
    abort(cpu, args)
}
