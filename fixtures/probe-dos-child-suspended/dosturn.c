/* DOSTURN.EXE: how a DOS program that a Win32 program started with
   CreateProcessA shares the processor with that program's thread on
   Windows 98 SE. Every time is counted from the return of CreateProcessA,
   with QueryPerformanceCounter.

   DSTB.COM (dstb.asm) creates C:\DSP\<letter>1.TXT, spins for 55 ticks
   (about 3 s) on the BIOS tick count without calling DOS or the BIOS,
   counting its passes in each tick, writes those counts to
   <letter>P.TXT, creates <letter>2.TXT and ends with 0.
   Case B: the thread waits for the process. The most passes DSTB made
   there in one tick, of those with at most 1.5 times the median, are
   its full speed.
   Case T: the thread spins on QueryPerformanceCounter until file 2 is
   there or the process has ended, and records each gap of more than
   1 ms between two reads, a time it didn't run, and the runs between
   the gaps. It looks for the files every 5 ms or so; a look that took
   more than 1 ms counts as a gap too. About 300 ms in, it logs the
   foreground window and the screen's mode once; that time is counted
   in neither.
   Case U: the thread calls Sleep(10) in a loop and records how long
   each Sleep took.
   Case S: case T again, after the others.
   In each case DSTB's passes per tick over that full speed give its
   share. A change of the tick count by other than one is listed, and
   left out of the per-tick figures.
   Case W: DSWT.COM (dswt.asm) looks for C:\DSP\GO.TXT with INT 21h
   AH=4Eh once a tick; when it finds it, it creates DONE.TXT and ends
   with 2Ah. It gives up after about 15 s and ends with 1. The thread
   sleeps 500 ms, creates GO.TXT and polls for DONE.TXT every 10 ms.

   Writes C:\DSP\TURN.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

#define MAX_GAPS 8192

static HANDLE log;
static DWORD freq, base_per_tick;
static DWORD run_us[MAX_GAPS], gap_us[MAX_GAPS], sorted[MAX_GAPS];
static DWORD per_tick[80];

static void put(const char *fmt, ...)
{
    char line[400];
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

/* The minimum, median and maximum of n values, as milliseconds when
   `in_ms`, else as counts. */
static void stats(const char *what, const DWORD *v, DWORD n, int in_ms)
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
    if (in_ms)
        put("  %s: %lu, min %s ms, median %s ms, max %s ms\r\n", what, n,
            ms(sorted[0]), ms(sorted[n / 2]), ms(sorted[n - 1]));
    else
        put("  %s: %lu, min %lu, median %lu, max %lu\r\n", what, n, sorted[0],
            sorted[n / 2], sorted[n - 1]);
}

/* The foreground window and the screen's mode. */
static void screen(const char *when)
{
    char cls[64], title[96];
    DEVMODEA dm;
    HWND fg = GetForegroundWindow();
    cls[0] = title[0] = 0;
    if (fg) {
        GetClassNameA(fg, cls, sizeof cls);
        GetWindowTextA(fg, title, sizeof title);
    }
    put("  %s: foreground window %s, class \"%s\", title \"%s\", "
        "minimized %d\r\n", when, fg ? "there" : "none", cls, title,
        fg ? IsIconic(fg) : 0);
    zero(&dm, sizeof dm);
    dm.dmSize = sizeof dm;
    if (EnumDisplaySettingsA(0, ENUM_CURRENT_SETTINGS, &dm))
        put("  %s: screen %lux%lux%lu\r\n", when, dm.dmPelsWidth,
            dm.dmPelsHeight, dm.dmBitsPerPel);
    else
        put("  %s: EnumDisplaySettings failed, error %lu; screen %dx%d\r\n",
            when, GetLastError(), GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN));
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

