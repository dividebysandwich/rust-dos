/* SBPRB.EXE: how Windows 98 SE paints the track of a scroll bar: the
   brush DefWindowProc gives for WM_CTLCOLORSCROLLBAR, and the pixels of
   the track of a window's own vertical scroll bar and of a SCROLLBAR
   control, read from the screen. Writes C:\YODAPRB\SBPRB.TXT. Built
   without the C runtime (build.cmd). */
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
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static void brush(const char *what, HBRUSH b)
{
    LOGBRUSH lb = {0};
    int n = GetObjectA(b, sizeof lb, &lb);
    put("%s: %08X size %d style %d color %06X hatch %08X\r\n", what, (DWORD)b, n,
        (int)lb.lbStyle, (DWORD)lb.lbColor, (DWORD)lb.lbHatch);
}

/* Eight pixels in a row and in a column from the screen point (x, y). */
static void pixels(const char *what, int x, int y)
{
    HDC dc = GetDC(0);
    int i;
    put("%s at %d,%d: row", what, x, y);
    for (i = 0; i < 8; i++)
        put(" %06X", (DWORD)GetPixel(dc, x + i, y));
    put(" column");
    for (i = 0; i < 8; i++)
        put(" %06X", (DWORD)GetPixel(dc, x, y + i));
    put("\r\n");
    ReleaseDC(0, dc);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND top, bar;
    HDC dc;
    RECT r;
    SCROLLINFO si = {sizeof si, SIF_RANGE | SIF_PAGE | SIF_POS, 0, 100, 10, 0};
    log = CreateFileA("C:\\YODAPRB\\SBPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());
    put("colors: scrollbar %06X 3dhilight %06X 3dface %06X window %06X\r\n",
        GetSysColor(COLOR_SCROLLBAR), GetSysColor(COLOR_3DHILIGHT), GetSysColor(COLOR_3DFACE),
        GetSysColor(COLOR_WINDOW));
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.lpszClassName = "SbPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SbPrb", "Probe", WS_OVERLAPPEDWINDOW | WS_VSCROLL | WS_VISIBLE,
                          40, 40, 400, 300, 0, 0, wc.hInstance, 0);
    SetScrollInfo(top, SB_VERT, &si, TRUE);
    bar = CreateWindowExA(0, "SCROLLBAR", 0, WS_CHILD | WS_VISIBLE | SBS_HORZ, 20, 20, 300, 17,
                          top, (HMENU)1, wc.hInstance, 0);
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    SetForegroundWindow(top);
    UpdateWindow(top);
    pump();
    Sleep(500);
    pump();

    brush("sysbrush scrollbar", GetSysColorBrush(COLOR_SCROLLBAR));
    dc = GetDC(top);
    brush("ctlcolor of the control", (HBRUSH)DefWindowProcA(top, WM_CTLCOLORSCROLLBAR,
                                                            (WPARAM)dc, (LPARAM)bar));
    put("dc after: text %06X back %06X\r\n", GetTextColor(dc), GetBkColor(dc));
    brush("ctlcolor of the window", (HBRUSH)DefWindowProcA(top, WM_CTLCOLORSCROLLBAR,
                                                           (WPARAM)dc, (LPARAM)top));
    ReleaseDC(top, dc);

    /* The window's scroll bar: 8 pixels left of the client area's right
       edge plus the bar's width, two thirds of the way down. */
    GetClientRect(top, &r);
    MapWindowPoints(top, 0, (POINT *)&r, 2);
    pixels("window bar track", r.right + 4, r.top + (r.bottom - r.top) * 2 / 3);
    GetWindowRect(bar, &r);
    pixels("control track", r.left + (r.right - r.left) * 2 / 3, r.top + 4);
    DestroyWindow(top);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
