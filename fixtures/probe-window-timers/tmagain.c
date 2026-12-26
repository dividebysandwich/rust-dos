/* Does a timer that is set again keep its place among those due at the same
   tick, and do windows and timers without one share the order? */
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

static UINT none;                /* the timer without a window */

/* The next 12 timer messages: 1 to 3 are the window's, 4 the other
   window's timer 1, 5 the one without a window. */
static void log_messages(const char *what, HWND other, double t0)
{
    MSG m;
    int i, id[12];
    double t[12];
    for (i = 0; i < 12; ) {
        GetMessage(&m, 0, 0, 0);
        if (m.message != WM_TIMER) {
            DispatchMessage(&m);
            continue;
        }
        t[i] = now();
        id[i++] = m.hwnd == win ? m.wParam : m.hwnd == other ? 4 : 5;
    }
    fprintf(out, "%s:", what);
    for (i = 0; i < 12; i++)
        fprintf(out, " %d@%.0f", id[i], t[i] - t0);
    fprintf(out, "\n");
    fflush(out);
}

static void three(void)
{
    SetTimer(win, 1, 40, 0);
    SetTimer(win, 2, 40, 0);
    SetTimer(win, 3, 40, 0);
}

static void end(void)
{
    KillTimer(win, 1);
    KillTimer(win, 2);
    KillTimer(win, 3);
    drain();
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS c;
    HWND other;
    double t0;
    int i;
    out = fopen("C:\\TMAGAIN.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.lpszClassName = "tmagain";
    RegisterClass(&c);
    win = CreateWindow("tmagain", "tmagain", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                       50, 50, 200, 100, 0, 0, inst, 0);
    other = CreateWindow("tmagain", "other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                         300, 50, 200, 100, 0, 0, inst, 0);
    spin(20000);
    drain();
    t0 = at_tick();
    three();
    log_messages("timers 1, 2 and 3 of 40 ms", other, t0);
    end();
    for (i = 1; i <= 3; i++) {
        char what[60];
        t0 = at_tick();
        three();
        SetTimer(win, i, 40, 0);
        sprintf(what, "the same, then %d set again", i);
        log_messages(what, other, t0);
        end();
    }
    t0 = at_tick();
    three();
    SetTimer(win, 1, 50, 0);
    log_messages("the same, then 1 set again to 50 ms", other, t0);
    end();
    t0 = at_tick();
    three();
    KillTimer(win, 2);
    SetTimer(win, 2, 40, 0);
    log_messages("the same, then 2 killed and set", other, t0);
    end();
    t0 = at_tick();
    SetTimer(win, 1, 40, 0);
    SetTimer(other, 1, 40, 0);
    none = SetTimer(0, 0, 40, 0);
    SetTimer(win, 2, 40, 0);
    log_messages("window's 1, other window's (4), no window's (5), window's 2", other, t0);
    KillTimer(other, 1);
    KillTimer(0, none);
    end();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
