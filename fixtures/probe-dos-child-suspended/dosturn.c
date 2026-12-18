/* DOSTURN.EXE: how a DOS program that a Win32 program started with
   CreateProcessA shares the processor with that program's thread on
   Windows 98 SE. Every time is counted from the return of CreateProcessA,
   with QueryPerformanceCounter.

   Case T: DSTB.COM (dstb.asm) creates C:\DSP\T1.TXT, spins for about 3 s
   on the BIOS tick count without calling DOS or the BIOS, creates
   T2.TXT and ends with 0. The thread spins on QueryPerformanceCounter
   until T2.TXT is there or the process has ended, and records each gap
   of more than 1 ms between two reads, a time it didn't run, and the
   runs between the gaps. It looks for the files only every 5 ms or so,
   and those looks aren't counted as gaps.
   Case U: the same DOS program (U1.TXT, U2.TXT), while the thread calls
   Sleep(10) in a loop and records how long each Sleep took.
   Case S: case T again (S1.TXT, S2.TXT), after the others.
   Case W: DSWT.COM (dswt.asm) looks for C:\DSP\GO.TXT with INT 21h
   AH=4Eh once a tick; when it finds it, it creates DONE.TXT and ends
   with 2Ah. It gives up after about 15 s and ends with 1. The thread
   sleeps 500 ms, creates GO.TXT and polls for DONE.TXT every 10 ms.

   Writes C:\DSP\TURN.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

#define MAX_GAPS 8192

static HANDLE log;
static DWORD freq;
static DWORD run_us[MAX_GAPS], gap_us[MAX_GAPS], sorted[MAX_GAPS];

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

static void zero(void *at, DWORD size)
{
    volatile char *p = at;
    while (size--)
        *p++ = 0;
}

static DWORD now(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.LowPart;
}

/* Ticks of the counter to microseconds. */
static DWORD us(DWORD ticks)
{
    return (DWORD)MulDiv((int)ticks, 1000000, (int)freq);
}

/* A time in microseconds as milliseconds with three decimals, in one of
   four buffers that take turns. */
static const char *ms(DWORD t)
{
    static char buf[4][24];
    static int next;
    char *b = buf[next++ & 3];
    wsprintfA(b, "%lu.%03lu", t / 1000, t % 1000);
    return b;
}

static BOOL exists(const char *path)
{
    return GetFileAttributesA(path) != 0xFFFFFFFF;
}

/* The minimum, median and maximum of n values. */
static void stats(const char *what, const DWORD *v, DWORD n)
{
    DWORD i, j, x;
    if (n == 0) {
        put("  %s: none\r\n", what);
        return;
    }
    for (i = 0; i < n; i++) {
        x = v[i];
        for (j = i; j > 0 && sorted[j - 1] > x; j--)
            sorted[j] = sorted[j - 1];
        sorted[j] = x;
    }
    put("  %s: %lu, min %s ms, median %s ms, max %s ms\r\n", what, n,
        ms(sorted[0]), ms(sorted[n / 2]), ms(sorted[n - 1]));
}

static BOOL start(const char *line, PROCESS_INFORMATION *pi, DWORD *t0)
{
    STARTUPINFOA si;
    char copy[MAX_PATH];
    DWORD before;
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(pi, sizeof *pi);
    lstrcpyA(copy, line);
    before = now();
    if (!CreateProcessA(0, copy, 0, 0, FALSE, NORMAL_PRIORITY_CLASS, 0,
                        "C:\\DSP", &si, pi)) {
        put("  CreateProcessA(\"%s\") failed, error %lu\r\n", line,
            GetLastError());
        return FALSE;
    }
    *t0 = now();
    put("  CreateProcessA(\"%s\") returned after %s ms\r\n", line,
        ms(us(*t0 - before)));
    return TRUE;
}

static void finish(PROCESS_INFORMATION *pi, DWORD t0, DWORD wait_ms)
{
    DWORD code = 0xDEADBEEF, wait;
    wait = WaitForSingleObject(pi->hProcess, wait_ms);
    GetExitCodeProcess(pi->hProcess, &code);
    put("  wait %08lX after %s ms, exit code %08lX\r\n", wait,
        ms(us(now() - t0)), code);
    CloseHandle(pi->hThread);
    CloseHandle(pi->hProcess);
}

/* Logs when each of the two files appears, the first time it is seen. */
static void look(const char *one, const char *two, int *seen, DWORD t0)
{
    if (!seen[0] && exists(one)) {
        seen[0] = 1;
        put("  %s appeared by %s ms\r\n", one, ms(us(now() - t0)));
    }
    if (!seen[1] && exists(two)) {
        seen[1] = 1;
        put("  %s appeared by %s ms\r\n", two, ms(us(now() - t0)));
    }
}

