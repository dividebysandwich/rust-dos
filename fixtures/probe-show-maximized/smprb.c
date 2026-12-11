/* SMPRB.EXE: what Windows 98 SE does for ShowWindow(SW_SHOWMAXIMIZED)
   of a window that already has WS_MAXIMIZE, hidden or shown, and moved
   or not since it was maximized (Wine's msg.c test_showwindow). Logs
   the messages and CBT hook calls the window gets, the WINDOWPOS of
   each WM_WINDOWPOSCHANGING and CHANGED, ShowWindow's result, and where
   the window is after. Writes C:\SMPRB\SMPRB.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;
static HWND watched;
static int logging;
/* What WM_GETMINMAXINFO answers: 0 leaves Windows' values, 1 gives
   300x200 at 5,7, 2 moves ptMaxPosition to 5,7 and keeps the size. */
static int custom_minmax;

static void put(const char *fmt, ...)
{
    char line[512];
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

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static const char *name(UINT m)
{
    switch (m) {
    case WM_SHOWWINDOW: return "WM_SHOWWINDOW";
    case WM_WINDOWPOSCHANGING: return "WM_WINDOWPOSCHANGING";
    case WM_WINDOWPOSCHANGED: return "WM_WINDOWPOSCHANGED";
    case WM_GETMINMAXINFO: return "WM_GETMINMAXINFO";
    case WM_NCCALCSIZE: return "WM_NCCALCSIZE";
    case WM_MOVE: return "WM_MOVE";
    case WM_SIZE: return "WM_SIZE";
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_NCPAINT: return "WM_NCPAINT";
    case WM_ERASEBKGND: return "WM_ERASEBKGND";
    case WM_PAINT: return "WM_PAINT";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    /* Case M watches the window it creates from its first message. */
    if (logging && !watched)
        watched = h;
    if (logging && h == watched) {
        const char *n = name(m);
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED) {
            WINDOWPOS *p = (WINDOWPOS *)lp;
            put("  %s %d,%d %dx%d flags %04X\r\n", n, p->x, p->y, p->cx, p->cy,
                p->flags);
        } else if (m == WM_SIZE || m == WM_MOVE) {
            put("  %s %d %d,%d\r\n", n, (int)wp, (short)LOWORD(lp), (short)HIWORD(lp));
        } else if (m == WM_GETMINMAXINFO) {
            MINMAXINFO *mm = (MINMAXINFO *)lp;
            put("  %s max %dx%d at %d,%d track %dx%d\r\n", n, mm->ptMaxSize.x,
                mm->ptMaxSize.y, mm->ptMaxPosition.x, mm->ptMaxPosition.y,
                mm->ptMaxTrackSize.x, mm->ptMaxTrackSize.y);
            if (custom_minmax == 1) {
                mm->ptMaxSize.x = 300;
                mm->ptMaxSize.y = 200;
            }
            if (custom_minmax) {
                mm->ptMaxPosition.x = 5;
                mm->ptMaxPosition.y = 7;
            }
        } else if (n) {
            put("  %s %X\r\n", n, (unsigned)wp);
        }
    }
    return DefWindowProcA(h, m, wp, lp);
}

static LRESULT CALLBACK cbt(int code, WPARAM wp, LPARAM lp)
{
    if (logging && (HWND)wp == watched) {
        if (code == HCBT_MINMAX)
            put("  CBT HCBT_MINMAX %d\r\n", (int)lp);
        else if (code == HCBT_ACTIVATE)
            put("  CBT HCBT_ACTIVATE\r\n");
        else if (code == HCBT_SETFOCUS)
            put("  CBT HCBT_SETFOCUS\r\n");
        else if (code == HCBT_MOVESIZE)
            put("  CBT HCBT_MOVESIZE\r\n");
    }
    return CallNextHookEx(0, code, wp, lp);
}

static void state(const char *what, HWND h)
{
    RECT r;
    GetWindowRect(h, &r);
    put("%s: zoomed %d iconic %d visible %d rect %d,%d %dx%d\r\n", what, IsZoomed(h),
        IsIconic(h), IsWindowVisible(h), r.left, r.top, r.right - r.left,
        r.bottom - r.top);
}

/* Show `h` with `cmd` and log what it got until the queue is empty. */
static void show(const char *what, HWND h, int cmd)
{
    BOOL ret;
    put("%s:\r\n", what);
    watched = h;
    logging = 1;
    ret = ShowWindow(h, cmd);
    pump();
    logging = 0;
    put("  returned %d\r\n", ret);
    state(what, h);
}

static HWND make_in(DWORD style, HWND parent)
{
    HWND h = CreateWindowExA(0, "SmPrb", "Probe", style, 100, 100, 200, 200, parent, 0, inst,
                             0);
    pump();
    return h;
}

static HWND make(DWORD style)
{
    return make_in(style, 0);
}

/* Whether `h` is active and the topmost of the top-level windows. */
static void front(const char *what, HWND h)
{
    put("%s: active %d top %d\r\n", what, GetActiveWindow() == h, GetTopWindow(0) == h);
}

static void moved(HWND h)
{
    SetWindowPos(h, 0, 10, 10, 200, 200, SWP_NOZORDER | SWP_NOACTIVATE);
    pump();
}

void start(void)
{
    WNDCLASSA wc = {0};
    HHOOK hook;
    HWND h;

    log = CreateFileA("C:\\SMPRB\\SMPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X screen %dx%d work area", GetVersion(),
        GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    {
        RECT wa;
        SystemParametersInfoA(SPI_GETWORKAREA, 0, &wa, 0);
        put(" %d,%d %dx%d\r\n", wa.left, wa.top, wa.right - wa.left, wa.bottom - wa.top);
    }
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "SmPrb";
    RegisterClassA(&wc);
    hook = SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());

    /* A: hidden WS_MAXIMIZE popup, moved, then shown maximized (Wine's
       test 1). */
    h = make(WS_POPUP | WS_MAXIMIZE);
    state("A created", h);
    moved(h);
    state("A moved", h);
    show("A SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* B: hidden WS_MAXIMIZE popup shown maximized (test 2). */
    h = make(WS_POPUP | WS_MAXIMIZE);
    show("B SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* C: shown WS_MAXIMIZE popup, moved, then shown maximized again. */
    h = make(WS_POPUP | WS_MAXIMIZE | WS_VISIBLE);
    state("C created", h);
    moved(h);
    state("C moved", h);
    show("C SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* D: overlapped window maximized, hidden, moved, shown maximized. */
    h = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    ShowWindow(h, SW_MAXIMIZE);
    pump();
    ShowWindow(h, SW_HIDE);
    pump();
    moved(h);
    state("D hidden and moved", h);
    show("D SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* E: overlapped window maximized and shown, moved, maximized again. */
    h = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    ShowWindow(h, SW_MAXIMIZE);
    pump();
    moved(h);
    state("E moved", h);
    show("E SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* F: as A, with WM_GETMINMAXINFO giving 300x200 at 5,7. */
    h = make(WS_POPUP | WS_MAXIMIZE);
    moved(h);
    custom_minmax = 1;
    show("F SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    custom_minmax = 0;
    DestroyWindow(h);
    pump();

    /* G: hidden WS_MAXIMIZE popup, moved, then SW_SHOW, which doesn't
       maximize. */
    h = make(WS_POPUP | WS_MAXIMIZE);
    moved(h);
    show("G SW_SHOW", h, SW_SHOW);
    DestroyWindow(h);
    pump();

    /* H: overlapped window maximized and shown, then another window
       made active over it, then SW_SHOWMAXIMIZED of the first. */
    h = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    ShowWindow(h, SW_MAXIMIZE);
    pump();
    {
        HWND o = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
        SetActiveWindow(o);
        pump();
        front("H before", h);
        show("H SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
        front("H after", h);
        DestroyWindow(o);
    }
    DestroyWindow(h);
    pump();

    /* I: as A, a WS_POPUP | WS_CAPTION window. */
    h = make(WS_POPUP | WS_CAPTION | WS_MAXIMIZE);
    moved(h);
    show("I SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* J: as A, a WS_POPUP | WS_THICKFRAME window. */
    h = make(WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE);
    moved(h);
    show("J SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    DestroyWindow(h);
    pump();

    /* K: as D, with WM_GETMINMAXINFO moving ptMaxPosition to 5,7 and
       keeping the size. */
    h = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    ShowWindow(h, SW_MAXIMIZE);
    pump();
    ShowWindow(h, SW_HIDE);
    pump();
    moved(h);
    custom_minmax = 2;
    show("K SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
    custom_minmax = 0;
    DestroyWindow(h);
    pump();

    /* L: a captioned child, WS_CHILD | WS_OVERLAPPEDWINDOW, of a shown
       window at 0,0, 400x300, maximized, hidden and moved to 10,10 in
       its parent, then shown maximized. Its rectangle is the screen's. */
    {
        HWND parent = CreateWindowExA(0, "SmPrb", "Parent", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                      0, 0, 400, 300, 0, 0, inst, 0);
        pump();
        h = make_in(WS_CHILD | WS_OVERLAPPEDWINDOW | WS_VISIBLE, parent);
        ShowWindow(h, SW_MAXIMIZE);
        pump();
        state("L maximized", h);
        ShowWindow(h, SW_HIDE);
        pump();
        moved(h);
        state("L hidden and moved", h);
        show("L SW_SHOWMAXIMIZED", h, SW_SHOWMAXIMIZED);
        DestroyWindow(parent);
        pump();
    }

    /* M: CreateWindow of a shown WS_MAXIMIZE popup, logged from its
       first message (Wine's test 3). */
    put("M CreateWindow WS_POPUP | WS_MAXIMIZE | WS_VISIBLE:\r\n");
    watched = 0;
    logging = 1;
    h = make(WS_POPUP | WS_MAXIMIZE | WS_VISIBLE);
    logging = 0;
    state("M created", h);
    DestroyWindow(h);
    pump();

    UnhookWindowsHookEx(hook);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
