/* Which threads share an input queue, and what each joining and parting
 * does to their active windows, the focus and the front. A controller
 * thread without windows gives jobs to threads A, B and C, one at a time,
 * and logs the activation messages and every thread's active window and
 * focus after each. See README.md. */
#include <stdarg.h>
#include <stdio.h>
#include <windows.h>

enum { A, B, C, THREADS };

typedef void (*job)(void);

static DWORD tid[THREADS];
static HANDLE done_event, never, thread[THREADS];
static HWND own, own2, win[THREADS], second, child;
static char events[8000];
static CRITICAL_SECTION busy;
static DWORD began;

static void put(const char *form, ...)
{
    static char line[8400];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA("C:\\PRB\\JOINS.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &n, 0);
    CloseHandle(f);
}

static void note(const char *form, ...)
{
    int at;
    va_list a;
    EnterCriticalSection(&busy);
    at = lstrlenA(events);
    if (at < (int)sizeof events - 100) {
        va_start(a, form);
        vsprintf(events + at, form, a);
        va_end(a);
    }
    LeaveCriticalSection(&busy);
}

static const char *who(HWND w)
{
    char kind[16];
    if (!w)
        return "none";
    if (w == own)
        return "own";
    if (w == own2)
        return "own2";
    if (w == win[B])
        return "b";
    if (w == win[C])
        return "c";
    if (w == second)
        return "b2";
    if (w == child)
        return "child";
    kind[0] = 0;
    GetClassNameA(w, kind, sizeof kind);
    return !lstrcmpA(kind, "#32770") ? "box" : !lstrcmpA(kind, "Button") ? "button" : "?";
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    const char *n = msg == WM_NCACTIVATE ? "NCACTIVATE" : msg == WM_ACTIVATE ? "ACTIVATE"
                    : msg == WM_ACTIVATEAPP ? "ACTIVATEAPP" : msg == WM_SETFOCUS ? "SETFOCUS"
                    : msg == WM_KILLFOCUS ? "KILLFOCUS" : msg == WM_DESTROY ? "DESTROY" : 0;
    if (n && (msg == WM_SETFOCUS || msg == WM_KILLFOCUS))
        note(" %s:%s(%s)%s", who(w), n, who((HWND)wp), InSendMessage() ? "sent" : "");
    else if (n)
        note(" %s:%s(%u)%s", who(w), n, LOWORD(wp), InSendMessage() ? "sent" : "");
    return DefWindowProcA(w, msg, wp, lp);
}

/* A window thread: takes messages, and the controller's jobs. */
static DWORD WINAPI worker(void *unused)
{
    MSG m;
    PeekMessageA(&m, 0, 0, 0, PM_NOREMOVE);
    SetEvent(done_event);
    while (GetMessageA(&m, 0, 0, 0) > 0) {
        if (!m.hwnd && m.message == WM_APP) {
            ((job)m.lParam)();
            if (m.wParam)
                SetEvent(done_event);
            continue;
        }
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
    return 0;
}

static HWND active, focus;

static void reports(void)
{
    active = GetActiveWindow();
    focus = GetFocus();
}

/* GetGUIThreadInfo, or what the thread says itself where there is none,
 * as in rust-dos. */
static BOOL ask(int t, GUITHREADINFO *g)
{
    if (GetGUIThreadInfo(tid[t], g))
        return TRUE;
    ResetEvent(done_event);
    PostThreadMessageA(tid[t], WM_APP, 1, (LPARAM)reports);
    if (WaitForSingleObject(done_event, 300))
        return FALSE;
    g->hwndActive = active;
    g->hwndFocus = focus;
    return TRUE;
}

static void state(void)
{
    GUITHREADINFO g;
    char line[300];
    int i, n = sprintf(line, "    front %s", who(GetForegroundWindow()));
    for (i = 0; i < THREADS; i++) {
        if (!thread[i])
            continue;
        memset(&g, 0, sizeof g);
        g.cbSize = sizeof g;
        if (ask(i, &g))
            n += sprintf(line + n, ", %c: active %s focus %s", 'A' + i, who(g.hwndActive),
                         who(g.hwndFocus));
        else
            n += sprintf(line + n, ", %c: no answer", 'A' + i);
    }
    put("%s", line);
}

/* The thread `t` does the job, which the log names. */
static void on(int t, const char *what, job j)
{
    DWORD i;
    events[0] = 0;
    began = GetTickCount();
    ResetEvent(done_event);
    PostThreadMessageA(tid[t], WM_APP, 1, (LPARAM)j);
    for (i = 0; i < 5 && WaitForSingleObject(done_event, 4000); i++)
        put("  still in the call after %lu s", 4 * (i + 1));
    note(" |%s", GetTickCount() - began > 2000 ? "late" : "back");
    Sleep(500);
    put("  %c %s:%s", 'A' + t, what, events);
    state();
}

static void start(int t)
{
    ResetEvent(done_event);
    thread[t] = CreateThread(0, 0, worker, 0, 0, &tid[t]);
    WaitForSingleObject(done_event, 4000);
}

static HWND make(DWORD style, int at, HWND of)
{
    return CreateWindowExA(0, "probe", "a window", style, at, at, 160, 80, of, 0,
                           GetModuleHandleA(0), 0);
}

#define TOP (WS_POPUP | WS_CAPTION | WS_VISIBLE)
#define HIDDEN (WS_POPUP | WS_CAPTION)

static void own_front(void) { SetForegroundWindow(own); }
static void b_unowned(void) { win[B] = make(TOP, 150, 0); }
static void c_unowned(void) { win[C] = make(TOP, 210, 0); }
static void b_owned(void) { win[B] = make(TOP, 150, own); }
static void b_owned2(void) { win[B] = make(TOP, 150, own2); }
static void b_hidden(void) { second = make(HIDDEN, 180, own); }
static void b_second(void) { second = make(TOP, 180, 0); }
static void b_child(void) { child = make(WS_CHILD | WS_VISIBLE, 5, own); }
static void b_own_child(void) { child = make(WS_CHILD | WS_VISIBLE, 5, win[B]); }
static void c_owned(void) { win[C] = make(TOP, 210, win[B]); }
static void b_show(void) { ShowWindow(second, SW_SHOW); }

static void end(HWND *w)
{
    HWND was = *w;
    DestroyWindow(was);
    *w = 0;
}

static void b_end_second(void) { end(&second); }
static void b_end_child(void) { end(&child); }
static void b_end(void) { end(&win[B]); }
static void c_end(void) { end(&win[C]); }
static void attach(int from, int to, BOOL on_off)
{
    note(" =%d", AttachThreadInput(tid[from], tid[to], on_off));
}
static void b_attach(void) { attach(B, A, TRUE); }
static void b_detach(void) { attach(B, A, FALSE); }
static void a_attach(void) { attach(A, B, TRUE); }
static void a_detach(void) { attach(A, B, FALSE); }
static void a_attach_c(void) { attach(A, C, TRUE); }
static void a_detach_c(void) { attach(A, C, FALSE); }
static void b_attach_c(void) { attach(B, C, TRUE); }
static void b_detach_c(void) { attach(B, C, FALSE); }
static void c_attach_b(void) { attach(C, B, TRUE); }
static void c_detach_b(void) { attach(C, B, FALSE); }
static void b_focus_child(void) { note(" =%s", who(SetFocus(child))); }
static void b_child_moves(void) { note(" =%s", who(SetParent(child, own))); }
static void b_child_back(void) { note(" =%s", who(SetParent(child, win[B]))); }
static void b_owner(HWND to)
{
    note(" =%s", who((HWND)SetWindowLongA(win[B], GWL_HWNDPARENT, (LONG)to)));
}
static void b_gets_owner(void) { b_owner(own); }
static void b_loses_owner(void) { b_owner(0); }
static void a_own2(void) { own2 = make(TOP, 90, 0); }
static void a_end_own2(void) { end(&own2); }
static void quits(void) { PostQuitMessage(0); }
static void hide_cursor(void) { note(" =%d", ShowCursor(FALSE)); }
static void show_cursor(void) { note(" =%d", ShowCursor(TRUE)); }

/* Closes the box when it shows. */
static DWORD WINAPI closes(void *unused)
{
    HWND w;
    int i;
    for (i = 0; i < 100; i++) {
        w = FindWindowA("#32770", "joins box");
        if (w && IsWindowVisible(w)) {
            note(" box seen %s", GetTickCount() - began > 2000 ? "late" : "at once");
            Sleep(300);
            PostMessageA(w, WM_CLOSE, 0, 0);
            return 0;
        }
        Sleep(100);
    }
    note(" no box");
    return 0;
}

static void b_box(void)
{
    DWORD id;
    CloseHandle(CreateThread(0, 0, closes, 0, 0, &id));
    note(" =%d", MessageBoxA(own, "text", "joins box", MB_OK));
}

static BOOL CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_CLOSE)
        EndDialog(w, 7);
    return msg == WM_INITDIALOG;
}

