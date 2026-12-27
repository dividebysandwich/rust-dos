/* What makes a second thread's unowned windows stay behind on Windows 98
 * SE. In each case the main thread shows its window, brings it to the
 * foreground and runs its messages; a new second thread does one thing
 * first, then makes an unowned popup visible (or shows a hidden one) and
 * logs who has the foreground. */
#include <windows.h>

static const char file[] = "C:\\PRB\\FIRST.TXT";
static WNDCLASSA wc;
static HWND main_window, own;
static HANDLE done_event;
static int step;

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
    char cls[32];
    if (!w)
        return "none";
    if (w == main_window)
        return "main";
    if (w == own)
        return "own";
    GetClassNameA(w, cls, sizeof(cls));
    if (lstrcmpA(cls, "#32770") == 0)
        return "box";
    return "other";
}

static void record(const char *what)
{
    char buf[160];
    wsprintfA(buf, "%s fg=%s active=%s focus=%s", what, who(GetForegroundWindow()),
        who(GetActiveWindow()), who(GetFocus()));
    line(buf);
}

static void flush(void)
{
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
}

static void CALLBACK close_box(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    KillTimer(NULL, id);
    record("box up");
    EndDialog(GetActiveWindow(), IDOK);
}

static void CALLBACK enter_box(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    KillTimer(NULL, id);
    record("box up");
    keybd_event(VK_RETURN, 0x1C, 0, 0);
    keybd_event(VK_RETURN, 0x1C, KEYEVENTF_KEYUP, 0);
    SetTimer(NULL, 0, 1000, close_box);
}

static void CALLBACK tick(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    KillTimer(NULL, id);
}

static DWORD WINAPI second(void *unused)
{
    MSG msg;
    int r;
    switch (step) {
    case 1: /* GetMessage once, for a message it posted itself */
        PeekMessageA(&msg, NULL, 0, 0, PM_NOREMOVE);
        PostThreadMessageA(GetCurrentThreadId(), WM_USER, 0, 0);
        GetMessageA(&msg, NULL, 0, 0);
        break;
    case 2: /* a thread timer taken with GetMessage */
        SetTimer(NULL, 0, 100, tick);
        GetMessageA(&msg, NULL, 0, 0);
        DispatchMessageA(&msg);
        break;
    case 3: /* a box owned by the main window, closed by a message */
        SetTimer(NULL, 0, 500, close_box);
        r = MessageBoxA(main_window, "probe", "probe", MB_OK);
        break;
    case 4: /* the same, closed by Enter */
        SetTimer(NULL, 0, 500, enter_box);
        r = MessageBoxA(main_window, "probe", "probe", MB_OK);
        break;
    case 5: /* a box with no owner, closed by a message */
        SetTimer(NULL, 0, 500, close_box);
        r = MessageBoxA(NULL, "probe", "probe", MB_OK);
        break;
    case 9: /* a box with no owner, closed by Enter */
        SetTimer(NULL, 0, 500, enter_box);
        r = MessageBoxA(NULL, "probe", "probe", MB_OK);
        break;
    case 6: /* the main window disabled and enabled again */
        EnableWindow(main_window, FALSE);
        Sleep(200);
        EnableWindow(main_window, TRUE);
        break;
    }
    if ((step >= 3 && step <= 6) || step == 9) {
        Sleep(300);
        record("before");
    }
    if (step == 7 || step == 8) {
        own = CreateWindowExA(0, wc.lpszClassName, "own", WS_POPUP, 100, 100, 200, 100, NULL,
            NULL, wc.hInstance, NULL);
        if (step == 7)
            ShowWindow(own, SW_SHOWNORMAL);
        else
            SetWindowPos(own, NULL, 0, 0, 0, 0,
                SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
    } else {
        own = CreateWindowExA(0, wc.lpszClassName, "own", WS_POPUP | WS_VISIBLE, 100, 100, 200,
            100, NULL, NULL, wc.hInstance, NULL);
    }
    record("own");
    DestroyWindow(own);
    flush();
    Sleep(300);
    record("after");
    own = NULL;
    SetEvent(done_event);
    return 0;
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_KEYDOWN && wp == VK_RETURN)
        line(w == main_window ? "main took enter" : "other took enter");
    return DefWindowProcA(w, msg, wp, lp);
}

void start(void)
{
    static const char *const names[] = {"nothing first", "GetMessage first",
        "thread timer first", "box owned by main first, closed by a message",
        "box owned by main first, closed by Enter", "box with no owner first",
        "main window disabled and enabled first", "hidden window shown with ShowWindow",
        "hidden window shown with SetWindowPos", "box with no owner first, closed by Enter"};
    HANDLE thread;
    DWORD id, start_time;
    int i;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "FirstProbe";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&wc);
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
    flush();
    record("main");
    for (step = 0; step <= 9; ++step) {
        line(names[step]);
        SetForegroundWindow(main_window);
        flush();
        done_event = CreateEventA(NULL, FALSE, FALSE, NULL);
        thread = CreateThread(NULL, 0, second, NULL, 0, &id);
        start_time = GetTickCount();
        for (;;) {
            DWORD r = MsgWaitForMultipleObjects(1, &done_event, FALSE, 500, QS_ALLINPUT);
            if (r == WAIT_OBJECT_0)
                break;
            flush();
            if (GetTickCount() - start_time > 20000) {
                line("stuck");
                TerminateThread(thread, 0);
                break;
            }
        }
        WaitForSingleObject(thread, 5000);
        CloseHandle(thread);
        CloseHandle(done_event);
        flush();
        Sleep(300);
    }
    line("done");
    ExitProcess(0);
}
