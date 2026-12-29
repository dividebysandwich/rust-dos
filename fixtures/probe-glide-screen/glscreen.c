/* GLSCREEN.EXE: what Windows says of its screen while a program has
   3dfx's Glide 2 open on a Voodoo3 or Banshee, whose driver sets the
   mode. The desktop is set to 800x600 at 16 bits first,
   in the registry too. Glide then opens
   640x480 on the program's window, 640x480 with no window (0), and
   1024x768 on the window. At each step the program logs the screen's
   size by GetSystemMetrics, the desktop window's rectangle,
   EnumDisplaySettings' current mode, the window's rectangle, how far
   SetCursorPos and mouse_event can move the cursor, and the cursor's
   place before. The window procedure logs WM_DISPLAYCHANGE, WM_SIZE,
   WM_MOVE and WM_ACTIVATEAPP with the screen's size and the clip rectangle
   at that moment, as does that of a second, maximized window behind it.
   The cursor is clipped to 700x500 before each open. Then a second
   copy of the program opens Glide and this one's window comes to the
   front and gives way again, and copies of it end by returning from
   WinMain and by TerminateProcess with Glide open. Loads glide2x.dll
   itself. Writes C:\GLSCREEN.TXT. */
#include <windows.h>

typedef void(__stdcall *V0)(void);
typedef int(__stdcall *I1)(DWORD);
typedef int(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);

static HANDLE log;
static HWND win, back;
static const char *who = "";

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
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
    ClipCursor(0);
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
    {
        RECT c;
        GetClipCursor(&c);
        put("    %s%s message %04X %08lX %08lX%s, screen %dx%d, clip %d,%d-%d,%d\r\n", who,
            h == back ? "back" : "window", m, w, l, InSendMessage() ? " (sent)" : "",
            GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), c.left, c.top, c.right,
            c.bottom);
    }
    return DefWindowProcA(h, m, w, l);
}

static void clip(void)
{
    RECT c;
    SetRect(&c, 0, 0, 700, 500);
    ClipCursor(&c);
}

/* Starts a copy of this program, which opens Glide at 640x480. */
static PROCESS_INFORMATION copy(const char *arg)
{
    PROCESS_INFORMATION p;
    STARTUPINFOA s;
    char line[60];
    ZeroMemory(&s, sizeof(s));
    s.cb = sizeof(s);
    ZeroMemory(&p, sizeof(p));
    clip();
    wsprintfA(line, "C:\\GLSCREEN.EXE %s", arg);
    put("copy %s: CreateProcess %d\r\n", arg,
        CreateProcessA(0, line, 0, 0, 0, 0, 0, 0, &s, &p));
    return p;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc;
    DEVMODEA d;
    HMODULE g;
    V0 init, close, shutdown;
    I1 select;
    OPEN open;
    PROCESS_INFORMATION p;
    int i;
    log = CreateFileA("C:\\GLSCREEN.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      *cmd ? OPEN_EXISTING : CREATE_ALWAYS, 0, 0);
    if (*cmd)
        who = "copy's ";
    ZeroMemory(&d, sizeof(d));
    d.dmSize = sizeof(d);
    d.dmPelsWidth = 800;
    d.dmPelsHeight = 600;
    d.dmBitsPerPel = 16;
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    if (!*cmd)
        put("ChangeDisplaySettings %ld\r\n", ChangeDisplaySettingsA(&d, CDS_UPDATEREGISTRY));
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "glscreen";
    RegisterClassA(&wc);
    if (!*cmd)
        back = CreateWindowExA(0, "glscreen", "back", WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE,
                               0, 0, 300, 200, 0, 0, inst, 0);
    win = CreateWindowExA(*cmd ? WS_EX_TOPMOST : 0, "glscreen", *cmd ? "copy" : "glscreen", WS_POPUP | WS_VISIBLE, 0, 0, 800,
                          600, 0, 0, inst, 0);
    SetForegroundWindow(win);
    pump(500);
    if (!*cmd)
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
    if (*cmd) {
        select(0);
        put("copy's grSstWinOpen %d\r\n", open((DWORD)win, 7, 0, 0, 0, 2, 0));
        pump(2500);
        if (*cmd == 'f') {
            put("copy's SetForegroundWindow %d\r\n",
                SetForegroundWindow(FindWindowA("glscreen", "glscreen")));
            pump(3000);
            put("copy's SetForegroundWindow %d\r\n", SetForegroundWindow(win));
            pump(3000);
        }
        put("copy ends\r\n");
        if (*cmd == 't')
            TerminateProcess(GetCurrentProcess(), 7);
        return 0;
    }
    for (i = 0; i < 3; i++) {
        static const char *names[] = {"640x480 on the window", "640x480 with no window",
                                      "1024x768 on the window"};
        int ok;
        select(0);
        clip();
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
    select(0);
    put("open 640x480, then 800x600 without a close\r\n");
    put("  grSstWinOpen %d\r\n", open((DWORD)win, 7, 0, 0, 0, 2, 0));
    pump(300);
    put("  grSstWinOpen %d\r\n", open((DWORD)win, 8, 0, 0, 0, 2, 0));
    pump(500);
    state("second open");
    close();
    pump(500);
    state("closed");
    shutdown();
    p = copy("front");
    pump(2000);
    state("copy has Glide open");
    pump(2000);
    state("this window in front");
    pump(2500);
    state("copy in front again");
    pump(3000);
    WaitForSingleObject(p.hProcess, 20000);
    pump(500);
    state("copy ended behind");
    p = copy("return");
    pump(3000);
    WaitForSingleObject(p.hProcess, 20000);
    pump(500);
    state("copy returned from WinMain");
    p = copy("terminate");
    pump(3000);
    WaitForSingleObject(p.hProcess, 20000);
    pump(500);
    state("copy terminated");
    ChangeDisplaySettingsA(0, 0);
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