/* DSTB's passes per tick, from C:\DSP\<letter>P.TXT. */
static void passes(char letter)
{
    unsigned char b[6 * 80];
    char path[32], line[200];
    HANDLE h;
    DWORD got = 0, i, n, count, total = 0, jumps = 0, ones = 0, top = 0;
    DWORD avg;
    int at, step, ticks = 0;
    wsprintfA(path, "C:\\DSP\\%cP.TXT", letter);
    h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0,
                    0);
    if (h == INVALID_HANDLE_VALUE) {
        put("  %s: can't open it, error %lu\r\n", path, GetLastError());
        return;
    }
    ReadFile(h, b, sizeof b, &got, 0);
    CloseHandle(h);
    n = got / 6;
    put("  DSTB's passes per change of the tick count (+N or -N: the count"
        " changed by that):\r\n");
    at = 0;
    line[0] = 0;
    for (i = 0; i < n; i++) {
        step = (short)(b[6 * i] | b[6 * i + 1] << 8);
        count = b[6 * i + 2] | (DWORD)b[6 * i + 3] << 8 |
                (DWORD)b[6 * i + 4] << 16 | (DWORD)b[6 * i + 5] << 24;
        ticks += step;
        total += count;
        if (step == 1) {
            per_tick[ones++] = count;
            at += wsprintfA(line + at, " %lu", count);
        } else {
            jumps++;
            at += wsprintfA(line + at, step > 0 ? " %lu(+%d)" : " %lu(%d)",
                            count, step);
        }
        if ((i % 8) == 7 || i + 1 == n) {
            put("   %s\r\n", line);
            at = 0;
            line[0] = 0;
        }
    }
    if (ticks <= 0) {
        put("  no ticks\r\n");
        return;
    }
    avg = total / ticks;
    put("  %lu changes over %d ticks, %lu of them by other than one; "
        "%lu passes, %lu a tick\r\n", n, ticks, jumps, total, avg);
    stats("passes in a tick that the count went up by one", per_tick, ones, 0);
    if (letter == 'B' && ones) {
        /* A tick with more than 1.5 times the median held more than one
           tick's time: the count changed late. */
        for (i = 0; i < ones; i++)
            if (per_tick[i] > top && per_tick[i] <= sorted[ones / 2] / 2 * 3)
                top = per_tick[i];
        base_per_tick = top;
        put("  full speed, the most passes in a tick of at most 1.5 times "
            "the median: %lu\r\n", top);
    }
    if (base_per_tick) {
        put("  passes a tick over full speed: %lu per mille\r\n",
            (DWORD)MulDiv((int)avg, 1000, (int)base_per_tick));
        if (ones)
            put("  the median tick over full speed: %lu per mille\r\n",
                (DWORD)MulDiv((int)sorted[ones / 2], 1000,
                              (int)base_per_tick));
    }
}

/* Case B: the thread waits while DSTB spins. */
static void baseline(void)
{
    PROCESS_INFORMATION pi;
    DWORD t0;
    put("case B: the thread waits while DSTB.COM spins\r\n");
    DeleteFileA("C:\\DSP\\B1.TXT");
    DeleteFileA("C:\\DSP\\B2.TXT");
    DeleteFileA("C:\\DSP\\BP.TXT");
    if (!start("C:\\DSP\\DSTB.COM B", &pi, &t0))
        return;
    finish(&pi, t0, INFINITE);
    put("  B1.TXT %s, B2.TXT %s\r\n",
        exists("C:\\DSP\\B1.TXT") ? "there" : "absent",
        exists("C:\\DSP\\B2.TXT") ? "there" : "absent");
    passes('B');
}

static DWORD kept, gaps;

static void gap(DWORD run, DWORD length)
{
    if (kept < MAX_GAPS) {
        run_us[kept] = us(run);
        gap_us[kept] = us(length);
        kept++;
    }
    gaps++;
}

