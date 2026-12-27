/* GLMORE.EXE: more of what 3dfx's Glide does to Windows on a Voodoo3
   (glscreen.c has the first part): windows of other sizes, places and
   styles, a child window, no valid window, a program that isn't in front,
   opens in the desktop's own mode, opens over an open display, small
   modes, grGlideShutdown without a close, ChangeDisplaySettings and
   grSstControl while Glide is open, desktops of 8 and 32 bits, and
   Glide 3. Writes C:\GLMORE.TXT. */
#include <windows.h>

typedef void(__stdcall *V0)(void);
typedef void(__stdcall *V1)(DWORD);
typedef int(__stdcall *I1)(DWORD);
typedef DWORD(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);

static HANDLE log;
static HWND win, back, child;
static int quiet = 1;
static V0 init, shut;
static I1 pick, control;
static OPEN open2;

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
    if (!quiet && (m == WM_ACTIVATEAPP || m == WM_ACTIVATE || m == WM_DISPLAYCHANGE || m == WM_SIZE ||
                   m == WM_MOVE || m == WM_SHOWWINDOW))
        put("    %s %04X %08lX %08lX, screen %dx%d\r\n", name(h), m, w, l,
            GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    return DefWindowProcA(h, m, w, l);
}

static void state(const char *step)
{
    RECT r, c;
    HDC dc = GetDC(0);
    put("  %s: screen %dx%d, gdi %dx%dx%d", step, GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN), GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES),
        GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(0, dc);
    GetWindowRect(win, &r);
    GetClipCursor(&c);
    put(", window %d,%d-%d,%d style %08lX/%08lX, clip %d,%d-%d,%d, front %s\r\n", r.left, r.top,
        r.right, r.bottom, GetWindowLongA(win, GWL_STYLE), GetWindowLongA(win, GWL_EXSTYLE), c.left,
        c.top, c.right, c.bottom, name(GetForegroundWindow()));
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

static void clip(void)
{
    RECT c;
    SetRect(&c, 0, 0, 500, 400);
    ClipCursor(&c);
}

static void gone(void)
{
    quiet = 1;
    ClipCursor(0);
    DestroyWindow(win);
    pump(200);
}

