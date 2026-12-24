/* Whether an activation in one thread waits for the messages it sends to
 * a window of another thread. See README.md. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

static char events[8000];
static CRITICAL_SECTION busy;
static HWND owner;
static volatile int slow;
static volatile BOOL steal;
static DWORD thread_a;
static HANDLE sleeping;

static void put(const char *form, ...)
{
    char line[8400];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA("C:\\PRB\\ACT.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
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

static const char *name(UINT msg)
{
    switch (msg) {
    case WM_NCACTIVATE: return "NCACTIVATE";
    case WM_ACTIVATE: return "ACTIVATE";
    case WM_ACTIVATEAPP: return "ACTIVATEAPP";
    case WM_SETFOCUS: return "SETFOCUS";
    case WM_KILLFOCUS: return "KILLFOCUS";
    case WM_ENABLE: return "ENABLE";
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    const char *n = name(msg);
    LRESULT r;
    if (!n)
        return DefWindowProcA(w, msg, wp, lp);
    note(" %s:%s(%u)%s", w == owner ? "own" : "dlg", n, LOWORD(wp),
         InSendMessage() ? "sent" : "");
    if (slow && w == owner) {
        Sleep(100);
        note("/end");
    }
    if (steal && w == owner && msg == WM_ACTIVATE && LOWORD(wp))
        note(" front%d", SetForegroundWindow(w));
    r = DefWindowProcA(w, msg, wp, lp);
    return r;
}

static void pump(DWORD ms)
{
    MSG m;
    DWORD t = GetTickCount();
    while (GetTickCount() - t < ms) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        MsgWaitForMultipleObjects(0, 0, FALSE, 10, QS_ALLINPUT);
    }
}

static void line(const char *what)
{
    pump(700);
    put("%s:%s", what, events);
    events[0] = 0;
}

static HWND make(HWND of, const char *title)
{
    return CreateWindowExA(0, "probe", title, WS_POPUP | WS_CAPTION | WS_VISIBLE,
                           120, 120, 200, 100, of, 0, GetModuleHandleA(0), 0);
}

/* A child window of the other thread's window, and its focus. */
static void children(void)
{
    HWND w, was;
    int k;
    for (k = 0; k < 2; k++) {
        put("== %s", k ? "moved into the other thread's window with SetParent"
                       : "a child of the other thread's window");
        slow = steal = 0;
        SetForegroundWindow(owner);
        line("SetForegroundWindow of the other");
        slow = 1;
        note(" |create");
        w = CreateWindowExA(0, "probe", "child", (k ? WS_POPUP : WS_CHILD) | WS_VISIBLE,
                            5, 5, 50, 50, k ? 0 : owner, 0, GetModuleHandleA(0), 0);
        note(" |made, focus is the other's: %d", GetFocus() == owner);
        line("CreateWindowEx");
        if (k) {
            note(" |call");
            SetParent(w, owner);
            note(" |ret, focus is the other's: %d", GetFocus() == owner);
            line("SetParent");
        }
        note(" |call");
        was = SetFocus(w);
        note(" |ret%d", was == owner);
        line("SetFocus of the child");
        note(" |call");
        was = SetFocus(owner);
        note(" |ret%d", was == w);
        line("SetFocus of the other");
        SetFocus(w);
        line("SetFocus of the child");
        note(" |call");
        DestroyWindow(w);
        note(" |ret, focus is the other's: %d", GetFocus() == owner);
        line("DestroyWindow");
        slow = 0;
    }
}

/* The first thread sleeps for 1.5 s while the second activates its window:
 * k 0, the second thread's window is owned by it, 1, it isn't, and the
 * threads are joined by AttachThreadInput, 2, neither. */
