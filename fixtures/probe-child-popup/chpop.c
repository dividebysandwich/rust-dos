/* CHPOP.EXE: how Windows 98 SE treats a window made with both WS_CHILD
   and WS_POPUP, with and without a parent (#3181, Streets of SimCity's
   Urban Renewal Kit makes one with no parent), against WS_CHILD alone.
   Writes C:\CHPOP\CHPOP.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static int rec;
static HWND main_wnd, kid;
static HWND found;
static int found_top, found_child;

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

/* Logs a message while `rec` is set, with the CREATESTRUCT's parent and
   style for WM_NCCREATE and WM_CREATE. */
static void note(const char *who, HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (!rec)
        return;
    if (m == WM_NCCREATE || m == WM_CREATE) {
        CREATESTRUCTA *cs = (CREATESTRUCTA *)l;
        put("  %s %04X: msg %04X cs parent %08X style %08X at %d,%d %dx%d\r\n", who,
            (UINT)h & 0xFFFF, m, (UINT)cs->hwndParent, cs->style, cs->x, cs->y, cs->cx,
            cs->cy);
    } else {
        put("  %s %04X: msg %04X w %08X l %08X\r\n", who, (UINT)h & 0xFFFF, m, (UINT)w,
            (UINT)l);
    }
}

static LRESULT CALLBACK main_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    note("main", h, m, w, l);
    return DefWindowProcA(h, m, w, l);
}

static LRESULT CALLBACK test_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    note("test", h, m, w, l);
    return DefWindowProcA(h, m, w, l);
}

static BOOL CALLBACK find_top(HWND h, LPARAM l)
{
    if (h == found)
        found_top = 1;
    return TRUE;
}

static BOOL CALLBACK find_child(HWND h, LPARAM l)
{
    if (h == found)
        found_child = 1;
    return TRUE;
}

/* Which window `w` is, of those the probe knows. */
static const char *name(HWND w)
{
    return !w ? "0" : w == main_wnd ? "main" : w == kid ? "kid" : "other";
}

/* Is `h` in the list GetWindow(GW_CHILD/GW_HWNDNEXT) walks from `p`? */
static int in_list(HWND p, HWND h)
{
    HWND c = GetWindow(p, GW_CHILD);
    while (c) {
        if (c == h)
            return 1;
        c = GetWindow(c, GW_HWNDNEXT);
    }
    return 0;
}

static void test(const char *what, DWORD style, HWND parent, HMENU menu, int x, int y, int cx,
                 int cy)
{
    HWND h;
    RECT r;
    POINT o;
    DWORD err;
    put("%s: style %08X parent %s at %d,%d %dx%d\r\n", what, style,
        parent ? name(parent) : "none", x, y, cx, cy);
    SetLastError(0);
    rec = 1;
    h = CreateWindowExA(0, "ChPop", "Test", style, x, y, cx, cy, parent, menu,
                        GetModuleHandleA(0), 0);
    err = GetLastError();
    pump();
    rec = 0;
    put("%s: hwnd %s, error %d\r\n", what, h ? "made" : "null", err);
    if (!h)
        return;
    GetWindowRect(h, &r);
    o.x = 0;
    o.y = 0;
    ClientToScreen(h, &o);
    found = h;
    found_top = 0;
    found_child = 0;
    EnumWindows(find_top, 0);
    EnumChildWindows(main_wnd, find_child, 0);
    put("%s: style %08X exstyle %08X\r\n", what, GetWindowLongA(h, GWL_STYLE),
        GetWindowLongA(h, GWL_EXSTYLE));
    put("%s: GetParent %s, owner %s, GWL_HWNDPARENT %s, IsChild(main) %d\r\n", what,
        name(GetParent(h)), name(GetWindow(h, GW_OWNER)),
        name((HWND)GetWindowLongA(h, GWL_HWNDPARENT)), IsChild(main_wnd, h));
    put("%s: EnumWindows finds it %d, EnumChildWindows(main) %d, in desktop's list %d, "
        "in main's list %d\r\n",
        what, found_top, found_child, in_list(GetDesktopWindow(), h), in_list(main_wnd, h));
    put("%s: rect %d,%d %dx%d, client origin %d,%d\r\n", what, r.left, r.top,
        r.right - r.left, r.bottom - r.top, o.x, o.y);
    if (menu)
        put("%s: GetMenu %s, GWL_ID %s\r\n", what, GetMenu(h) == menu ? "it" : "other",
            GetWindowLongA(h, GWL_ID) == (LONG)menu ? "menu" : "other");
    put("%s: visible %d, active %s, foreground %s, WindowFromPoint(centre) %s\r\n", what,
        IsWindowVisible(h),
        GetActiveWindow() == h ? "it" : name(GetActiveWindow()),
        GetForegroundWindow() == h ? "it" : name(GetForegroundWindow()),
        WindowFromPoint((o.x = (r.left + r.right) / 2, o.y = (r.top + r.bottom) / 2, o)) == h
            ? "it"
            : "other");
    rec = 1;
    put("%s: destroying\r\n", what);
    DestroyWindow(h);
    pump();
    rec = 0;
    SetActiveWindow(main_wnd);
    pump();
}