static void b_dialog(void)
{
    static struct {
        DLGTEMPLATE t;
        WORD menu, kind;
        WCHAR title[10];
    } t = {{WS_POPUP | WS_CAPTION | WS_VISIBLE, 0, 0, 20, 20, 80, 40}, 0, 0, L"joins box"};
    DWORD id;
    CloseHandle(CreateThread(0, 0, closes, 0, 0, &id));
    note(" =%d", (int)DialogBoxIndirectParamA(GetModuleHandleA(0), &t.t, own, dialog, 0));
}

/* A looks for no messages for 3 s. */
static void sleeps(void)
{
    note(" A:sleeps");
    WaitForSingleObject(never, 3000);
    note(" A:awake");
}

static void asleep(const char *what, job j)
{
    PostThreadMessageA(tid[A], WM_APP, 0, (LPARAM)sleeps);
    Sleep(200);
    on(B, what, j);
    events[0] = 0;
    Sleep(3500);
    put("    after that:%s", events);
    state();
}

/* The next case has a new thread B, and A's window in front. */
static void next(const char *what)
{
    int i;
    for (i = B; i < THREADS; i++) {
        if (!thread[i])
            continue;
        PostThreadMessageA(tid[i], WM_QUIT, 0, 0);
        WaitForSingleObject(thread[i], 4000);
        CloseHandle(thread[i]);
        thread[i] = 0;
        win[i] = 0;
    }
    second = child = 0;
    put("== %s", what);
    Sleep(300);
    start(B);
    on(A, "SetForegroundWindow(own)", own_front);
}

