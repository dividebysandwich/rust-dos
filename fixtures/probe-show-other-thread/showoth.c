/* SHOWOTH.EXE: ShowWindow on a window of another process, of another
   thread and of the calling thread. The messages the window gets, and what
   has the activation and the focus afterwards. Writes C:\SHOWOTH.TXT.
   README.md says how to build and run it. */
#include <windows.h>

#define TEXTMAX 400000

typedef struct {
    LONG used;
    LONG flags; /* the case's */
    HWND main, win, kid, two, third, spare;
    char text[TEXTMAX];
} SHARED;

enum { C_MAKE = WM_APP + 1, C_SHOW, C_BACK, C_STATE, C_DROP, C_BUSY, C_QUIT };
/* KID: a child has the focus. PLAIN: the window's style is WS_VISIBLE
   alone. BACK: the main window is in front before the call. FRONT:
   SetForegroundWindow of the window comes right before it.
   EATS: the window returns 0 for WM_ACTIVATE. TOKID: it gives its child
   the focus then, and returns 0. TWO: its thread has a second window,
   which was active before it. THIRD: a window of a third thread was. LEAVE:
   the second window is in front before the call. LATER: the caller, and not
   the window's thread, makes the first ShowWindow. DISABLED: the window is,
   from right before the call on. CAPTURE: it has the mouse's capture.
   ALONE: the main window is hidden. ASYNC: ShowWindowAsync. BUSY: the
   window's thread sleeps for 1 s from right before the call on. SPARE: the
   caller has a second window, which was active after the main one but is
   below it. BEHIND: minimized first and restored behind the main window with
   SW_SHOWNOACTIVATE, before the state is looked at. TIED: the caller's input
   queue is attached to the window's thread's. TOFRONT: no ShowWindow, but
   SetForegroundWindow. OTHERWAY: the window's thread, in front, shows the
   caller's main window, which was minimized. */
enum {
    KID = 1, PLAIN = 2, BACK = 4, FRONT = 8, EATS = 16, TOKID = 32, TWO = 64, THIRD = 128,
    LEAVE = 256, LATER = 512, DISABLED = 1024, CAPTURE = 2048, ALONE = 4096, ASYNC = 8192,
    BUSY = 16384, SPARE = 1 << 15, BEHIND = 1 << 16, TIED = 1 << 17, TOFRONT = 1 << 18,
    OTHERWAY = 1 << 19
};

typedef struct {
    const char *what;
    int first; /* the window's own ShowWindow before, or -1 */
    int cmd;   /* the ShowWindow looked at, or -1 for SetWindowPos */
    int flags;
} CASE;

