/* DOSMORE.EXE: what a Win32 program can do with a DOS program that it
   started and that hasn't run yet, on Windows 98 SE, and how the other
   ways of starting one behave. The children are DSPW.COM (dspw.asm),
   which creates C:\DSP\<letter>1.TXT as it starts and <letter>2.TXT
   about 2 s later, DSPX.COM (dspx.asm), which ends at once with exit
   code 2Ah, and DSPE.EXE (dspe.asm), DSPW as an MZ program. Writes
   C:\DSP\MORE.TXT. Built without the C runtime (build.cmd). */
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

static char name[2][32];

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
    wsprintfA(name[0], "C:\\DSP\\%c1.TXT", letter);
    wsprintfA(name[1], "C:\\DSP\\%c2.TXT", letter);
    DeleteFileA(name[0]);
    DeleteFileA(name[1]);
}

/* Poll for both files for up to `ms`, logging when each appears,
   counted from `from`. */
static void watch(DWORD from, DWORD ms)
{
    int seen[2] = {exists(0), exists(1)};
    DWORD end = GetTickCount() + ms;
    int i;
    put("  at once: file 1 %s, file 2 %s\r\n", seen[0] ? "there" : "absent",
        seen[1] ? "there" : "absent");
    while (!(seen[0] && seen[1]) && GetTickCount() < end) {
        Sleep(50);
        for (i = 0; i < 2; i++) {
            if (!seen[i] && exists(i)) {
                seen[i] = 1;
                put("  file %d appeared after %lu ms\r\n", i + 1,
                    GetTickCount() - from);
            }
        }
    }
    for (i = 0; i < 2; i++)
        if (!seen[i])
            put("  file %d didn't appear in %lu ms\r\n", i + 1, ms);
}

static BOOL start(const char *line, DWORD flags, PROCESS_INFORMATION *pi)
{
    STARTUPINFOA si;
    char copy[MAX_PATH + 64];
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(pi, sizeof *pi);
    lstrcpyA(copy, line);
    put("  CreateProcessA(\"%s\", flags %08lX)\r\n", line, flags);
    if (!CreateProcessA(0, copy, 0, 0, FALSE, flags, 0, "C:\\DSP", &si, pi)) {
        put("  CreateProcessA failed, error %lu\r\n", GetLastError());
        return FALSE;
    }
    return TRUE;
}

static void finish(PROCESS_INFORMATION *pi, DWORD from)
{
    DWORD wait = WaitForSingleObject(pi->hProcess, 15000), code = 0xDEADBEEF;
    DWORD tcode = 0xDEADBEEF;
    GetExitCodeProcess(pi->hProcess, &code);
    GetExitCodeThread(pi->hThread, &tcode);
    put("  the process: wait %08lX after %lu ms, exit code %08lX, the "
        "thread's %08lX\r\n",
        wait, GetTickCount() - from, code, tcode);
    CloseHandle(pi->hThread);
    CloseHandle(pi->hProcess);
}

/* N: ResumeThread and SuspendThread at once, with the last error set to
   a value no call gives first. */
static void resume(char letter, DWORD flags)
{
    PROCESS_INFORMATION pi;
    DWORD t1, r, e;
    put("case %c: ResumeThread and SuspendThread at once\r\n", letter);
    names(letter);
    {
        char line[64];
        wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
        if (!start(line, flags, &pi))
            return;
    }
    t1 = GetTickCount();
    SetLastError(0x5EED);
    r = ResumeThread(pi.hThread);
    e = GetLastError();
    put("  ResumeThread gave %08lX, last error %lu\r\n", r, e);
    SetLastError(0x5EED);
    r = SuspendThread(pi.hThread);
    e = GetLastError();
    put("  SuspendThread gave %08lX, last error %lu\r\n", r, e);
    SetLastError(0x5EED);
    r = ResumeThread(pi.hThread);
    e = GetLastError();
    put("  ResumeThread again gave %08lX, last error %lu\r\n", r, e);
    watch(t1, 6000);
    finish(&pi, t1);
}

