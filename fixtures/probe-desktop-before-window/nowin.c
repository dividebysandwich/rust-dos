/* NOWIN.EXE: what Windows 98 SE shows while a program for the GUI
   subsystem runs and has made no window yet (#4117: Etherlords II works
   for a minute on its first start before it makes its window). It logs,
   sleeps 60 s with no window, during which the screen is looked at from
   outside, then makes and shows a window, logs again and ends. It calls
   nothing of GDI's or USER's before the sleep, so that nothing it does
   brings the desktop up. Writes C:\NOWIN\NOWIN.TXT. Built without the C
   runtime (build.cmd). */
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

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

/* What the screen holds: its size and depth, and whether the pixel at
   x,y is the desktop's background colour. */
static void screen(int x, int y)
{
    HDC dc = GetDC(0);
    COLORREF c = GetPixel(dc, x, y);
    COLORREF desk = GetSysColor(COLOR_DESKTOP);
    put("screen %dx%d, %d bits; pixel %d,%d %06X, desktop colour %06X, same %d\r\n",
        GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, BITSPIXEL),
        x, y, (UINT)c, (UINT)desk, GetNearestColor(dc, desk) == c);
    ReleaseDC(0, dc);
}

void start(void)
{
    WNDCLASSA wc;
    HWND h;
    MSG m;
    CreateDirectoryA("C:\\NOWIN", 0);
    log = CreateFileA("C:\\NOWIN\\NOWIN.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    put("sleeping 60000 ms with no window\r\n");
    Sleep(60000);
    put("slept\r\n");
    /* The middle of the screen, where no window or icon is. */
    screen(GetSystemMetrics(SM_CXSCREEN) / 2, GetSystemMetrics(SM_CYSCREEN) / 2);
    /* Field by field: ZeroMemory would need the C runtime's memset. */
    wc.style = 0;
    wc.cbClsExtra = 0;
    wc.cbWndExtra = 0;
    wc.hIcon = 0;
    wc.hCursor = 0;
    wc.lpszMenuName = 0;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "NoWin";
    RegisterClassA(&wc);
    h = CreateWindowExA(0, "NoWin", "NoWin", WS_OVERLAPPEDWINDOW, 10, 10, 200, 100, 0, 0,
                        wc.hInstance, 0);
    ShowWindow(h, SW_SHOWNORMAL);
    UpdateWindow(h);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    put("window made %d, visible %d\r\n", h != 0, IsWindowVisible(h));
    DestroyWindow(h);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
