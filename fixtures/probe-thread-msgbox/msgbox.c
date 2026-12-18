/* A message box from a second thread of the program in the foreground.
 * The main thread shows the program's window and runs its messages.
 * A second thread, with no window of its own, opens message boxes owned
 * by that window, after starting a child program that takes the
 * foreground and ends, and with or without SetForegroundWindow first.
 * A timer in the box logs who has the foreground and presses Enter.
 * Before its first box, and after it, the thread also makes windows of
 * its own visible. */
#include <windows.h>

static const char file[] = "C:\\PRB\\MSGBOX.TXT";
static const char exe[] = "C:\\PRB\\MSGBOX.EXE";
static WNDCLASSA wc;
static STARTUPINFOA si;
static HWND main_window;
static DWORD box_thread;
static int pressed;
static UINT_PTR press_timer, give_up_timer;

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

/* What `w` is, as seen from the second thread. */
static const char *who(HWND w)
{
    char cls[32];
    if (!w)
        return "none";
    if (w == main_window)
        return "main";
    if (w == FindWindowA("BoxProbe", "child"))
        return "child";
    if (w == FindWindowA("BoxProbe", "own"))
        return "own";
    GetClassNameA(w, cls, sizeof(cls));
    if (lstrcmpA(cls, "#32770") == 0)
        return GetWindowThreadProcessId(w, NULL) == box_thread ? "box" : "dialog";
    return "other";
}

static void record(const char *step)
{
    char buf[160];
    wsprintfA(buf, "%s fg=%s active=%s focus=%s", step, who(GetForegroundWindow()),
        who(GetActiveWindow()), who(GetFocus()));
    line(buf);
}

static void CALLBACK give_up(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    HWND box = GetActiveWindow();
    KillTimer(NULL, id);
    record("no enter");
    if (box)
        PostMessageA(box, WM_COMMAND, IDCANCEL, 0);
}

static void CALLBACK press(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    KillTimer(NULL, id);
    if (pressed)
        return;
    pressed = 1;
    record("box shown");
    keybd_event(VK_RETURN, 0x1C, 0, 0);
    keybd_event(VK_RETURN, 0x1C, KEYEVENTF_KEYUP, 0);
    give_up_timer = SetTimer(NULL, 0, 2000, give_up);
}

static void click(int x, int y)
{
    SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
}

/* The child: shows a window, takes the foreground, takes a click like a
 * registration program's button, and ends. */
static void child(int stay)
{
    MSG msg;
    int i;
    HWND w = CreateWindowExA(0, wc.lpszClassName, "child", WS_POPUP | WS_VISIBLE,
        400, 300, 200, 150, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(w);
    click(500, 375);
    for (i = 0; i < 20; ++i) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(25);
    }
    if (stay) {
        while (IsWindow(w) && GetMessageA(&msg, NULL, 0, 0) > 0)
            DispatchMessageA(&msg);
        return;
    }
    DestroyWindow(w);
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
    if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0)
        line("child timeout");
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

static void trial_owned(const char *name, int with_child, int set_foreground, HWND owner)
{
    char buf[96];
    int result;
    line(name);
    if (with_child) {
        run_child();
        Sleep(300);
        record("child ended");
    } else {
        record("before");
    }
    if (set_foreground) {
        BOOL ok = SetForegroundWindow(main_window);
        record(ok ? "SetForegroundWindow yes" : "SetForegroundWindow no");
    }
    pressed = 0;
    give_up_timer = 0;
    press_timer = SetTimer(NULL, 0, 500, press);
    result = MessageBoxA(owner, "probe", "probe", MB_OKCANCEL | MB_ICONINFORMATION);
    wsprintfA(buf, "result=%s", result == IDOK ? "ok" : result == IDCANCEL ? "cancel" : "other");
    line(buf);
    /* A box closed by Enter leaves its timers behind. */
    KillTimer(NULL, press_timer);
    if (give_up_timer)
        KillTimer(NULL, give_up_timer);
    Sleep(300);
    record("after");
}

/* A window of the second thread's own, owned by the main window or not:
 * made visible (0), hidden and then activated (1), or hidden and then
 * shown with ShowWindow (2). */
static void trial(const char *name, int with_child, int set_foreground)
{
    trial_owned(name, with_child, set_foreground, main_window);
}