static const CASE cases[] = {
    {"minimized, brought to the front, SW_SHOWNORMAL", SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, BACK | FRONT},
    {"the same, only WS_VISIBLE", SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, BACK | FRONT | PLAIN},
    {"the same, its child had the focus", SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, BACK | FRONT | KID},
    {"minimized, brought to the front, SW_RESTORE", SW_SHOWMINNOACTIVE, SW_RESTORE, BACK | FRONT},
    {"minimized, brought to the front, SW_SHOWNOACTIVATE", SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, BACK | FRONT},
    {"minimized, brought to the front, SW_SHOWMAXIMIZED", SW_SHOWMINNOACTIVE, SW_SHOWMAXIMIZED, BACK | FRONT},
    {"minimized, behind, SW_SHOWNORMAL", SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, BACK},
    {"minimized, behind, SW_RESTORE", SW_SHOWMINNOACTIVE, SW_RESTORE, BACK},
    {"minimized, behind, SW_SHOWNOACTIVATE", SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, BACK},
    {"minimized, behind, SW_SHOWMAXIMIZED", SW_SHOWMINNOACTIVE, SW_SHOWMAXIMIZED, BACK},
    {"minimized and still active, SW_RESTORE", SW_SHOWMINNOACTIVE, SW_RESTORE, 0},
    {"in front, SW_MINIMIZE", -1, SW_MINIMIZE, 0},
    {"in front, its child has the focus, SW_MINIMIZE", -1, SW_MINIMIZE, KID},
    {"in front, SW_SHOWMINIMIZED", -1, SW_SHOWMINIMIZED, 0},
    {"in front, SW_SHOWMINNOACTIVE", -1, SW_SHOWMINNOACTIVE, 0},
    {"in front, its child has the focus, SW_SHOWMINNOACTIVE", -1, SW_SHOWMINNOACTIVE, KID},
    {"in front, SW_HIDE", -1, SW_HIDE, 0},
    {"in front, its child has the focus, SW_HIDE", -1, SW_HIDE, KID},
    {"behind, SW_MINIMIZE", -1, SW_MINIMIZE, BACK},
    {"behind, SW_HIDE", -1, SW_HIDE, BACK},
    {"minimized, brought to the front, SetWindowPos of 500x400", SW_SHOWMINNOACTIVE, -1, BACK | FRONT},
    {"minimized, behind, SetWindowPos of 500x400", SW_SHOWMINNOACTIVE, -1, BACK},
    {"hidden, SW_SHOW", SW_HIDE, SW_SHOW, BACK},
    {"hidden, SW_SHOWNORMAL", SW_HIDE, SW_SHOWNORMAL, BACK},
    {"minimized, brought to the front, SW_SHOWNORMAL, WM_ACTIVATE eaten", SW_SHOWMINNOACTIVE,
     SW_SHOWNORMAL, BACK | FRONT | EATS},
    {"minimized, behind, SW_SHOWNORMAL, WM_ACTIVATE eaten", SW_SHOWMINNOACTIVE,
     SW_SHOWNORMAL, BACK | EATS},
    {"minimized, behind, SW_SHOWNOACTIVATE, WM_ACTIVATE eaten", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, BACK | EATS},
    {"minimized and still active, SW_RESTORE, WM_ACTIVATE eaten", SW_SHOWMINNOACTIVE,
     SW_RESTORE, EATS},
    {"minimized, brought to the front, SW_SHOWNORMAL, focus to the child", SW_SHOWMINNOACTIVE,
     SW_SHOWNORMAL, BACK | FRONT | KID | TOKID},
    {"minimized, behind, SW_SHOWNOACTIVATE, focus to the child", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, BACK | KID | TOKID},
    {"minimized and still active, SW_RESTORE, focus to the child", SW_SHOWMINNOACTIVE,
     SW_RESTORE, KID | TOKID},
    {"minimized, its thread's second window in front, SW_SHOWNOACTIVATE", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, TWO | LEAVE},
    {"minimized, its thread's second window in front, SW_RESTORE", SW_SHOWMINNOACTIVE,
     SW_RESTORE, TWO | LEAVE},
    {"minimized by the caller with SW_SHOWMINNOACTIVE, SW_RESTORE", SW_SHOWMINNOACTIVE,
     SW_RESTORE, KID | LATER},
    {"minimized by the caller with SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE", SW_SHOWMINIMIZED,
     SW_SHOWNOACTIVATE, KID | LATER},
    {"minimized, behind, disabled, SW_SHOWNOACTIVATE", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, BACK | DISABLED},
    {"minimized and still active, disabled, SW_RESTORE", SW_SHOWMINNOACTIVE, SW_RESTORE, DISABLED},
    {"in front, its thread's second window active before, SW_MINIMIZE", -1, SW_MINIMIZE, TWO},
    {"in front, a third thread's window active before, SW_MINIMIZE", -1, SW_MINIMIZE, THIRD},
    {"in front, no other window, SW_MINIMIZE", -1, SW_MINIMIZE, ALONE},
    {"in front, with the capture, SW_MINIMIZE", -1, SW_MINIMIZE, CAPTURE},
    {"in front, with the capture, SW_HIDE", -1, SW_HIDE, CAPTURE},
    {"in front, ShowWindowAsync(SW_HIDE)", -1, SW_HIDE, ASYNC},
    {"in front, with the capture, ShowWindowAsync(SW_HIDE)", -1, SW_HIDE, ASYNC | CAPTURE},
    {"in front, its child has the focus, ShowWindowAsync(SW_SHOWMINNOACTIVE)", -1,
     SW_SHOWMINNOACTIVE, ASYNC | KID},
    {"in front, ShowWindowAsync(SW_MINIMIZE)", -1, SW_MINIMIZE, ASYNC},
    {"minimized, brought to the front, ShowWindowAsync(SW_SHOWNORMAL)", SW_SHOWMINNOACTIVE,
     SW_SHOWNORMAL, ASYNC | BACK | FRONT},
    {"minimized, behind, ShowWindowAsync(SW_SHOWNOACTIVATE)", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, ASYNC | BACK},
    {"hidden, ShowWindowAsync(SW_SHOW)", SW_HIDE, SW_SHOW, ASYNC | BACK},
    {"in front, its thread asleep, ShowWindowAsync(SW_HIDE)", -1, SW_HIDE, ASYNC | BUSY},
    {"hidden, its thread asleep, ShowWindowAsync(SW_SHOW)", SW_HIDE, SW_SHOW, ASYNC | BUSY | BACK},
    {"in front, two windows of the caller, SW_MINIMIZE", -1, SW_MINIMIZE, SPARE},
    {"in front, only its thread's second window left, SW_MINIMIZE", -1, SW_MINIMIZE, TWO | ALONE},
    {"in front, only a third thread's window left, SW_MINIMIZE", -1, SW_MINIMIZE, THIRD | ALONE},
    {"active behind, SW_MINIMIZE", -1, SW_MINIMIZE, BEHIND},
    {"active behind, SW_HIDE", -1, SW_HIDE, BEHIND},
    {"active behind, SetForegroundWindow", -1, SW_SHOW, BEHIND | TOFRONT},
    {"queues attached, minimized, behind, SW_SHOWNORMAL", SW_SHOWMINNOACTIVE,
     SW_SHOWNORMAL, BACK | TIED},
    {"queues attached, minimized, behind, SW_SHOWNOACTIVATE", SW_SHOWMINNOACTIVE,
     SW_SHOWNOACTIVATE, BACK | TIED},
    {"queues attached, in front, SW_MINIMIZE", -1, SW_MINIMIZE, TIED},
    {"queues attached, in front, SW_HIDE", -1, SW_HIDE, TIED},
    {"in front, it shows the minimized main window, SW_RESTORE", -1, SW_RESTORE, OTHERWAY},
    {"in front, it shows the minimized main window, ShowWindowAsync(SW_RESTORE)", -1, SW_RESTORE,
     OTHERWAY | ASYNC},
};

