/* What a loop of one message for each MsgWaitForMultipleObjects gets when
   two timers are due, where a new timer goes when others were killed, and
   when a WAITALL ends whose event another thread sets. */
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

static HANDLE event;
static double set_after, work_after, began;

/* Sets the event `set_after` ms after `began`, and works on for
   `work_after` ms. */
static DWORD WINAPI setter(void *unused)
{
    while (now() < began + set_after)
        ;
    SetEvent(event);
    spin(work_after);
    return 0;
}

static void one_a_wait(UINT first, UINT second, double work)
{
    double t0 = at_tick(), t[40];
    DWORD r[40];
    int id[40], i;
    MSG m;
    SetTimer(win, 1, first, 0);
    SetTimer(win, 2, second, 0);
    for (i = 0; i < 40; i++) {
        r[i] = MsgWaitForMultipleObjects(0, 0, FALSE, 700, QS_ALLINPUT);
        t[i] = now();
        id[i] = 0;
        if (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            id[i] = m.message == WM_TIMER ? (int)m.wParam : 9;
        spin(work);
    }
    KillTimer(win, 1);
    KillTimer(win, 2);
    drain();
    fprintf(out, "1 of %u ms, 2 of %u ms, one message a wait, then %.0f ms of work:", first, second, work);
    for (i = 0; i < 40; i++)
        fprintf(out, r[i] ? " %d@%.0f(%lX)" : " %d@%.0f", id[i], t[i] - t0, r[i]);
    fprintf(out, "\n");
    fflush(out);
}

static void messages(const char *what, int n)
{
    int i;
    fprintf(out, "%s:", what);
    for (i = 0; i < n; i++) {
        MSG m;
        do
            GetMessage(&m, 0, 0, 0);
        while (m.message != WM_TIMER);
        fprintf(out, " %u", (unsigned)m.wParam);
    }
    fprintf(out, "\n");
    fflush(out);
}

static void three(void)
{
    at_tick();
    SetTimer(win, 1, 40, 0);
    SetTimer(win, 2, 40, 0);
    SetTimer(win, 3, 40, 0);
}

static void end(void)
{
    int i;
    for (i = 1; i <= 6; i++)
        KillTimer(win, i);
    drain();
}

static DWORD WINAPI poster(void *to)
{
    Sleep(1800);
    PostMessage((HWND)to, WM_USER, 0, 0);
    return 0;
}

/* When a wait ends while the message of a timer of 220 ms is left where it
   is: `how` 0 waits in MsgWaitForMultipleObjects, 1 in WaitMessage, and
   after each a look at another window makes what waits old. 2 asks
   GetQueueStatus over and over, and logs when QS_TIMER is new. A posted
   message ends it. */
static void left_waiting(int how)
{
    static const char *const names[] = {
        "MsgWaitForMultipleObjects", "WaitMessage", "GetQueueStatus"
    };
    HWND other = CreateWindow("tmseen", "other", WS_POPUP, 0, 0, 5, 5, 0, 0, 0, 0);
    double t0, t[30];
    DWORD tid;
    HANDLE h;
    MSG m;
    int n = 0;
    drain();
    t0 = at_tick();
    SetTimer(win, 1, 220, 0);
    h = CreateThread(0, 0, poster, other, 0, &tid);
    while (n < 30) {
        if (how == 0)
            MsgWaitForMultipleObjects(0, 0, FALSE, 3000, QS_ALLINPUT);
        else if (how == 1)
            WaitMessage();
        else
            while (!(LOWORD(GetQueueStatus(QS_TIMER)) & QS_TIMER) && now() < t0 + 1900)
                ;
        t[n++] = now();
        if (PeekMessage(&m, other, WM_USER, WM_USER, PM_REMOVE))
            break;
        if (how < 2)
            PeekMessage(&m, other, 0, 0, PM_NOREMOVE);
    }
    KillTimer(win, 1);
    WaitForSingleObject(h, INFINITE);
    CloseHandle(h);
    DestroyWindow(other);
    drain();
    fprintf(out, "a timer of 220 ms left waiting, %s:", names[how]);
    for (how = 0; how < n; how++)
        fprintf(out, " %.0f", t[how] - t0);
    fprintf(out, "\n");
    fflush(out);
}

static void waitall(double after, double work)
{
    double t0 = at_tick(), t;
    DWORD r, tid;
    HANDLE h;
    MSG m;
    ResetEvent(event);
    SetTimer(win, 1, 100, 0);
    began = t0;
    set_after = after;
    work_after = work;
    h = CreateThread(0, 0, setter, 0, 0, &tid);
    r = MsgWaitForMultipleObjects(1, &event, TRUE, 2000, QS_ALLINPUT);
    t = now();
    KillTimer(win, 1);
    WaitForSingleObject(h, INFINITE);
    CloseHandle(h);
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        ;
    fprintf(out, "WAITALL, a timer due at 110 ms, the event set at %.0f by a thread that works %.0f ms more: %lX at %.1f\n",
            after, work, r, t - t0);
    fflush(out);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS c;
    out = fopen("C:\\TMSEEN.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.lpszClassName = "tmseen";
    RegisterClass(&c);
    win = CreateWindow("tmseen", "tmseen", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                       50, 50, 200, 100, 0, 0, inst, 0);
    spin(20000);
    drain();
    one_a_wait(40, 40, 0);
    one_a_wait(40, 1000, 0);
    one_a_wait(1000, 40, 0);
    one_a_wait(40, 220, 0);
    one_a_wait(220, 40, 0);
    one_a_wait(40, 220, 20);
    one_a_wait(40, 40, 60);
    one_a_wait(220, 220, 0);
    left_waiting(0);
    left_waiting(1);
    left_waiting(2);

    three();
    KillTimer(win, 1);
    SetTimer(win, 4, 40, 0);
    messages("1, 2, 3 set, 1 killed, 4 set", 12);
    end();
    three();
    messages("1, 2, 3 set", 9);
    KillTimer(win, 1);
    messages("then 1 killed", 6);
    SetTimer(win, 4, 40, 0);
    messages("then 4 set", 12);
    end();
    three();
    KillTimer(win, 1);
    KillTimer(win, 2);
    SetTimer(win, 4, 40, 0);
    SetTimer(win, 5, 40, 0);
    messages("1, 2, 3 set, 1 and 2 killed, 4 and 5 set", 12);
    end();
    three();
    KillTimer(win, 2);
    KillTimer(win, 1);
    SetTimer(win, 4, 40, 0);
    SetTimer(win, 5, 40, 0);
    messages("1, 2, 3 set, 2 and 1 killed, 4 and 5 set", 12);
    end();
    three();
    KillTimer(win, 2);
    KillTimer(win, 1);
    SetTimer(win, 4, 40, 0);
    SetTimer(win, 5, 40, 0);
    SetTimer(win, 6, 40, 0);
    messages("the same, then 6 set", 12);
    end();

    three();
    KillTimer(win, 1);
    SetTimer(win, 4, 40, 0);
    KillTimer(win, 2);
    KillTimer(win, 4);
    SetTimer(win, 5, 40, 0);
    SetTimer(win, 6, 40, 0);
    messages("1, 2, 3 set, 1 killed, 4 set, 2 and 4 killed, 5 and 6 set", 12);
    end();

    event = CreateEvent(0, TRUE, FALSE, 0);
    waitall(30, 0);
    waitall(30, 200);
    waitall(130, 0);
    waitall(130, 200);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
