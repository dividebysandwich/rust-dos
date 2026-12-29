/* What the windows on the screen have to paint after a mode set, where a
 * game's window covers them whole, in part or not at all (#5335).
 *
 * Windows of one program: "inside", which the game covers whole, "edge",
 * which reaches out of 640x480, "game", a popup, and in some runs "other"
 * above them. After each
 * call, before any message is taken, the log has each window's place and
 * update region (its rectangles, in client coordinates); then, after a
 * second of messages, how many WM_PAINT, WM_ERASEBKGND and WM_NCPAINT
 * each got since the step before. The runs:
 *
 * full: DirectDraw's exclusive mode, which makes the game's window as
 *   large as the screen.
 * small: the same with DDSCL_NOWINDOWCHANGES, and a game of 400x300 that
 *   covers "inside" and leaves "edge" free.
 * gdi: ChangeDisplaySettings under a window as large as the desktop.
 * halves: the game has the screen's left half and "other" the right one.
 * gap: the same with a column of the screen left between them.
 * above: "other" is a small window above a game as large as the screen.
 * large: the game's window is 800x600 already as the mode becomes that.
 * hidden: a hidden "other" as large as the screen above a small game.
 * fits: "small" with a game of 640x480, which covers the new screen but
 *   not the old one as RestoreDisplayMode goes back from 800x600.
 * shrink: the same with ChangeDisplaySettings, from 800x600 to 640x480.
 * below: the game, as large as the screen, is under the others, and
 *   "other" covers "inside" and the screen's left half. */
#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0300
#include <windows.h>
#include <ddraw.h>

typedef HRESULT (WINAPI *Create)(GUID *, IDirectDraw **, IUnknown *);

static const char file[] = "C:\\PRB\\MODEPNT.TXT";
static HWND win[4];
static const char *const names[4] = { "inside", "edge", "game", "other" };
static int paints[4], erases[4], frames[4];

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
        OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    int i;
    for (i = 0; i < 4; ++i) {
        if (win[i] != w)
            continue;
        if (msg == WM_PAINT)
            ++paints[i];
        if (msg == WM_ERASEBKGND)
            ++erases[i];
        if (msg == WM_NCPAINT)
            ++frames[i];
    }
    return DefWindowProcA(w, msg, wp, lp);
}

/* What each window has to paint now. */
static void left(const char *step, HRESULT hr)
{
    static char buf[1024];
    static struct { RGNDATAHEADER h; RECT r[32]; } data;
    int i, n;
    DWORD k;
    HDC dc = GetDC(NULL);
    wsprintfA(buf, "%s: %08lX, the screen %dx%dx%d", step, hr, GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN), GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(NULL, dc);
    line(buf);
    for (i = 0; i < 4; ++i) {
        RECT at;
        HRGN rgn;
        int kind;
        if (!IsWindow(win[i]))
            continue;
        GetWindowRect(win[i], &at);
        rgn = CreateRectRgn(0, 0, 0, 0);
        kind = GetUpdateRgn(win[i], rgn, FALSE);
        n = wsprintfA(buf, "  %s at %ld,%ld-%ld,%ld%s:", names[i], at.left, at.top, at.right,
            at.bottom, IsWindowVisible(win[i]) ? "" : " hidden");
        if (kind <= NULLREGION) {
            lstrcpyA(buf + n, " nothing");
        } else {
            data.h.nCount = 0;
            GetRegionData(rgn, sizeof data, (RGNDATA *)&data);
            for (k = 0; k < data.h.nCount && k < 12; ++k)
                n += wsprintfA(buf + n, " %ld,%ld-%ld,%ld", data.r[k].left, data.r[k].top,
                    data.r[k].right, data.r[k].bottom);
        }
        line(buf);
        DeleteObject(rgn);
    }
}

/* A second of messages, and what came. */
static void messages(void)
{
    static char buf[256];
    MSG msg;
    int i, n;
    DWORD start = GetTickCount();
    while (GetTickCount() - start < 1000) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(10);
    }
    n = wsprintfA(buf, "  came (paint/erase/frame):");
    for (i = 0; i < 4; ++i) {
        if (i == 3 && !win[3])
            continue;
        n += wsprintfA(buf + n, " %s %d/%d/%d", names[i], paints[i], erases[i], frames[i]);
        paints[i] = erases[i] = frames[i] = 0;
    }
    line(buf);
}

static void step(const char *what, HRESULT hr)
{
    left(what, hr);
    messages();
}

