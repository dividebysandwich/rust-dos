/* What the holder of the system's lock can do without letting go of it: a
 * thread has a DirectDraw surface locked and waits in USER, sends a message
 * to a window of the other thread, or unlocks and locks again at once.
 * Writes C:\PRB\HOLDER.TXT. Each case is named before it starts, and each
 * wait has an end. */
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

static IDirectDraw *dd;
static IDirectDrawSurface *front, *back, *video;
static HWND window, theirs;
static LARGE_INTEGER hz, start;
static HANDLE go, ended;
static volatile int op;
static volatile long began, took;
static volatile int calls, stop;

static void say(const char *form, ...)
{
    char s[400];
    va_list a;
    DWORD n;
    HANDLE f = CreateFileA("C:\\PRB\\HOLDER.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, FILE_FLAG_WRITE_THROUGH, 0);
    va_start(a, form);
    vsprintf(s, form, a);
    va_end(a);
    strcat(s, "\r\n");
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, s, strlen(s), &n, 0);
    FlushFileBuffers(f);
    CloseHandle(f);
}

static long now(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return (long)((t.QuadPart - start.QuadPart) * 1000 / hz.QuadPart);
}

static HRESULT lock(IDirectDrawSurface *s, DWORD flags)
{
    DDSURFACEDESC d;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    return IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT | flags, NULL);
}

enum { CURSOR, POST, SEND_OWN, THREAD_ID, PUMP, LOOP, DEFPROC };

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_USER)
        return 77;
    if (m == WM_USER + 1) {
        POINT p;
        GetCursorPos(&p);
        return 78;
    }
    return DefWindowProcA(w, m, wp, lp);
}