/* Case T, the thread spins; case U, it sleeps 10 ms at a time. */
static void turns(char letter)
{
    PROCESS_INFORMATION pi;
    char line[32], one[32], two[32];
    int seen[2] = {0, 0}, ended = 0;
    DWORD t0, prev, t, d, run_from, last_look, step, limit, i;
    DWORD gaps = 0, kept = 0, looks = 0, long_looks = 0, longest_look = 0;
    DWORD spun = 0;
    put("case %c: %s while DSTB.COM spins\r\n", letter,
        letter != 'U' ? "the thread spins" : "the thread calls Sleep(10)");
    wsprintfA(one, "C:\\DSP\\%c1.TXT", letter);
    wsprintfA(two, "C:\\DSP\\%c2.TXT", letter);
    DeleteFileA(one);
    DeleteFileA(two);
    wsprintfA(line, "C:\\DSP\\DSTB.COM %c", letter);
    if (!start(line, &pi, &t0))
        return;
    put("  at once: %s %s, %s %s\r\n", one, exists(one) ? "there" : "absent",
        two, exists(two) ? "there" : "absent");
    step = freq / 1000;
    limit = 20000;
    prev = run_from = last_look = now();
    while (!ended && !seen[1]) {
        if (letter != 'U') {
            t = now();
            d = t - prev;
            if (d > step) {
                if (kept < MAX_GAPS) {
                    run_us[kept] = us(prev - run_from);
                    gap_us[kept] = us(d);
                    kept++;
                }
                gaps++;
                run_from = t;
            }
            prev = t;
            if (t - last_look < 5 * step)
                continue;
            look(one, two, seen, t0);
            if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0)
                ended = 1;
            prev = last_look = now();
            looks++;
            d = us(prev - t);
            if (d > longest_look)
                longest_look = d;
            if (d > 1000)
                long_looks++;
        } else {
            t = now();
            Sleep(10);
            d = now() - t;
            if (kept < MAX_GAPS)
                gap_us[kept++] = us(d);
            gaps++;
            look(one, two, seen, t0);
            if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0)
                ended = 1;
        }
        if (us(now() - t0) / 1000 > limit) {
            put("  gave up after %lu ms\r\n", limit);
            break;
        }
    }
    put("  the loop ended after %s ms: %s\r\n", ms(us(now() - t0)),
        seen[1] ? "file 2 is there" : ended ? "the process ended"
                                            : "time limit");
    if (letter != 'U') {
        put("  gaps of more than 1 ms: %lu; the last run %s ms\r\n", gaps,
            ms(us(prev - run_from)));
        put("  looks for the files: %lu, longest %s ms, %lu over 1 ms\r\n",
            looks, ms(longest_look), long_looks);
        stats("gaps", gap_us, kept);
        stats("runs before them", run_us, kept);
        put("  the first (run, gap) pairs in ms:\r\n");
        for (i = 0; i < kept && i < 30; i++)
            put("    %s, %s\r\n", ms(run_us[i]), ms(gap_us[i]));
        for (i = 0; i < kept; i++)
            spun += gap_us[i];
        put("  time in gaps: %s ms\r\n", ms(spun));
    } else {
        stats("Sleep(10)", gap_us, kept);
        put("  the first Sleep(10) lengths in ms:\r\n");
        for (i = 0; i < kept && i < 30; i++)
            put("    %s\r\n", ms(gap_us[i]));
    }
    look(one, two, seen, t0);
    finish(&pi, t0, INFINITE);
}

/* Case W: the DOS program waits for a file the thread makes. */
static void waits(void)
{
    PROCESS_INFORMATION pi;
    HANDLE h;
    DWORD t0, i;
    int done = 0;
    put("case W: DSWT.COM waits for GO.TXT\r\n");
    DeleteFileA("C:\\DSP\\GO.TXT");
    DeleteFileA("C:\\DSP\\DONE.TXT");
    if (!start("C:\\DSP\\DSWT.COM", &pi, &t0))
        return;
    put("  at once: DONE.TXT %s\r\n",
        exists("C:\\DSP\\DONE.TXT") ? "there" : "absent");
    Sleep(500);
    h = CreateFileA("C:\\DSP\\GO.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0,
                    0);
    if (h == INVALID_HANDLE_VALUE) {
        put("  creating GO.TXT failed, error %lu\r\n", GetLastError());
    } else {
        CloseHandle(h);
        put("  GO.TXT made at %s ms\r\n", ms(us(now() - t0)));
    }
    for (i = 0; i < 1000; i++) {
        if (exists("C:\\DSP\\DONE.TXT")) {
            done = 1;
            put("  DONE.TXT appeared by %s ms\r\n", ms(us(now() - t0)));
            break;
        }
        Sleep(10);
    }
    if (!done)
        put("  DONE.TXT didn't appear by %s ms\r\n", ms(us(now() - t0)));
    finish(&pi, t0, 10000);
}

void start_(void)
{
    LARGE_INTEGER f;
    CreateDirectoryA("C:\\DSP", 0);
    log = CreateFileA("C:\\DSP\\TURN.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    if (!QueryPerformanceFrequency(&f) || f.HighPart || !f.LowPart) {
        put("no usable performance counter\r\ndone\r\n");
        ExitProcess(1);
    }
    freq = f.LowPart;
    put("QueryPerformanceFrequency %lu\r\n", freq);
    turns('T');
    turns('U');
    turns('S');
    waits();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
