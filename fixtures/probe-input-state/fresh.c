#include <windows.h>
#include <stdio.h>

/* Which change bits does one look at the queue leave new for
 * MsgWaitForMultipleObjects without MWMO_INPUTAVAILABLE? Each case
 * queues work, makes one PeekMessage or GetMessage call, and then waits
 * with a zero timeout for each class alone. `new` has the classes whose
 * wait returned the input index; `status` is GetQueueStatus after the
 * waits. A is under the cursor and has the focus; B is beside it. */

#define POST_A 0x001
#define POST_B 0x002
#define TIMER_A 0x004
#define TIMER_B 0x008
#define PAINT_A 0x010
#define KEY 0x020
#define MOVE_A 0x040
#define BUTTON 0x080
#define KEY_B 0x100

#define NO_PEEK 0xffff

#define WORK_POST 1
#define WORK_REJECT 2

static HWND a, b, front, back;
static FILE *out;
static int moves, sent_seen, hit_work, worked;
static int hook_mode, send_work;
static LRESULT back_hit = HTCLIENT, b_hit = HTCLIENT;
static HANDLE send_ready;

static void work(void)
{
    if (worked)
        return;
    worked = 1;
    PostMessage(b, WM_APP, 0, 0);
    InvalidateRect(b, NULL, FALSE);
    SetTimer(b, 2, 150, NULL);
    Sleep(220);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        BeginPaint(hwnd, &ps);
        EndPaint(hwnd, &ps);
        return 0;
    }
    if (msg == WM_NCHITTEST) {
        if (hit_work && hwnd == a)
            work();
        return hwnd == back ? back_hit : hwnd == b ? b_hit : HTCLIENT;
    }
    if (msg == WM_APP + 1) {
        if (send_work)
            work();
        sent_seen++;
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static LRESULT CALLBACK hook(int code, WPARAM wp, LPARAM lp)
{
    if (code < 0)
        return CallNextHookEx(NULL, code, wp, lp);
    if (hook_mode & WORK_POST)
        work();
    return (hook_mode & WORK_REJECT) ? 1 : 0;
}

static void release(void)
{
    if (GetAsyncKeyState('A') & 0x8000)
        keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    if (GetAsyncKeyState(VK_RBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
}

static void drain(void)
{
    MSG m;
    release();
    KillTimer(a, 1);
    KillTimer(b, 1);
    KillTimer(b, 2);
    Sleep(GetDoubleClickTime() + 80);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
    worked = 0;
    sent_seen = 0;
}

static void queue(unsigned what)
{
    RECT half = { 0, 0, 100, 100 };
    drain();
    if (what & MOVE_A) {
        mouse_event(MOUSEEVENTF_MOVE, (moves++ & 1) ? -5 : 5, 0, 0, 0);
        Sleep(80);
    }
    if (what & KEY_B)
        SetFocus(b);
    if (what & (KEY | KEY_B)) {
        keybd_event('A', 30, 0, 0);
        Sleep(80);
    }
    if (what & BUTTON) {
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        Sleep(80);
    }
    if (what & PAINT_A)
        InvalidateRect(a, &half, FALSE);
    if (what & POST_A)
        PostMessage(a, WM_APP, 0, 0);
    if (what & POST_B)
        PostMessage(b, WM_APP, 0, 0);
    if (what & (TIMER_A | TIMER_B)) {
        if (what & TIMER_A)
            SetTimer(a, 1, 300, NULL);
        if (what & TIMER_B)
            SetTimer(b, 1, 300, NULL);
        Sleep(400);
    }
}

static char who(HWND hwnd)
{
    return hwnd == a ? 'A' : hwnd == b ? 'B' : hwnd == front ? 'F' :
        hwnd == back ? 'K' : hwnd == NULL ? '0' : '?';
}

static void report(const char *label, BOOL found, const MSG *m)
{
    static const UINT classes[] = { QS_KEY, QS_MOUSEMOVE, QS_MOUSEBUTTON,
        QS_POSTMESSAGE, QS_TIMER, QS_PAINT, QS_SENDMESSAGE };
    DWORD fresh = 0, status;
    int i;
    for (i = 0; i < sizeof(classes) / sizeof(classes[0]); i++)
        if (MsgWaitForMultipleObjects(0, NULL, FALSE, 0, classes[i]) == WAIT_OBJECT_0)
            fresh |= classes[i];
    status = GetQueueStatus(QS_ALLINPUT);
    fprintf(out, "%s found=%d", label, !!found);
    if (found)
        fprintf(out, " msg=%04x hwnd=%c", m->message, who(m->hwnd));
    fprintf(out, " new=%04lx status=%08lx\n", fresh, status);
}

static void peek_case(const char *label, unsigned what, HWND hwnd, UINT min,
    UINT max, UINT flags)
{
    MSG m;
    BOOL found;
    queue(what);
    found = flags == NO_PEEK ? FALSE : PeekMessage(&m, hwnd, min, max, flags);
    report(label, found, &m);
    if (what & KEY_B)
        SetFocus(a);
}

static void get_case(const char *label, unsigned what, UINT min, UINT max)
{
    MSG m;
    BOOL found;
    queue(what);
    found = GetMessage(&m, NULL, min, max);
    report(label, found, &m);
}

static void hook_case(const char *label, int type, int mode, unsigned what,
    HWND hwnd, UINT min, UINT max)
{
    MSG m;
    BOOL found;
    HHOOK h;
    queue(what);
    hook_mode = mode;
    h = SetWindowsHookEx(type, hook, NULL, GetCurrentThreadId());
    found = PeekMessage(&m, hwnd, min, max, PM_REMOVE);
    UnhookWindowsHookEx(h);
    hook_mode = 0;
    fprintf(out, "hook=%d worked=%d ", h != NULL, worked);
    report(label, found, &m);
}

static void hit_case(const char *label, unsigned what)
{
    MSG m;
    BOOL found;
    queue(what);
    hit_work = 1;
    found = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    hit_work = 0;
    fprintf(out, "worked=%d ", worked);
    report(label, found, &m);
}

static DWORD WINAPI sender(LPVOID unused)
{
    SetEvent(send_ready);
    SendMessage(b, WM_APP + 1, 0, 0);
    return 0;
}

static void sent_case(const char *label, HWND hwnd, UINT min, UINT max,
    UINT flags)
{
    MSG m;
    BOOL found;
    HANDLE thread;
    DWORD id;
    queue(0);
    send_ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, sender, NULL, 0, &id);
    WaitForSingleObject(send_ready, 1000);
    Sleep(100);
    found = PeekMessage(&m, hwnd, min, max, flags);
    fprintf(out, "handled=%d worked=%d ", sent_seen, worked);
    report(label, found, &m);
    WaitForSingleObject(thread, 2000);
    CloseHandle(thread);
    CloseHandle(send_ready);
}

/* A move read and then, without GetQueueStatus between, the next look. */
static void move_case(const char *label, int x, int y, int then)
{
    MSG m;
    BOOL found, second = FALSE;
    queue(0);
    SetCursorPos(x, y);
    Sleep(80);
    found = PeekMessage(&m, NULL, WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE);
    fprintf(out, "read=%d hwnd=%c ", !!found, found ? who(m.hwnd) : '-');
    if (then == 1)
        second = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    else if (then == 2)
        second = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    report(label, second, &m);
}

/* A move read with another filter or left queued, then the wait. */
static void move_read_case(const char *label, int x, int y, UINT min,
    UINT max, UINT flags)
{
    MSG m;
    BOOL found;
    queue(0);
    SetCursorPos(x, y);
    Sleep(80);
    found = PeekMessage(&m, NULL, min, max, flags);
    report(label, found, &m);
}

/* Which reads of a move leave it new: `before` queues a key (1) or a
 * click through the popup at (103, 100) after a move there (2) ahead of
 * the move to B; `after` queues a click on B (1) or a key (2) behind
 * it. */
static void move_order_case(const char *label, int before, int after,
    HWND hwnd, UINT min, UINT max)
{
    MSG m;
    BOOL found;
    queue(0);
    if (before == 1) {
        keybd_event('A', 30, 0, 0);
    } else if (before == 2) {
        SetCursorPos(103, 100);
        Sleep(80);
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    }
    Sleep(80);
    SetCursorPos(450 + 3 * before + after, 100);
    Sleep(80);
    if (after == 1) {
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        Sleep(80);
    } else if (after == 2) {
        keybd_event('A', 30, 0, 0);
        Sleep(80);
    }
    found = PeekMessage(&m, hwnd, min, max, PM_REMOVE);
    report(label, found, &m);
}

static void paint_case(const char *label, int how)
{
    MSG m;
    queue(0);
    InvalidateRect(a, NULL, FALSE);
    if (how == 0) {
        UpdateWindow(a);
    } else {
        GetQueueStatus(QS_PAINT);
        if (how == 1)
            ValidateRect(a, NULL);
        InvalidateRect(a, NULL, FALSE);
    }
    report(label, FALSE, &m);
}

/* B's click with A's move and A's key before it: the key stops Windows
 * from folding A's move into the move to B. */
static void click_b_case(const char *label)
{
    MSG m;
    BOOL found;
    queue(MOVE_A | KEY);
    SetCursorPos(450, 100);
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(80);
    found = PeekMessage(&m, b, 0, 0, PM_REMOVE);
    report(label, found, &m);
    SetCursorPos(150, 150);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS cls;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    ZeroMemory(&cls, sizeof(cls));
    cls.lpfnWndProc = proc;
    cls.hInstance = inst;
    cls.lpszClassName = "Fresh";
    RegisterClass(&cls);
    a = CreateWindow("Fresh", "A", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 300, NULL, NULL, inst, NULL);
    b = CreateWindow("Fresh", "B", WS_VISIBLE | WS_POPUP,
        400, 0, 200, 200, NULL, NULL, inst, NULL);
    SetForegroundWindow(a);
    SetFocus(a);
    SetCursorPos(150, 150);

    /* Work queued from inside a hook or a hit test. */
    hook_case("kbd hook posts, peek all", WH_KEYBOARD, WORK_POST, KEY, NULL,
        0, 0);
    hook_case("kbd hook posts, peek keys", WH_KEYBOARD, WORK_POST, KEY, NULL,
        WM_KEYFIRST, WM_KEYLAST);
    hook_case("kbd hook posts and rejects, peek keys", WH_KEYBOARD,
        WORK_POST | WORK_REJECT, KEY, NULL, WM_KEYFIRST, WM_KEYLAST);
    hook_case("mouse hook posts, peek all", WH_MOUSE, WORK_POST, BUTTON, NULL,
        0, 0);
    hit_case("hit test posts, peek all", BUTTON);

    /* Posted and timer work behind input that a look finds and drops. */
    hook_case("kbd hook rejects, post B timer B, peek A", WH_KEYBOARD,
        WORK_REJECT, KEY | POST_B | TIMER_B, a, 0, 0);
    hook_case("kbd hook rejects, post B timer B, peek keys", WH_KEYBOARD,
        WORK_REJECT, KEY | POST_B | TIMER_B, NULL, WM_KEYFIRST, WM_KEYLAST);
    peek_case("key, post B timer B, peek keys", KEY | POST_B | TIMER_B, NULL,
        WM_KEYFIRST, WM_KEYLAST, PM_REMOVE);

    /* One look for B with A's move queued first. */
    peek_case("move A, post B, peek B once", MOVE_A | POST_B, b, 0, 0, PM_REMOVE);
    peek_case("move A, key B, peek B once", MOVE_A | KEY_B, b, 0, 0, PM_REMOVE);
    click_b_case("move A, key A, click B, peek B once");
    peek_case("move A, no peek", MOVE_A, NULL, 0, 0, NO_PEEK);

    /* Empty looks. */
    peek_case("paint A, peek B noremove", PAINT_A, b, 0, 0, PM_NOREMOVE);
    peek_case("paint A, peek -1", PAINT_A, (HWND)-1, 0, 0, PM_REMOVE);
    peek_case("post A, peek B", POST_A, b, 0, 0, PM_REMOVE);
    peek_case("post A, peek B noremove", POST_A, b, 0, 0, PM_NOREMOVE);
    peek_case("post A, peek -1", POST_A, (HWND)-1, 0, 0, PM_REMOVE);
    peek_case("timer A, peek B", TIMER_A, b, 0, 0, PM_REMOVE);
    peek_case("timer A, peek B noremove", TIMER_A, b, 0, 0, PM_NOREMOVE);
    peek_case("timer A, no peek", TIMER_A, NULL, 0, 0, NO_PEEK);
    peek_case("paint A, peek timers", PAINT_A, NULL, WM_TIMER, WM_TIMER,
        PM_REMOVE);
    peek_case("timer A, peek up to paint", TIMER_A, NULL, 0, WM_PAINT,
        PM_REMOVE);
    peek_case("timer A, peek -1", TIMER_A, (HWND)-1, 0, 0, PM_REMOVE);
    sent_case("sent B, peek B", b, 0, 0, PM_REMOVE);
    sent_case("sent B, peek B noremove", b, 0, 0, PM_NOREMOVE);
    send_work = 1;
    sent_case("sent B posts, peek A", a, 0, 0, PM_REMOVE);
    sent_case("sent B posts, peek keys", NULL, WM_KEYFIRST, WM_KEYLAST,
        PM_REMOVE);
    send_work = 0;

    /* A found message and the due timers. */
    peek_case("timer A behind post A, peek all", TIMER_A | POST_A, NULL, 0, 0,
        PM_REMOVE);
    peek_case("timer A behind post A, peek all noremove", TIMER_A | POST_A,
        NULL, 0, 0, PM_NOREMOVE);
    peek_case("timer A, post B, peek B", TIMER_A | POST_B, b, 0, 0, PM_REMOVE);
    peek_case("timer A behind post A, peek posted", TIMER_A | POST_A, NULL,
        WM_APP, WM_APP, PM_REMOVE);

    /* GetMessage against PeekMessage. */
    get_case("get posted, key queued", POST_A | KEY, WM_APP, WM_APP);
    get_case("get all, timer A behind post A", TIMER_A | POST_A, 0, 0);
    get_case("get keys, post A queued", POST_A | KEY, WM_KEYFIRST, WM_KEYLAST);
    peek_case("peek keys, post A queued", POST_A | KEY, NULL, WM_KEYFIRST,
        WM_KEYLAST, PM_REMOVE);
    peek_case("peek posted, key queued", POST_A | KEY, NULL, WM_APP, WM_APP,
        PM_REMOVE);

    /* Paint's change bit. */
    paint_case("invalidate, update", 0);
    paint_case("invalidate, status, validate, invalidate", 1);
    paint_case("invalidate, status, invalidate", 2);

    /* A move read through a transparent popup or from an opaque window,
     * with the cursor still afterwards. */
    back = CreateWindow("Fresh", "Back", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    front = CreateWindow("STATIC", "Front", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetActiveWindow(back);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    move_case("move through popup, wait", 103, 100, 0);
    move_case("move through popup, empty peek, wait", 105, 100, 1);
    move_case("move through popup, key peek, wait", 103, 100, 2);
    move_case("move over B, wait", 450, 100, 0);
    move_case("move over B, empty peek, wait", 452, 100, 1);
    SetCursorPos(100, 100);
    back_hit = HTCAPTION;
    {
        MSG m;
        BOOL found;
        queue(POST_B | TIMER_B);
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        Sleep(80);
        found = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
        report("client right filter, post B timer B", found, &m);
    }
    back_hit = HTCLIENT;
    move_read_case("move through popup, read all", 103, 100, 0, 0, PM_REMOVE);
    move_read_case("move over B, read all", 450, 100, 0, 0, PM_REMOVE);
    move_read_case("move over B, peek move noremove", 452, 100, WM_MOUSEMOVE,
        WM_MOUSEMOVE, PM_NOREMOVE);
    move_order_case("move over B, peek B once", 0, 0, b, 0, 0);
    move_order_case("key, move over B, read move", 1, 0, NULL, WM_MOUSEMOVE,
        WM_MOUSEMOVE);
    move_order_case("move over B, click B, read move", 0, 1, NULL,
        WM_MOUSEMOVE, WM_MOUSEMOVE);
    move_order_case("move and click K, move over B, peek B once", 2, 0, b, 0,
        0);
    move_order_case("move over B, key, read move", 0, 2, NULL,
        WM_MOUSEMOVE, WM_MOUSEMOVE);
    b_hit = HTCAPTION;
    move_read_case("nc move over B, read all", 460, 100, 0, 0, PM_REMOVE);
    b_hit = HTCLIENT;
    {
        MSG m;
        BOOL found;
        queue(0);
        SetCursorPos(465, 100);
        Sleep(80);
        found = GetMessage(&m, NULL, 0, 0);
        report("move over B, get all", found, &m);
    }
    {
        MSG m;
        BOOL found;
        DWORD before, after;
        queue(0);
        before = GetQueueStatus(QS_ALLINPUT);
        SetCursorPos(470, 100);
        Sleep(80);
        found = GetMessage(&m, NULL, 0, 0);
        after = GetQueueStatus(QS_ALLINPUT);
        fprintf(out, "timer check before=%08lx got=%04x after=%08lx",
            before, found ? m.message : 0, after);
        found = PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
        fprintf(out, " timer=%d", !!found);
        if (found)
            fprintf(out, ":%c/%lu", who(m.hwnd), m.wParam);
        fprintf(out, " last=%08lx\n", GetQueueStatus(QS_ALLINPUT));
    }
    drain();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
