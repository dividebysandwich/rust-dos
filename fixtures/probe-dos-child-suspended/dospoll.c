/* DOSPOLL.EXE: what a Windows program sees of a DOS program it started
   with CreateProcessA on Windows 98 SE, when it looks at once and when
   it polls without blocking. The child is DSPW.COM (dspw.asm), which
   creates C:\DSP\<letter>1.TXT as it starts and <letter>2.TXT about 2 s
   later. Cases G and H log GetExitCodeProcess and a wait of 0 ms right
   after CreateProcessA. Cases I, J and K poll in a loop that never
   blocks, for up to 10 s: GetExitCodeProcess and Sleep(0) (I),
   WaitForSingleObject with a timeout of 0 (J), and PeekMessage with
   PM_REMOVE (K). Cases L and M only look for the files, with no call that
   names the process, waits or asks for a message; in M a second thread
   is always busy. Each logs when each file appears and when the loop
   sees the program end, counted from the return of CreateProcessA.
   Writes C:\DSP\POLL.TXT. Built without the C runtime (build.cmd). */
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

static BOOL start(char letter, DWORD flags, PROCESS_INFORMATION *pi,
                  DWORD *t1)
{
    STARTUPINFOA si;
    char line[64];
    DWORD t0;
    wsprintfA(name[0], "C:\\DSP\\%c1.TXT", letter);
    wsprintfA(name[1], "C:\\DSP\\%c2.TXT", letter);
    DeleteFileA(name[0]);
    DeleteFileA(name[1]);
    wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(pi, sizeof *pi);
    t0 = GetTickCount();
    if (!CreateProcessA(0, line, 0, 0, FALSE, flags, 0, "C:\\DSP", &si, pi)) {
        put("case %c: CreateProcessA failed, error %lu\r\n", letter,
            GetLastError());
        return FALSE;
    }
    *t1 = GetTickCount();
    put("case %c: flags %08lX, CreateProcessA returned after %lu ms\r\n",
        letter, flags, *t1 - t0);
    return TRUE;
}

static void finish(PROCESS_INFORMATION *pi)
{
    DWORD code = 0xDEADBEEF;
    WaitForSingleObject(pi->hProcess, 15000);
    GetExitCodeProcess(pi->hProcess, &code);
    put("  in the end: exit code %08lX, file 1 %s, file 2 %s\r\n", code,
        exists(0) ? "there" : "absent", exists(1) ? "there" : "absent");
    CloseHandle(pi->hThread);
    CloseHandle(pi->hProcess);
}

/* Right after CreateProcessA: the exit code and a wait of 0 ms. */
static void at_once(char letter, DWORD flags)
{
    PROCESS_INFORMATION pi;
    DWORD t1, code = 0xDEADBEEF, wait;
    if (!start(letter, flags, &pi, &t1))
        return;
    GetExitCodeProcess(pi.hProcess, &code);
    wait = WaitForSingleObject(pi.hProcess, 0);
    put("  at once: exit code %08lX, wait %08lX, file 1 %s\r\n", code, wait,
        exists(0) ? "there" : "absent");
    finish(&pi);
}

static volatile LONG busy;

static DWORD WINAPI spin(void *arg)
{
    static volatile DWORD n;
    while (busy)
        n++;
    return 0;
}

/* A loop that never blocks. kind: 'I' GetExitCodeProcess and Sleep(0),
   'J' WaitForSingleObject(0), 'K' PeekMessage, 'L' and 'M' the files
   alone. */
static void poll(char letter)
{
    PROCESS_INFORMATION pi;
    DWORD t1, code, end, loops = 0, first_still = 0;
    int seen[2] = {0, 0}, i, ended = 0;
    MSG msg;
    HANDLE spinner = 0;
    if (letter == 'M') {
        busy = 1;
        spinner = CreateThread(0, 0, spin, 0, 0, &code);
    }
    if (!start(letter, NORMAL_PRIORITY_CLASS, &pi, &t1))
        return;
    end = t1 + 10000;
    while (!ended && GetTickCount() < end) {
        loops++;
        if (letter == 'I') {
            code = 0xDEADBEEF;
            GetExitCodeProcess(pi.hProcess, &code);
            if (code == STILL_ACTIVE)
                first_still = first_still ? first_still : loops;
            else
                ended = 1;
            Sleep(0);
        } else if (letter == 'J') {
            if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0)
                ended = 1;
            else
                first_still = first_still ? first_still : loops;
        } else if (letter == 'K') {
            while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&msg);
        }
        for (i = 0; i < 2; i++) {
            if (!seen[i] && exists(i)) {
                seen[i] = 1;
                put("  file %d appeared after %lu ms, loop %lu\r\n", i + 1,
                    GetTickCount() - t1, loops);
            }
        }
        if (letter >= 'K' && seen[1])
            ended = 1;
    }
    if (spinner) {
        busy = 0;
        WaitForSingleObject(spinner, 5000);
        CloseHandle(spinner);
    }
    if (letter < 'K')
        put("  %s; the first loop that saw it running: %lu\r\n",
            ended ? "the loop saw it end" : "the loop didn't see it end in 10 s",
            first_still);
    else
        put("  %s\r\n", ended ? "the loop saw file 2"
                              : "the loop didn't see file 2 in 10 s");
    put("  after %lu ms and %lu loops\r\n", GetTickCount() - t1, loops);
    finish(&pi);
}

void start_(void)
{
    CreateDirectoryA("C:\\DSP", 0);
    log = CreateFileA("C:\\DSP\\POLL.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    at_once('G', NORMAL_PRIORITY_CLASS);
    at_once('H', CREATE_SUSPENDED | DETACHED_PROCESS | NORMAL_PRIORITY_CLASS);
    poll('I');
    poll('J');
    poll('K');
    poll('L');
    poll('M');
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
