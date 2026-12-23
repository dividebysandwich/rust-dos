/* What comes in front on Windows 98 SE when a window goes whose owner is
 * hidden, disabled, minimized or in order, and has an owner of its own.
 * `main` owns `mid`, which owns the window that goes (`own`, or a message
 * box); `deep` has another hidden window between the two. `peer` belongs
 * to nobody and is just below `own`, so that "the topmost window left"
 * and "an owner" are different answers. `mid` stays until the log is
 * written. Each case runs in the main thread, and in a second thread that
 * makes `mid` and `own` itself. The last cases have the main thread bring
 * its own owned window forward while a second thread's window is in
 * front. After them come dialogs ended by EndDialog, from DialogBox and
 * CreateDialog, and a second thread's windows and boxes whose `mid` the
 * main thread made; these also log whether `mid` is enabled at the end. */
#include <windows.h>

static const char file[] = "C:\\PRB\\GONE.TXT";
static WNDCLASSA wc;
static HWND main_window, peer, mid, deep, own, theirs;
static int state, end;
/* Whether the main thread makes `mid` for the second one, and whether the
 * log says if it is enabled. */
static int mid_of_main, tell_enabled;

enum { HIDDEN, DISABLED, MINIMIZED, IN_ORDER, TWO_HIDDEN, HIDDEN_MAIN_MINIMIZED, HIDDEN_MAIN_DISABLED, STATES };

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
    if (w == peer)
        return "peer";
    if (w == mid)
        return "mid";
    if (w == deep)
        return "deep";
    if (w == own)
        return "own";
    if (w == theirs)
        return "theirs";
    GetClassNameA(w, cls, sizeof(cls));
    return lstrcmpA(cls, "#32770") == 0 ? "box" : "other";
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

static void rest(void)
{
    int i;
    for (i = 0; i < 6; ++i) {
        flush();
        Sleep(50);
    }
}

static void CALLBACK close_box(HWND w, UINT msg, UINT_PTR id, DWORD time)
{
    KillTimer(NULL, id);
    record("box up");
    EndDialog(GetActiveWindow(), IDOK);
}

static INT_PTR CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_INITDIALOG)
        SetTimer(w, 1, 400, NULL);
    if (msg == WM_TIMER) {
        KillTimer(w, 1);
        record("dialog up");
        EndDialog(w, IDOK);
    }
    return FALSE;
}

/* A dialog without controls, owned by `owner`, until its timer ends it. */
static void show_dialog(HWND owner, int modal)
{
    static struct { DLGTEMPLATE t; WORD menu, cls, title; } tpl;
    HWND w;
    tpl.t.style = WS_POPUP | WS_CAPTION | (modal ? 0 : WS_VISIBLE);
    tpl.t.cx = tpl.t.cy = 80;
    if (modal) {
        DialogBoxIndirectParamA(wc.hInstance, &tpl.t, owner, dialog, 0);
        return;
    }
    w = CreateDialogIndirectParamA(wc.hInstance, &tpl.t, owner, dialog, 0);
    rest();
    rest();
    record("ended");
    DestroyWindow(w);
}

static HWND window(HWND owner, DWORD style, const char *title)
{
    return CreateWindowExA(0, wc.lpszClassName, title, style, 100, 100, 200, 100, owner, NULL,
        wc.hInstance, NULL);
}

static void make_mid(void)
{
    deep = state == TWO_HIDDEN ? window(main_window, WS_POPUP, "deep") : NULL;
    mid = window(deep ? deep : main_window, WS_POPUP | WS_CAPTION | WS_MINIMIZEBOX, "mid");
    if (state == DISABLED || state == MINIMIZED || state == IN_ORDER)
        ShowWindow(mid, SW_SHOWNA);
    if (state == MINIMIZED)
        ShowWindow(mid, SW_SHOWMINNOACTIVE);
    if (state == DISABLED)
        EnableWindow(mid, FALSE);
}

static void destroy_mid(void)
{
    DestroyWindow(mid);
    if (deep)
        DestroyWindow(deep);
    mid = deep = NULL;
}

static DWORD WINAPI run(void *unused)
{
    HWND owner;
    own = NULL;
    if (!mid_of_main)
        make_mid();
    owner = mid;
    record("before");
    if (end == 0) {
        SetTimer(NULL, 0, 400, close_box);
        MessageBoxA(owner, "probe", "probe", MB_OK);
    } else if (end > 2) {
        show_dialog(owner, end == 3);
    } else {
        own = window(owner, WS_POPUP | WS_VISIBLE, "own");
        SetActiveWindow(own);
        rest();
        record("own up");
        if (end == 1)
            DestroyWindow(own);
        else
            ShowWindow(own, SW_HIDE);
    }
    record("gone");
    rest();
    record("later");
    if (tell_enabled)
        line(IsWindowEnabled(mid) ? "mid is enabled" : "mid is disabled");
    if (own && end == 2)
        DestroyWindow(own);
    own = NULL;
    if (!mid_of_main)
        destroy_mid();
    return 0;
}