static void sleeper(void)
{
    static const char *const names[] = {"owned", "AttachThreadInput", "neither"};
    HWND w;
    DWORD t;
    int k;
    for (k = 0; k < 3; k++) {
        put("== the other thread sleeps: %s", names[k]);
        w = make(k ? 0 : owner, "second");
        line("CreateWindowEx");
        if (k == 1) {
            note(" |attach%d", AttachThreadInput(GetCurrentThreadId(), thread_a, TRUE));
            line("AttachThreadInput");
            note(" |call");
            SetActiveWindow(owner);
            note(" |ret");
            line("SetActiveWindow of the other");
            note(" |call");
            SetActiveWindow(w);
            note(" |ret");
            line("SetActiveWindow of its own");
        }
        PostThreadMessageA(thread_a, WM_APP, 0, 0);
        WaitForSingleObject(sleeping, 1000);
        t = GetTickCount();
        note(" |call");
        SetForegroundWindow(owner);
        note(" |ret %s", GetTickCount() - t > 700 ? "late" : "at once");
        pump(2000);
        line("SetForegroundWindow of the other");
        SetForegroundWindow(w);
        line("SetForegroundWindow of its own");
        PostThreadMessageA(thread_a, WM_APP, 0, 0);
        WaitForSingleObject(sleeping, 1000);
        t = GetTickCount();
        note(" |call");
        SetFocus(owner);
        note(" |ret %s", GetTickCount() - t > 700 ? "late" : "at once");
        pump(2000);
        line("SetFocus of the other");
        if (k == 1)
            AttachThreadInput(GetCurrentThreadId(), thread_a, FALSE);
        DestroyWindow(w);
        line("DestroyWindow");
    }
}

/* The second thread: the windows that the first one's owns, or not. */
static DWORD WINAPI second(void *p)
{
    int i, k;
    HWND w, was;
    pump(500);
    for (k = 0; k < 2; k++) {
        put("== %s", k ? "no owner" : "owned by the other thread's window");
        for (i = 0; i < 3; i++) {
            slow = i == 1;
            steal = i == 2;
            put("- %s", i == 0 ? "quick" : i == 1 ? "slow" : "takes the front");
            note(" |create");
            w = make(k ? 0 : owner, "second");
            note(" |made");
            line("CreateWindowEx, visible");
            note(" |call");
            was = SetActiveWindow(owner);
            note(" |ret%d", was == w);
            line("SetActiveWindow of the other");
            note(" |call");
            was = SetActiveWindow(w);
            note(" |ret%d", was == owner);
            line("SetActiveWindow of its own");
            note(" |call");
            EnableWindow(owner, FALSE);
            note(" |disabled");
            EnableWindow(owner, TRUE);
            note(" |enabled");
            line("EnableWindow");
            note(" |call");
            SetForegroundWindow(owner);
            note(" |ret");
            line("SetForegroundWindow of the other");
            note(" |call");
            SetForegroundWindow(w);
            note(" |ret");
            line("SetForegroundWindow of its own");
            note(" |call");
            DestroyWindow(w);
            note(" |ret");
            line("DestroyWindow");
            /* One goes, the next comes. */
            w = make(k ? 0 : owner, "second");
            line("CreateWindowEx");
            note(" |call");
            DestroyWindow(w);
            note(" |gone");
            w = make(k ? 0 : owner, "third");
            note(" |made");
            line("DestroyWindow and CreateWindowEx");
            DestroyWindow(w);
            line("DestroyWindow");
        }
        slow = steal = 0;
        /* The first thread doesn't look for messages for 1.5 s. */
        w = make(k ? 0 : owner, "second");
        line("CreateWindowEx");
        PostThreadMessageA(thread_a, WM_APP, 0, 0);
        WaitForSingleObject(sleeping, 1000);
        note(" |call");
        DestroyWindow(w);
        note(" |ret");
        pump(2000);
        line("DestroyWindow, the other thread sleeps");
    }
    children();
    sleeper();
    put("done");
    PostThreadMessageA(thread_a, WM_QUIT, 0, 0);
    return 0;
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR cmd, int show)
{
    WNDCLASSA c = {0};
    MSG m;
    DWORD id;
    InitializeCriticalSection(&busy);
    sleeping = CreateEventA(0, FALSE, FALSE, 0);
    thread_a = GetCurrentThreadId();
    DeleteFileA("C:\\PRB\\ACT.TXT");
    c.lpfnWndProc = proc;
    c.hInstance = i;
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszClassName = "probe";
    RegisterClassA(&c);
    owner = CreateWindowExA(0, "probe", "first", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                            40, 40, 300, 200, 0, 0, i, 0);
    SetForegroundWindow(owner);
    CreateThread(0, 0, second, 0, 0, &id);
    while (GetMessageA(&m, 0, 0, 0) > 0) {
        if (m.message == WM_APP) {
            note(" own:sleeps");
            SetEvent(sleeping);
            Sleep(1500);
            note(" own:awake");
            continue;
        }
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
    return 0;
}