void start(void)
{
    WNDCLASSA wc;
    HINSTANCE inst = GetModuleHandleA(0);
    log = CreateFileA("C:\\CHPOP\\CHPOP.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());
    wc.style = 0;
    wc.cbClsExtra = 0;
    wc.cbWndExtra = 0;
    wc.hIcon = 0;
    wc.lpszMenuName = 0;
    wc.lpfnWndProc = main_proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.lpszClassName = "ChMain";
    RegisterClassA(&wc);
    wc.lpfnWndProc = test_proc;
    wc.lpszClassName = "ChPop";
    RegisterClassA(&wc);

    main_wnd = CreateWindowExA(0, "ChMain", "Main", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100,
                               400, 300, 0, 0, inst, 0);
    pump();

    /* The Urban Renewal Kit's window: D0C00000, no parent. */
    test("A child|popup|caption, no parent", WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION, 0, 0,
         0xAA, 0, 0x12C, 0x64);
    test("B child, no parent", WS_CHILD | WS_VISIBLE, 0, 0, 0xAA, 0, 0x12C, 0x64);
    test("C child|popup|caption, parent", WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION,
         main_wnd, 0, 20, 30, 0x12C, 0x64);
    test("D child, parent", WS_CHILD | WS_VISIBLE, main_wnd, 0, 20, 30, 0x12C, 0x64);
    test("E popup|caption, parent", WS_POPUP | WS_VISIBLE | WS_CAPTION, main_wnd, 0, 20, 30,
         0x12C, 0x64);
    /* With a menu: does it get a menu bar, as a top-level window does? */
    {
        HMENU m = CreateMenu();
        AppendMenuA(m, MF_STRING, 1, "File");
        test("F child|popup|caption, no parent, menu",
             WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION, 0, m, 0xAA, 0, 0x12C, 0x64);
    }
    /* A child of the main window as the parent, with the style of the
       kit's floating palettes: C2C00000. */
    kid = CreateWindowExA(0, "ChMain", "Kid", WS_CHILD | WS_VISIBLE | WS_CAPTION, 10, 10, 200,
                          150, main_wnd, 0, inst, 0);
    pump();
    test("G child|popup|caption, parent a child",
         WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CAPTION, kid, 0, 20, 30, 0x12C,
         0x64);
    /* Does ShowWindow(SW_SHOWNORMAL) activate such a window, hidden and
       then already shown? */
    {
        HWND h = CreateWindowExA(0, "ChPop", "Palette",
                                 WS_POPUP | WS_CHILD | WS_CLIPCHILDREN | WS_CAPTION, 20, 30, 100,
                                 50, kid, 0, inst, 0);
        SetActiveWindow(main_wnd);
        pump();
        put("H: before, active %s\r\n",
            GetActiveWindow() == h ? "it" : name(GetActiveWindow()));
        ShowWindow(h, SW_SHOWNORMAL);
        pump();
        put("H: shown from hidden, active %s, focus %s\r\n",
            GetActiveWindow() == h ? "it" : name(GetActiveWindow()),
            GetFocus() == h ? "it" : name(GetFocus()));
        SetActiveWindow(main_wnd);
        pump();
        ShowWindow(h, SW_SHOWNORMAL);
        pump();
        put("H: shown again, active %s, focus %s\r\n",
            GetActiveWindow() == h ? "it" : name(GetActiveWindow()),
            GetFocus() == h ? "it" : name(GetFocus()));
        SetFocus(kid);
        pump();
        put("H: after SetFocus(kid), active %s, focus %s\r\n",
            GetActiveWindow() == h ? "it" : name(GetActiveWindow()),
            GetFocus() == h ? "it" : name(GetFocus()));
        DestroyWindow(h);
    }
    DestroyWindow(main_wnd);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
