/* DOSEND.EXE: how a DOS program that a Win32 program started ends early
   or outlives its creator, on Windows 98 SE. The child is DSTO.COM
   (dsto.asm): it writes INT 2Fh AX=1600h's AX into C:\DSP\<letter>1.TXT,
   keeps C:\DSP\<letter>3.TXT open with "OPEN" written into it, and creates
   <letter>2.TXT about 2 s after it starts, then ends with exit code 3.
   Writes C:\DSP\END.TXT. Run as "DOSEND.EXE child <letter>", it starts
   DSTO.COM <letter> and ends at once. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[320];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static char name[3][32];

static void zero(void *at, DWORD size)
{
    volatile char *p = at;
    while (size--)
        *p++ = 0;
}

static BOOL exists(int which)
{
    return GetFileAttributesA(name[which]) != 0xFFFFFFFF;
}

static void names(char letter)
{
    int i;
    for (i = 0; i < 3; i++) {
        wsprintfA(name[i], "C:\\DSP\\%c%d.TXT", letter, i + 1);
        DeleteFileA(name[i]);
    }
}

static BOOL start(const char *line, PROCESS_INFORMATION *pi)
{
    STARTUPINFOA si;
    char copy[MAX_PATH + 64];
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(pi, sizeof *pi);
    lstrcpyA(copy, line);
    put("  CreateProcessA(\"%s\", flags 00000020)\r\n", line);
    if (!CreateProcessA(0, copy, 0, 0, FALSE, 0x20, 0, "C:\\DSP", &si, pi)) {
        put("  CreateProcessA failed, error %lu\r\n", GetLastError());
        return FALSE;
    }
    return TRUE;
}

/* Wait up to `ms` for file `which`; whether it came. */
static BOOL await(int which, DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    while (!exists(which)) {
        if (GetTickCount() >= end)
            return FALSE;
        Sleep(20);
    }
    return TRUE;
}

/* The process's and thread's state now. */
static void state(const char *when, PROCESS_INFORMATION *pi)
{
    DWORD code = 0xDEADBEEF, tcode = 0xDEADBEEF;
    DWORD w = WaitForSingleObject(pi->hProcess, 0);
    DWORD tw = WaitForSingleObject(pi->hThread, 0);
    GetExitCodeProcess(pi->hProcess, &code);
    GetExitCodeThread(pi->hThread, &tcode);
    put("  %s: process wait(0) %08lX, exit code %08lX; thread wait(0) "
        "%08lX, exit code %08lX; a tty window %s\r\n",
        when, w, code, tw, tcode, FindWindowA("tty", 0) ? "there" : "absent");
}

/* What the files hold: INT 2Fh AX=1600h's AX in file 1, whether file 3
   opens with no sharing (its creator's handle closed) and its size. */
static void files(void)
{
    HANDLE f;
    BYTE ax[2] = {0xEE, 0xEE};
    DWORD got = 0;
    f = CreateFileA(name[0], GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING,
                    0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, ax, 2, &got, 0);
        CloseHandle(f);
        put("  file 1: %lu bytes, AX %02X%02X\r\n", got, ax[1], ax[0]);
    } else {
        put("  file 1 doesn't open, error %lu\r\n", GetLastError());
    }
    f = CreateFileA(name[2], GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING,
                    0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        put("  file 3 opens with no sharing, %lu bytes\r\n",
            GetFileSize(f, 0));
        CloseHandle(f);
    } else {
        put("  file 3 doesn't open with no sharing, error %lu\r\n",
            GetLastError());
    }
}

static void finish(PROCESS_INFORMATION *pi, DWORD from)
{
    DWORD wait = WaitForSingleObject(pi->hProcess, 15000);
    put("  the end: wait %08lX after %lu ms\r\n", wait, GetTickCount() - from);
    state("after the wait", pi);
    CloseHandle(pi->hThread);
    CloseHandle(pi->hProcess);
}

/* AA, AB, AE, AF: TerminateProcess once the program runs (file 1 is
   there), of DSTO.COM itself or of COMMAND.COM /C DSTO.COM, or of DSPW.COM,
   which keeps no file open (dspw.asm). */
static void terminate(const char *label, const char *program, char letter,
                      BOOL shell)
{
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 64], comspec[MAX_PATH];
    DWORD t1, r, e;
    BOOL open = program[2] == 'T';
    put("case %s: TerminateProcess of %s%s as it runs\r\n", label, program,
        shell ? " through COMMAND.COM /C" : "");
    names(letter);
    if (!GetEnvironmentVariableA("COMSPEC", comspec, sizeof comspec))
        lstrcpyA(comspec, "C:\\COMMAND.COM");
    if (shell)
        wsprintfA(line, "%s /C C:\\DSP\\%s %c", comspec, program, letter);
    else
        wsprintfA(line, "C:\\DSP\\%s %c", program, letter);
    if (!start(line, &pi))
        return;
    t1 = GetTickCount();
    if (!await(0, 3000) || (open && !await(2, 1000))) {
        put("  file 1%s not there in 4000 ms\r\n", open ? " or 3" : "");
    } else {
        put("  file 1%s there after %lu ms\r\n", open ? " and 3" : "",
            GetTickCount() - t1);
    }
    Sleep(200);
    state("before", &pi);
    SetLastError(0x5EED);
    r = TerminateProcess(pi.hProcess, 0x12345);
    e = GetLastError();
    put("  TerminateProcess(0x12345) gave %lu, last error %lu\r\n", r, e);
    state("at once", &pi);
    SetLastError(0x5EED);
    r = TerminateProcess(pi.hProcess, 0x777);
    e = GetLastError();
    put("  TerminateProcess(0x777) again gave %lu, last error %lu\r\n", r, e);
    Sleep(100);
    state("100 ms later", &pi);
    if (await(1, 4000))
        put("  file 2 appeared after %lu ms\r\n", GetTickCount() - t1);
    else
        put("  file 2 didn't appear in 4000 ms\r\n");
    files();
    finish(&pi, t1);
}

