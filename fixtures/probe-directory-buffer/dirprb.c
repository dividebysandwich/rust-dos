/* DIRPRB.EXE: what Windows 98 SE's KERNEL32 does when GetCurrentDirectoryA,
   GetWindowsDirectoryA and GetSystemDirectoryA get a buffer they can't
   write (issue 3026, Yoda Stories' WaveMix). Writes DIRPRB.TXT next to
   itself. Built without the C runtime (build.cmd), so it registers its
   own exception handler instead of using __try. */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* The exception the guarded call raised (0 for none), and where the
   handler sends the thread on. */
static DWORD code, resume_eip, resume_esp, resume_ebp;

static EXCEPTION_DISPOSITION __cdecl handler(EXCEPTION_RECORD *rec, void *frame,
                                             CONTEXT *ctx, void *dispatcher)
{
    code = rec->ExceptionCode;
    ctx->Eip = resume_eip;
    ctx->Esp = resume_esp;
    ctx->Ebp = resume_ebp;
    return ExceptionContinueExecution;
}

/* Calls f with the handler registered: f's value, or CCCCCCCCh when it
   raised an exception (`code`). */
static DWORD guarded(DWORD (*f)(void))
{
    DWORD r = 0xCCCCCCCC;
    code = 0;
    __asm {
        push offset handler
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
        mov resume_esp, esp
        mov resume_ebp, ebp
        mov resume_eip, offset after
        call f
        mov r, eax
    after:
        mov eax, [esp]
        mov dword ptr fs:[0], eax
        add esp, 8
    }
    return r;
}

static char buf[MAX_PATH];

static DWORD gcd_ok(void) { return GetCurrentDirectoryA(MAX_PATH, buf); }
static DWORD gcd_wavemix(void) { return GetCurrentDirectoryA(0x10006DC0, (LPSTR)0x104); }
static DWORD gcd_104(void) { return GetCurrentDirectoryA(MAX_PATH, (LPSTR)0x104); }
static DWORD gcd_null(void) { return GetCurrentDirectoryA(MAX_PATH, NULL); }
static DWORD gcd_0_null(void) { return GetCurrentDirectoryA(0, NULL); }
static DWORD gwd_104(void) { return GetWindowsDirectoryA((LPSTR)0x104, MAX_PATH); }
static DWORD gwd_null(void) { return GetWindowsDirectoryA(NULL, MAX_PATH); }
static DWORD gsd_104(void) { return GetSystemDirectoryA((LPSTR)0x104, MAX_PATH); }
static DWORD gsd_null(void) { return GetSystemDirectoryA(NULL, MAX_PATH); }
/* The reads keep nothing of what they read: the system's memory isn't
   logged, only whether the read raised an exception. */
static DWORD touch(volatile BYTE *p)
{
    BYTE b = *p;
    (void)b;
    return 0;
}
static DWORD read_0(void) { return touch((volatile BYTE *)0); }
static DWORD read_104(void) { return touch((volatile BYTE *)0x104); }
static DWORD read_1000(void) { return touch((volatile BYTE *)0x1000); }
static DWORD write_104(void)
{
    volatile BYTE *p = (volatile BYTE *)0x104;
    *p = *p;
    return 0;
}

static const struct {
    const char *text;
    DWORD (*f)(void);
} cases[] = {
    {"GetCurrentDirectoryA(MAX_PATH, buf)", gcd_ok},
    {"GetCurrentDirectoryA(10006DC0, 104)", gcd_wavemix},
    {"GetCurrentDirectoryA(MAX_PATH, 104)", gcd_104},
    {"GetCurrentDirectoryA(MAX_PATH, NULL)", gcd_null},
    {"GetCurrentDirectoryA(0, NULL)", gcd_0_null},
    {"GetWindowsDirectoryA(104, MAX_PATH)", gwd_104},
    {"GetWindowsDirectoryA(NULL, MAX_PATH)", gwd_null},
    {"GetSystemDirectoryA(104, MAX_PATH)", gsd_104},
    {"GetSystemDirectoryA(NULL, MAX_PATH)", gsd_null},
    {"read 0", read_0},
    {"read 104", read_104},
    {"read 1000", read_1000},
    {"write 104", write_104},
};

/* Runs case `i` in this process and logs its line. */
static void run(int i)
{
    DWORD r, e;
    put("%s: ", cases[i].text);
    SetLastError(0x1234);
    r = guarded(cases[i].f);
    e = GetLastError();
    put("%08lX error %lu exception %08lX\r\n", r, e, code);
    if (cases[i].f == gcd_ok)
        put("  buf \"%s\"\r\n", buf);
}

/* Each case runs in a process of its own ("DIRPRB.EXE n"), as a fault
   the handler doesn't get stops the program: the parent waits 10 s for
   it, then ends it and logs that it didn't finish. */
void start(void)
{
    char name[MAX_PATH], line[MAX_PATH + 16];
    const char *arg = GetCommandLineA();
    DWORD n = GetModuleFileNameA(0, name, sizeof name);
    int i, child = -1;
    for (; *arg && *arg != ' '; arg++)
        if (*arg == '"')
            for (arg++; *arg && *arg != '"'; arg++)
                ;
    while (*arg == ' ')
        arg++;
    if (*arg >= '0' && *arg <= '9') {
        child = 0;
        while (*arg >= '0' && *arg <= '9')
            child = child * 10 + *arg++ - '0';
    }
    lstrcpyA(line, name);
    lstrcpyA(name + n - 3, "TXT");
    log = CreateFileA(name, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      child < 0 ? CREATE_ALWAYS : OPEN_EXISTING, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
    if (child >= 0) {
        run(child);
        CloseHandle(log);
        ExitProcess(0);
    }
    put("GetVersion %08lX\r\n", GetVersion());
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char cmd[MAX_PATH + 16];
        int k;
        for (k = 0; k < sizeof si; k++)
            ((char *)&si)[k] = 0;
        si.cb = sizeof si;
        wsprintfA(cmd, "\"%s\" %d", line, i);
        if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
            put("case %d: CreateProcess failed %lu\r\n", i, GetLastError());
            continue;
        }
        if (WaitForSingleObject(pi.hProcess, 10000) != WAIT_OBJECT_0) {
            TerminateProcess(pi.hProcess, 1);
            put("(no answer: the process faulted)\r\n");
        }
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