static HWND window(int i, int x, int y, int w, int h)
{
    win[i] = CreateWindowExA(0, "ModePaint", names[i], WS_POPUP | WS_BORDER | WS_VISIBLE, x, y,
        w, h, NULL, NULL, GetModuleHandleA(NULL), NULL);
    return win[i];
}

static void setup(const char *name, int w, int h)
{
    line(name);
    window(0, 100, 80, 200, 150);
    window(1, 500, 350, 250, 200);
    window(2, 0, 0, w, h);
    SetForegroundWindow(win[2]);
    messages();
}

static LONG mode(int w, int h)
{
    static DEVMODEA m;
    m.dmSize = sizeof m;
    m.dmPelsWidth = w;
    m.dmPelsHeight = h;
    m.dmBitsPerPel = 16;
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    return ChangeDisplaySettingsA(&m, CDS_FULLSCREEN);
}

static void end(void)
{
    int i;
    for (i = 0; i < 4; ++i)
        if (IsWindow(win[i]))
            DestroyWindow(win[i]);
    messages();
}

static void ddraw_run(const char *name, DWORD flags, int w, int h)
{
    static Create create;
    IDirectDraw *dd = NULL;
    HRESULT hr;
    if (!create)
        create = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    setup(name, w, h);
    create(NULL, &dd, NULL);
    if (!dd) {
        line("no DirectDraw");
        return;
    }
    hr = IDirectDraw_SetCooperativeLevel(dd, win[2], flags);
    step("exclusive", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    step("640x480x16", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 8);
    step("640x480x8", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 8);
    step("640x480x8 again", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 800, 600, 8);
    step("800x600x8", hr);
    ShowWindow(win[2], SW_MINIMIZE);
    step("minimized", 0);
    ShowWindow(win[2], SW_RESTORE);
    SetForegroundWindow(win[2]);
    step("back", 0);
    hr = IDirectDraw_RestoreDisplayMode(dd);
    step("RestoreDisplayMode", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    step("640x480x16 once more", hr);
    hr = IDirectDraw_SetCooperativeLevel(dd, win[2], DDSCL_NORMAL);
    step("DDSCL_NORMAL", hr);
    IDirectDraw_Release(dd);
    step("released", 0);
    DestroyWindow(win[2]);
    step("the game's window destroyed", 0);
    end();
}

/* The game's window is `w` by `h`; "other", if `ow` isn't 0, is at `ox`,
 * `oy`. The desktop is 640x480, and the mode set is `mw` by `mh`. */
static void gdi_run(const char *name, int w, int h, int ox, int oy, int ow, int oh, int mw,
    int mh, BOOL hide)
{
    LONG r;
    win[3] = NULL;
    setup(name, w, h);
    if (ow) {
        window(3, ox, oy, ow, oh);
        if (hide)
            ShowWindow(win[3], SW_HIDE);
        messages();
    }
    if (!lstrcmpA(name, "below")) {
        SetWindowPos(win[2], HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        messages();
    }
    r = mode(mw, mh);
    step("ChangeDisplaySettings", r);
    r = ChangeDisplaySettingsA(NULL, 0);
    step("ChangeDisplaySettings back", r);
    DestroyWindow(win[2]);
    step("the game's window destroyed", 0);
    end();
}

void start(void)
{
    static WNDCLASSA wc;
    DeleteFileA(file);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = (HBRUSH)GetStockObject(LTGRAY_BRUSH);
    wc.hCursor = LoadCursorA(NULL, (LPCSTR)IDC_ARROW);
    wc.lpszClassName = "ModePaint";
    RegisterClassA(&wc);
    ddraw_run("full", DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN, 640, 480);
    ddraw_run("small", DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_NOWINDOWCHANGES, 400, 300);
    gdi_run("gdi", 640, 480, 0, 0, 0, 0, 640, 480, FALSE);
    gdi_run("halves", 320, 480, 320, 0, 320, 480, 640, 480, FALSE);
    gdi_run("gap", 320, 480, 340, 0, 300, 480, 640, 480, FALSE);
    gdi_run("above", 640, 480, 250, 300, 200, 100, 640, 480, FALSE);
    gdi_run("large", 800, 600, 0, 0, 0, 0, 800, 600, FALSE);
    gdi_run("hidden", 400, 300, 0, 0, 640, 480, 640, 480, TRUE);
    win[3] = NULL;
    ddraw_run("fits", DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_NOWINDOWCHANGES, 640, 480);
    mode(800, 600);
    gdi_run("shrink", 640, 480, 0, 0, 0, 0, 640, 480, FALSE);
    gdi_run("below", 640, 480, 0, 0, 320, 480, 640, 480, FALSE);
    line("done");
    ExitProcess(0);
}
