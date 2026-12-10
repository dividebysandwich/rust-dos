/* RMPRB.EXE: how Windows 98 SE restores a window that was maximized when
   it was minimized, by each of the ways a program or the user restores
   it, and what GetWindowPlacement says meanwhile (#3789, Iron Helix's
   Pause). Writes C:\RMPRB\RMPRB.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;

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

/* Where the window is and what Windows says of it. A minimized
   top-level window's place is where the taskbar keeps it, so only
   whether it is minimized is logged then. */
static void state(const char *what, HWND h)
{
    RECT r;
    WINDOWPLACEMENT wp;
    GetWindowRect(h, &r);
    wp.length = sizeof wp;
    GetWindowPlacement(h, &wp);
    put("%s: iconic %d zoomed %d visible %d", what, IsIconic(h), IsZoomed(h),
        IsWindowVisible(h));
    if (!IsIconic(h))
        put(" rect %d,%d %dx%d", r.left, r.top, r.right - r.left, r.bottom - r.top);
    put(" | placement flags %d show %d max %d,%d normal %d,%d %dx%d\r\n", wp.flags,
        wp.showCmd, wp.ptMaxPosition.x, wp.ptMaxPosition.y, wp.rcNormalPosition.left,
        wp.rcNormalPosition.top, wp.rcNormalPosition.right - wp.rcNormalPosition.left,
        wp.rcNormalPosition.bottom - wp.rcNormalPosition.top);
}

static HWND make(int popup)
{
    HWND h;
    if (popup)
        /* As Iron Helix makes its window: a popup of no size. */
        h = CreateWindowExA(0, "RmPrb", "Probe", WS_POPUP | WS_VISIBLE, 0, 0, 0, 0, 0, 0,
                            inst, 0);
    else
        h = CreateWindowExA(0, "RmPrb", "Probe", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50,
                            300, 200, 0, 0, inst, 0);
    pump();
    return h;
}

static void show(HWND h, int cmd)
{
    ShowWindow(h, cmd);
    pump();
}

/* Maximize, then minimize. */
static void max_min(HWND h)
{
    show(h, SW_MAXIMIZE);
    show(h, SW_MINIMIZE);
}

static void kind(const char *name, int popup)
{
    HWND h = make(popup);
    WINDOWPLACEMENT wp;
    RECT r;
    char what[64];

    wsprintfA(what, "%s created", name);
    state(what, h);
    show(h, SW_MAXIMIZE);
    wsprintfA(what, "%s maximized", name);
    state(what, h);
    show(h, SW_MINIMIZE);
    wsprintfA(what, "%s minimized", name);
    state(what, h);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s SW_RESTORE", name);
    state(what, h);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s SW_RESTORE again", name);
    state(what, h);

    max_min(h);
    show(h, SW_SHOWNORMAL);
    wsprintfA(what, "%s SW_SHOWNORMAL", name);
    state(what, h);

    max_min(h);
    show(h, SW_SHOWNOACTIVATE);
    wsprintfA(what, "%s SW_SHOWNOACTIVATE", name);
    state(what, h);

    max_min(h);
    show(h, SW_SHOWDEFAULT);
    wsprintfA(what, "%s SW_SHOWDEFAULT", name);
    state(what, h);

    max_min(h);
    show(h, SW_SHOW);
    wsprintfA(what, "%s SW_SHOW", name);
    state(what, h);
    show(h, SW_RESTORE);

    max_min(h);
    SendMessageA(h, WM_SYSCOMMAND, SC_RESTORE, 0);
    pump();
    wsprintfA(what, "%s SC_RESTORE", name);
    state(what, h);

    max_min(h);
    GetWindowRect(h, &r);
    DefWindowProcA(h, WM_NCLBUTTONDBLCLK, HTCAPTION,
                   MAKELPARAM((r.left + r.right) / 2, r.top + 8));
    pump();
    wsprintfA(what, "%s caption double click", name);
    state(what, h);

    max_min(h);
    OpenIcon(h);
    pump();
    wsprintfA(what, "%s OpenIcon", name);
    state(what, h);

    /* Minimized from maximized, then maximized and restored. */
    max_min(h);
    show(h, SW_SHOWMAXIMIZED);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s min, max, SW_RESTORE", name);
    state(what, h);

    /* Minimized from the normal size: restores to it. */
    show(h, SW_RESTORE);
    show(h, SW_MINIMIZE);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s normal, min, SW_RESTORE", name);
    state(what, h);

    /* SetWindowPlacement of a normal window, minimized with
       WPF_RESTORETOMAXIMIZED, then restored. */
    wp.length = sizeof wp;
    GetWindowPlacement(h, &wp);
    wp.flags = WPF_RESTORETOMAXIMIZED;
    wp.showCmd = SW_SHOWMINIMIZED;
    SetWindowPlacement(h, &wp);
    pump();
    wsprintfA(what, "%s placement min+restoretomax", name);
    state(what, h);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s placement then SW_RESTORE", name);
    state(what, h);

    /* Minimized from maximized, then SetWindowPlacement without the
       flag, then restored. */
    max_min(h);
    wp.length = sizeof wp;
    GetWindowPlacement(h, &wp);
    wp.flags = 0;
    wp.showCmd = SW_SHOWMINIMIZED;
    SetWindowPlacement(h, &wp);
    pump();
    wsprintfA(what, "%s max, min, placement flags 0", name);
    state(what, h);
    show(h, SW_RESTORE);
    wsprintfA(what, "%s placement flags 0 then SW_RESTORE", name);
    state(what, h);

    DestroyWindow(h);
}

void start(void)
{
    WNDCLASSA wc = {0};
    log = CreateFileA("C:\\RMPRB\\RMPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X screen %dx%d\r\n", GetVersion(), GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.lpszClassName = "RmPrb";
    RegisterClassA(&wc);
    kind("overlapped", 0);
    kind("popup", 1);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