static SHARED *shared;
static HINSTANCE instance;
static HANDLE done;
static DWORD worker;
static WNDPROC edit;
static volatile LONG *logging;

static void put(const char *fmt, ...)
{
    char line[400];
    va_list ap;
    int n;
    if (!*logging) return;
    va_start(ap, fmt);
    n = wvsprintf(line, fmt, ap);
    va_end(ap);
    if (shared->used + n < TEXTMAX) {
        CopyMemory(shared->text + shared->used, line, n);
        shared->used += n;
    }
}

/* The window's name here, or its class. */
static const char *name(HWND h)
{
    static char other[64];
    if (!h) return "none";
    if (h == shared->main) return "main";
    if (h == shared->win) return "win";
    if (h == shared->kid) return "kid";
    if (h == shared->two) return "two";
    if (h == shared->third) return "third";
    if (h == shared->spare) return "spare";
    if (GetClassName(h, other, sizeof(other))) return other;
    return "other";
}

/* A message, with ! where another thread's call sent it. */
static void note(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *sent = InSendMessage() ? "!" : "";
    const char *who = name(h);
    switch (m) {
    case WM_SETFOCUS: put(" %s%s:SETFOCUS(%s)", sent, who, name((HWND)w)); break;
    case WM_KILLFOCUS: put(" %s%s:KILLFOCUS(%s)", sent, who, name((HWND)w)); break;
    case WM_ACTIVATE:
        put(" %s%s:ACTIVATE(%d,%d,%s)", sent, who, LOWORD(w), HIWORD(w) != 0, name((HWND)l));
        break;
    case WM_ACTIVATEAPP: put(" %s%s:ACTIVATEAPP(%d)", sent, who, (int)w); break;
    case WM_NCACTIVATE: put(" %s%s:NCACTIVATE(%d)", sent, who, LOWORD(w)); break;
    case WM_CANCELMODE: put(" %s%s:CANCELMODE", sent, who); break;
    case WM_CAPTURECHANGED: put(" %s%s:CAPTURECHANGED(%s)", sent, who, name((HWND)l)); break;
    case WM_QUERYOPEN: put(" %s%s:QUERYOPEN", sent, who); break;
    case WM_SHOWWINDOW: put(" %s%s:SHOWWINDOW(%d,%d)", sent, who, (int)w, (int)l); break;
    case WM_SIZE: put(" %s%s:SIZE(%d)", sent, who, (int)w); break;
    case WM_WINDOWPOSCHANGING:
        put(" %s%s:CHANGING(%04x)", sent, who, ((WINDOWPOS *)l)->flags);
        break;
    case WM_WINDOWPOSCHANGED:
        put(" %s%s:CHANGED(%04x)", sent, who, ((WINDOWPOS *)l)->flags);
        break;
    }
}