/* O: the exit code the creator gets, of DSPX.COM itself and through
   COMMAND.COM /C. */
static void exit_code(char letter, BOOL shell)
{
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 64], comspec[MAX_PATH];
    put("case %c: the exit code of DSPX.COM%s\r\n", letter,
        shell ? " through COMMAND.COM /C" : "");
    if (!GetEnvironmentVariableA("COMSPEC", comspec, sizeof comspec))
        lstrcpyA(comspec, "C:\\COMMAND.COM");
    if (shell)
        wsprintfA(line, "%s /C C:\\DSP\\DSPX.COM", comspec);
    else
        lstrcpyA(line, "C:\\DSP\\DSPX.COM");
    if (!start(line, NORMAL_PRIORITY_CLASS, &pi))
        return;
    finish(&pi, GetTickCount());
}

/* P: the other ways to start a DOS program: whether each returns before
   the program has run. */
static void other_way(char letter, int how)
{
    char line[MAX_PATH];
    DWORD t0, t1, r;
    PROCESS_INFORMATION pi;
    HANDLE f;
    names(letter);
    t0 = GetTickCount();
    switch (how) {
    case 0:
        wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
        put("case %c: WinExec(\"%s\", SW_SHOWNORMAL)\r\n", letter, line);
        r = WinExec(line, SW_SHOWNORMAL);
        t1 = GetTickCount();
        put("  WinExec gave %lu after %lu ms\r\n", r, t1 - t0);
        watch(t1, 6000);
        return;
    case 1: {
        HMODULE shell = LoadLibraryA("SHELL32.DLL");
        typedef HINSTANCE(WINAPI * Exec)(HWND, LPCSTR, LPCSTR, LPCSTR, LPCSTR,
                                          INT);
        Exec exec = (Exec)GetProcAddress(shell, "ShellExecuteA");
        char arg[2] = {letter, 0};
        put("case %c: ShellExecuteA(\"open\", \"C:\\DSP\\DSPW.COM\", \"%s\")\r\n",
            letter, arg);
        t0 = GetTickCount();
        r = (DWORD)exec(0, "open", "C:\\DSP\\DSPW.COM", arg, "C:\\DSP",
                        SW_SHOWNORMAL);
        t1 = GetTickCount();
        put("  ShellExecuteA gave %lu after %lu ms\r\n", r, t1 - t0);
        watch(t1, 6000);
        return;
    }
    case 2:
        /* A batch file, started by CreateProcessA itself. */
        f = CreateFileA("C:\\DSP\\R.BAT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                        0, 0);
        wsprintfA(line, "C:\\DSP\\DSPW.COM %c\r\n", letter);
        WriteFile(f, line, lstrlenA(line), &r, 0);
        CloseHandle(f);
        put("case %c: a batch file\r\n", letter);
        if (!start("C:\\DSP\\R.BAT", NORMAL_PRIORITY_CLASS, &pi))
            return;
        break;
    default:
        wsprintfA(line, "C:\\DSP\\DSPE.EXE %c", letter);
        put("case %c: a DOS .EXE\r\n", letter);
        if (!start(line, NORMAL_PRIORITY_CLASS, &pi))
            return;
        break;
    }
    t1 = GetTickCount();
    put("  CreateProcessA returned after %lu ms\r\n", t1 - t0);
    watch(t1, 6000);
    finish(&pi, t1);
}

/* Q: what the creator gets from the handles right after CreateProcessA,
   and TerminateProcess before the program has run. */
static void handles(char letter, BOOL terminate)
{
    PROCESS_INFORMATION pi;
    char line[64];
    DWORD t1, r, code;
    names(letter);
    put("case %c: the handles at once%s\r\n", letter,
        terminate ? ", then TerminateProcess" : "");
    wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
    if (!start(line, NORMAL_PRIORITY_CLASS, &pi))
        return;
    t1 = GetTickCount();
    code = 0xDEADBEEF;
    r = GetExitCodeThread(pi.hThread, &code);
    put("  GetExitCodeThread gave %lu, code %08lX\r\n", r, code);
    put("  a wait of 0 ms on the thread gave %08lX\r\n",
        WaitForSingleObject(pi.hThread, 0));
    SetLastError(0x5EED);
    r = WaitForInputIdle(pi.hProcess, 0);
    put("  WaitForInputIdle(0) gave %08lX, last error %lu\r\n", r,
        GetLastError());
    if (terminate) {
        SetLastError(0x5EED);
        r = TerminateProcess(pi.hProcess, 7);
        put("  TerminateProcess gave %lu, last error %lu\r\n", r,
            GetLastError());
    }
    watch(t1, 4000);
    finish(&pi, t1);
}

/* R: the creator deletes the program's file right after CreateProcessA. */
static void delete_program(char letter)
{
    PROCESS_INFORMATION pi;
    char line[64];
    DWORD t1, r;
    names(letter);
    put("case %c: the program's file deleted at once\r\n", letter);
    CopyFileA("C:\\DSP\\DSPW.COM", "C:\\DSP\\DSPD.COM", FALSE);
    wsprintfA(line, "C:\\DSP\\DSPD.COM %c", letter);
    if (!start(line, NORMAL_PRIORITY_CLASS, &pi))
        return;
    t1 = GetTickCount();
    SetLastError(0x5EED);
    r = DeleteFileA("C:\\DSP\\DSPD.COM");
    put("  DeleteFileA gave %lu, last error %lu, after %lu ms\r\n", r,
        GetLastError(), GetTickCount() - t1);
    watch(t1, 6000);
    finish(&pi, t1);
}

/* S: ExitWindowsEx(EWX_LOGOFF) right after a DOS program is started. */
static void log_off(char letter)
{
    PROCESS_INFORMATION pi;
    char line[64];
    DWORD t1, r;
    names(letter);
    put("case %c: ExitWindowsEx(EWX_LOGOFF) at once\r\n", letter);
    wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
    if (!start(line, NORMAL_PRIORITY_CLASS, &pi))
        return;
    t1 = GetTickCount();
    SetLastError(0x5EED);
    r = ExitWindowsEx(EWX_LOGOFF, 0);
    put("  ExitWindowsEx gave %lu, last error %lu, after %lu ms\r\n", r,
        GetLastError(), GetTickCount() - t1);
    watch(t1, 6000);
    finish(&pi, t1);
}

void start_(void)
{
    CreateDirectoryA("C:\\DSP", 0);
    log = CreateFileA("C:\\DSP\\MORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    resume('N', NORMAL_PRIORITY_CLASS);
    resume('O', CREATE_SUSPENDED | NORMAL_PRIORITY_CLASS);
    resume('P', CREATE_SUSPENDED | DETACHED_PROCESS | NORMAL_PRIORITY_CLASS);
    exit_code('Q', FALSE);
    exit_code('R', TRUE);
    other_way('S', 0);
    other_way('T', 1);
    other_way('U', 2);
    other_way('V', 3);
    handles('W', FALSE);
    handles('X', TRUE);
    delete_program('Y');
    /* DOSSCR.EXE, when it is there, runs before the logoff, so that both
       probes run in one boot. */
    if (GetFileAttributesA("C:\\DSP\\DOSSCR.EXE") != 0xFFFFFFFF) {
        PROCESS_INFORMATION pi;
        put("DOSSCR.EXE:\r\n");
        if (start("C:\\DSP\\DOSSCR.EXE", NORMAL_PRIORITY_CLASS, &pi)) {
            put("  it ended: wait %08lX\r\n",
                WaitForSingleObject(pi.hProcess, 300000));
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }
    log_off('Z');
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
