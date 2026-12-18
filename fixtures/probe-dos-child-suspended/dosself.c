/* DOSSELF.EXE: when a batch file that deletes the program that started it
   gets to its end, on Windows 98 SE. Setups end so: their last act is a
   batch file that deletes the setup's own program in a loop.

   With no argument it copies itself to C:\DSP\S<n>.EXE, for a number of
   milliseconds n, runs the copy with n as its argument and waits for it.
   The copy writes C:\DSP\S<n>.BAT, starts it through COMMAND.COM with the
   flags those setups use (2Ch), stays busy for n ms without a call that
   waits, and ends. The batch file deletes the copy until it is gone and
   then makes C:\DSP\S<n>.TXT. Each time is counted from the copy's return
   from CreateProcessA. Writes C:\DSP\SELF.TXT. Built without the C
   runtime (build.cmd). */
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
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *at, DWORD size)
{
    volatile char *p = at;
    while (size--)
        *p++ = 0;
}

static BOOL exists(const char *name)
{
    return GetFileAttributesA(name) != 0xFFFFFFFF;
}

static void open_log(DWORD how)
{
    log = CreateFileA("C:\\DSP\\SELF.TXT", GENERIC_WRITE,
                      FILE_SHARE_READ | FILE_SHARE_WRITE, 0, how, 0, 0);
}

/* The copy: starts its batch file, stays busy for `ms` and ends. The time
   CreateProcessA returned goes to the driver in C:\DSP\START.BIN. */
static void child(DWORD ms)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char text[400], line[MAX_PATH + 64], comspec[MAX_PATH], name[40];
    DWORD t0, t1, w;
    HANDLE f;
    BOOL ok;
    wsprintfA(name, "C:\\DSP\\S%lu.BAT", ms);
    w = wsprintfA(text,
                  "@echo off\r\n:again\r\ndel C:\\DSP\\S%lu.EXE\r\n"
                  "if exist C:\\DSP\\S%lu.EXE goto again\r\n"
                  "echo done > C:\\DSP\\S%lu.TXT\r\n",
                  ms, ms, ms);
    f = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, text, w, &w, 0);
    CloseHandle(f);
    if (!GetEnvironmentVariableA("COMSPEC", comspec, sizeof comspec))
        lstrcpyA(comspec, "C:\\COMMAND.COM");
    wsprintfA(line, "%s /C %s", comspec, name);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(&pi, sizeof pi);
    t0 = GetTickCount();
    ok = CreateProcessA(0, line, 0, 0, FALSE,
                        CREATE_SUSPENDED | DETACHED_PROCESS | NORMAL_PRIORITY_CLASS,
                        0, "C:\\DSP", &si, &pi);
    t1 = GetTickCount();
    f = CreateFileA("C:\\DSP\\START.BIN", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, &t1, 4, &w, 0);
    CloseHandle(f);
    while (GetTickCount() - t1 < ms)
        ;
    open_log(OPEN_ALWAYS);
    put("  CreateProcessA gave %d after %lu ms; the program ends after %lu ms\r\n",
        ok, t1 - t0, GetTickCount() - t1);
    ExitProcess(0);
}

static void run(DWORD ms)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char self[MAX_PATH], exe[40], txt[40], line[64];
    DWORD t1 = 0, w, gone = 0, done = 0, limit;
    HANDLE f;
    wsprintfA(exe, "C:\\DSP\\S%lu.EXE", ms);
    wsprintfA(txt, "C:\\DSP\\S%lu.TXT", ms);
    DeleteFileA(txt);
    GetModuleFileNameA(0, self, sizeof self);
    CopyFileA(self, exe, FALSE);
    put("busy for %lu ms\r\n", ms);
    wsprintfA(line, "%s %lu", exe, ms);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(0, line, 0, 0, FALSE, 0, 0, "C:\\DSP", &si, &pi)) {
        put("  CreateProcessA failed, error %lu\r\n", GetLastError());
        return;
    }
    limit = GetTickCount() + 20000;
    WaitForSingleObject(pi.hProcess, 20000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    f = CreateFileA("C:\\DSP\\START.BIN", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    ReadFile(f, &t1, 4, &w, 0);
    CloseHandle(f);
    while (!done && GetTickCount() < limit) {
        if (!gone && !exists(exe))
            gone = GetTickCount() - t1;
        if (exists(txt))
            done = GetTickCount() - t1;
        else
            Sleep(20);
    }
    if (done)
        put("  the program's file is gone after %lu ms, the batch file ended after %lu ms\r\n",
            gone, done);
    else
        put("  the batch file didn't end in 20 s\r\n");
}

void start(void)
{
    const char *p = GetCommandLineA();
    DWORD ms = 0, digits = 0;
    while (*p && *p != ' ')
        p++;
    while (*p == ' ')
        p++;
    for (; *p >= '0' && *p <= '9'; p++, digits++)
        ms = ms * 10 + (*p - '0');
    CreateDirectoryA("C:\\DSP", 0);
    if (digits)
        child(ms);
    open_log(CREATE_ALWAYS);
    put("GetVersion %08lX\r\n", GetVersion());
    run(0);
    run(200);
    run(500);
    run(1000);
    run(3000);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