/* Opens Glide 2 at resolution `res` on `h` and closes it. */
static void session(const char *what, DWORD h, int res)
{
    DWORD ok;
    put("%s\r\n", what);
    state("before");
    pick(0);
    ok = open2(h, res, 0, 0, 0, 2, 0);
    put("  grSstWinOpen %lu\r\n", ok);
    pump(300);
    state("open");
    if (ok) {
        put("  close\r\n");
        shut();
        pump(300);
        state("closed");
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int depths[] = {8, 32};
    HMODULE g;
    WNDCLASSA wc;
    V0 finish;
    DWORD ok;
    int i;
    log = CreateFileA("C:\\GLMORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "glmore";
    RegisterClassA(&wc);
    mode(800, 600, 16);
    back = CreateWindowExA(0, "glmore", "back", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 80, 400, 300,
                           0, 0, inst, 0);
    g = LoadLibraryA("glide2x.dll");
    init = (V0)GetProcAddress(g, "_grGlideInit@0");
    pick = (I1)GetProcAddress(g, "_grSstSelect@4");
    open2 = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    shut = (V0)GetProcAddress(g, "_grSstWinClose@0");
    finish = (V0)GetProcAddress(g, "_grGlideShutdown@0");
    control = (I1)GetProcAddress(g, "_grSstControl@4");
    if (!init || !pick || !open2 || !shut || !finish || !control) {
        put("no Glide\r\ndone\r\n");
        return 1;
    }
    init();

    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    session("a popup of 300x200 at 10,20", (DWORD)win, 7);
    session("the same window again", (DWORD)win, 7);
    gone();
    windows(WS_OVERLAPPEDWINDOW | WS_VISIBLE, 30, 40, 400, 300, 0);
    session("a captioned window of 400x300 at 30,40", (DWORD)win, 7);
    gone();
    windows(WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE, 30, 40, 400, 300, 0);
    ShowWindow(win, SW_MAXIMIZE);
    session("a maximized window", (DWORD)win, 7);
    gone();
    windows(WS_POPUP, 10, 20, 300, 200, 0);
    session("a hidden window", (DWORD)win, 7);
    gone();
    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    session("its child window", (DWORD)child, 7);
    gone();
    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    session("no window (0), it is in front", 0, 7);
    gone();
    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, back);
    session("the window, another of the program in front", (DWORD)win, 7);
    gone();
    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, back);
    session("no window (0), another of the program in front", 0, 7);
    state("the first window after it");
    gone();
    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    session("a handle that is no window", 0x1234, 7);
    gone();
    quiet = 1;
    SetWindowPos(back, 0, 100, 80, 400, 300, SWP_NOZORDER);

    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    clip();
    session("800x600, the desktop's mode, with a clip", (DWORD)win, 8);
    gone();
    windows(WS_POPUP | WS_VISIBLE, 0, 0, 800, 600, 0);
    put("640x480, then 640x480 again, then 1024x768, without a close\r\n");
    pick(0);
    put("  grSstWinOpen %lu\r\n", open2((DWORD)win, 7, 0, 0, 0, 2, 0));
    pump(300);
    clip();
    put("  grSstWinOpen %lu\r\n", open2((DWORD)win, 7, 0, 0, 0, 2, 0));
    pump(300);
    state("the second");
    put("  grSstWinOpen %lu\r\n", open2((DWORD)win, 12, 0, 0, 0, 2, 0));
    pump(300);
    state("the third");
    shut();
    pump(300);
    state("closed");
    gone();

    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    session("resolution 1 (320x240)", (DWORD)win, 1);
    session("resolution 2 (400x256)", (DWORD)win, 2);
    session("resolution 3 (512x384)", (DWORD)win, 3);
    session("resolution 14 (400x300)", (DWORD)win, 14);
    gone();

    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    put("while Glide is open\r\n");
    pick(0);
    put("  grSstWinOpen %lu\r\n", open2((DWORD)win, 7, 0, 0, 0, 2, 0));
    pump(300);
    put("  grSstControl DEACTIVATE %d\r\n", control(2));
    pump(300);
    state("deactivated");
    put("  grSstControl ACTIVATE %d\r\n", control(1));
    pump(300);
    state("activated");
    mode(1024, 768, 16);
    state("another mode set");
    put("  ChangeDisplaySettings NULL %ld\r\n", ChangeDisplaySettingsA(0, 0));
    pump(1500);
    state("the registry's mode set");
    put("  grGlideShutdown\r\n");
    finish();
    pump(500);
    state("shut down");
    gone();
    mode(800, 600, 16);
    init();

    windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
    put("grGlideShutdown without a close\r\n");
    pick(0);
    put("  grSstWinOpen %lu\r\n", open2((DWORD)win, 7, 0, 0, 0, 2, 0));
    pump(300);
    put("  grGlideShutdown\r\n");
    finish();
    pump(500);
    state("shut down");
    gone();
    ChangeDisplaySettingsA(0, 0);
    pump(1000);

    for (i = 0; i < 2; i++) {
        mode(800, 600, depths[i]);
        init();
        windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
        session("on that desktop", (DWORD)win, 7);
        finish();
        gone();
        ChangeDisplaySettingsA(0, 0);
        pump(1000);
    }
    mode(800, 600, 16);
    FreeLibrary(g);

    g = LoadLibraryA("glide3x.dll");
    init = (V0)GetProcAddress(g, "_grGlideInit@0");
    pick = (I1)GetProcAddress(g, "_grSstSelect@4");
    open2 = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    finish = (V0)GetProcAddress(g, "_grGlideShutdown@0");
    if (init && pick && open2 && finish) {
        I1 shut3 = (I1)GetProcAddress(g, "_grSstWinClose@4");
        V1 on = (V1)GetProcAddress(g, "_grEnable@4"), off = (V1)GetProcAddress(g, "_grDisable@4");
        windows(WS_POPUP | WS_VISIBLE, 10, 20, 300, 200, 0);
        put("Glide 3, 640x480\r\n");
        init();
        pick(0);
        ok = open2((DWORD)win, 7, 0, 0, 0, 2, 1);
        put("  grSstWinOpen %d\r\n", ok != 0);
        pump(300);
        state("open");
        put("  grEnable GR_PASSTHRU\r\n");
        on(3);
        pump(300);
        state("passed through");
        put("  grDisable GR_PASSTHRU\r\n");
        off(3);
        pump(300);
        state("Glide's again");
        put("  grSstWinClose %d\r\n", shut3(ok));
        pump(300);
        state("closed");
        finish();
        gone();
    } else
        put("no Glide 3\r\n");
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
