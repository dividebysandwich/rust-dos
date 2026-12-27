/* TEWPRB.EXE: what becomes of a thread's windows on Windows 98 SE when
   the thread ends while they are still there (Wine's msg.c, "window
   should be destroyed on thread exit"). A thread makes a top-level
   window and a child of it, logs the messages they get, and ends: by
   returning, by ExitThread, or by TerminateThread from the main thread.
   The main thread logs whether the windows are there before the thread
   ends, then whether they are still there and visible after it ended,
   and the messages they got meanwhile. Writes
   C:\TEWPRB\TEWPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;
static HWND top, kid;
static HANDLE made, go;
static int how;
static volatile int ended;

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

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    const char *n = 0;
    switch (m) {
    case WM_DESTROY: n = "WM_DESTROY"; break;
    case WM_NCDESTROY: n = "WM_NCDESTROY"; break;
    case WM_SHOWWINDOW: n = "WM_SHOWWINDOW"; break;
    case WM_WINDOWPOSCHANGED: n = "WM_WINDOWPOSCHANGED"; break;
    case WM_ACTIVATE: n = "WM_ACTIVATE"; break;
    case WM_CLOSE: n = "WM_CLOSE"; break;
    }
    if (n)
        put("  %s %s %X (thread %s)\r\n", h == top ? "top" : h == kid ? "kid" : "other", n,
            (unsigned)wp, ended ? "ended" : "running");
    return DefWindowProcA(h, m, wp, lp);
}

static DWORD WINAPI maker(void *arg)
{
    MSG m;
    (void)arg;
    top = CreateWindowExA(0, "TewPrb", "Probe", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100,
                          200, 200, 0, 0, inst, 0);
    kid = CreateWindowExA(0, "TewPrb", "Kid", WS_CHILD | WS_VISIBLE, 10, 10, 50, 50, top, 0,
                          inst, 0);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    SetEvent(made);
    /* End only once the main thread has seen the windows. */
    WaitForSingleObject(go, INFINITE);
    if (how == 1)
        ExitThread(7);
    if (how == 2)
        for (;;)
            Sleep(1000);
    return 7;
}

static void run(const char *what, int kind)
{
    HANDLE t;
    DWORD id, code = 0;
    MSG m;
    int i;

    put("%s:\r\n", what);
    how = kind;
    ended = 0;
    ResetEvent(made);
    ResetEvent(go);
    t = CreateThread(0, 0, maker, 0, 0, &id);
    WaitForSingleObject(made, INFINITE);
    put("  made: top %d kid %d\r\n", IsWindow(top), IsWindow(kid));
    SetEvent(go);
    if (kind == 2) {
        Sleep(100);
        put("  TerminateThread %d\r\n", TerminateThread(t, 9));
    }
    WaitForSingleObject(t, INFINITE);
    ended = 1;
    GetExitCodeThread(t, &code);
    CloseHandle(t);
    put("  thread ended, code %d\r\n", (int)code);
    /* Give Windows time and messages to clean up after the thread. */
    for (i = 0; i < 20; i++) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(50);
    }
    put("  after: top %d visible %d kid %d\r\n", IsWindow(top), IsWindow(top) && IsWindowVisible(top),
        IsWindow(kid));
    if (IsWindow(top)) {
        put("  GetWindowThreadProcessId %s\r\n",
            GetWindowThreadProcessId(top, 0) == id ? "the ended thread" : "another");
        put("  DestroyWindow from main: %d\r\n", DestroyWindow(top));
        put("  then: top %d kid %d\r\n", IsWindow(top), IsWindow(kid));
    }
}

void start(void)
{
    WNDCLASSA wc = {0};

    log = CreateFileA("C:\\TEWPRB\\TEWPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "TewPrb";
    RegisterClassA(&wc);
    made = CreateEventA(0, TRUE, FALSE, 0);
    go = CreateEventA(0, TRUE, FALSE, 0);

    run("A thread returns", 0);
    run("B ExitThread", 1);
    run("C TerminateThread", 2);

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
