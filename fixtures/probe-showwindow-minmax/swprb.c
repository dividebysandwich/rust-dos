/* SWPRB.EXE: what Windows 98 SE does for the 57 ShowWindow calls of
   Wine's msg.c test_ShowWindow, in its order, on one WS_POPUP window
   with a caption, a system menu and minimize and maximize boxes. For
   each call it logs ShowWindow's result, the window's style bits other
   than the base ones, and what the window gets until the queue is
   empty: the CBT hook's HCBT_MINMAX, HCBT_ACTIVATE, HCBT_SETFOCUS and
   HCBT_MOVESIZE; WM_SHOWWINDOW; WM_WINDOWPOSCHANGING and CHANGED with
   their flags and rectangles; WM_GETMINMAXINFO, WM_NCCALCSIZE, WM_MOVE,
   WM_SIZE, WM_QUERYOPEN; the activation, focus and paint messages. Then
   where the window is. Writes C:\SWPRB\SWPRB.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>

#ifndef SW_NORMALNA
#define SW_NORMALNA 0xCC
#endif
#define WS_BASE (WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_POPUP | \
                 WS_CLIPSIBLINGS)

static HANDLE log;
static HWND watched;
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
    case WM_QUERYOPEN: return "WM_QUERYOPEN";
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_NCPAINT: return "WM_NCPAINT";
    case WM_ERASEBKGND: return "WM_ERASEBKGND";
    case WM_PAINT: return "WM_PAINT";
    case WM_SYNCPAINT: return "WM_SYNCPAINT";
    case WM_PAINTICON: return "WM_PAINTICON";
    case WM_ICONERASEBKGND: return "WM_ICONERASEBKGND";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    case WM_CHILDACTIVATE: return "WM_CHILDACTIVATE";
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (logging && h == watched) {
        const char *n = name(m);
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED) {
            WINDOWPOS *p = (WINDOWPOS *)lp;
            put("  %s %d,%d %dx%d flags %04X\r\n", n, p->x, p->y, p->cx, p->cy,
                p->flags);
        } else if (m == WM_SIZE || m == WM_MOVE) {
            put("  %s %d %d,%d\r\n", n, (int)wp, (short)LOWORD(lp), (short)HIWORD(lp));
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

static const struct {
    int cmd;
    const char *name;
} sw[] = {
    {SW_SHOWNORMAL, "SW_SHOWNORMAL"}, {SW_SHOWNORMAL, "SW_SHOWNORMAL"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_SHOWMINIMIZED, "SW_SHOWMINIMIZED"}, {SW_SHOWMINIMIZED, "SW_SHOWMINIMIZED"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_SHOWMAXIMIZED, "SW_SHOWMAXIMIZED"}, {SW_SHOWMAXIMIZED, "SW_SHOWMAXIMIZED"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_SHOWNOACTIVATE, "SW_SHOWNOACTIVATE"}, {SW_SHOWNOACTIVATE, "SW_SHOWNOACTIVATE"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_SHOW, "SW_SHOW"}, {SW_SHOW, "SW_SHOW"},
    {SW_MINIMIZE, "SW_MINIMIZE"}, {SW_MINIMIZE, "SW_MINIMIZE"},
    {SW_HIDE, "SW_HIDE"},
    {SW_SHOWMINNOACTIVE, "SW_SHOWMINNOACTIVE"}, {SW_SHOWMINNOACTIVE, "SW_SHOWMINNOACTIVE"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_SHOWNA, "SW_SHOWNA"}, {SW_SHOWNA, "SW_SHOWNA"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_RESTORE, "SW_RESTORE"}, {SW_RESTORE, "SW_RESTORE"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_NORMALNA, "SW_NORMALNA"}, {SW_NORMALNA, "SW_NORMALNA"},
    {SW_HIDE, "SW_HIDE"},
    {SW_RESTORE, "SW_RESTORE"}, {SW_RESTORE, "SW_RESTORE"},
    {SW_SHOWNOACTIVATE, "SW_SHOWNOACTIVATE"},
    {SW_MINIMIZE, "SW_MINIMIZE"}, {SW_MINIMIZE, "SW_MINIMIZE"},
    {SW_SHOWMAXIMIZED, "SW_SHOWMAXIMIZED"}, {SW_SHOWMAXIMIZED, "SW_SHOWMAXIMIZED"},
    {SW_MINIMIZE, "SW_MINIMIZE"}, {SW_MINIMIZE, "SW_MINIMIZE"},
    {SW_RESTORE, "SW_RESTORE"}, {SW_RESTORE, "SW_RESTORE"},
    {SW_SHOWMAXIMIZED, "SW_SHOWMAXIMIZED"},
    {SW_SHOW, "SW_SHOW"},
    {SW_SHOWNORMAL, "SW_SHOWNORMAL"}, {SW_SHOWNORMAL, "SW_SHOWNORMAL"},
    {SW_HIDE, "SW_HIDE"}, {SW_HIDE, "SW_HIDE"},
    {SW_MINIMIZE, "SW_MINIMIZE"},
    {SW_HIDE, "SW_HIDE"},
    {SW_SHOWNOACTIVATE, "SW_SHOWNOACTIVATE"},
    {SW_SHOW, "SW_SHOW"},
};

void start(void)
{
    WNDCLASSA wc = {0};
    RECT r;
    int i;

    log = CreateFileA("C:\\SWPRB\\SWPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X screen %dx%d\r\n", GetVersion(), GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));
    /* The desktop takes the foreground for a while after Windows starts
       the program from WIN.INI: wait until it has. */
    Sleep(8000);
    pump();

    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "SwPrb";
    RegisterClassA(&wc);
    SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());

    watched = CreateWindowExA(0, "SwPrb", 0, WS_BASE, 120, 120, 90, 90, 0, 0, wc.hInstance, 0);
    put("created style %08X\r\n", GetWindowLongA(watched, GWL_STYLE) & ~WS_BASE);
    /* Wine's msg.c reads the style with GetWindowLongW. */
    SetLastError(0);
    put("GetWindowLongW style %08X error %u\r\n", GetWindowLongW(watched, GWL_STYLE),
        GetLastError());
    pump();

    for (i = 0; i < sizeof(sw) / sizeof(sw[0]); i++) {
        LONG before = GetWindowLongA(watched, GWL_STYLE) & ~WS_BASE;
        BOOL ret;
        put("%d: %s, style %08X\r\n", i + 1, sw[i].name, before);
        logging = 1;
        ret = ShowWindow(watched, sw[i].cmd);
        pump();
        logging = 0;
        GetWindowRect(watched, &r);
        put("  returned %d, style %08X, rect %d,%d %dx%d, active %d\r\n", ret,
            GetWindowLongA(watched, GWL_STYLE) & ~WS_BASE, r.left, r.top,
            r.right - r.left, r.bottom - r.top, GetActiveWindow() == watched);
    }

    DestroyWindow(watched);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
