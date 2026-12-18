/* NOWIN.EXE: what Windows 98 SE shows while a program for the GUI
   subsystem runs and has made no window yet (#4117: Etherlords II works
   for a minute on its first start before it makes its window). Its main
   thread sleeps 60 s with no window, then makes and shows one, and the
   program ends. Meanwhile a second thread, which makes no window either,
   logs every 5 s the display mode, a pixel of the screen against the
   desktop's colour and the visible top-level windows. Run as SYSTEM.INI's
   shell, it is the only program Windows starts, and no other program's
   window is on the screen. Writes C:\NOWIN\NOWIN.TXT. Built without the
   C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static CRITICAL_SECTION lock;
static DWORD me;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    EnterCriticalSection(&lock);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
    LeaveCriticalSection(&lock);
}

static int visible, own;

static BOOL CALLBACK count(HWND h, LPARAM l)
{
    DWORD pid;
    if (IsWindowVisible(h)) {
        visible++;
        GetWindowThreadProcessId(h, &pid);
        if (pid == me)
            own++;
    }
    return TRUE;
}

/* The display mode, the pixel at x,y against the desktop's colour, and
   the visible top-level windows, those of this process among them. */
static void look(const char *when, int x, int y)
{
    DEVMODEA dm;
    HDC dc;
    COLORREF c, desk;
    dm.dmSize = sizeof dm;
    dm.dmDriverExtra = 0;
    EnumDisplaySettingsA(0, ENUM_CURRENT_SETTINGS, &dm);
    dc = GetDC(0);
    c = GetPixel(dc, x, y);
    desk = GetNearestColor(dc, GetSysColor(COLOR_DESKTOP));
    ReleaseDC(0, dc);
    visible = own = 0;
    EnumWindows(count, 0);
    put("%s: mode %ux%u %u bits; pixel %d,%d %06X, desktop colour %06X, same %d; "
        "visible windows %d, own %d\r\n",
        when, dm.dmPelsWidth, dm.dmPelsHeight, dm.dmBitsPerPel, x, y, (UINT)c, (UINT)desk,
        c == desk, visible, own);
}

static DWORD WINAPI watcher(void *p)
{
    int i;
    char when[32];
    for (i = 0; i < 11; i++) {
        Sleep(5000);
        wsprintfA(when, "sleep +%ds", 5 * (i + 1));
        look(when, GetSystemMetrics(SM_CXSCREEN) - 8, 8);
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

void start(void)
{
    WNDCLASSA wc;
    HWND h;
    MSG m;
    DWORD tid;
    HANDLE t;
    /* Started as the shell and again from WIN.INI's run= line, if
       Windows reads it without Explorer: the second one ends. */
    CreateMutexA(0, FALSE, "NoWinProbe");
    if (GetLastError() == ERROR_ALREADY_EXISTS)
        ExitProcess(0);
    InitializeCriticalSection(&lock);
    me = GetCurrentProcessId();
    CreateDirectoryA("C:\\NOWIN", 0);
    log = CreateFileA("C:\\NOWIN\\NOWIN.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    t = CreateThread(0, 0, watcher, 0, 0, &tid);
    put("main thread sleeps 60000 ms with no window\r\n");
    Sleep(60000);
    WaitForSingleObject(t, 10000);
    put("slept\r\n");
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
    look("window shown", 100, 50);
    DestroyWindow(h);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
