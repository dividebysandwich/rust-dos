/* EWXQ.EXE: whether ExitWindowsEx asks the calling process's own window
   with WM_QUERYENDSESSION on Windows 98 SE. The window refuses. Writes
   C:\EWXQ\EWXQ.TXT. Built without the C runtime. */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[256];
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
    if (m == WM_QUERYENDSESSION) {
        put("WM_QUERYENDSESSION lParam %08X: refused\r\n", (UINT)l);
        return FALSE;
    }
    if (m == WM_ENDSESSION) {
        put("WM_ENDSESSION wParam %d lParam %08X\r\n", (int)w, (UINT)l);
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND h;
    BOOL r;
    CreateDirectoryA("C:\\EWXQ", 0);
    log = CreateFileA("C:\\EWXQ\\EWXQ.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "EwxqMain";
    RegisterClassA(&wc);
    h = CreateWindowExA(0, "EwxqMain", "ewxq", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 200,
                        100, 0, 0, wc.hInstance, 0);
    put("window %s\r\n", h ? "made" : "not made");
    put("ExitWindowsEx(EWX_LOGOFF) called\r\n");
    r = ExitWindowsEx(EWX_LOGOFF, 0);
    put("ExitWindowsEx returned %d, GetLastError %d\r\n", r, GetLastError());
    {
        /* Messages for 20 s after the call: WM_ENDSESSION shows here if
           the window is told. */
        DWORD until = GetTickCount() + 20000;
        MSG m;
        while ((int)(until - GetTickCount()) > 0) {
            while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&m);
            Sleep(50);
        }
    }
    put("20 s of messages later\r\n");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