static DWORD WINAPI second(LPVOID unused)
{
    MSG m;
    POINT p;
    DWORD id;
    theirs = CreateWindowA("holder", "", WS_POPUP, 0, 0, 8, 8, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetEvent(ended);
    for (;;) {
        WaitForSingleObject(go, INFINITE);
        if (stop)
            return 0;
        if (op != PUMP)
            Sleep(50);
        began = now();
        switch (op) {
        case CURSOR: GetCursorPos(&p); break;
        case POST: PostMessageA(window, WM_USER, 0, 0); break;
        case SEND_OWN: SendMessageA(theirs, WM_USER, 0, 0); break;
        case THREAD_ID: GetWindowThreadProcessId(window, &id); break;
        case DEFPROC: DefWindowProcA(theirs, WM_SETTEXT, 0, (LPARAM)"x"); break;
        case PUMP:
            SetTimer(theirs, 1, 700, NULL);
            while (GetMessageA(&m, NULL, 0, 0) && m.message != WM_TIMER)
                DispatchMessageA(&m);
            KillTimer(theirs, 1);
            break;
        case LOOP:
            while (!stop) {
                GetCursorPos(&p);
                calls++;
                Sleep(1);
            }
            stop = 0;
            break;
        }
        took = now() - began;
        SetEvent(ended);
    }
}

static void begin(int o)
{
    op = o;
    took = -1;
    ResetEvent(ended);
    SetEvent(go);
}

static void end(const char *what)
{
    if (WaitForSingleObject(ended, 3000) != WAIT_OBJECT_0)
        say("  %s: the other thread's call hasn't ended after 3 s", what);
    else
        say("  %s: began at %ld, took %ld ms", what, began, took);
}

static void flags(const char *mode)
{
    IDirectDrawSurface *s[3];
    static const char *name[] = {"front", "back", "video"};
    static const char *call[] = {"GetCursorPos", "PostMessage", "SendMessage to its own window", "GetWindowThreadProcessId"};
    int i, k;
    s[0] = front;
    s[1] = back;
    s[2] = video;
    say("== %s: a hold of 200 ms, the other thread's call 50 ms into it", mode);
    for (i = 0; i < 3; i++)
        for (k = 0; k < 2; k++) {
            HRESULT hr;
            say(" %s%s", name[i], k ? ", DDLOCK_NOSYSLOCK" : "");
            hr = lock(s[i], k ? DDLOCK_NOSYSLOCK : 0);
            begin(CURSOR);
            Sleep(200);
            IDirectDrawSurface_Unlock(s[i], NULL);
            if (hr)
                say("  Lock %08lX", (long)hr);
            end("GetCursorPos");
        }
    for (i = 1; i < 4; i++) {
        lock(back, 0);
        begin(i);
        Sleep(200);
        IDirectDrawSurface_Unlock(back, NULL);
        end(call[i]);
    }
    lock(back, 0);
    begin(DEFPROC);
    Sleep(200);
    IDirectDrawSurface_Unlock(back, NULL);
    end("DefWindowProc WM_SETTEXT");
}

static void waits(void)
{
    static const char *name[] = {"MsgWaitForMultipleObjects for 400 ms", "GetMessage with a timer of 400 ms",
                                 "WaitMessage with a timer of 400 ms", "PeekMessage in a loop for 400 ms", "Sleep 400 ms",
                                 "WaitForSingleObject for 400 ms"};
    int i, k;
    MSG m;
    say("== the holder of the back buffer waits; the other thread starts 50 ms after it");
    static const int order[] = {4, 5, 3, 1, 2, 0};
    int j;
    for (j = 0; j < 6; j++)
        for (k = 0; k < 2; k++) {
            long a, b;
            DWORD r = 0;
            HANDLE none = CreateEventA(NULL, TRUE, FALSE, NULL);
            i = order[j];
            while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
                DispatchMessageA(&m);
            say(" %s, the other calls %s", name[i], k ? "PostMessage to it" : "GetCursorPos");
            if (i == 1 || i == 2)
                SetTimer(window, 1, 400, NULL);
            lock(back, 0);
            begin(k ? POST : CURSOR);
            a = now();
            switch (i) {
            case 0: r = MsgWaitForMultipleObjects(0, NULL, FALSE, 400, QS_ALLINPUT); break;
            case 1: GetMessageA(&m, NULL, 0, 0); r = m.message; break;
            case 2: WaitMessage(); break;
            case 3:
                while (now() - a < 400)
                    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
                break;
            case 4: Sleep(400); break;
            case 5: r = WaitForSingleObject(none, 400); break;
            }
            b = now();
            KillTimer(window, 1);
            Sleep(200);
            IDirectDrawSurface_Unlock(back, NULL);
            say("  waited from %ld to %ld, gave %lX, unlocked at %ld", a, b, r, now());
            end("the other");
            CloseHandle(none);
        }
    say("== the holder waits in MsgWaitForMultipleObjects until 100 ms, then has the surface for 300 ms more; the other calls at 200 ms");
    {
        long a = now();
        lock(back, 0);
        MsgWaitForMultipleObjects(0, NULL, FALSE, 100, QS_ALLINPUT);
        Sleep(50);
        begin(CURSOR);
        Sleep(300);
        IDirectDrawSurface_Unlock(back, NULL);
        say("  from %ld to %ld", a, now());
        end("the other");
    }
}

static void sends(void)
{
    int k;
    say("== the holder sends a message to a window of the other thread, which waits in GetMessage");
    for (k = 0; k < 4; k++) {
        DWORD answer = 0;
        LRESULT r;
        long a;
        say(" %s, its procedure %s", k & 1 ? "with the back buffer locked" : "without a lock",
            k & 2 ? "calls GetCursorPos" : "answers at once");
        begin(PUMP);
        Sleep(100);
        if (k & 1)
            lock(back, 0);
        a = now();
        r = SendMessageTimeoutA(theirs, WM_USER + (k >> 1), 0, 0, SMTO_NORMAL, 400, &answer);
        a = now() - a;
        if (k & 1)
            IDirectDrawSurface_Unlock(back, NULL);
        say("  SendMessageTimeout gave %ld, answer %lu, after %ld ms", (long)r, answer, a);
        end("the other's loop");
    }
}

static void again(HANDLE thread)
{
    static const int priority[] = {THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL};
    int k, i, j;
    say("== the holder unlocks and locks again at once, 40 holds of 10 ms; the other calls GetCursorPos with Sleep(1) between");
    for (k = 0; k < 6; k++) {
        long a;
        SetThreadPriority(thread, priority[k % 3]);
        calls = 0;
        begin(LOOP);
        a = now();
        for (i = 0; i < 40; i++) {
            long t = now();
            lock(back, 0);
            if (k < 3)
                Sleep(10);
            else
                while (now() - t < 10)
                    for (j = 0; j < 1000; j++)
                        __asm__ volatile("nop");
            IDirectDrawSurface_Unlock(back, NULL);
        }
        a = now() - a;
        i = calls;
        stop = 1;
        WaitForSingleObject(ended, 3000);
        stop = 0;
        say("  priority %d, the holder %s: %d calls in %ld ms", priority[k % 3], k < 3 ? "sleeps" : "is busy", i, a);
    }
    SetThreadPriority(thread, THREAD_PRIORITY_NORMAL);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    DDSURFACEDESC d;
    DDSCAPS caps;
    DWORD id;
    HANDLE t;
    WNDCLASSA c;

    QueryPerformanceFrequency(&hz);
    QueryPerformanceCounter(&start);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = proc;
    c.lpszClassName = "holder";
    c.hInstance = inst;
    RegisterClassA(&c);
    window = CreateWindowA("holder", "holder", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL, inst, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    ended = CreateEventA(NULL, FALSE, FALSE, NULL);
    DirectDrawCreate(NULL, &dd, NULL);
    t = CreateThread(NULL, 0, second, NULL, 0, &id);
    WaitForSingleObject(ended, 3000);

    IDirectDraw_SetCooperativeLevel(dd, window, DDSCL_NORMAL);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    IDirectDraw_CreateSurface(dd, &d, &back, NULL);
    IDirectDraw_CreateSurface(dd, &d, &video, NULL);
    flags("windowed");
    IDirectDrawSurface_Release(video);
    IDirectDrawSurface_Release(back);
    IDirectDrawSurface_Release(front);

    IDirectDraw_SetCooperativeLevel(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    IDirectDrawSurface_GetAttachedSurface(front, &caps, &back);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    IDirectDraw_CreateSurface(dd, &d, &video, NULL);
    flags("exclusive, 640x480x16");
    again(t);
    sends();
    waits();
    IDirectDraw_RestoreDisplayMode(dd);
    stop = 1;
    SetEvent(go);
    WaitForSingleObject(t, 1000);
    say("done");
    return 0;
}
