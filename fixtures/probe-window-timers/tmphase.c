/* Where does a window timer's first period start, and do timers share ticks? */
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

static double called[8];
static int calls;
static void CALLBACK proc(HWND w, UINT msg, UINT id, DWORD time)
{
    if (calls < 8)
        called[calls++] = now();
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const UINT periods[] = { 1, 40, 55, 56, 100, 250 };
    WNDCLASS c;
    HWND win;
    int i, phase;
    double tick, set, a, b;
    MSG m;
    out = fopen("C:\\TMPHASE.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.lpszClassName = "tmphase";
    RegisterClass(&c);
    win = CreateWindow("tmphase", "tmphase", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                       50, 50, 200, 100, 0, 0, inst, 0);
    spin(3000);
    drain();

    fprintf(out, "timer 1 runs on every tick; timer 2 is set some ms after a tick\n");
    for (i = 0; i < sizeof periods / sizeof *periods; i++) {
        fprintf(out, "period %u: first message, in ms after that tick:", periods[i]);
        for (phase = 1; phase < 55; phase += 6) {
            SetTimer(win, 1, 10, 0);
            next(1);
            tick = next(1);
            KillTimer(win, 1);
            spin(phase);
            SetTimer(win, 2, periods[i], 0);
            a = next(2);
            b = next(2);
            KillTimer(win, 2);
            fprintf(out, "  +%d: %.1f, then %.1f", phase, a - tick, b - a);
        }
        fprintf(out, "\n");
        fflush(out);
    }

    fprintf(out, "set again each time its message comes, 20 ms of work before\n");
    for (i = 0; i < sizeof periods / sizeof *periods; i++) {
        SetTimer(win, 2, periods[i], 0);
        a = next(2);
        fprintf(out, "period %u:", periods[i]);
        for (phase = 0; phase < 6; phase++) {
            spin(20);
            SetTimer(win, 2, periods[i], 0);
            b = next(2);
            fprintf(out, " %.1f", b - a);
            a = b;
        }
        KillTimer(win, 2);
        fprintf(out, "\n");
        fflush(out);
    }

    fprintf(out, "set again every 30 ms, before it is due:");
    set = now();
    for (i = 0; i < 20; i++) {
        SetTimer(win, 2, 40, 0);
        spin(30);
        if (PeekMessage(&m, 0, WM_TIMER, WM_TIMER, PM_REMOVE))
            fprintf(out, " %d", i);
    }
    KillTimer(win, 2);
    fprintf(out, "\n");

    fprintf(out, "not looked at for 300 ms, then:");
    SetTimer(win, 2, 40, 0);
    next(2);
    a = now();
    spin(300);
    for (i = 0; i < 5; i++)
        fprintf(out, " %.1f", next(2) - a);
    KillTimer(win, 2);
    fprintf(out, "\n");

    fprintf(out, "a callback, period 40:");
    set = SetTimer(0, 0, 40, (TIMERPROC)proc);
    a = now();
    while (calls < 8) {
        GetMessage(&m, 0, 0, 0);
        DispatchMessage(&m);
    }
    KillTimer(0, (UINT)set);
    for (i = 0; i < 8; i++)
        fprintf(out, " %.1f", called[i] - a);
    fprintf(out, "\n");
    drain();

    {
        DWORD t = GetTickCount(), l = t;
        fprintf(out, "GetTickCount steps:");
        for (i = 0; i < 12; ) {
            t = GetTickCount();
            if (t != l) {
                fprintf(out, " %lu", t - l);
                l = t;
                i++;
            }
        }
        fprintf(out, "\nat a tick, GetTickCount against the tick before:");
        SetTimer(win, 2, 10, 0);
        next(2);
        l = GetTickCount();
        for (i = 0; i < 20; i++) {
            next(2);
            t = GetTickCount();
            fprintf(out, " %lu", t - l);
            l = t;
        }
        KillTimer(win, 2);
        fprintf(out, "\n");
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
