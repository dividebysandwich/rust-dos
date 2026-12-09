/* SUSPRB.EXE: what a process that CreateProcessA started with
   CREATE_SUSPENDED holds before its first thread runs, on Windows 98 SE.
   Started with no argument it is the parent: it starts itself again
   with the argument "child", suspended. From the child's memory
   (ReadProcessMemory) it logs, for the program's import descriptors and
   for SUSPDLL.DLL's own, whether each import address table entry still
   holds what the file has (the name's RVA, as the import lookup table
   has it) or a function's address; whether SUSPDLL.DLL, which the child
   imports, is mapped and whether its entry point ran; and the suspended
   thread's context (GetThreadContext) against the child's entry point
   and KERNEL32. Then it resumes the child and logs the same once the
   child has run. Writes C:\SUSPRB\SUSPRB.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>

__declspec(dllimport) extern DWORD attached;
__declspec(dllimport) DWORD __stdcall susp_value(void);

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* A dword of the child's, or DEADBEEF and the error when it can't be
   read. */
static DWORD read32(HANDLE process, DWORD at, BOOL *ok)
{
    DWORD value = 0xDEADBEEF, got = 0;
    BOOL read = ReadProcessMemory(process, (void *)at, &value, 4, &got);
    if (ok)
        *ok = read && got == 4;
    return value;
}

static const char *where(DWORD value, DWORD entry, DWORD k32, DWORD k32_end)
{
    if (value == entry)
        return "the entry point";
    if (value >= k32 && value < k32_end)
        return "in KERNEL32";
    if (value >= 0x80000000)
        return "above 2 GB, not KERNEL32";
    if (value >= 0x400000 && value < 0x410000)
        return "in the program, not its entry point";
    return "elsewhere";
}

/* For each DLL the child imports, the first two entries of its lookup
   table and of its address table. */
static void imports(HANDLE process, DWORD base, const char *when)
{
    DWORD pe = base + read32(process, base + 0x3C, 0);
    DWORD dir = base + read32(process, pe + 0x80, 0);
    int d, i;
    for (d = 0; d < 8; d++) {
        DWORD desc = dir + 20 * d;
        DWORD lookup = read32(process, desc, 0);
        DWORD name = read32(process, desc + 12, 0);
        DWORD address = read32(process, desc + 16, 0);
        char dll[32];
        DWORD got;
        if (name == 0)
            break;
        ReadProcessMemory(process, (void *)(base + name), dll, sizeof dll, &got);
        dll[31] = 0;
        put("%s: %s descriptor: time stamp %08lX, forwarder chain %08lX\r\n", when, dll,
            read32(process, desc + 4, 0), read32(process, desc + 8, 0));
        for (i = 0; i < 2; i++) {
            DWORD l = read32(process, base + lookup + 4 * i, 0);
            DWORD a = read32(process, base + address + 4 * i, 0);
            if (l == 0)
                break;
            put("%s: %s entry %d: lookup %08lX, address table %s\r\n", when, dll, i, l,
                a == l ? "the same (not bound)"
                : a >= 0x80000000 ? "a function above 2 GB (bound)"
                                  : "another value (bound)");
        }
    }
}

/* Whether SUSPDLL.DLL is mapped in the child at the address it has in
   this process (its base is fixed), and whether its entry point ran. */
static void dll_state(HANDLE process, const char *when)
{
    DWORD base = (DWORD)GetModuleHandleA("SUSPDLL.DLL");
    BOOL mapped, readable;
    DWORD mz = read32(process, base, &mapped);
    DWORD flag = read32(process, (DWORD)&attached, &readable);
    put("%s: SUSPDLL.DLL %s, its entry point %s\r\n", when,
        mapped && (mz & 0xFFFF) == 0x5A4D ? "mapped" : "not mapped",
        !readable ? "unknown (data unreadable)"
        : flag == 1 ? "has run" : flag == 0 ? "hasn't run" : "left another value");
}

static void context(HANDLE thread, DWORD entry, const char *when)
{
    DWORD k32 = (DWORD)GetModuleHandleA("KERNEL32.DLL");
    DWORD pe = k32 + *(DWORD *)(k32 + 0x3C);
    DWORD k32_end = k32 + *(DWORD *)(pe + 0x50);
    CONTEXT ctx;
    ctx.ContextFlags = CONTEXT_FULL;
    if (!GetThreadContext(thread, &ctx)) {
        put("%s: GetThreadContext failed: %lu\r\n", when, GetLastError());
        return;
    }
    put("%s: EIP %s, EAX %s, EBX %s, ECX %s, EDX %s\r\n", when,
        where(ctx.Eip, entry, k32, k32_end), where(ctx.Eax, entry, k32, k32_end),
        where(ctx.Ebx, entry, k32, k32_end), where(ctx.Ecx, entry, k32, k32_end),
        where(ctx.Edx, entry, k32, k32_end));
    put("%s: ESI %08lX EDI %08lX EBP %08lX EFLAGS %08lX\r\n", when, ctx.Esi, ctx.Edi,
        ctx.Ebp, ctx.EFlags);
}

static void child(void)
{
    /* A function of each DLL, so that all three are imported. */
    GetTickCount();
    GetDesktopWindow();
    susp_value();
    Sleep(INFINITE);
}

static void parent(void)
{
    char path[MAX_PATH], line[MAX_PATH + 16];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD base = 0x400000, entry, i;
    CreateDirectoryA("C:\\SUSPRB", 0);
    log = CreateFileA("C:\\SUSPRB\\SUSPRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    put("parent: SUSPDLL.DLL's entry point %s\r\n", attached == 1 ? "has run" : "hasn't run");
    GetModuleFileNameA(0, path, sizeof path);
    wsprintfA(line, "\"%s\" child", path);
    for (i = 0; i < sizeof si; i++)
        ((BYTE *)&si)[i] = 0;
    si.cb = sizeof si;
    if (!CreateProcessA(path, line, 0, 0, FALSE, CREATE_SUSPENDED, 0, 0, &si, &pi)) {
        put("CreateProcessA failed: %lu\r\ndone\r\n", GetLastError());
        ExitProcess(1);
    }
    entry = base + read32(pi.hProcess, base + read32(pi.hProcess, base + 0x3C, 0) + 0x28, 0);
    imports(pi.hProcess, base, "suspended");
    imports(pi.hProcess, (DWORD)GetModuleHandleA("SUSPDLL.DLL"), "suspended, SUSPDLL.DLL's");
    dll_state(pi.hProcess, "suspended");
    context(pi.hThread, entry, "suspended");
    put("ResumeThread %lu\r\n", ResumeThread(pi.hThread));
    Sleep(1000);
    imports(pi.hProcess, base, "running");
    imports(pi.hProcess, (DWORD)GetModuleHandleA("SUSPDLL.DLL"), "running, SUSPDLL.DLL's");
    dll_state(pi.hProcess, "running");
    TerminateProcess(pi.hProcess, 0);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

void start(void)
{
    const char *line = GetCommandLineA();
    const char *p = line;
    while (*p)
        p++;
    if (p - line >= 5 && lstrcmpA(p - 5, "child") == 0)
        child();
    parent();
}
