/* DOSSUSP.EXE: what CreateProcessA does with a DOS program on Windows
   98 SE, for each set of creation flags a case below gives: whether the
   call returns before the program has run, whether CREATE_SUSPENDED
   holds the program until ResumeThread, and whether the caller goes on
   running while the program runs. The child is DSPW.COM (dspw.asm),
   which creates C:\DSP\<letter>1.TXT as it starts and <letter>2.TXT
   about 2 s later. The probe polls for the two files every 50 ms and
   logs when each appears, counted from the return of CreateProcessA or
   of ResumeThread. Writes C:\DSP\DSP.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>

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

static char name[2][32];

/* ZeroMemory without the C runtime's memset. */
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

static void run(char letter, const char *line_fmt, DWORD flags)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 64], comspec[MAX_PATH];
    DWORD t0, t1, code = 0xDEADBEEF, wait, previous;
    BOOL ok;
    wsprintfA(name[0], "C:\\DSP\\%c1.TXT", letter);
    wsprintfA(name[1], "C:\\DSP\\%c2.TXT", letter);
    DeleteFileA(name[0]);
    DeleteFileA(name[1]);
    if (!GetEnvironmentVariableA("COMSPEC", comspec, sizeof comspec))
        lstrcpyA(comspec, "C:\\COMMAND.COM");
    if (line_fmt[0] == '%')
        wsprintfA(line, line_fmt, comspec, letter);
    else
        wsprintfA(line, line_fmt, letter);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(&pi, sizeof pi);
    put("case %c: flags %08lX, \"%s\"\r\n", letter, flags, line);
    t0 = GetTickCount();
    ok = CreateProcessA(0, line, 0, 0, FALSE, flags, 0, "C:\\DSP", &si, &pi);
    t1 = GetTickCount();
    if (!ok) {
        put("  CreateProcessA failed, error %lu\r\n", GetLastError());
        return;
    }
    put("  CreateProcessA returned after %lu ms\r\n", t1 - t0);
    if (flags & CREATE_SUSPENDED) {
        watch(t1, 3000);
        GetExitCodeProcess(pi.hProcess, &code);
        put("  before ResumeThread: exit code %08lX, wait %08lX\r\n", code,
            WaitForSingleObject(pi.hProcess, 0));
        previous = ResumeThread(pi.hThread);
        t1 = GetTickCount();
        put("  ResumeThread gave %08lX (error %lu)\r\n", previous,
            previous == 0xFFFFFFFF ? GetLastError() : 0);
    }
    watch(t1, 15000);
    wait = WaitForSingleObject(pi.hProcess, 15000);
    GetExitCodeProcess(pi.hProcess, &code);
    put("  the process: wait %08lX after %lu ms, exit code %08lX\r\n", wait,
        GetTickCount() - t1, code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

void start(void)
{
    CreateDirectoryA("C:\\DSP", 0);
    log = CreateFileA("C:\\DSP\\DSP.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    /* Crimson Skies' setup: COMMAND.COM /C, detached and suspended. */
    run('A', "%s /C C:\\DSP\\DSPW.COM %c",
        CREATE_SUSPENDED | DETACHED_PROCESS | NORMAL_PRIORITY_CLASS);
    run('B', "C:\\DSP\\DSPW.COM %c",
        CREATE_SUSPENDED | DETACHED_PROCESS | NORMAL_PRIORITY_CLASS);
    run('C', "C:\\DSP\\DSPW.COM %c", CREATE_SUSPENDED | NORMAL_PRIORITY_CLASS);
    run('D', "C:\\DSP\\DSPW.COM %c", DETACHED_PROCESS | NORMAL_PRIORITY_CLASS);
    run('E', "C:\\DSP\\DSPW.COM %c", NORMAL_PRIORITY_CLASS);
    run('F', "C:\\DSP\\DSPW.COM %c", CREATE_NEW_CONSOLE | NORMAL_PRIORITY_CLASS);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