static LRESULT CALLBACK kidproc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_SETFOCUS || m == WM_KILLFOCUS) note(h, m, w, l);
    return CallWindowProc(edit, h, m, w, l);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (h == shared->win || h == shared->main || h == shared->two || h == shared->third ||
        h == shared->spare)
        note(h, m, w, l);
    if (m == WM_ACTIVATE && h == shared->win && (shared->flags & (EATS | TOKID))) {
        if (LOWORD(w) && (shared->flags & TOKID)) SetFocus(shared->kid);
        return 0;
    }
    return DefWindowProc(h, m, w, l);
}

/* Looks for messages until `until` is signaled, or for `ms`. */
static BOOL pump(DWORD ms, HANDLE until)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
        if (until && WaitForSingleObject(until, 0) == WAIT_OBJECT_0) return TRUE;
        Sleep(10);
    } while ((LONG)(end - GetTickCount()) > 0);
    return FALSE;
}

static void show(int cmd)
{
    BOOL was;
    HWND h = shared->flags & OTHERWAY ? shared->main : shared->win;
    if (shared->flags & TOFRONT) {
        put("\r\n   |SetForegroundWindow");
        was = SetForegroundWindow(shared->win);
        put(" |returns %d", was != 0);
        return;
    }
    if (shared->flags & ASYNC) {
        DWORD start = GetTickCount();
        put("\r\n   |ShowWindowAsync");
        was = ShowWindowAsync(h, cmd);
        put(" |returns %d%s", was != 0, GetTickCount() - start < 500 ? "" : ", late");
        return;
    }
    put(cmd < 0 ? "\r\n   |SetWindowPos" : "\r\n   |ShowWindow");
    if (cmd < 0)
        was = SetWindowPos(shared->win, 0, 20, 30, 500, 400, SWP_NOZORDER | SWP_NOACTIVATE);
    else
        was = ShowWindow(h, cmd);
    put(" |returns %d", was != 0);
}

