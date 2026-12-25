/* PLACE2.EXE: what SetWindowPlacement does to a window in each state with
   each show command: where the window is after it, its state, what
   GetWindowPlacement says, and the messages it gets. Writes PLACE2.TXT
   beside itself. */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;
static int logging;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (logging) {
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED) {
            WINDOWPOS *p = (WINDOWPOS *)l;
            put("    %s %d,%d %dx%d flags %x\r\n",
                m == WM_WINDOWPOSCHANGING ? "changing" : "changed", p->x, p->y,
                p->cx, p->cy, p->flags);
        } else if (m == WM_SHOWWINDOW)
            put("    showwindow %d %d\r\n", (int)w, (int)l);
        else if (m == WM_SIZE)
            put("    size %d %dx%d\r\n", (int)w, LOWORD(l), HIWORD(l));
        else if (m == WM_MOVE)
            put("    move %d,%d\r\n", (short)LOWORD(l), (short)HIWORD(l));
        else if (m == WM_ACTIVATE)
            put("    activate %d\r\n", LOWORD(w));
    }
    return DefWindowProcA(h, m, w, l);
}

static void state(HWND h)
{
    RECT r;
    WINDOWPLACEMENT p;
    GetWindowRect(h, &r);
    memset(&p, 0, sizeof p);
    p.length = sizeof p;
    GetWindowPlacement(h, &p);
    put("  iconic %d zoomed %d visible %d active %d", IsIconic(h) != 0,
        IsZoomed(h) != 0, IsWindowVisible(h) != 0, GetActiveWindow() == h);
    if (!IsIconic(h))
        put(" rect %d,%d %dx%d", r.left, r.top, r.right - r.left, r.bottom - r.top);
    put(" | flags %d show %d min %d,%d max %d,%d normal %d,%d %dx%d\r\n", p.flags,
        p.showCmd, p.ptMinPosition.x, p.ptMinPosition.y, p.ptMaxPosition.x,
        p.ptMaxPosition.y, p.rcNormalPosition.left, p.rcNormalPosition.top,
        p.rcNormalPosition.right - p.rcNormalPosition.left,
        p.rcNormalPosition.bottom - p.rcNormalPosition.top);
}

static HWND make(HINSTANCE inst, int how)
{
    static const int first[4] = { SW_HIDE, SW_SHOW, SW_SHOWMINIMIZED, SW_SHOWMAXIMIZED };
    HWND h = CreateWindowExA(0, "Place2", "Probe", WS_OVERLAPPEDWINDOW, 50, 60, 300,
                             200, 0, 0, inst, 0);
    if (how)
        ShowWindow(h, first[how]);
    pump();
    return h;
}

static const int lengths[] = { 1, 22, 40, 43, 45, 48, 100 };

