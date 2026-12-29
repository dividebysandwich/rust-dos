/* phase.c: where in a millisecond timeSetEvent's calls and WM_TIMER
 * come, and how often both are due at once. One source for a Win16 and a
 * Win32 program (build.sh, build.cmd). Writes C:\PRB\PHASE16.TXT or PHASE32.TXT and
 * ends it with "done". The README says what each part is for. */
#include <windows.h>
#include <mmsystem.h>
#ifdef _WIN32
#define NAME "C:\\PRB\\PHASE32.TXT"
#define CALLEE
#else
#include <i86.h>
#define NAME "C:\\PRB\\PHASE16.TXT"
#define CALLEE _export _loadds
#endif

#define WM_CHAIN (WM_USER + 1)

static HFILE out;
static char line[200];
static volatile DWORD called_at, calls;
static volatile DWORD times[64], read_there;
static HWND post_to;
static UINT set, posted;

static void put(const char *s)
{
    _lwrite(out, s, lstrlen(s));
#ifdef _WIN32
    FlushFileBuffers((HANDLE)out);
#endif
}

/* The PC's timer chip's count, 1193182 a second: VTD's service for a
 * Win16 program, QueryPerformanceCounter for a Win32 one. */
#ifdef _WIN32
static DWORD chip(void)
{
    LARGE_INTEGER c;
    QueryPerformanceCounter(&c);
    return c.LowPart;
}
static int chip_ready(void)
{
    LARGE_INTEGER f;
    QueryPerformanceFrequency(&f);
    wsprintf(line, "chip counts a second: %lu\r\n", f.LowPart);
    put(line);
    return f.LowPart == 1193182 || f.LowPart == 1193180;
}
#else
static DWORD vtd;
static DWORD ask_vtd(void);
#pragma aux ask_vtd = \
    "mov ax, 0100h" \
    "call dword ptr vtd" \
    ".386" \
    "mov edx, eax" \
    "shr edx, 16" \
    value [dx ax] modify [bx cx];
/* Without that service (the built-in Windows of rust-dos has none), whole
 * milliseconds, which show the chains but not the places in one. */
static DWORD chip(void) { return vtd ? ask_vtd() : timeGetTime() * 1193; }
static int chip_ready(void)
{
    union REGS r;
    struct SREGS s;
    segread(&s);
    s.es = 0;
    r.x.di = 0;
    r.x.ax = 0x1684;
    r.x.bx = 5;
    int86x(0x2F, &r, &r, &s);
    vtd = MAKELONG(r.x.di, s.es);
    wsprintf(line, "VTD's service: %s\r\n", (LPSTR)(vtd ? "there" : "none, whole milliseconds"));
    put(line);
    return 1;
}
#endif

/* Microseconds of a few seconds of the chip's counts at most. */
static DWORD micros(DWORD counts) { return counts / 1193 * 1000 + counts % 1193 * 1000 / 1193; }

void CALLBACK CALLEE called(UINT id, UINT msg, DWORD user, DWORD a, DWORD b)
{
    DWORD now = chip();
    called_at = now;
    read_there = timeGetTime();
    if (calls < 64) times[calls] = now;
    calls++;
    if (post_to) posted = PostMessage(post_to, WM_CHAIN, 0, 0);
}

static LPTIMECALLBACK proc;

/* The moment timeGetTime moves on. */
static DWORD step(void)
{
    DWORD t = timeGetTime();
    while (timeGetTime() == t) {}
    return chip();
}

static void busy(DWORD us)
{
    DWORD from = chip();
    while (micros(chip() - from) < us) {}
}

/* The milliseconds that timeGetTime moves on from before timeSetEvent to
 * the call, as read in it, for calls made all over a millisecond. */
static void readings(UINT delay)
{
    int i;
    wsprintf(line, "one shot %u, timeGetTime in the call less the one before setting it:", delay);
    put(line);
    for (i = 0; i < 12; i++) {
        DWORD t;
        step();
        busy(i * 80);
        calls = 0;
        t = timeGetTime();
        timeSetEvent(delay, 1, proc, 0, TIME_ONESHOT);
        while (!calls) {}
        wsprintf(line, " %lu", read_there - t);
        put(line);
    }
    put("\r\n");
}

/* One-shot timers set `after` microseconds after a millisecond's start:
 * when the call came, from there and before the start of the next one. */
static void one_shots(UINT delay, UINT res, int begin, UINT after)
{
    int i;
    wsprintf(line, "one shot %u, resolution %u, period asked %d, set %u us in:", delay, res, begin, after);
    put(line);
    if (begin) timeBeginPeriod(1);
    for (i = 0; i < 6; i++) {
        DWORD s = step(), n;
        busy(after);
        calls = 0;
        timeSetEvent(delay, res, proc, 0, TIME_ONESHOT);
        while (!calls) {}
        n = step();
        wsprintf(line, " %lu/%lu", micros(called_at - s), micros(n - called_at));
        put(line);
    }
    if (begin) timeEndPeriod(1);
    put("\r\n");
}

static void periodic(UINT delay, UINT res)
{
    UINT id, i;
    DWORD s = step(), n;
    calls = 0;
    id = timeSetEvent(delay, res, proc, 0, TIME_PERIODIC);
    while (calls < 24) {}
    timeKillEvent(id);
    n = step();
    wsprintf(line, "periodic %u, resolution %u: first after %lu, last %lu before a start, steps", delay, res,
             micros(times[0] - s), micros(n - times[23]));
    put(line);
    for (i = 1; i < 24; i++) {
        wsprintf(line, " %lu", micros(times[i] - times[i - 1]));
        put(line);
    }
    put("\r\n");
}