/* The thread that owns `win`: does what the main thread posts to it. */
static void own(void)
{
    MSG m;
    while (GetMessage(&m, 0, 0, 0) > 0) {
        if (m.hwnd || m.message < C_MAKE || m.message > C_QUIT) {
            DispatchMessage(&m);
            continue;
        }
        switch (m.message) {
        case C_MAKE: {
            HWND h, k = 0;
            if (m.wParam & TWO) {
                shared->two = CreateWindow("ShowOth", "two", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60,
                                           250, 200, 120, 0, 0, instance, 0);
                SetForegroundWindow(shared->two);
            }
            h = CreateWindow("ShowOth", "win", WS_OVERLAPPEDWINDOW, 40, 60, 300, 200, 0, 0,
                                  instance, 0);
            if (m.wParam & KID) {
                k = CreateWindow("EDIT", "", WS_CHILD | WS_VISIBLE, 5, 5, 90, 20, h, (HMENU)1,
                                 instance, 0);
                edit = (WNDPROC)SetWindowLong(k, GWL_WNDPROC, (LONG)kidproc);
            }
            ShowWindow(h, SW_SHOW);
            if (m.wParam & PLAIN) SetWindowLong(h, GWL_STYLE, WS_VISIBLE);
            SetForegroundWindow(h);
            if (k) SetFocus(k);
            shared->kid = k;
            shared->win = h;
            if (m.wParam & CAPTURE) SetCapture(h);
            break;
        }
        case C_SHOW:
            if (m.lParam) show((int)m.wParam);
            else ShowWindow(shared->win, (int)m.wParam);
            break;
        case C_BACK: SetForegroundWindow(m.wParam ? shared->two : shared->main); break;
        case C_BUSY:
            SetEvent(done);
            Sleep(1000);
            continue;
        case C_STATE: {
            WINDOWPLACEMENT p;
            RECT r;
            GetWindowRect(shared->win, &r);
            p.length = sizeof(p);
            GetWindowPlacement(shared->win, &p);
            put("\r\n   its thread: active %s, focus %s, capture %s; iconic %d, zoomed %d, visible %d;"
                " %dx%d",
                name(GetActiveWindow()), name(GetFocus()), name(GetCapture()),
                IsIconic(shared->win) != 0, IsZoomed(shared->win) != 0, IsWindowVisible(shared->win) != 0,
                (int)(r.right - r.left), (int)(r.bottom - r.top));
            r = p.rcNormalPosition;
            put(", normal %d,%d-%d,%d", (int)r.left, (int)r.top, (int)r.right, (int)r.bottom);
            break;
        }
        case C_DROP:
            DestroyWindow(shared->win);
            if (shared->two) DestroyWindow(shared->two);
            shared->win = shared->kid = shared->two = 0;
            break;
        case C_QUIT: SetEvent(done); return;
        }
        SetEvent(done);
    }
}

static void tell(UINT what, WPARAM w, LPARAM l)
{
    PostThreadMessage(worker, what, w, l);
    if (!pump(5000, done)) put("\r\n   (no answer)");
}

static DWORD WINAPI thread(void *unused)
{
    MSG m;
    PeekMessage(&m, 0, 0, 0, PM_NOREMOVE);
    SetEvent(done);
    own();
    return 0;
}

/* The third thread, with a window of its own. */
static DWORD WINAPI other(void *unused)
{
    MSG m;
    shared->third = CreateWindow("ShowOth", "third", WS_OVERLAPPEDWINDOW, 300, 40, 200, 120, 0, 0,
                                 instance, 0);
    SetEvent(done);
    while (GetMessage(&m, 0, 0, 0) > 0) DispatchMessage(&m);
    return 0;
}