static void own_window(int how, int owned)
{
    static const char *const names[] = {"created visible", "SetActiveWindow", "ShowWindow"};
    char buf[64];
    HWND w = CreateWindowExA(0, wc.lpszClassName, "own",
        (owned ? WS_POPUP | WS_CAPTION : WS_OVERLAPPEDWINDOW) | (how == 0 ? WS_VISIBLE : 0),
        100, 100, 300, 200, owned ? main_window : NULL, NULL, wc.hInstance, NULL);
    wsprintfA(buf, "%s window %s", owned ? "owned" : "unowned", names[how]);
    line(buf);
    if (how == 1)
        SetActiveWindow(w);
    else if (how == 2)
        ShowWindow(w, SW_SHOWNORMAL);
    record("own");
    DestroyWindow(w);
    Sleep(300);
    record("after");
}

/* Another program shows a window and takes a click, and stays in front
 * while the second thread opens its box. */
static void other_in_front(void)
{
    PROCESS_INFORMATION pi;
    char cmd[80];
    HWND w = NULL;
    int i;
    wsprintfA(cmd, "%s o", exe);
    if (!CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        line("no child");
        return;
    }
    for (i = 0; i < 100 && !w; ++i) {
        Sleep(100);
        w = FindWindowA("BoxProbe", "child");
    }
    Sleep(1000);
    trial("other program in front", 0, 0);
    PostMessageA(w, WM_CLOSE, 0, 0);
    WaitForSingleObject(pi.hProcess, 10000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    Sleep(300);
    record("child closed");
}

/* An unowned window of the second thread takes a key. */
static void key_to_own(void)
{
    MSG msg;
    int i;
    HWND w = CreateWindowExA(0, wc.lpszClassName, "own", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        100, 100, 300, 200, NULL, NULL, wc.hInstance, NULL);
    line("key to an unowned window");
    record("own");
    keybd_event(VK_SHIFT, 0x2A, 0, 0);
    keybd_event(VK_SHIFT, 0x2A, KEYEVENTF_KEYUP, 0);
    for (i = 0; i < 10; ++i) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(50);
    }
    DestroyWindow(w);
    Sleep(300);
    record("after");
}

static DWORD WINAPI second(void *unused)
{
    box_thread = GetCurrentThreadId();
    Sleep(500);
    record("second thread");
    /* Before the thread's first message box: its unowned window, after
     * an owned window of its own and after a key it took. */
    own_window(0, 0);
    own_window(0, 1);
    own_window(0, 0);
    own_window(1, 1);
    own_window(0, 0);
    key_to_own();
    own_window(0, 0);
    trial("plain", 0, 0);
    own_window(0, 0);
    trial("SetForegroundWindow", 0, 1);
    trial("after child", 1, 0);
    trial("after child, SetForegroundWindow", 1, 1);
    trial_owned("no owner", 0, 0, NULL);
    own_window(0, 0);
    own_window(1, 0);
    own_window(2, 0);
    own_window(0, 1);
    own_window(1, 1);
    own_window(2, 1);
    other_in_front();
    PostMessageA(main_window, WM_CLOSE, 0, 0);
    return 0;
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_KEYDOWN && wp == VK_RETURN)
        line(w == main_window ? "main window took enter" : "child took enter");
    if (msg == WM_KEYDOWN && wp == VK_SHIFT)
        line(w == main_window ? "main window took shift" : "own took shift");
    if (msg == WM_DESTROY && w == main_window)
        PostQuitMessage(0);
    return DefWindowProcA(w, msg, wp, lp);
}

void start(void)
{
    const char *cmd = GetCommandLineA();
    MSG msg;
    DWORD id;
    HANDLE thread;
    int i;
    while (*cmd && *cmd != ' ')
        ++cmd;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "BoxProbe";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&wc);
    si.cb = sizeof(si);
    if (*cmd == ' ' && (cmd[1] == 'c' || cmd[1] == 'o')) {
        child(cmd[1] == 'o');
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
    main_window = CreateWindowExA(0, wc.lpszClassName, "main",
        WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(main_window);
    record("main");
    thread = CreateThread(NULL, 0, second, NULL, 0, &id);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
    WaitForSingleObject(thread, 5000);
    line("done");
    ExitProcess(0);
}
