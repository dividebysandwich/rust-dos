/* What of a timer set or left alone: late takes of periods longer than a
   tick, waits in MsgWaitForMultipleObjects, and timers due at one tick. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static LARGE_INTEGER freq;

static double now(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart * 1000.0 / freq.QuadPart;
}

static void spin(double ms)
{
    double end = now() + ms;
    while (now() < end)
        ;
}

static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
}

/* The time of the next message of timer `id`. */
static double next(UINT id)
{
    MSG m;
    for (;;) {
        GetMessage(&m, 0, 0, 0);
        if (m.message == WM_TIMER && m.wParam == id)
            return now();
        DispatchMessage(&m);
    }
}

static HWND win;

/* The time of a tick, by a timer of 10 ms. */
static double at_tick(void)
{
    double t;
    SetTimer(win, 9, 10, 0);
    next(9);
    t = next(9);
    KillTimer(win, 9);
    return t;
}

static void steps(const char *when)
{
    DWORD t, l = GetTickCount();
    int i = 0;
    fprintf(out, "GetTickCount steps, %s:", when);
    while (i < 16) {
        t = GetTickCount();
        if (t != l) {
            fprintf(out, " %lu", t - l);
            l = t;
            i++;
        }
    }
    fprintf(out, "\n");
}

/* Timer 1 of `period`: after its second message nobody looks for `late`
   ms, then the times of the next four, in ms after a tick. */
static void left_alone(UINT period, double late)
{
    double t0 = at_tick(), t[6];
    int i;
    SetTimer(win, 1, period, 0);
    for (i = 0; i < 6; i++) {
        t[i] = next(1);
        if (i == 1)
            spin(late);
    }
    KillTimer(win, 1);
    fprintf(out, "period %u, not looked at for %.0f ms after the second:", period, late);
    for (i = 0; i < 6; i++)
        fprintf(out, " %.1f", t[i] - t0);
    fprintf(out, "\n");
}

/* Every message's handler works for `work` ms. */
static void handler(UINT period, double work)
{
    double t0 = at_tick(), t[10];
    int i;
    SetTimer(win, 1, period, 0);
    for (i = 0; i < 10; i++) {
        t[i] = next(1);
        spin(work);
    }
    KillTimer(win, 1);
    fprintf(out, "period %u, a handler of %.0f ms:", period, work);
    for (i = 0; i < 10; i++)
        fprintf(out, " %.1f", t[i] - t0);
    fprintf(out, "\n");
}

/* The returns of a message wait while timer 1 runs, in ms after a tick,
   and those of GetMessage right after, to compare. */
static void waits(const char *what, UINT period, DWORD count, HANDLE h, BOOL all)
{
    double t0 = at_tick(), t[8];
    DWORD r[8];
    MSG m;
    int i;
    SetTimer(win, 1, period, 0);
    for (i = 0; i < 8; i++) {
        r[i] = MsgWaitForMultipleObjects(count, count ? &h : 0, all, 2000, QS_ALLINPUT);
        t[i] = now();
        if (PeekMessage(&m, 0, WM_TIMER, WM_TIMER, PM_REMOVE))
            r[i] |= 0x10;
        else
            drain();
    }
    fprintf(out, "%s, period %u, returns (+10 with the message):", what, period);
    for (i = 0; i < 8; i++)
        fprintf(out, " %.1f=%lX", t[i] - t0, r[i]);
    fprintf(out, "; GetMessage:");
    for (i = 0; i < 3; i++)
        fprintf(out, " %.1f", next(1) - t0);
    KillTimer(win, 1);
    fprintf(out, "\n");
}

/* Which timer's message comes: `n` timers with these ids and periods, set
   in this order right after a tick, a handler of `work` ms. */
static void order(int n, const UINT *id, const UINT *period, double work)
{
    double t0 = at_tick(), t[24];
    UINT got[24];
    MSG m;
    int i;
    for (i = 0; i < n; i++)
        SetTimer(win, id[i], period[i], 0);
    for (i = 0; i < 24; ) {
        GetMessage(&m, 0, 0, 0);
        if (m.message != WM_TIMER) {
            DispatchMessage(&m);
            continue;
        }
        t[i] = now();
        got[i++] = m.wParam;
        spin(work);
    }
    for (i = 0; i < n; i++)
        KillTimer(win, id[i]);
    drain();
    fprintf(out, "set in this order:");
    for (i = 0; i < n; i++)
        fprintf(out, " %u of %u ms", id[i], period[i]);
    fprintf(out, "; a handler of %.0f ms:", work);
    for (i = 0; i < 24; i++)
        fprintf(out, " %u@%.0f", got[i], t[i] - t0);
    fprintf(out, "\n");
    fflush(out);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const UINT ids[][3] = { { 1, 2, 3 }, { 2, 1, 3 }, { 3, 2, 1 } };
    static const UINT periods[][3] = {
        { 10, 40, 0 }, { 40, 10, 0 }, { 40, 40, 0 }, { 55, 110, 0 }, { 110, 55, 0 },
        { 40, 40, 40 }, { 10, 100, 150 }, { 150, 100, 10 } };
    static const double works[] = { 0, 20, 60 };
    static const double lates[] = { 60, 120, 150, 170, 200, 230, 290 };
    static const UINT longer[] = { 100, 150, 250 };
    WNDCLASS c;
    HANDLE unset, set;
    int i, j, k;
    out = fopen("C:\\TMTIE.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.lpszClassName = "tmtie";
    RegisterClass(&c);
    win = CreateWindow("tmtie", "tmtie", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                       50, 50, 200, 100, 0, 0, inst, 0);
    spin(20000);
    drain();
    steps("at the start");
    for (i = 0; i < sizeof longer / sizeof *longer; i++)
        for (j = 0; j < sizeof lates / sizeof *lates; j++)
            left_alone(longer[i], lates[j]);
    handler(100, 60);
    handler(100, 130);
    handler(100, 160);
    handler(150, 180);
    handler(150, 200);
    fflush(out);
    unset = CreateEvent(0, TRUE, FALSE, 0);
    set = CreateEvent(0, TRUE, TRUE, 0);
    for (i = 40; i <= 100; i += 60) {
        waits("no handles", i, 0, 0, FALSE);
        waits("an event not set", i, 1, unset, FALSE);
        waits("WAITALL, an event set", i, 1, set, TRUE);
        waits("WAITALL, an event not set", i, 1, unset, TRUE);
    }
    fflush(out);
    for (i = 0; i < sizeof periods / sizeof *periods; i++)
        for (j = 0; j < (periods[i][2] ? 3 : 2); j++)
            for (k = 0; k < sizeof works / sizeof *works; k++)
                order(periods[i][2] ? 3 : 2, ids[j], periods[i], works[k]);
    steps("at the end");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
