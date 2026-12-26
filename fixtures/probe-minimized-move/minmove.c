/* MINMOVE.EXE: where a minimized top-level window goes on Windows 98 SE
   when a program moves it, and whether it then shows on the screen.
   3D Ultra Pinball: Thrillride moves its minimized window down by 38
   pixels (#3248). Writes C:\MINMOVE.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;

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
    DWORD end = GetTickCount() + 300;
    while (GetTickCount() < end) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
}

/* The window's rectangle, whether it is minimized and visible, its
   placement's minimized point and normal rectangle, which window is at
   the middle of its rectangle when that is on the screen, and the
   screen's pixel there against the desktop's colour. */
static void state(const char *what, HWND h)
{
    RECT r;
    WINDOWPLACEMENT wp;
    POINT p;
    HDC dc;
    COLORREF px, desk = GetSysColor(COLOR_DESKTOP);
    GetWindowRect(h, &r);
    wp.length = sizeof wp;
    GetWindowPlacement(h, &wp);
    put("%s: rect %d,%d %dx%d iconic %d visible %d minpos %d,%d normal %d,%d %dx%d\r\n",
        what, r.left, r.top, r.right - r.left, r.bottom - r.top, IsIconic(h),
        IsWindowVisible(h), wp.ptMinPosition.x, wp.ptMinPosition.y, wp.rcNormalPosition.left,
        wp.rcNormalPosition.top, wp.rcNormalPosition.right - wp.rcNormalPosition.left,
        wp.rcNormalPosition.bottom - wp.rcNormalPosition.top);
    p.x = (r.left + r.right) / 2;
    p.y = (r.top + r.bottom) / 2;
    if (p.x >= 0 && p.y >= 0 && p.x < GetSystemMetrics(SM_CXSCREEN) &&
        p.y < GetSystemMetrics(SM_CYSCREEN)) {
        dc = GetDC(0);
        px = GetPixel(dc, p.x, p.y);
        ReleaseDC(0, dc);
        put("%s: at %d,%d window is ours %d, pixel %06X, desktop %06X\r\n", what, p.x, p.y,
            WindowFromPoint(p) == h, px, desk);
    } else {
        put("%s: middle %d,%d is off the screen\r\n", what, p.x, p.y);
    }
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND top;
    RECT r;
    int sw = GetSystemMetrics(SM_CXSCREEN), sh = GetSystemMetrics(SM_CYSCREEN);
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE;
    log = CreateFileA("C:\\MINMOVE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0,
                      0);
    put("version %08X screen %dx%d\r\n", GetVersion(), sw, sh);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.lpszClassName = "MinMove";
    RegisterClassA(&wc);

    top = CreateWindowExA(0, "MinMove", "Probe", style, 50, 50, 300, 200, 0, 0, wc.hInstance,
                          0);
    pump();
    state("normal", top);
    ShowWindow(top, SW_MINIMIZE);
    pump();
    state("minimized", top);

    /* Down by 38 pixels from where it is, as Thrillride moves it. */
    GetWindowRect(top, &r);
    MoveWindow(top, r.left, r.top + 38, r.right - r.left, r.bottom - r.top, TRUE);
    pump();
    state("moved down 38", top);

    /* Onto the screen at its left, 100 pixels above its bottom, near
       where the built-in Windows puts a minimized caption. */
    GetWindowRect(top, &r);
    MoveWindow(top, 0, sh - 100, r.right - r.left, r.bottom - r.top, TRUE);
    pump();
    state("moved onto the screen", top);

    /* To 38 pixels below where the built-in Windows puts a minimized
       caption, off the screen, as Thrillride's move does there. */
    GetWindowRect(top, &r);
    MoveWindow(top, 0, sh + 14, r.right - r.left, r.bottom - r.top, TRUE);
    pump();
    state("moved below the screen", top);

    /* SetWindowPos with SWP_NOSIZE to 100,100. */
    SetWindowPos(top, 0, 100, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    pump();
    state("SetWindowPos 100,100", top);

    /* Minimized again after a restore: where it goes. */
    ShowWindow(top, SW_RESTORE);
    pump();
    state("restored", top);
    ShowWindow(top, SW_MINIMIZE);
    pump();
    state("minimized again", top);

    DestroyWindow(top);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
