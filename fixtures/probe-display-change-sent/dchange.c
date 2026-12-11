/* When WM_DISPLAYCHANGE reaches a program's windows. The main thread
   makes a popup window; a second thread makes another and pumps its
   messages. The main thread then changes the mode with DirectDraw
   (IDirectDraw::SetDisplayMode, then RestoreDisplayMode) and with
   ChangeDisplaySettings (with CDS_FULLSCREEN, then back with NULL), to
   640x480x16, or 800x600x16 on a 640x480 desktop, and sends
   SendNotifyMessage(HWND_BROADCAST) with WM_APP, a registered message
   and WM_USER+1, then PostMessage(HWND_BROADCAST, WM_APP+1) and
   SendMessage(HWND_BROADCAST, WM_APP+2).
   Each window procedure logs the messages it gets (but WM_NCHITTEST,
   WM_SETCURSOR and WM_MOUSEMOVE), with InSendMessage
   and whether the main thread was inside one of those calls then.
   Writes C:\DCHANGE.TXT and quits. */
#include <windows.h>
#include <stdio.h>
#include <ddraw.h>

static FILE *out;
static CRITICAL_SECTION lock;
static const char *inside = NULL;
static HWND win, other;
static HANDLE ready;
static UINT registered;

static void logf(const char *fmt, ...)
{
    va_list ap;
    EnterCriticalSection(&lock);
    va_start(ap, fmt);
    vfprintf(out, fmt, ap);
    va_end(ap);
    fflush(out);
    LeaveCriticalSection(&lock);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_DISPLAYCHANGE || (m >= WM_USER && m <= WM_APP + 2) || (registered && m == registered))
        logf("  %s window: %s w %08lX l %08lX, InSendMessage %d, main thread %s\n",
             h == win ? "main" : "other",
             m == WM_APP ? "WM_APP" : m == WM_APP + 1 ? "WM_APP+1" : m == WM_APP + 2 ? "WM_APP+2"
             : m == WM_USER + 1 ? "WM_USER+1" : m == registered ? "registered" : m == WM_DISPLAYCHANGE ? "WM_DISPLAYCHANGE" : "another WM_USER",
             (unsigned long)w, (unsigned long)l, InSendMessage() ? 1 : 0,
             inside ? inside : "outside the calls");
    else if (m != WM_NCHITTEST && m != WM_SETCURSOR && m != WM_MOUSEMOVE)
        logf("  %s window: message %04X, InSendMessage %d, main thread %s\n",
             h == win ? "main" : "other", m, InSendMessage() ? 1 : 0,
             inside ? inside : "outside the calls");
    return DefWindowProc(h, m, w, l);
}

static HWND make(const char *title, int x)
{
    return CreateWindowEx(0, "DCHANGE", title, WS_POPUP | WS_VISIBLE, x, 0, 200, 100,
                          NULL, NULL, GetModuleHandle(NULL), NULL);
}