static void run(void)
{
    next("b in front, B attaches to A");
    on(B, "makes b", b_unowned);
    on(B, "attaches", b_attach);
    on(B, "detaches", b_detach);
    on(B, "makes b2", b_second);

    next("own in front, B attaches to A");
    on(B, "makes b", b_unowned);
    on(A, "SetForegroundWindow(own)", own_front);
    on(B, "attaches", b_attach);
    on(B, "detaches", b_detach);
    on(B, "makes b2", b_second);

    next("b in front, A attaches to B");
    on(B, "makes b", b_unowned);
    on(A, "attaches", a_attach);
    on(A, "detaches", a_detach);

    next("own in front, A attaches to B");
    on(B, "makes b", b_unowned);
    on(A, "SetForegroundWindow(own)", own_front);
    on(A, "attaches", a_attach);
    on(A, "detaches", a_detach);

    next("B has no window, attaches and detaches, then makes one");
    on(B, "attaches", b_attach);
    on(B, "detaches", b_detach);
    on(B, "makes b", b_unowned);

    next("a child of own, destroyed, then an unowned window");
    on(B, "makes the child", b_child);
    on(B, "destroys the child", b_end_child);
    on(B, "makes b", b_unowned);

    next("a child of own with the focus, destroyed, then an unowned window");
    on(B, "makes the child", b_child);
    on(B, "SetFocus(child)", b_focus_child);
    on(B, "destroys the child", b_end_child);
    on(B, "makes b", b_unowned);

    next("an owned window, destroyed, then an unowned window");
    on(B, "makes b, owned", b_owned);
    on(B, "destroys b", b_end);
    on(B, "makes b2", b_second);

    next("a hidden owned window, destroyed, then an unowned window");
    on(B, "makes b2, hidden and owned", b_hidden);
    on(B, "destroys b2", b_end_second);
    on(B, "makes b", b_unowned);

    next("a dialog that own owns, ended, then an unowned window");
    on(B, "DialogBoxIndirectParam", b_dialog);
    on(B, "makes b", b_unowned);

    next("b in front, then a hidden window that own owns");
    on(B, "makes b", b_unowned);
    on(B, "makes b2, hidden and owned", b_hidden);
    on(B, "destroys b2", b_end_second);

    next("own in front, b behind, then a hidden window that own owns");
    on(B, "makes b", b_unowned);
    on(A, "SetForegroundWindow(own)", own_front);
    on(B, "makes b2, hidden and owned", b_hidden);
    on(B, "destroys b2", b_end_second);

    next("a detach without an attach while an owned window joins the threads");
    on(B, "makes b2, hidden and owned", b_hidden);
    on(B, "detaches", b_detach);
    on(B, "shows b2", b_show);

    next("a child moves into own with SetParent, and back");
    on(B, "makes b", b_unowned);
    on(B, "makes the child in b", b_own_child);
    on(B, "SetParent(child, own)", b_child_moves);
    on(B, "SetFocus(child)", b_focus_child);
    on(B, "SetParent(child, b)", b_child_back);

    next("a child made in own moves to b with SetParent");
    on(B, "makes b", b_unowned);
    on(B, "makes the child in own", b_child);
    on(B, "SetParent(child, b)", b_child_back);

    next("b gets the owner own with SetWindowLong, and loses it");
    on(B, "makes b", b_unowned);
    on(B, "SetWindowLong(b, own)", b_gets_owner);
    on(A, "SetForegroundWindow(own)", own_front);
    on(B, "SetWindowLong(b, 0)", b_loses_owner);

    next("b, made with the owner own, loses it with SetWindowLong");
    on(B, "makes b, owned", b_owned);
    on(B, "SetWindowLong(b, 0)", b_loses_owner);
    on(A, "SetForegroundWindow(own)", own_front);
    on(B, "destroys b", b_end);

    next("the owner goes");
    on(A, "makes own2", a_own2);
    on(B, "makes b, owned by own2", b_owned2);
    on(A, "destroys own2", a_end_own2);
    put("    b is a window: %d", IsWindow(win[B]));

    next("thread B ends with its owned window");
    on(B, "makes b, owned", b_owned);
    on(B, "ends", quits);

    next("three threads: c, of C, has the owner b, of B, which has own");
    start(C);
    on(B, "makes b, owned", b_owned);
    on(C, "makes c, owned", c_owned);
    on(C, "destroys c", c_end);
    on(B, "destroys b", b_end);

    next("three threads, joined the other way round");
    start(C);
    on(B, "makes b", b_unowned);
    on(C, "makes c, owned", c_owned);
    on(B, "makes b2, hidden and owned by own", b_hidden);
    on(B, "destroys b2", b_end_second);

    next("A attaches to B and then to C");
    start(C);
    on(B, "makes b", b_unowned);
    on(C, "makes c", c_unowned);
    on(A, "attaches to B", a_attach);
    on(A, "attaches to C", a_attach_c);
    on(A, "detaches from B", a_detach);
    on(A, "detaches from C", a_detach_c);

    /* Which active window a joined queue keeps: the newer thread's or the
     * one activated last. */
    next("A's own2 is activated after b, B attaches to A");
    on(B, "makes b", b_unowned);
    on(A, "makes own2", a_own2);
    on(B, "attaches", b_attach);
    on(B, "detaches", b_detach);
    on(A, "destroys own2", a_end_own2);

    next("A's own2 is activated after b, A attaches to B");
    on(B, "makes b", b_unowned);
    on(A, "makes own2", a_own2);
    on(A, "attaches", a_attach);
    on(A, "detaches", a_detach);
    on(A, "destroys own2", a_end_own2);

    next("C, the newer thread, makes c, then B makes b, and B attaches to C");
    start(C);
    on(C, "makes c", c_unowned);
    on(B, "makes b", b_unowned);
    on(B, "attaches to C", b_attach_c);
    on(B, "detaches from C", b_detach_c);

    next("the same, and C attaches to B");
    start(C);
    on(C, "makes c", c_unowned);
    on(B, "makes b", b_unowned);
    on(C, "attaches to B", c_attach_b);
    on(C, "detaches from B", c_detach_b);

    next("ShowCursor's count, the threads joined by B's window");
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(B, "makes b2, hidden and owned", b_hidden);
    on(B, "ShowCursor(FALSE)", hide_cursor);
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(B, "destroys b2", b_end_second);
    on(B, "ShowCursor(FALSE)", hide_cursor);
    on(A, "ShowCursor(TRUE)", show_cursor);
    on(A, "ShowCursor(TRUE)", show_cursor);
    on(A, "ShowCursor(TRUE)", show_cursor);

    next("ShowCursor's count, A attached to B");
    on(A, "ShowCursor(TRUE)", show_cursor);
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(A, "attaches", a_attach);
    on(B, "ShowCursor(FALSE)", hide_cursor);
    on(A, "ShowCursor(FALSE)", hide_cursor);
    on(A, "detaches", a_detach);
    on(B, "ShowCursor(TRUE)", show_cursor);
    on(A, "ShowCursor(TRUE)", show_cursor);

    next("A sleeps while B makes an owned window");
    asleep("makes b, owned", b_owned);

    next("A sleeps while B makes a hidden owned window and shows it");
    asleep("makes b2, hidden and owned", b_hidden);
    asleep("shows b2", b_show);

    next("A sleeps while B shows a message box that own owns");
    asleep("MessageBox", b_box);

    next("A sleeps while B, which has b, makes a hidden owned window");
    on(B, "makes b", b_unowned);
    asleep("makes b2, hidden and owned", b_hidden);
    put("done");
}

static DWORD WINAPI controller(void *unused)
{
    HWND welcome;
    Sleep(3000);
    /* Windows 98's Welcome window would take the activation. */
    welcome = FindWindowA("WL98CLASS", 0);
    if (welcome)
        PostMessageA(welcome, WM_CLOSE, 0, 0);
    Sleep(1000);
    run();
    ExitProcess(0);
    return 0;
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR cmd, int show)
{
    WNDCLASSA c = {0};
    DWORD id;
    InitializeCriticalSection(&busy);
    done_event = CreateEventA(0, FALSE, FALSE, 0);
    never = CreateEventA(0, FALSE, FALSE, 0);
    DeleteFileA("C:\\PRB\\JOINS.TXT");
    c.lpfnWndProc = proc;
    c.hInstance = i;
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszClassName = "probe";
    RegisterClassA(&c);
    own = make(WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 0);
    SetForegroundWindow(own);
    tid[A] = GetCurrentThreadId();
    thread[A] = GetCurrentThread();
    CreateThread(0, 0, controller, 0, 0, &id);
    return worker(0);
}
