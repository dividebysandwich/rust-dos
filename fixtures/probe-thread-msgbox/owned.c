/* A second thread's owned windows on Windows 98 SE while the window in
 * front isn't their owner. The main thread has a window (`main`), a popup
 * that `main` owns (`cover`) and another unowned window (`peer`), brings
 * one of them to the foreground and runs its messages. A new second
 * thread then shows a window and logs who has the foreground, and who
 * takes Enter. InstallShield 6's wizard opens its pages so: each is owned
 * by the setup's main window while a disabled popup of the main thread is
 * in front, which the main thread hides afterwards. */
#include <windows.h>

static const char file[] = "C:\\PRB\\OWNED.TXT";
static WNDCLASSA wc;
static HWND main_window, cover, peer, own, mine;
static HANDLE done_event;
static int step, how;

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
    if (w == cover)
        return "cover";
    if (w == peer)
        return "peer";
    if (w == mine)
        return "mine";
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

static HWND window(HWND owner, DWORD style, const char *title)
{
    return CreateWindowExA(0, wc.lpszClassName, title, style, 100, 100, 200, 100, owner, NULL,
        wc.hInstance, NULL);
}

static HWND owner_of(void)
{
    switch (step) {
    case 2: /* the owned popup, `main` in front */
        return cover;
    case 5: /* the other window, `main` in front */
        return peer;
    case 6: /* the second thread's own window, which `main` owns */
    case 8: /* the same with `cover` in front */
    case 9: /* the same with `peer` in front */
        mine = window(main_window, WS_POPUP, "mine");
        return mine;
    }
    return main_window;
}

static DWORD WINAPI second(void *unused)
{
    if (step == 7) { /* a box owned by the main window first */
        SetTimer(NULL, 0, 500, close_box);
        MessageBoxA(main_window, "probe", "probe", MB_OK);
        Sleep(300);
        PostMessageA(main_window, WM_USER, 0, 0);
        Sleep(300);
    }
    record("before");
    if (how == 3) { /* a message box */
        SetTimer(NULL, 0, 500, close_box);
        MessageBoxA(owner_of(), "probe", "probe", MB_OK);
    } else {
        own = window(owner_of(), WS_POPUP | (how == 0 ? WS_VISIBLE : 0), "own");
        if (how == 1)
            ShowWindow(own, SW_SHOWNORMAL);
        if (how == 2)
            SetActiveWindow(own);
        if (how == 4) {
            ShowWindow(own, SW_SHOWNA);
            record("shown inactive");
            SetFocus(own);
        }
        record("own");
        /* The setup's main thread hides its popup now. */
        SendMessageA(main_window, WM_USER + 1, 0, 0);
        flush();
        record("cover hidden");
        keybd_event(VK_RETURN, 0x1C, 0, 0);
        keybd_event(VK_RETURN, 0x1C, KEYEVENTF_KEYUP, 0);
        Sleep(300);
        flush();
        DestroyWindow(own);
        flush();
    }
    if (mine)
        DestroyWindow(mine);
    flush();
    Sleep(300);
    record("after");
    own = mine = NULL;
    SetEvent(done_event);
    return 0;
}

/* Puts the window of this case in front. */
static void bring(void)
{
    HWND front = main_window;
    if (step == 0 || step == 1 || step == 7 || step == 8)
        front = cover;
    if (step == 3 || step == 4 || step == 9)
        front = peer;
    EnableWindow(cover, TRUE);
    ShowWindow(cover, SW_SHOWNA);
    SetForegroundWindow(front);
    if (step == 1)
        EnableWindow(cover, FALSE);
    if (step == 4)
        EnableWindow(main_window, FALSE);
    else
        EnableWindow(main_window, TRUE);
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    char buf[64];
    if (msg == WM_USER)
        bring();
    if (msg == WM_USER + 1)
        ShowWindow(cover, SW_HIDE);
    if (msg == WM_KEYDOWN && wp == VK_RETURN) {
        wsprintfA(buf, "%s took enter", who(w));
        line(buf);
    }
    return DefWindowProcA(w, msg, wp, lp);
}

void start(void)
{
    static const char *const names[] = {"cover in front, owned by main",
        "cover in front and disabled, owned by main", "main in front, owned by cover",
        "peer in front, owned by main", "peer in front, owned by main, which is disabled",
        "main in front, owned by peer", "main in front, owned by the thread's own window",
        "cover in front, owned by main, after a box",
        "cover in front, owned by the thread's own window",
        "peer in front, owned by the thread's own window"};
    static const char *const hows[] = {"made visible", "shown", "activated", "message box",
        "given the focus"};
    HANDLE thread;
    DWORD id, start_time;
    char buf[128];
    int i;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "OwnedProbe";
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
    peer = CreateWindowExA(0, wc.lpszClassName, "peer",
        WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 0, 300, 300, NULL, NULL, wc.hInstance, NULL);
    cover = CreateWindowExA(0, wc.lpszClassName, "cover", WS_POPUP | WS_VISIBLE, 50, 50, 300,
        200, main_window, NULL, wc.hInstance, NULL);
    SetForegroundWindow(main_window);
    flush();
    record("main");
    /* Each window in front with each way, then the last two windows with
       a box, and then the first eight given the focus. */
    for (i = 0; i < 8 * 4 + 2 + 8; ++i) {
        step = i < 32 ? i / 4 : i < 34 ? i - 24 : i - 34;
        how = i < 32 ? i % 4 : i < 34 ? 3 : 4;
        wsprintfA(buf, "-- %s: %s", names[step], hows[how]);
        line(buf);
        bring();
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