static void wait(HANDLE thread)
{
    DWORD from = GetTickCount();
    while (MsgWaitForMultipleObjects(1, &thread, FALSE, 200, QS_ALLINPUT) != WAIT_OBJECT_0) {
        flush();
        if (GetTickCount() - from > 15000) {
            line("stuck");
            TerminateThread(thread, 0);
            break;
        }
    }
    CloseHandle(thread);
}

/* `main` as the case wants it, and `peer` in front. */
static void bring(void)
{
    EnableWindow(main_window, TRUE);
    ShowWindow(main_window, SW_SHOWNORMAL);
    SetForegroundWindow(main_window);
    rest();
    if (state == HIDDEN_MAIN_MINIMIZED)
        ShowWindow(main_window, SW_SHOWMINNOACTIVE);
    if (state == HIDDEN_MAIN_DISABLED)
        EnableWindow(main_window, FALSE);
    SetForegroundWindow(peer);
    rest();
}

/* A second thread's unowned window in front until `end` is 9. */
static DWORD WINAPI in_front(void *unused)
{
    theirs = window(NULL, WS_POPUP | WS_VISIBLE, "theirs");
    SetForegroundWindow(theirs);
    while (end != 9) {
        flush();
        Sleep(20);
    }
    DestroyWindow(theirs);
    theirs = NULL;
    return 0;
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, msg, wp, lp);
}

void start(void)
{
    static const char *const states[] = {"mid hidden", "mid disabled", "mid minimized",
        "mid in order", "mid and deep hidden", "mid hidden, main minimized",
        "mid hidden, main disabled"};
    static const char *const ends[] = {"a box ends", "destroyed", "hidden", "a modal dialog ends",
        "a modeless dialog ends"};
    static const int some[] = {HIDDEN, DISABLED, IN_ORDER, TWO_HIDDEN};
    static const char *const hows[] = {"made visible", "activated", "message box"};
    HANDLE thread;
    DWORD id;
    char buf[128];
    int i, second;
    DeleteFileA(file);
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "GoneProbe";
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
    main_window = CreateWindowExA(0, wc.lpszClassName, "main", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0, 0, 500, 400, NULL, NULL, wc.hInstance, NULL);
    peer = CreateWindowExA(0, wc.lpszClassName, "peer", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 0,
        300, 300, NULL, NULL, wc.hInstance, NULL);
    for (second = 0; second < 2; ++second)
        for (state = 0; state < STATES; ++state)
            for (end = 0; end < 3; ++end) {
                wsprintfA(buf, "-- %s thread, %s, %s", second ? "second" : "main", states[state],
                    ends[end]);
                line(buf);
                bring();
                if (second) {
                    thread = CreateThread(NULL, 0, run, NULL, 0, &id);
                    wait(thread);
                } else {
                    run(NULL);
                }
                rest();
            }
    state = IN_ORDER;
    for (i = 0; i < 3; ++i) {
        wsprintfA(buf, "-- a second thread's window in front, the main thread's %s", hows[i]);
        line(buf);
        bring();
        end = 0;
        thread = CreateThread(NULL, 0, in_front, NULL, 0, &id);
        rest();
        rest();
        record("before");
        if (i == 2) {
            SetTimer(NULL, 0, 400, close_box);
            MessageBoxA(main_window, "probe", "probe", MB_OK);
        } else {
            own = window(main_window, WS_POPUP | (i == 0 ? WS_VISIBLE : 0), "own");
            if (i == 1)
                SetActiveWindow(own);
            record("own");
            rest();
            record("later");
            DestroyWindow(own);
            own = NULL;
        }
        rest();
        record("after");
        end = 9;
        wait(thread);
    }
    tell_enabled = 1;
    for (second = 0; second < 3; ++second) {
        mid_of_main = second == 2;
        for (i = 0; i < 4; ++i)
            for (end = 0; end < 5; ++end) {
                /* The boxes and windows of the first two rounds are above. */
                if (second < 2 && (end == 1 || end == 2))
                    continue;
                state = some[i];
                wsprintfA(buf, "-- %s thread%s, %s, %s", second ? "second" : "main",
                    mid_of_main ? ", mid of the main one" : "", states[state], ends[end]);
                line(buf);
                bring();
                if (mid_of_main)
                    make_mid();
                if (second) {
                    thread = CreateThread(NULL, 0, run, NULL, 0, &id);
                    wait(thread);
                } else {
                    run(NULL);
                }
                if (mid_of_main)
                    destroy_mid();
                rest();
            }
    }
    line("done");
    ExitProcess(0);
}