static void run(const char *from, int self)
{
    int i;
    for (i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
        const CASE *c = &cases[i];
        shared->flags = c->flags;
        SetForegroundWindow(shared->main);
        pump(200, 0);
        if (c->flags & THIRD) {
            ShowWindow(shared->third, SW_SHOW);
            SetForegroundWindow(shared->third);
            pump(200, 0);
        }
        if (c->flags & SPARE) {
            shared->spare = CreateWindow("ShowOth", "spare", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 400,
                                         280, 200, 120, 0, 0, instance, 0);
            SetForegroundWindow(shared->spare);
            pump(200, 0);
            SetWindowPos(shared->main, HWND_TOP, 0, 0, 0, 0,
                         SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            pump(200, 0);
        }
        tell(C_MAKE, c->flags, 0);
        pump(200, 0);
        if (GetForegroundWindow() != shared->win) SetForegroundWindow(shared->win);
        pump(200, 0);
        if (c->flags & ALONE) ShowWindow(shared->main, SW_HIDE);
        if (c->first >= 0) {
            if ((c->flags & LATER) && !self) ShowWindow(shared->win, c->first);
            else tell(C_SHOW, c->first, 0);
        }
        if (c->flags & BEHIND) {
            tell(C_SHOW, SW_SHOWMINNOACTIVE, 0);
            tell(C_BACK, 0, 0);
            pump(200, 0);
            tell(C_SHOW, SW_SHOWNOACTIVATE, 0);
        }
        if (c->flags & (BACK | LEAVE)) tell(C_BACK, c->flags & LEAVE, 0);
        if (c->flags & TIED) AttachThreadInput(GetCurrentThreadId(), worker, TRUE);
        if (c->flags & OTHERWAY) ShowWindow(shared->main, SW_SHOWMINNOACTIVE);
        pump(300, 0);
        *logging = 1;
        put("%s %d: %s", from, i + 1, c->what);
        put("\r\n   before: front %s", name(GetForegroundWindow()));
        tell(C_STATE, 0, 0);
        if (c->flags & FRONT) {
            BOOL ok;
            put("\r\n   |SetForegroundWindow");
            ok = SetForegroundWindow(shared->win);
            put(" |returns %d", ok != 0);
        }
        if (c->flags & DISABLED) EnableWindow(shared->win, FALSE);
        if ((c->flags & BUSY) && !self) tell(C_BUSY, 0, 0);
        if (self || c->flags & OTHERWAY) tell(C_SHOW, c->cmd, 1);
        else show(c->cmd);
        if (c->flags & BUSY) {
            put("\r\n   in its sleep: visible %d;", IsWindowVisible(shared->win) != 0);
            pump(1000, 0);
        }
        pump(500, 0);
        put("\r\n   after: front %s", name(GetForegroundWindow()));
        tell(C_STATE, 0, 0);
        put("\r\n");
        *logging = 0;
        tell(C_DROP, 0, 0);
        if (c->flags & TIED) AttachThreadInput(GetCurrentThreadId(), worker, FALSE);
        if (c->flags & THIRD) ShowWindow(shared->third, SW_HIDE);
        if (c->flags & SPARE) {
            DestroyWindow(shared->spare);
            shared->spare = 0;
        }
        if (c->flags & ALONE) ShowWindow(shared->main, SW_SHOW);
        if (c->flags & OTHERWAY) ShowWindow(shared->main, SW_RESTORE);
        pump(200, 0);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int cmd)
{
    WNDCLASS wc;
    HANDLE map, flag, file;
    DWORD id;
    MSG m;
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    char exe[MAX_PATH + 8];
    int child = line[0] == 'c';
    instance = inst;
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "ShowOth";
    RegisterClass(&wc);
    map = CreateFileMapping(INVALID_HANDLE_VALUE, 0, PAGE_READWRITE, 0, sizeof(SHARED), "SHOWOTHMAP");
    shared = (SHARED *)MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, 0);
    flag = CreateFileMapping(INVALID_HANDLE_VALUE, 0, PAGE_READWRITE, 0, 4, "SHOWOTHFLAG");
    logging = (volatile LONG *)MapViewOfFile(flag, FILE_MAP_ALL_ACCESS, 0, 0, 0);
    done = CreateEvent(0, FALSE, FALSE, "SHOWOTHDONE");
    if (child) {
        PeekMessage(&m, 0, 0, 0, PM_NOREMOVE);
        SetEvent(done);
        own();
        return 0;
    }
    shared->main = CreateWindow("ShowOth", "main", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 380, 300, 250,
                                150, 0, 0, inst, 0);
    SetForegroundWindow(shared->main);
    pump(1000, 0);
    CreateThread(0, 0, other, 0, 0, &id);
    pump(10000, done);
    exe[0] = '"';
    GetModuleFileName(0, exe + 1, MAX_PATH);
    lstrcat(exe, "\" c");
    ZeroMemory(&si, sizeof(si));
    si.cb = sizeof(si);
    if (CreateProcess(0, exe, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        worker = pi.dwThreadId;
        pump(10000, done);
        run("process", 0);
        tell(C_QUIT, 0, 0);
    }
    CreateThread(0, 0, thread, 0, 0, &worker);
    pump(10000, done);
    run("thread", 0);
    run("own", 1);
    tell(C_QUIT, 0, 0);
    file = CreateFile("C:\\SHOWOTH.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(file, shared->text, shared->used, &id, 0);
    WriteFile(file, "done\r\n", 6, &id, 0);
    CloseHandle(file);
    return 0;
}
