/* What Windows' clocks read when the first program after boot starts.
   Run from WIN.INI's run= line, it logs GetTickCount, timeGetTime,
   timeGetSystemTime and QueryPerformanceCounter (in milliseconds), then
   the three read in turn 20 times, then the times of the messages it
   gets (one it posts itself, WM_PAINT, WM_TIMER from a timer of its
   window and the time a TimerProc is given, WM_QUIT), each beside
   GetTickCount, with their places beside GetMessagePos, and last
   DirectShow's system clock and DirectMusic's master clock read in turn
   with timeGetTime. The log goes to the file given as its argument
   (C:\UPTIME.TXT by default). */
#include <windows.h>
#include <mmsystem.h>
#include <objbase.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static DWORD proc_time, proc_tick;
static int proc_calls;

/* QueryPerformanceCounter, in microseconds. */
static DWORD qpc_us(void)
{
    LARGE_INTEGER count, rate;

    if (!QueryPerformanceFrequency(&rate) || !QueryPerformanceCounter(&count))
        return 0;
    return (DWORD)(count.QuadPart * 1000000 / rate.QuadPart);
}

static void CALLBACK timer_proc(HWND hwnd, UINT msg, UINT id, DWORD time)
{
    if (proc_calls++ == 0) {
        proc_time = time;
        proc_tick = GetTickCount();
    }
}

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;

    if (msg == WM_PAINT) {
        BeginPaint(hwnd, &ps);
        EndPaint(hwnd, &ps);
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

/* Takes the next message from first to last, logs its time beside
   GetTickCount and its place beside GetMessagePos, and dispatches it.
   The cursor moves to a new place first, so that a place shows whether
   it was taken before or after the move. With get, GetMessage takes
   it, and otherwise PeekMessage. */
static void take(const char *what, UINT first, UINT last, int get)
{
    static int moves;
    MSG msg;
    DWORD start = GetTickCount(), pos;

    moves++;
    SetCursorPos(100 + moves * 10, 200 + moves * 10);
    while (GetTickCount() - start < 3000) {
        if (get ? GetMessage(&msg, NULL, first, last) >= 0
                : PeekMessage(&msg, NULL, first, last, PM_REMOVE)) {
            pos = GetMessagePos();
            fprintf(out, "%s time %lu, GetMessageTime %lu, GetTickCount %lu, pt %ld,%ld, GetMessagePos %d,%d\n",
                    what, msg.time, (DWORD)GetMessageTime(), GetTickCount(),
                    msg.pt.x, msg.pt.y, (short)LOWORD(pos), (short)HIWORD(pos));
            if (msg.message != WM_QUIT)
                DispatchMessage(&msg);
            return;
        }
    }
    fprintf(out, "%s not received\n", what);
}

/* IReferenceClock's GetTime, the fourth entry of its table. */
typedef HRESULT (STDMETHODCALLTYPE *get_time_fn)(void *, LONGLONG *);
/* IDirectMusic's GetMasterClock, the eighth. */
typedef HRESULT (STDMETHODCALLTYPE *master_clock_fn)(void *, GUID *, void **);
typedef ULONG (STDMETHODCALLTYPE *release_fn)(void *);

#define VTABLE(p) (*(void ***)(p))

static const GUID clsid_system_clock =
    {0xe436ebb1, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_reference_clock =
    {0x56a86897, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID clsid_direct_music =
    {0x636b9f10, 0x0c7d, 0x11d1, {0x95, 0xb2, 0x00, 0x20, 0xaf, 0xdc, 0x74, 0x21}};
static const GUID iid_direct_music =
    {0x6536115a, 0x7b2d, 0x11d2, {0xba, 0x18, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};

/* Reads timeGetTime and a reference clock in turn, 5 times. The clock's
   time is logged in milliseconds. */
static void read_clock(const char *what, void *clock)
{
    get_time_fn get_time = (get_time_fn)VTABLE(clock)[3];
    LONGLONG t;
    DWORD mm, i;
    HRESULT hr;

    for (i = 0; i < 5; i++) {
        mm = timeGetTime();
        t = 0;
        hr = get_time(clock, &t);
        fprintf(out, "%s GetTime %08lX %lu ms, timeGetTime before %lu\n",
                what, (DWORD)hr, (DWORD)(t / 10000), mm);
        Sleep(7);
    }
    ((release_fn)VTABLE(clock)[2])(clock);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *name = (cmd && *cmd) ? cmd : "C:\\UPTIME.TXT";
    DWORD tick, mm, us, i;
    MMTIME sys;
    LARGE_INTEGER count, rate;
    MSG msg;
    POINT cursor;
    OSVERSIONINFO version;
    WNDCLASS wc;
    HWND hwnd;
    HRESULT hr;
    void *obj, *clock;

    out = fopen(name, "w");
    tick = GetTickCount();
    mm = timeGetTime();
    if (!out)
        return 1;
    sys.wType = TIME_MS;
    timeGetSystemTime(&sys, sizeof sys);
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionEx(&version);
    fprintf(out, "Windows %lu.%02lu build %lu platform %lu\n",
            version.dwMajorVersion, version.dwMinorVersion,
            version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    fprintf(out, "GetTickCount %lu\n", tick);
    fprintf(out, "timeGetTime %lu\n", mm);
    fprintf(out, "timeGetSystemTime %lu (type %u)\n", sys.u.ms, sys.wType);
    if (QueryPerformanceFrequency(&rate) && QueryPerformanceCounter(&count))
        fprintf(out, "QueryPerformanceCounter %lu ms (rate %lu)\n",
                (DWORD)(count.QuadPart * 1000 / rate.QuadPart),
                (DWORD)rate.QuadPart);

    /* The three clocks read one after the other, 20 times, with a pause
       between the rounds: a gap between two clocks that stays the same
       in every round is one between their counts, and one that goes is
       how long the first read took. */
    for (i = 0; i < 20; i++) {
        tick = GetTickCount();
        mm = timeGetTime();
        us = qpc_us();
        fprintf(out, "round %lu: GetTickCount %lu timeGetTime %lu QueryPerformanceCounter %lu.%03lu ms\n",
                i, tick, mm, us / 1000, us % 1000);
        Sleep(13);
    }

    /* A thread has no message queue until it calls a USER function
       that makes one, and PostThreadMessage fails without it. */
    PeekMessage(&msg, NULL, 0, 0, PM_NOREMOVE);
    PostThreadMessage(GetCurrentThreadId(), WM_USER, 0, 0);
    GetCursorPos(&cursor);
    if (PeekMessage(&msg, NULL, WM_USER, WM_USER, PM_REMOVE))
        fprintf(out, "posted message time %lu, GetMessageTime %lu, GetTickCount %lu, pt %s GetCursorPos\n",
                msg.time, (DWORD)GetMessageTime(), GetTickCount(),
                msg.pt.x == cursor.x && msg.pt.y == cursor.y ? "is" : "isn't");
    else
        fprintf(out, "posted message not received\n");

    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "UptimeProbe";
    RegisterClass(&wc);
    hwnd = CreateWindow("UptimeProbe", "uptime", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        10, 10, 200, 100, NULL, NULL, inst, NULL);
    /* The window's first WM_PAINT, from showing it, is taken first. */
    take("first WM_PAINT", WM_PAINT, WM_PAINT, 0);
    Sleep(30);
    InvalidateRect(hwnd, NULL, TRUE);
    take("WM_PAINT", WM_PAINT, WM_PAINT, 0);
    Sleep(30);
    InvalidateRect(hwnd, NULL, TRUE);
    take("WM_PAINT by GetMessage", WM_PAINT, WM_PAINT, 1);
    SetTimer(hwnd, 1, 50, NULL);
    take("WM_TIMER", WM_TIMER, WM_TIMER, 0);
    KillTimer(hwnd, 1);
    SetTimer(NULL, 0, 50, (TIMERPROC)timer_proc);
    take("WM_TIMER with a TimerProc", WM_TIMER, WM_TIMER, 0);
    fprintf(out, "TimerProc calls %d, time %lu, GetTickCount in it %lu\n",
            proc_calls, proc_time, proc_tick);
    DestroyWindow(hwnd);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    PostThreadMessage(GetCurrentThreadId(), WM_USER, 0, 0);
    take("posted message", WM_USER, WM_USER, 0);
    Sleep(30);
    PostQuitMessage(0);
    take("WM_QUIT", 0, 0, 0);
    PostThreadMessage(GetCurrentThreadId(), WM_USER, 0, 0);
    take("posted message", WM_USER, WM_USER, 0);
    Sleep(30);
    PostQuitMessage(0);
    take("WM_QUIT by GetMessage", 0, 0, 1);

    hr = CoInitialize(NULL);
    fprintf(out, "CoInitialize %08lX\n", (DWORD)hr);
    obj = NULL;
    hr = CoCreateInstance(&clsid_system_clock, NULL, CLSCTX_INPROC_SERVER,
                          &iid_reference_clock, &obj);
    fprintf(out, "system clock %08lX\n", (DWORD)hr);
    if (SUCCEEDED(hr) && obj)
        read_clock("system clock", obj);
    obj = NULL;
    hr = CoCreateInstance(&clsid_direct_music, NULL, CLSCTX_INPROC_SERVER,
                          &iid_direct_music, &obj);
    fprintf(out, "DirectMusic %08lX\n", (DWORD)hr);
    if (SUCCEEDED(hr) && obj) {
        clock = NULL;
        hr = ((master_clock_fn)VTABLE(obj)[7])(obj, NULL, &clock);
        fprintf(out, "GetMasterClock %08lX\n", (DWORD)hr);
        if (SUCCEEDED(hr) && clock)
            read_clock("master clock", clock);
        ((release_fn)VTABLE(obj)[2])(obj);
    }
    CoUninitialize();

    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
