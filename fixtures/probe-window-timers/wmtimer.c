/* When do a window timer's messages come, for a period of N ms? */
#include <windows.h>
#include <stdio.h>
#include <mmsystem.h>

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

/* Take the timer's messages for `length` ms. Each one's handler works for
   `work` ms. The loop peeks, and counts the looks that found nothing. */
static void run(const char *what, HWND win, UINT period, int length, double work,
                int wait)
{
    static double at[4000];
    int n = 0, empty = 0, i;
    double start, set, least = 1e9, most = 0;
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    set = now();
    SetTimer(win, 7, period, 0);
    start = now();
    while (now() < start + length) {
        if (wait)
            GetMessage(&m, 0, 0, 0);
        else if (!PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            empty++;
            continue;
        }
        if (m.message == WM_TIMER && n < 4000) {
            at[n++] = now() - set;
            if (work)
                spin(work);
        } else
            DispatchMessage(&m);
    }
    KillTimer(win, 7);
    for (i = 1; i < n; i++) {
        double gap = at[i] - at[i - 1];
        if (gap < least) least = gap;
        if (gap > most) most = gap;
    }
    fprintf(out, "%s period %u: %d messages, first after %.1f, mean %.2f, "
            "least %.1f, most %.1f, empty looks %s\n",
            what, period, n, n ? at[0] : -1.0,
            n > 1 ? (at[n - 1] - at[0]) / (n - 1) : -1.0,
            n > 1 ? least : -1.0, most, empty ? "yes" : "none");
    fprintf(out, "   ");
    for (i = 0; i < n && i < 12; i++)
        fprintf(out, " %.1f", at[i]);
    fprintf(out, "\n");
    fflush(out);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const UINT periods[] = { 0, 1, 10, 20, 27, 28, 40, 50, 54, 55, 56, 60, 82, 83,
                                    100, 109, 110, 111, 150, 165, 200, 250, 500, 1000 };
    static const double works[] = { 5, 30, 45, 52, 60, 100 };
    WNDCLASS c;
    HWND win;
    int i;
    out = fopen("C:\\WMTIMER.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.lpszClassName = "wmtimer";
    RegisterClass(&c);
    win = CreateWindow("wmtimer", "wmtimer", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                       50, 50, 200, 100, 0, 0, inst, 0);
    spin(3000);
    for (i = 0; i < sizeof periods / sizeof *periods; i++)
        run("wait", win, periods[i], periods[i] < 200 ? 3000 : 6000, 0, 1);
    for (i = 0; i < 4; i++)
        run("peek", win, periods[i * 4 + 2], 3000, 0, 0);
    timeBeginPeriod(1);
    run("wait, timeBeginPeriod(1)", win, 10, 3000, 0, 1);
    run("wait, timeBeginPeriod(1)", win, 40, 3000, 0, 1);
    run("wait, timeBeginPeriod(1)", win, 100, 3000, 0, 1);
    timeEndPeriod(1);
    for (i = 0; i < sizeof works / sizeof *works; i++) {
        char what[40];
        sprintf(what, "peek, handler %.0f ms,", works[i]);
        run(what, win, 40, 3000, works[i], 0);
        run(what, win, 100, 3000, works[i], 0);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
