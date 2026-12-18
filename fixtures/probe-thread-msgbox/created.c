/* A second thread creates a visible unowned window while a window of the
 * main thread is in front, as Wine's tests do in user32's win.c
 * (test_SetForegroundWindow) and d3d8's device.c (test_wndproc). The
 * main thread waits in WaitForSingleObject, or runs its messages, while
 * the second thread creates the window, and then logs which window has
 * the foreground. The cases run in this process before it has taken any
 * input, again after it has taken a key, in a child process that it
 * starts, and 210 s after the last key. */
#include <windows.h>

static const char file[] = "C:\\PRB\\CREATED.TXT";
static const char exe[] = "C:\\PRB\\CREATED.EXE";
static WNDCLASSA wc;
static STARTUPINFOA si;
static HWND main_window, main2, thread_window;
static HANDLE created, finished;
static int d3d_style, pump, mode;

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static const char *who(HWND w)
{
    if (!w)
        return "none";
    if (w == main_window)
        return "main";
    if (w == main2)
        return "main2";
    if (w == thread_window)
        return "thread";
    return "other";
}

static void record(const char *step)
{
    char buf[160];
    wsprintfA(buf, "%s fg=%s active=%s focus=%s", step, who(GetForegroundWindow()),
        who(GetActiveWindow()), who(GetFocus()));
    line(buf);
}

static void flush(void)
{
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
}

static DWORD style(void)
{
    return d3d_style ? WS_MAXIMIZE | WS_VISIBLE | WS_CAPTION : WS_POPUP | WS_VISIBLE;
}

/* Mode 1: an overlapped window, as msgbox.c's. Mode 2: the thread first
 * shows a popup and destroys it. Mode 3: the main thread takes a key
 * after the thread starts. */
static DWORD WINAPI second(void *unused)
{
    if (mode == 2) {
        HWND w = CreateWindowExA(0, wc.lpszClassName, "first", WS_POPUP | WS_VISIBLE, 0, 0,
            0, 0, NULL, NULL, wc.hInstance, NULL);
        record("thread first window");
        DestroyWindow(w);
        flush();
        Sleep(300);
        record("thread first window gone");
    } else if (mode == 3) {
        Sleep(300);
        keybd_event(VK_SHIFT, 0x2A, 0, 0);
        keybd_event(VK_SHIFT, 0x2A, KEYEVENTF_KEYUP, 0);
        Sleep(500);
        record("thread after key");
    }
    if (mode == 1)
        thread_window = CreateWindowExA(0, wc.lpszClassName, "thread",
            WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 300, 200, NULL, NULL, wc.hInstance,
            NULL);
    else
        thread_window = CreateWindowExA(0, wc.lpszClassName, "thread", style(), 0, 0,
            d3d_style ? 640 : 0, d3d_style ? 480 : 0, NULL, NULL, wc.hInstance, NULL);
    record("thread");
    SetEvent(created);
    for (;;) {
        flush();
        if (WaitForSingleObject(finished, 100) == WAIT_OBJECT_0)
            break;
    }
    DestroyWindow(thread_window);
    return 0;
}

/* win.c: the main thread's popup, then the second thread's popup.
 * device.c: two captioned, maximized windows of the main thread, then
 * the second thread's. */
static void run_case(const char *name)
{
    HANDLE thread;
    DWORD id;
    line(name);
    main_window = CreateWindowExA(0, wc.lpszClassName, "main",
        d3d_style ? style() : WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL,
        NULL, wc.hInstance, NULL);
    if (!d3d_style)
        SetForegroundWindow(main_window);
    main2 = CreateWindowExA(0, wc.lpszClassName, "main2", style(), 0, 0,
        d3d_style ? 640 : 0, d3d_style ? 480 : 0, NULL, NULL, wc.hInstance, NULL);
    record("before");
    created = CreateEventA(NULL, FALSE, FALSE, NULL);
    finished = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, second, NULL, 0, &id);
    if (pump) {
        while (MsgWaitForMultipleObjects(1, &created, FALSE, INFINITE, QS_ALLINPUT) !=
               WAIT_OBJECT_0)
            flush();
    } else {
        WaitForSingleObject(created, INFINITE);
    }
    record("created");
    Sleep(300);
    record("later");
    SetEvent(finished);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    CloseHandle(created);
    CloseHandle(finished);
    DestroyWindow(main2);
    DestroyWindow(main_window);
    thread_window = main2 = main_window = NULL;
    flush();
    Sleep(300);
}

static void cases(const char *where)
{
    char buf[160];
    d3d_style = 0;
    pump = 0;
    wsprintfA(buf, "%s: win.c, main thread waits", where);
    run_case(buf);
    d3d_style = 1;
    wsprintfA(buf, "%s: device.c, main thread waits", where);
    run_case(buf);
    d3d_style = 0;
    pump = 1;
    wsprintfA(buf, "%s: win.c, main thread runs its messages", where);
    run_case(buf);
    for (mode = 1; mode <= 3; ++mode) {
        static const char *const names[] = {"", "overlapped window",
            "after the thread's popup", "after main took a key"};
        wsprintfA(buf, "%s: win.c, main thread runs its messages, %s", where, names[mode]);
        run_case(buf);
    }
    mode = 0;
    pump = 0;
}

static void run_child(void)
{
    PROCESS_INFORMATION pi;
    char cmd[80];
    wsprintfA(cmd, "%s c", exe);
    if (!CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        line("no child");
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 60000) != WAIT_OBJECT_0)
        line("child timeout");
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_KEYDOWN && wp == VK_SHIFT)
        line(w == thread_window ? "thread took the key" : "main took the key");
    return DefWindowProcA(w, msg, wp, lp);
}

void start(void)
{
    const char *cmd = GetCommandLineA();
    int i;
    while (*cmd && *cmd != ' ')
        ++cmd;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "CreatedProbe";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&wc);
    si.cb = sizeof(si);
    if (*cmd == ' ' && cmd[1] == 'c') {
        cases("child");
        ExitProcess(0);
    }
    for (i = 0; i < 80; ++i) {
        HWND welcome = FindWindowA("WL98CLASS", NULL);
        if (welcome) {
            PostMessageA(welcome, WM_CLOSE, 0, 0);
            Sleep(1000);
            break;
        }
        Sleep(100);
    }
    {
        char buf[64];
        DWORD timeout = 0;
        SystemParametersInfoA(0x2000 /* SPI_GETFOREGROUNDLOCKTIMEOUT */, 0, &timeout, 0);
        wsprintfA(buf, "foreground lock timeout %lu ms", timeout);
        line(buf);
    }
    record("start");
    cases("no input yet");
    /* A key taken by a window of this process. */
    main_window = CreateWindowExA(0, wc.lpszClassName, "main",
        WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(main_window);
    keybd_event(VK_SHIFT, 0x2A, 0, 0);
    keybd_event(VK_SHIFT, 0x2A, KEYEVENTF_KEYUP, 0);
    Sleep(200);
    flush();
    DestroyWindow(main_window);
    main_window = NULL;
    flush();
    Sleep(300);
    cases("after a key");
    run_child();
    /* Past the foreground lock's timeout since the last key (mode 3's). */
    line("waiting 210 s");
    Sleep(210000);
    d3d_style = 0;
    pump = 0;
    run_case("long after a key: win.c, main thread waits");
    pump = 1;
    run_case("long after a key: win.c, main thread runs its messages");
    pump = 0;
    line("done");
    ExitProcess(0);
}