static DWORD WINAPI thread(LPVOID p)
{
    MSG m;
    other = make("other", 300);
    SetEvent(ready);
    while (GetMessage(&m, NULL, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessage(&m);
    }
    return 0;
}

static void pump(const char *what)
{
    MSG m;
    DWORD until = GetTickCount() + 500;
    logf("%s: pumping\n", what);
    while (GetTickCount() < until) {
        while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
        Sleep(10);
    }
}

int main(void)
{
    WNDCLASS wc;
    LPDIRECTDRAW dd1;
    LPDIRECTDRAW dd;
    DEVMODE dm;
    HRESULT hr;
    LONG r;
    DWORD tid, mw, mh;

    out = fopen("C:\\DCHANGE.TXT", "w");
    InitializeCriticalSection(&lock);
    logf("GetVersion %08lX\n", (unsigned long)GetVersion());
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandle(NULL);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "DCHANGE";
    RegisterClass(&wc);
    win = make("main", 0);
    logf("main window %08lX\n", (unsigned long)win);
    ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    CreateThread(NULL, 0, thread, NULL, 0, &tid);
    WaitForSingleObject(ready, 5000);
    pump("start");

    hr = DirectDrawCreate(NULL, &dd1, NULL);
    dd = dd1;
    logf("DirectDrawCreate %08lX\n", (unsigned long)hr);
    if (FAILED(hr)) return 1;
    hr = IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    logf("SetCooperativeLevel %08lX\n", (unsigned long)hr);
    pump("after SetCooperativeLevel");

    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    EnumDisplaySettings(NULL, ENUM_CURRENT_SETTINGS, &dm);
    logf("desktop %lux%lux%lu\n", dm.dmPelsWidth, dm.dmPelsHeight, dm.dmBitsPerPel);
    mw = dm.dmPelsWidth == 640 ? 800 : 640;
    mh = dm.dmPelsWidth == 640 ? 600 : 480;
    inside = "inside SetDisplayMode";
    hr = IDirectDraw_SetDisplayMode(dd, mw, mh, 16);
    inside = NULL;
    logf("SetDisplayMode %lux%lux16 returned %08lX\n", mw, mh, (unsigned long)hr);
    pump("after SetDisplayMode");

    inside = "inside RestoreDisplayMode";
    hr = IDirectDraw_RestoreDisplayMode(dd);
    inside = NULL;
    logf("RestoreDisplayMode returned %08lX\n", (unsigned long)hr);
    pump("after RestoreDisplayMode");
    IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_NORMAL);
    IDirectDraw_Release(dd);
    pump("after the release");

    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmPelsWidth = mw;
    dm.dmPelsHeight = mh;
    dm.dmBitsPerPel = 16;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    inside = "inside ChangeDisplaySettings";
    r = ChangeDisplaySettings(&dm, CDS_FULLSCREEN);
    inside = NULL;
    logf("ChangeDisplaySettings %lux%lux16 returned %ld\n", mw, mh, r);
    pump("after ChangeDisplaySettings");
    inside = "inside ChangeDisplaySettings(NULL)";
    r = ChangeDisplaySettings(NULL, 0);
    inside = NULL;
    logf("ChangeDisplaySettings(NULL) returned %ld\n", r);
    pump("after ChangeDisplaySettings(NULL)");

    inside = "inside SendNotifyMessage";
    r = SendNotifyMessage(HWND_BROADCAST, WM_APP, 1, 2);
    inside = NULL;
    logf("SendNotifyMessage(HWND_BROADCAST, WM_APP) returned %ld\n", r);
    pump("after SendNotifyMessage");
    registered = RegisterWindowMessage("DCHANGE probe");
    inside = "inside SendNotifyMessage of a registered message";
    r = SendNotifyMessage(HWND_BROADCAST, registered, 3, 4);
    inside = NULL;
    logf("SendNotifyMessage(HWND_BROADCAST, registered) returned %ld\n", r);
    pump("after the registered SendNotifyMessage");
    inside = "inside SendNotifyMessage of WM_USER+1";
    r = SendNotifyMessage(HWND_BROADCAST, WM_USER + 1, 5, 6);
    inside = NULL;
    logf("SendNotifyMessage(HWND_BROADCAST, WM_USER+1) returned %ld\n", r);
    pump("after SendNotifyMessage of WM_USER+1");
    inside = "inside PostMessage";
    r = PostMessage(HWND_BROADCAST, WM_APP + 1, 7, 8);
    inside = NULL;
    logf("PostMessage(HWND_BROADCAST, WM_APP+1) returned %ld\n", r);
    pump("after PostMessage");
    inside = "inside SendMessage";
    r = SendMessage(HWND_BROADCAST, WM_APP + 2, 9, 10);
    inside = NULL;
    logf("SendMessage(HWND_BROADCAST, WM_APP+2) returned %ld\n", r);
    pump("after SendMessage");

    logf("done\n");
    fclose(out);
    return 0;
}