/* WM_TIMER alone: the steps, and how long before a millisecond's start. */
static void timer_messages(HWND w, UINT period)
{
    MSG m;
    int i;
    DWORD last = 0;
    SetTimer(w, 1, period, NULL);
    wsprintf(line, "WM_TIMER of %u, step/before a start:", period);
    put(line);
    for (i = 0; i < 16;) {
        DWORD now, n;
        GetMessage(&m, NULL, 0, 0);
        if (m.message != WM_TIMER) continue;
        now = chip();
        n = step();
        if (i) {
            wsprintf(line, " %lu/%lu", micros(now - last), micros(n - now));
            put(line);
        }
        last = now;
        i++;
    }
    KillTimer(w, 1);
    put("\r\n");
}

/* As QuickTime for Windows does: a one-shot timer's call posts a
 * message; the program takes it, works for `work` microseconds, looks
 * whether another message waits, and sets the next timer. */
static void chain(HWND w, UINT period, UINT delay, DWORD work)
{
    MSG m, seen;
    DWORD from = timeGetTime(), n = 0, hits = 0, timers = 0, first = 0;
    char where[90];
    int at = 0;
    where[0] = 0;
    post_to = w;
    if (period) SetTimer(w, 1, period, NULL);
    set = timeSetEvent(delay, 1, proc, 0, TIME_ONESHOT);
    while (timeGetTime() - from < 8000) {
#ifdef _WIN32
        /* As GetMessage waits, but for a second at most. */
        if (!PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {
            if (MsgWaitForMultipleObjects(0, NULL, FALSE, 1000, QS_ALLINPUT) == WAIT_TIMEOUT) {
                wsprintf(line, "nothing for 1000 ms: %lu taken, %lu calls, timeSetEvent gave %u, PostMessage %u\r\n",
                         n, calls, set, posted);
                put(line);
                set = timeSetEvent(delay, 1, proc, 0, TIME_ONESHOT);
            }
            continue;
        }
#else
        GetMessage(&m, NULL, 0, 0);
#endif
        if (m.message == WM_TIMER) timers++;
        if (m.message == WM_CHAIN) {
            if (work) busy(work);
            n++;
            if (PeekMessage(&seen, NULL, 0, 0, PM_NOREMOVE)) {
                if (!hits) first = timeGetTime() - from;
                hits++;
                if (at < 70) at += wsprintf(where + at, " %lu:%x", n, seen.message);
            }
            set = timeSetEvent(delay, 1, proc, 0, TIME_ONESHOT);
        }
        DispatchMessage(&m);
    }
    post_to = 0;
    if (period) KillTimer(w, 1);
    busy(100000);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {}
    wsprintf(line, "timer %u, chain %u, work %lu us: %lu taken, %lu timers, a message waits %lu times, first at %lu ms:",
             period, delay, work, n, timers, hits, first);
    put(line);
    put(where);
    put("\r\n");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const UINT delays[] = {1, 2, 10, 35, 50}, in[] = {100, 500, 850}, periods[] = {10, 50, 55, 100};
    OFSTRUCT of;
    HWND w;
    int i, j;
    MSG m;
    out = OpenFile(NAME, &of, OF_CREATE | OF_WRITE);
    if (out == HFILE_ERROR) out = OpenFile("C:\\PHASE.TXT", &of, OF_CREATE | OF_WRITE);
    if (!chip_ready()) {
        put("no clock\r\ndone\r\n");
        _lclose(out);
        return 0;
    }
#ifdef _WIN32
    proc = called;
#else
    proc = (LPTIMECALLBACK)MakeProcInstance((FARPROC)called, inst);
    GlobalPageLock((HGLOBAL)FP_SEG(called));
    GlobalPageLock((HGLOBAL)FP_SEG(&calls));
#endif
    w = CreateWindow("STATIC", "phase", WS_POPUP, 0, 0, 10, 10, NULL, NULL, inst, NULL);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {}
    for (i = 0; i < 5; i++)
        for (j = 0; j < 3; j++) one_shots(delays[i], 1, 1, in[j]);
    for (j = 0; j < 3; j++) one_shots(10, 1, 0, in[j]);
    for (j = 0; j < 3; j++) one_shots(10, 0, 0, in[j]);
    for (j = 0; j < 3; j++) one_shots(10, 10, 0, in[j]);
    one_shots(35, 35, 0, 500);
    readings(1);
    readings(10);
    readings(35);
    periodic(1, 1);
    periodic(7, 1);
    periodic(35, 1);
    periodic(35, 35);
    for (i = 0; i < 4; i++) timer_messages(w, periods[i]);
    chain(w, 0, 35, 0);
    chain(w, 50, 35, 0);
    chain(w, 50, 35, 1500);
    chain(w, 10, 35, 0);
    chain(w, 100, 34, 0);
    timeBeginPeriod(1);
    put("period of 1 asked for:\r\n");
    readings(1);
    readings(10);
    readings(35);
    periodic(1, 1);
    periodic(7, 1);
    periodic(35, 1);
    chain(w, 50, 35, 0);
    timeEndPeriod(1);
    DestroyWindow(w);
    put("done\r\n");
    _lclose(out);
    return 0;
}

#ifdef _WIN32
/* No C runtime: MSVC's needs functions that Windows 98 lacks. */
void start(void) { ExitProcess(WinMain(GetModuleHandle(NULL), NULL, GetCommandLine(), 0)); }
#endif
