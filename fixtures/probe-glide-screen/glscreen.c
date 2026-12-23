/* GLSCREEN.EXE: what Windows says of its screen while a program has
   3dfx's Glide 2 open on a Voodoo3 or Banshee, whose driver sets the
   mode. The desktop is set to 800x600 at 16 bits first. Glide then opens
   640x480 on the program's window, 640x480 with no window (0), and
   1024x768 on the window. At each step the program logs the screen's
   size by GetSystemMetrics, the desktop window's rectangle,
   EnumDisplaySettings' current mode, the window's rectangle, how far
   SetCursorPos and mouse_event can move the cursor, and the cursor's
   place before. The window procedure logs WM_DISPLAYCHANGE, WM_SIZE,
   WM_MOVE and WM_ACTIVATEAPP. Loads glide2x.dll itself. Writes
   C:\GLSCREEN.TXT. */
#include <windows.h>

typedef void(__stdcall *V0)(void);
typedef int(__stdcall *I1)(DWORD);
typedef int(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);

static HANDLE log;
static HWND win;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    } while ((LONG)(end - GetTickCount()) > 0);
}

static void state(const char *step)
{
    DEVMODEA d;
    RECT r;
    POINT p, a, b;
    HDC dc = GetDC(0);
    put("%s\r\n  metrics %dx%d, gdi %dx%dx%d", step, GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN), GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES),
        GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(0, dc);
    GetWindowRect(GetDesktopWindow(), &r);
    put(", desktop %d,%d-%d,%d", r.left, r.top, r.right, r.bottom);
    ZeroMemory(&d, sizeof(d));
    d.dmSize = sizeof(d);
    if (EnumDisplaySettingsA(0, (DWORD)-1, &d))
        put(", current %lux%lux%lu", d.dmPelsWidth, d.dmPelsHeight, d.dmBitsPerPel);
    GetWindowRect(win, &r);
    put("\r\n  window %d,%d-%d,%d", r.left, r.top, r.right, r.bottom);
    GetClipCursor(&r);
    put(", clip %d,%d-%d,%d", r.left, r.top, r.right, r.bottom);
    GetCursorPos(&p);
    SetCursorPos(3000, 3000);
    GetCursorPos(&a);
    SetCursorPos(10, 10);
    mouse_event(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, 65535, 65535, 0, 0);
    pump(100);
    GetCursorPos(&b);
    put("\r\n  cursor at %d,%d; SetCursorPos to %d,%d; mouse_event to %d,%d\r\n", p.x, p.y, a.x,
        a.y, b.x, b.y);
    SetCursorPos(700, 500);
    pump(100);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_ACTIVATEAPP || m == WM_DISPLAYCHANGE || m == WM_SIZE || m == WM_MOVE)
        put("    message %04X %08lX %08lX%s\r\n", m, w, l, InSendMessage() ? " (sent)" : "");
    return DefWindowProcA(h, m, w, l);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc;
    DEVMODEA d;
    HMODULE g;
    V0 init, close, shutdown;
    I1 select;
    OPEN open;
    int i;
    log = CreateFileA("C:\\GLSCREEN.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    ZeroMemory(&d, sizeof(d));
    d.dmSize = sizeof(d);
    d.dmPelsWidth = 800;
    d.dmPelsHeight = 600;
    d.dmBitsPerPel = 16;
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    put("ChangeDisplaySettings %ld\r\n", ChangeDisplaySettingsA(&d, 0));
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "glscreen";
    RegisterClassA(&wc);
    win = CreateWindowExA(WS_EX_TOPMOST, "glscreen", "glscreen", WS_POPUP | WS_VISIBLE, 0, 0, 800,
                          600, 0, 0, inst, 0);
    SetForegroundWindow(win);
    pump(500);
    state("desktop");
    g = LoadLibraryA("glide2x.dll");
    init = (V0)GetProcAddress(g, "_grGlideInit@0");
    select = (I1)GetProcAddress(g, "_grSstSelect@4");
    open = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    close = (V0)GetProcAddress(g, "_grSstWinClose@0");
    shutdown = (V0)GetProcAddress(g, "_grGlideShutdown@0");
    if (!init || !select || !open || !close || !shutdown) {
        put("no glide2x.dll\r\ndone\r\n");
        return 1;
    }
    init();
    for (i = 0; i < 3; i++) {
        static const char *names[] = {"640x480 on the window", "640x480 with no window",
                                      "1024x768 on the window"};
        int ok;
        select(0);
        put("open %s\r\n", names[i]);
        ok = open(i == 1 ? 0 : (DWORD)win, i == 2 ? 12 : 7, 0, 0, 0, 2, 0);
        put("  grSstWinOpen %d\r\n", ok);
        state("after the call");
        pump(500);
        state("half a second later");
        if (ok) {
            put("close\r\n");
            close();
            pump(500);
            state("closed");
        }
    }
    shutdown();
    ChangeDisplaySettingsA(0, 0);
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