/* AC: TerminateProcess of a DOS program that has ended. */
static void ended(void)
{
    PROCESS_INFORMATION pi;
    DWORD t1, r, e;
    put("case AC: TerminateProcess of DSTO.COM once it has ended\r\n");
    names('C');
    if (!start("C:\\DSP\\DSTO.COM C", &pi))
        return;
    t1 = GetTickCount();
    put("  wait %08lX after %lu ms\r\n", WaitForSingleObject(pi.hProcess, 15000),
        GetTickCount() - t1);
    state("ended", &pi);
    SetLastError(0x5EED);
    r = TerminateProcess(pi.hProcess, 0x12345);
    e = GetLastError();
    put("  TerminateProcess(0x12345) gave %lu, last error %lu\r\n", r, e);
    state("after", &pi);
    files();
    finish(&pi, t1);
}

/* AD: the creator, a copy of this program, starts DSTO.COM D and ends at
   once; this one watches for its files. */
static void orphan(void)
{
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 64], self[MAX_PATH];
    DWORD t1, code = 0xDEADBEEF;
    put("case AD: the creator ends as soon as DSTO.COM is started\r\n");
    names('D');
    GetModuleFileNameA(0, self, sizeof self);
    wsprintfA(line, "%s child D", self);
    if (!start(line, &pi))
        return;
    t1 = GetTickCount();
    WaitForSingleObject(pi.hProcess, 15000);
    GetExitCodeProcess(pi.hProcess, &code);
    put("  the creator ended after %lu ms with %08lX; file 1 %s\r\n",
        GetTickCount() - t1, code, exists(0) ? "there" : "absent");
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    if (await(0, 4000))
        put("  file 1 appeared after %lu ms\r\n", GetTickCount() - t1);
    else
        put("  file 1 didn't appear in 4000 ms\r\n");
    if (await(1, 6000))
        put("  file 2 appeared after %lu ms\r\n", GetTickCount() - t1);
    else
        put("  file 2 didn't appear in 6000 ms\r\n");
    Sleep(500);
    files();
}

/* AH: TerminateProcess of a Win32 process, a copy of this program that
   ends at once with 5, once it has ended. */
static void win32_ended(void)
{
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 64], self[MAX_PATH];
    DWORD r, e, code = 0xDEADBEEF;
    put("case AH: TerminateProcess of a Win32 process once it has ended\r\n");
    GetModuleFileNameA(0, self, sizeof self);
    wsprintfA(line, "%s quit", self);
    if (!start(line, &pi))
        return;
    WaitForSingleObject(pi.hProcess, 15000);
    GetExitCodeProcess(pi.hProcess, &code);
    put("  ended with %08lX\r\n", code);
    SetLastError(0x5EED);
    r = TerminateProcess(pi.hProcess, 0x12345);
    e = GetLastError();
    code = 0xDEADBEEF;
    GetExitCodeProcess(pi.hProcess, &code);
    put("  TerminateProcess(0x12345) gave %lu, last error %lu; exit code "
        "%08lX\r\n", r, e, code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

static void child(const char *p)
{
    PROCESS_INFORMATION pi;
    STARTUPINFOA si;
    char line[64];
    zero(&si, sizeof si);
    si.cb = sizeof si;
    wsprintfA(line, "C:\\DSP\\DSTO.COM %c", *p);
    if (CreateProcessA(0, line, 0, 0, FALSE, 0x20, 0, "C:\\DSP", &si, &pi)) {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        ExitProcess(0);
    }
    ExitProcess(GetLastError());
}

void start_(void)
{
    const char *p = GetCommandLineA();
    /* The arguments after the program's name. */
    if (*p == '"') {
        for (p++; *p && *p != '"'; p++)
            ;
        if (*p)
            p++;
    } else {
        while (*p && *p != ' ')
            p++;
    }
    while (*p == ' ')
        p++;
    if (p[0] == 'c' && p[1] == 'h' && p[2] == 'i' && p[3] == 'l' &&
        p[4] == 'd' && p[5] == ' ')
        child(p + 6);
    if (p[0] == 'q' && p[1] == 'u' && p[2] == 'i' && p[3] == 't')
        ExitProcess(5);
    log = CreateFileA("C:\\DSP\\END.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    terminate("AA", "DSTO.COM", 'A', FALSE);
    terminate("AB", "DSTO.COM", 'B', TRUE);
    terminate("AE", "DSPW.COM", 'E', FALSE);
    terminate("AF", "DSTO.COM", 'F', FALSE);
    terminate("AG", "DSPW.COM", 'G', TRUE);
    ended();
    orphan();
    win32_ended();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
