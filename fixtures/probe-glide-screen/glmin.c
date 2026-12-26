/* GLMIN.EXE: 3dfx's Glide 2 and 3 on a Voodoo3 close while their window is
   minimized, hidden or maximized. What the window gets, its place and
   the place it is restored to, then the window shown again. Also
   grSstWinOpen on a minimized window. glscreen.c and glmore.c have the
   window that is shown as Glide made it. Writes C:\GLMIN.TXT. */
#include <windows.h>

typedef void(__stdcall *V0)(void);
typedef int(__stdcall *I1)(DWORD);
typedef DWORD(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);

static HANDLE log;
static HWND win, back, child;
static int quiet = 1;
static V0 init, shut, finish;
static I1 pick, shut3;
static OPEN open2;
static DWORD opened;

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
    FlushFileBuffers(log);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    } while ((LONG)(end - GetTickCount()) > 0);
}

static const char *name(HWND h)
{
    return h == win ? "window" : h == back ? "back" : h == child ? "child" : h ? "another" : "none";
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (!quiet && h != child && (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED)) {
        WINDOWPOS *p = (WINDOWPOS *)l;
        put("    %s %04X after %ld, %d,%d %dx%d, flags %04X\r\n", name(h), m, (LONG)p->hwndInsertAfter,
            p->x, p->y, p->cx, p->cy, p->flags);
    }
    if (!quiet && h != child &&
        (m == WM_ACTIVATEAPP || m == WM_ACTIVATE || m == WM_DISPLAYCHANGE || m == WM_SIZE ||
         m == WM_MOVE || m == WM_SHOWWINDOW || m == WM_SETFOCUS || m == WM_KILLFOCUS ||
         m == WM_QUERYOPEN))
        put("    %s %04X %08lX %08lX, screen %dx%d\r\n", name(h), m, w, l,
            GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    return DefWindowProcA(h, m, w, l);
}

static void state(const char *step)
{
    WINDOWPLACEMENT p;
    RECT r;
    put("  %s: screen %dx%d", step, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    GetWindowRect(win, &r);
    ZeroMemory(&p, sizeof(p));
    p.length = sizeof(p);
    GetWindowPlacement(win, &p);
    put(", window %d,%d-%d,%d style %08lX/%08lX", r.left, r.top, r.right, r.bottom,
        GetWindowLongA(win, GWL_STYLE), GetWindowLongA(win, GWL_EXSTYLE));
    r = p.rcNormalPosition;
    put(", placement %u normal %d,%d-%d,%d, front %s, focus %s\r\n", p.showCmd, r.left, r.top,
        r.right, r.bottom, name(GetForegroundWindow()), name(GetFocus()));
}

static void mode(int w, int h, int bpp)
{
    DEVMODEA d;
    ZeroMemory(&d, sizeof(d));
    d.dmSize = sizeof(d);
    d.dmPelsWidth = w;
    d.dmPelsHeight = h;
    d.dmBitsPerPel = bpp;
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    put("ChangeDisplaySettings %dx%dx%d: %ld\r\n", w, h, bpp,
        ChangeDisplaySettingsA(&d, CDS_UPDATEREGISTRY));
    pump(1500);
}

static void windows(DWORD style, int x, int y, int w, int h, HWND front)
{
    quiet = 1;
    win = CreateWindowExA(0, "glmore", "glmore", style, x, y, w, h, 0, 0, GetModuleHandleA(0), 0);
    child = CreateWindowExA(0, "glmore", "", WS_CHILD | WS_VISIBLE, 5, 5, 50, 40, win, 0,
                            GetModuleHandleA(0), 0);
    SetForegroundWindow(front ? front : win);
    pump(300);
    quiet = 0;
}

enum { AT_ONCE = 1, SHUTDOWN = 2, PLAIN = 4, FIRST = 8, AGAIN = 16, OTHER = 32, REOPEN = 64 };

/* Opens Glide at resolution `res`, shows the window with `cmd`, closes
   Glide and shows the window with `then`. */
static void session(const char *what, DWORD style, int res, int cmd, int then, int more)
{
    put("%s\r\n", what);
    windows(style, 10, 20, 300, 200, 0);
    /* The style of GTA 2's window: only WS_VISIBLE. */
    if (more & PLAIN)
        SetWindowLongA(win, GWL_STYLE, WS_VISIBLE);
    if (more & FIRST) {
        put("  ShowWindow %d: %d\r\n", cmd, ShowWindow(win, cmd));
        pump(300);
    }
    state("before");
    pick(0);
    opened = open2((DWORD)win, res, 0, 0, 0, 2, shut3 ? 1 : 0);
    put("  grSstWinOpen %d\r\n", opened != 0);
    pump(300);
    state("open");
    if (cmd >= 0 && !(more & FIRST)) {
        put("  ShowWindow %d: %d\r\n", cmd, ShowWindow(win, cmd));
        if (!(more & AT_ONCE))
            pump(300);
        state("shown so");
    }
    /* Glide 2 only: 800x600 while 640x480 is open. */
    if (more & REOPEN) {
        put("  grSstWinOpen 8 %d\r\n", open2((DWORD)win, 8, 0, 0, 0, 2, 0) != 0);
        pump(300);
        state("opened again");
    }
    if (more & OTHER) {
        put("  SetForegroundWindow back: %d\r\n", SetForegroundWindow(back) != 0);
        pump(300);
        state("behind");
    }
    if (more & AGAIN) {
        put("  ShowWindow %d: %d\r\n", then, ShowWindow(win, then));
        pump(300);
        state("shown again");
    }
    put(more & SHUTDOWN ? "  grGlideShutdown\r\n" : "  grSstWinClose\r\n");
    if (more & SHUTDOWN)
        finish();
    else if (shut3)
        shut3(opened);
    else
        shut();
    state("closed");
    pump(300);
    state("later");
    if (then >= 0 && !(more & AGAIN)) {
        put("  ShowWindow %d: %d\r\n", then, ShowWindow(win, then));
        pump(300);
        state("shown again");
    }
    quiet = 1;
    DestroyWindow(win);
    if (more & SHUTDOWN) {
        mode(800, 600, 16);
        init();
    }
    pump(300);
    SetWindowPos(back, HWND_BOTTOM, 100, 80, 400, 300, 0);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE g;
    WNDCLASSA wc;
    const DWORD popup = WS_POPUP | WS_VISIBLE, framed = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
    log = CreateFileA("C:\\GLMIN.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "glmore";
    RegisterClassA(&wc);
    mode(800, 600, 16);
    back = CreateWindowExA(0, "glmore", "back", framed, 100, 80, 400, 300, 0, 0, inst, 0);
    g = LoadLibraryA("glide2x.dll");
    init = (V0)GetProcAddress(g, "_grGlideInit@0");
    pick = (I1)GetProcAddress(g, "_grSstSelect@4");
    open2 = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    shut = (V0)GetProcAddress(g, "_grSstWinClose@0");
    finish = (V0)GetProcAddress(g, "_grGlideShutdown@0");
    if (!init || !pick || !open2 || !shut || !finish) {
        put("no Glide\r\ndone\r\n");
        return 1;
    }
    init();
    /* Resolutions: 7 is 640x480, 8 is 800x600 and 12 is 1024x768. */
    session("1 a popup, 640x480", popup, 7, -1, -1, 0);
    session("2 minimized with SW_SHOWMINNOACTIVE, restored", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
    session("3 the same, closed at once", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, AT_ONCE);
    session("4 only WS_VISIBLE, closed at once, SW_SHOWNORMAL", popup, 7, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, AT_ONCE | PLAIN);
    session("5 minimized with SW_MINIMIZE", popup, 7, SW_MINIMIZE, SW_RESTORE, 0);
    session("6 minimized with SW_SHOWMINIMIZED", popup, 7, SW_SHOWMINIMIZED, SW_RESTORE, 0);
    session("7 a framed window minimized", framed, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
    session("8 minimized, 1024x768", popup, 12, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
    session("9 minimized, 800x600, the desktop's mode", popup, 8, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
    session("10 minimized, grGlideShutdown", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, SHUTDOWN);
    session("11 minimized and restored while open", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, AGAIN);
    session("12 hidden", popup, 7, SW_HIDE, SW_SHOW, 0);
    session("13 hidden, 1024x768", popup, 12, SW_HIDE, SW_SHOW, 0);
    session("14 maximized", framed, 7, SW_SHOWMAXIMIZED, SW_RESTORE, 0);
    session("15 another window in front", popup, 7, -1, SW_RESTORE, OTHER);
    session("16 opened on a minimized window", popup, 7, SW_SHOWMINNOACTIVE, -1, FIRST);
    session("17 opened on a minimized framed window", framed, 7, SW_SHOWMINNOACTIVE, -1, FIRST);
    session("18 another window in front, 1024x768", popup, 12, -1, SW_RESTORE, OTHER);
    session("19 minimized with SW_MINIMIZE, 1024x768", popup, 12, SW_MINIMIZE, SW_RESTORE, 0);
    session("20 a popup, 1024x768", popup, 12, -1, -1, 0);
    session("21 minimized, opened again", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, REOPEN);
    finish();
    FreeLibrary(g);
    g = LoadLibraryA("glide3x.dll");
    init = (V0)GetProcAddress(g, "_grGlideInit@0");
    pick = (I1)GetProcAddress(g, "_grSstSelect@4");
    open2 = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    shut3 = (I1)GetProcAddress(g, "_grSstWinClose@4");
    finish = (V0)GetProcAddress(g, "_grGlideShutdown@0");
    if (init && pick && open2 && shut3 && finish) {
        init();
        session("22 Glide 3, a popup, 640x480", popup, 7, -1, -1, 0);
        session("23 Glide 3, minimized", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
        session("24 Glide 3, minimized, 1024x768", popup, 12, SW_SHOWMINNOACTIVE, SW_RESTORE, 0);
        session("25 Glide 3, a popup, 1024x768", popup, 12, -1, -1, 0);
        session("26 Glide 3, hidden, 1024x768", popup, 12, SW_HIDE, SW_SHOW, 0);
        session("27 Glide 3, another window in front, 1024x768", popup, 12, -1, SW_RESTORE, OTHER);
        session("28 Glide 3, maximized", framed, 7, SW_SHOWMAXIMIZED, SW_RESTORE, 0);
        session("29 Glide 3, minimized, grGlideShutdown", popup, 7, SW_SHOWMINNOACTIVE, SW_RESTORE, SHUTDOWN);
    } else
        put("no Glide 3\r\n");
    ChangeDisplaySettingsA(0, 0);
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