static const int places[][4] = {
    { 20000, 20000, 300, 200 }, { 600, 400, 300, 200 }, { 639, 100, 300, 200 },
    { 640, 100, 300, 200 },     { 700, 100, 300, 200 }, { -299, 100, 300, 200 },
    { -300, 100, 300, 200 },    { -500, -500, 300, 200 }, { 100, -199, 300, 200 },
    { 100, -200, 300, 200 },    { 100, 451, 300, 200 }, { 100, 452, 300, 200 },
    { 100, 470, 300, 200 },     { 100, 480, 300, 200 }, { 900, 100, 800, 600 },
    { -900, 100, 800, 600 },    { 100, 900, 300, 600 },
};

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmdline, int show)
{
    static const char *names[4] = { "hidden", "shown", "minimized", "maximized" };
    char path[MAX_PATH];
    WNDCLASSA wc;
    WINDOWPLACEMENT p;
    STARTUPINFOA si;
    HWND h, c;
    RECT r;
    int i, cmd, n;

    n = GetModuleFileNameA(0, path, MAX_PATH);
    lstrcpyA(path + n - 3, "TXT");
    out = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "Place2";
    RegisterClassA(&wc);
    GetStartupInfoA(&si);
    put("version %x nCmdShow %d startup flags %x show %d\r\n", GetVersion(), show,
        si.dwFlags, si.wShowWindow);
    for (i = 0; i < 4; i++)
        for (cmd = 0; cmd <= 12; cmd++) {
            h = make(inst, i);
            memset(&p, 0, sizeof p);
            p.length = sizeof p;
            p.showCmd = cmd;
            p.ptMinPosition.x = 7;
            p.ptMinPosition.y = 9;
            p.ptMaxPosition.x = p.ptMaxPosition.y = -1;
            SetRect(&p.rcNormalPosition, 100, 120, 420, 340);
            put("%s, show command %d\r\n", names[i], cmd);
            logging = 1;
            SetLastError(0);
            n = SetWindowPlacement(h, &p);
            logging = 0;
            put("  returned %d error %d\r\n", n, GetLastError());
            pump();
            state(h);
            ShowWindow(h, SW_SHOWNORMAL);
            pump();
            put("  then SW_SHOWNORMAL:\r\n");
            state(h);
            DestroyWindow(h);
            pump();
        }
    /* The minimized position with and without WPF_SETMINPOSITION. */
    for (i = 0; i < 2; i++) {
        h = make(inst, 1);
        memset(&p, 0, sizeof p);
        p.length = sizeof p;
        p.showCmd = SW_SHOWNORMAL;
        p.flags = i ? WPF_SETMINPOSITION : 0;
        p.ptMinPosition.x = 7;
        p.ptMinPosition.y = 9;
        SetRect(&p.rcNormalPosition, 100, 120, 420, 340);
        SetWindowPlacement(h, &p);
        put("minimized position, flags %d\r\n", p.flags);
        state(h);
        ShowWindow(h, SW_SHOWMINIMIZED);
        pump();
        state(h);
        DestroyWindow(h);
    }
    /* Normal rectangles partly and wholly off the screen. */
    h = make(inst, 1);
    memset(&p, 0, sizeof p);
    p.length = sizeof p;
    p.showCmd = SW_SHOWNORMAL;
    for (i = 0; i < sizeof places / sizeof places[0]; i++) {
        const int *at = places[i];
        SetRect(&p.rcNormalPosition, at[0], at[1], at[0] + at[2], at[1] + at[3]);
        SetWindowPlacement(h, &p);
        put("placed at %d,%d %dx%d\r\n", at[0], at[1], at[2], at[3]);
        state(h);
    }
    /* The same for a window that is minimized, then restored. */
    ShowWindow(h, SW_SHOWMINIMIZED);
    p.showCmd = SW_SHOWMINIMIZED;
    SetRect(&p.rcNormalPosition, 20000, 20000, 20300, 20200);
    SetWindowPlacement(h, &p);
    put("minimized, placed at 20000,20000\r\n");
    state(h);
    ShowWindow(h, SW_RESTORE);
    state(h);
    /* A child window: its parent's client area and off it. */
    c = CreateWindowExA(0, "Place2", "", WS_CHILD | WS_VISIBLE, 5, 6, 50, 40, h, 0, inst, 0);
    p.showCmd = SW_SHOWNORMAL;
    SetRect(&p.rcNormalPosition, 20, 30, 90, 80);
    SetWindowPlacement(c, &p);
    GetWindowRect(c, &r);
    MapWindowPoints(0, h, (POINT *)&r, 2);
    put("child placed at 20,30 70x50: %d,%d %dx%d\r\n", r.left, r.top, r.right - r.left, r.bottom - r.top);
    SetRect(&p.rcNormalPosition, 2000, 3000, 2070, 3050);
    SetWindowPlacement(c, &p);
    GetWindowRect(c, &r);
    MapWindowPoints(0, h, (POINT *)&r, 2);
    put("child placed at 2000,3000 70x50: %d,%d %dx%d\r\n", r.left, r.top, r.right - r.left, r.bottom - r.top);
    /* A structure of the wrong length. */
    p.length = 0;
    SetRect(&p.rcNormalPosition, 10, 20, 310, 220);
    SetLastError(0);
    n = SetWindowPlacement(h, &p);
    put("length 0: returned %d error %d\r\n", n, GetLastError());
    state(h);
    /* Other lengths. */
    for (i = 0; i < sizeof lengths / sizeof lengths[0]; i++) {
        p.length = lengths[i];
        SetRect(&p.rcNormalPosition, 10 + i, 20, 310 + i, 220);
        SetLastError(0);
        n = SetWindowPlacement(h, &p);
        put("length %d: returned %d error %d\r\n", lengths[i], n, GetLastError());
        state(h);
    }
    p.length = sizeof p;
    /* The flags of a window that ends up at its normal size, and what a
       later minimize and restore make of a maximized one's. */
    for (i = 0; i < 4; i++) {
        SetRect(&p.rcNormalPosition, 10, 20, 310, 220);
        p.flags = i & 1 ? WPF_RESTORETOMAXIMIZED : 0;
        p.showCmd = i & 2 ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL;
        SetWindowPlacement(h, &p);
        put("show command %d, flags %d\r\n", p.showCmd, p.flags);
        state(h);
        ShowWindow(h, SW_MINIMIZE);
        state(h);
        ShowWindow(h, SW_RESTORE);
        state(h);
        ShowWindow(h, SW_SHOWNORMAL);
    }
    /* A child window that is minimized. */
    for (i = 0; i < 3; i++) {
        SetRect(&p.rcNormalPosition, 20, 30, 90, 80);
        p.flags = i ? WPF_SETMINPOSITION : 0;
        p.showCmd = i == 2 ? SW_SHOWMINIMIZED : SW_SHOWNORMAL;
        p.ptMinPosition.x = 15 + i;
        p.ptMinPosition.y = 25;
        SetWindowPlacement(c, &p);
        put("child, show command %d, flags %d, minimized position %d,25\r\n", p.showCmd,
            p.flags, 15 + i);
        state(c);
        ShowWindow(c, SW_SHOWMINIMIZED);
        GetWindowRect(c, &r);
        MapWindowPoints(0, h, (POINT *)&r, 2);
        put("  minimized at %d,%d %dx%d\r\n", r.left, r.top, r.right - r.left,
            r.bottom - r.top);
        state(c);
        ShowWindow(c, SW_SHOWNORMAL);
    }
    /* ShowWindow itself with the commands past SW_SHOWDEFAULT. */
    for (i = 11; i < 13; i++) {
        put("ShowWindow %d\r\n", i);
        logging = 1;
        ShowWindow(h, i);
        logging = 0;
        state(h);
    }
    put("done\r\n");
    CloseHandle(out);
    return 0;
}
