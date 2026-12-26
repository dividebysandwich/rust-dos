/* EWXR.EXE: which windows ExitWindowsEx(EWX_REBOOT) asks and tells on
   Windows 98 SE, when the calling thread's own window refuses
   WM_QUERYENDSESSION.

   EWXR.EXE with no argument is the caller. It starts "EWXR.EXE other",
   a second process with a window, waits for it to be idle, makes a
   window on a second thread of its own, makes its own window, which
   refuses, and calls ExitWindowsEx(EWX_REBOOT, 0). Each window appends
   to C:\EWXR\EWXR.TXT what it gets, with its name: "own" (the calling
   thread), "thread" (the caller's second thread), "other" (the second
   process). The second thread's window writes "done" on WM_ENDSESSION
   with wParam TRUE, and the caller writes "done" if the call returns
   FALSE. If neither comes, the log stops where the restart came, and the
   program started again after it says so. Built without the C runtime. */
#include <windows.h>

static const char *path = "C:\\EWXR\\EWXR.TXT";

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD w;
    int n;
    HANDLE log;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    log = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_ALWAYS,
                      0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
    CloseHandle(log);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    char name[16];
    /* GetWindowText sends WM_GETTEXT here, so only for these two. */
    if (m == WM_QUERYENDSESSION || m == WM_ENDSESSION)
        GetWindowTextA(h, name, sizeof name);
    if (m == WM_QUERYENDSESSION) {
        BOOL own = lstrcmpA(name, "own") == 0;
        put("%s: WM_QUERYENDSESSION lParam %08X, answers %s\r\n", name, (UINT)l,
            own ? "FALSE" : "TRUE");
        return !own;
    }
    if (m == WM_ENDSESSION) {
        put("%s: WM_ENDSESSION wParam %d lParam %08X\r\n", name, (int)w, (UINT)l);
        if (w && lstrcmpA(name, "thread") == 0)
            put("done\r\n");
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static HWND window(const char *name, int y)
{
    return CreateWindowExA(0, "EwxrMain", name, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, y, 200,
                           80, 0, 0, GetModuleHandleA(0), 0);
}

static void pump(void)
{
    MSG m;
    while (GetMessageA(&m, 0, 0, 0) > 0)
        DispatchMessageA(&m);
}

static DWORD WINAPI second_thread(LPVOID ready)
{
    window("thread", 150);
    SetEvent((HANDLE)ready);
    pump();
    return 0;
}

void start(void)
{
    static WNDCLASSA wc;
    const char *cmd = GetCommandLineA();
    BOOL other = 0;
    const char *p;
    for (p = cmd; *p; p++)
        if (p[0] == 'o' && p[1] == 't' && p[2] == 'h' && p[3] == 'e' && p[4] == 'r')
            other = 1;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "EwxrMain";
    RegisterClassA(&wc);
    if (other) {
        window("other", 250);
        pump();
        ExitProcess(0);
    } else {
        static STARTUPINFOA si;
        static PROCESS_INFORMATION pi;
        static char line[] = "C:\\EWXR\\EWXR.EXE other";
        HANDLE ready = CreateEventA(0, TRUE, FALSE, 0);
        BOOL r;
        si.cb = sizeof si;
        CreateDirectoryA("C:\\EWXR", 0);
        if (GetFileAttributesA(path) != INVALID_FILE_ATTRIBUTES) {
            /* Started again after the restart: the log stays. */
            put("started again after the restart\r\n");
            put("done\r\n");
            ExitProcess(0);
        }
        put("start\r\n");
        if (!CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi))
            put("CreateProcess failed %d\r\n", GetLastError());
        else
            put("other process: WaitForInputIdle %d\r\n", WaitForInputIdle(pi.hProcess, 10000));
        CreateThread(0, 0, second_thread, ready, 0, 0);
        WaitForSingleObject(ready, 10000);
        window("own", 50);
        put("ExitWindowsEx(EWX_REBOOT) called\r\n");
        r = ExitWindowsEx(EWX_REBOOT, 0);
        put("ExitWindowsEx returned %d, GetLastError %d\r\n", r, GetLastError());
        if (!r)
            put("done\r\n");
        pump();
        ExitProcess(0);
    }
}