/* Case T and S, the thread spins; case U, it sleeps 10 ms at a time. */
static void turns(char letter)
{
    PROCESS_INFORMATION pi;
    char line[32], name[3][32];
    DWORD seen[2] = {0, 0}, t0, prev, t, t2, d, run_from, last_look, step;
    DWORD limit = 20000, i, looks = 0, long_looks = 0, longest_look = 0;
    DWORD in_gaps = 0, snap_at = 0, snap_us = 0;
    int ended = 0, snapped = 0;
    put("case %c: %s while DSTB.COM spins\r\n", letter,
        letter != 'U' ? "the thread spins" : "the thread calls Sleep(10)");
    for (i = 0; i < 3; i++) {
        wsprintfA(name[i], "C:\\DSP\\%c%c.TXT", letter, "12P"[i]);
        DeleteFileA(name[i]);
    }
    wsprintfA(line, "C:\\DSP\\DSTB.COM %c", letter);
    kept = gaps = 0;
    if (!start(line, &pi, &t0))
        return;
    put("  at once: %s %s, %s %s\r\n", name[0],
        exists(name[0]) ? "there" : "absent", name[1],
        exists(name[1]) ? "there" : "absent");
    step = freq / 1000;
    prev = run_from = last_look = now();
    while (!ended && !seen[1]) {
        if (letter != 'U') {
            t = now();
            d = t - prev;
            if (d > step) {
                gap(prev - run_from, d);
                run_from = t;
            }
            prev = t;
            if (!snapped && us(t - t0) >= 300000) {
                snapped = 1;
                snap_at = us(t - t0);
                screen("about 300 ms in");
                t2 = now();
                snap_us = us(t2 - t);
                /* The time the snapshot took is left out of the run. */
                run_from += t2 - t;
                prev = last_look = t2;
                continue;
            }
            if (t - last_look < 5 * step)
                continue;
        } else {
            t = now();
            Sleep(10);
            d = now() - t;
            if (kept < MAX_GAPS)
                gap_us[kept++] = us(d);
            gaps++;
            t = now();
        }
        for (i = 0; i < 2; i++)
            if (!seen[i] && exists(name[i]))
                seen[i] = us(now() - t0) | 1;
        if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0)
            ended = 1;
        if (letter != 'U') {
            t2 = now();
            d = t2 - t;
            looks++;
            if (us(d) > longest_look)
                longest_look = us(d);
            if (d > step) {
                long_looks++;
                gap(t - run_from, d);
                run_from = t2;
            }
            prev = last_look = t2;
        }
        if (us(now() - t0) / 1000 > limit) {
            put("  gave up after %lu ms\r\n", limit);
            break;
        }
    }
    put("  the loop ended after %s ms: %s\r\n", ms(us(now() - t0)),
        seen[1] ? "file 2 is there" : ended ? "the process ended"
                                            : "time limit");
    for (i = 0; i < 2; i++)
        if (seen[i])
            put("  %s appeared by %s ms\r\n", name[i], ms(seen[i] & ~1));
    if (snapped)
        put("  the look at the screen was at %s ms and took %s ms\r\n",
            ms(snap_at), ms(snap_us));
    if (letter != 'U') {
        put("  gaps of more than 1 ms: %lu; the last run %s ms\r\n", gaps,
            ms(us(prev - run_from)));
        put("  looks for the files: %lu, longest %s ms, %lu over 1 ms "
            "(counted as gaps)\r\n", looks, ms(longest_look), long_looks);
        stats("gaps", gap_us, kept, 1);
        stats("runs before them", run_us, kept, 1);
        put("  the first (run, gap) pairs in ms:\r\n");
        for (i = 0; i < kept && i < 30; i++)
            put("    %s, %s\r\n", ms(run_us[i]), ms(gap_us[i]));
        for (i = 0; i < kept; i++)
            in_gaps += gap_us[i];
        put("  time in gaps: %s ms\r\n", ms(in_gaps));
    } else {
        stats("Sleep(10)", gap_us, kept, 1);
        put("  the first Sleep(10) lengths in ms:\r\n");
        for (i = 0; i < kept && i < 30; i++)
            put("    %s\r\n", ms(gap_us[i]));
    }
    finish(&pi, t0, INFINITE);
    passes(letter);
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
    screen("before the cases");
    baseline();
    turns('T');
    turns('U');
    turns('S');
    waits();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
