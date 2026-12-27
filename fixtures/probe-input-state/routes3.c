#include <windows.h>
#include <stdio.h>

/* Where a queued key or click goes when it is read: the focus at read
 * time, a window destroyed with the focus, another thread in the
 * foreground, children that pass the hit on, and the button flags of
 * clicks queued before the first read. GetKeyState after dropped input. */

static FILE *out;
static HINSTANCE instance;
static HWND root, a, b, c, front, back, parent, top, under, other, cap,
    foreign;
static HANDLE ready, quit;
static char order[16];
static unsigned hits;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCHITTEST) {
        if (hits < sizeof(order) - 1)
            order[hits] = hwnd == top ? 'T' : hwnd == under ? 'U' :
                hwnd == parent ? 'P' : hwnd == back ? 'K' : '?';
        ++hits;
        return hwnd == top ? HTTRANSPARENT : HTCLIENT;
    }
    if (msg == WM_PAINT) {
        ValidateRect(hwnd, NULL);
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static char who(HWND hwnd)
{
    return hwnd == NULL ? '0' : hwnd == root ? 'R' : hwnd == a ? 'A' :
        hwnd == b ? 'B' : hwnd == c ? 'C' : hwnd == back ? 'K' :
        hwnd == front ? 'F' : hwnd == parent ? 'P' : hwnd == top ? 'T' :
        hwnd == under ? 'U' : hwnd == other ? 'O' : hwnd == cap ? 'Y' :
        hwnd == foreign ? 'G' : '?';
}

static void drain(void)
{
    MSG m;
    if (GetAsyncKeyState('A') & 0x8000)
        keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    if (GetAsyncKeyState(VK_RBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    if (GetAsyncKeyState(VK_LBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    Sleep(GetDoubleClickTime() + 80);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
}

static HWND child(int x)
{
    return CreateWindow("Route3", "Child", WS_VISIBLE | WS_CHILD,
        x, 0, 100, 100, root, NULL, instance, NULL);
}

static void key_read(const char *label)
{
    MSG m;
    BOOL got;
    HWND focus = GetFocus();
    got = PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE);
    fprintf(out, "%s focus=%c got=%d", label, who(focus), !!got);
    if (got)
        fprintf(out, " msg=%04x target=%c", m.message, who(m.hwnd));
    fprintf(out, " state=%04x\n", (unsigned)GetKeyState('A') & 0xffff);
}

/* `how`: 0 moves the focus to B, 1 destroys A with the focus and then
 * gives C the focus, 2 destroys A with the focus, 3 sets no focus. */
static void focus_case(const char *label, int how)
{
    SetFocus(a);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    if (how == 0)
        SetFocus(b);
    if (how == 1 || how == 2) {
        DestroyWindow(a);
        a = NULL;
        fprintf(out, "after destroy focus=%c ", who(GetFocus()));
    }
    if (how == 1)
        SetFocus(c);
    if (how == 3)
        SetFocus(NULL);
    key_read(label);
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    key_read("  then up");
    if (!a)
        a = child(0);
}

static DWORD WINAPI foreground_thread(LPVOID unused)
{
    MSG m;
    other = CreateWindow("Route3", "Other", WS_VISIBLE | WS_POPUP,
        0, 320, 200, 100, NULL, NULL, instance, NULL);
    SetForegroundWindow(other);
    SetEvent(ready);
    for (;;) {
        if (MsgWaitForMultipleObjects(1, &quit, FALSE, 5000, QS_ALLINPUT) !=
            WAIT_OBJECT_0 + 1)
            break;
        while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
    }
    DestroyWindow(other);
    other = NULL;
    return 0;
}

/* A key for A, the focus moved to C, then another thread of the process
 * takes the foreground before A goes (`destroy`) or stays. */
static void background_case(const char *label, int destroy)
{
    HANDLE thread;
    DWORD id;
    SetForegroundWindow(root);
    SetFocus(a);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    SetFocus(c);
    ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    quit = CreateEvent(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, foreground_thread, NULL, 0, &id);
    WaitForSingleObject(ready, 2000);
    Sleep(100);
    fprintf(out, "foreground=%c ", who(GetForegroundWindow()));
    if (destroy) {
        DestroyWindow(a);
        a = NULL;
    }
    key_read(label);
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    key_read("  then up");
    SetEvent(quit);
    WaitForSingleObject(thread, 3000);
    CloseHandle(thread);
    CloseHandle(ready);
    CloseHandle(quit);
    if (!a)
        a = child(0);
    SetForegroundWindow(root);
}

static LRESULT CALLBACK reject(int code, WPARAM wp, LPARAM lp)
{
    if (code < 0)
        return CallNextHookEx(NULL, code, wp, lp);
    return 1;
}

static void state_line(const char *label, int vk, BOOL got)
{
    fprintf(out, "%s got=%d state=%04x async=%04x\n", label, !!got,
        (unsigned)GetKeyState(vk) & 0xffff,
        (unsigned)GetAsyncKeyState(vk) & 0x8000);
}

static void rejected_key(void)
{
    MSG m;
    BOOL got;
    HHOOK h;
    SetFocus(a);
    drain();
    h = SetWindowsHookEx(WH_KEYBOARD, reject, NULL, GetCurrentThreadId());
    keybd_event('A', 30, 0, 0);
    Sleep(80);
    got = PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE);
    state_line("key down rejected", 'A', got);
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    got = PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE);
    state_line("key up rejected", 'A', got);
    UnhookWindowsHookEx(h);
}

static void rejected_click(void)
{
    MSG m;
    BOOL got;
    HHOOK h;
    SetCursorPos(400, 200);
    drain();
    h = SetWindowsHookEx(WH_MOUSE, reject, NULL, GetCurrentThreadId());
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(80);
    got = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
    state_line("button down rejected", VK_RBUTTON, got);
    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(80);
    got = PeekMessage(&m, NULL, WM_RBUTTONUP, WM_RBUTTONUP, PM_REMOVE);
    state_line("button up rejected", VK_RBUTTON, got);
    UnhookWindowsHookEx(h);
}

/* Right down, right up and left down queued before the first read. */
static void buttons_case(const char *label)
{
    MSG m;
    BOOL got;
    int i;
    static const UINT wanted[] = { WM_RBUTTONDOWN, WM_RBUTTONUP, WM_LBUTTONDOWN };
    drain();
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(100);
    fprintf(out, "%s", label);
    for (i = 0; i < 3; i++) {
        got = PeekMessage(&m, NULL, wanted[i], wanted[i], PM_REMOVE);
        fprintf(out, " %d", !!got);
        if (got)
            fprintf(out, ":%04x/%c/%04lx", m.message, who(m.hwnd), m.wParam);
    }
    fputc('\n', out);
    drain();
}

static void hit_case(const char *label)
{
    MSG m;
    BOOL got;
    drain();
    hits = 0;
    ZeroMemory(order, sizeof(order));
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
    fprintf(out, "%s got=%d order=%s", label, !!got, order);
    if (got)
        fprintf(out, " msg=%04x target=%c lp=%08lx", m.message, who(m.hwnd), m.lParam);
    fputc('\n', out);
    drain();
}

static void dropped_click(void)
{
    MSG m;
    BOOL got;
    drain();
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
    state_line("disabled behind popup, down", VK_RBUTTON, got);
    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, WM_RBUTTONUP, WM_RBUTTONUP, PM_REMOVE);
    state_line("disabled behind popup, up", VK_RBUTTON, got);
}

/* A key queued with no focus, peeked with PM_NOREMOVE, then read after B
 * gets the focus. */
static void noremove_focus_case(void)
{
    MSG m;
    BOOL got;
    SetFocus(a);
    drain();
    SetFocus(NULL);
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE);
    fprintf(out, "no focus, peek got=%d", !!got);
    if (got)
        fprintf(out, " msg=%04x target=%c", m.message, who(m.hwnd));
    fputc('\n', out);
    SetFocus(b);
    key_read("  then focus B, read");
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    key_read("  then up");
}

static void print_msg(const char *what, BOOL got, const MSG *m)
{
    fprintf(out, " %s%d", what, !!got);
    if (got)
        fprintf(out, ":%04x/%c/%04lx", m->message, who(m->hwnd), m->wParam);
}

/* Right down, left down and right up queued before the first read.
 * `left` 0 peeks with PM_NOREMOVE, then reads them in turn; 1 peeks for
 * the left down, reads it first, then the rest. */
static void wparam_case(const char *label, int left)
{
    MSG m;
    BOOL got;
    int i;
    UINT filter = left ? WM_LBUTTONDOWN : 0;
    drain();
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(100);
    fprintf(out, "%s", label);
    got = PeekMessage(&m, NULL, filter, filter, PM_NOREMOVE);
    print_msg("peek ", got, &m);
    got = PeekMessage(&m, NULL, filter, filter, PM_REMOVE);
    print_msg("read ", got, &m);
    for (i = 0; i < 3; i++) {
        got = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
        if (!got)
            break;
        print_msg("", got, &m);
    }
    fputc('\n', out);
    drain();
}

/* A right click that no window of the thread takes: peeked with
 * PM_NOREMOVE if `peek`, then `then` runs, then it is read. The status
 * is GetQueueStatus(QS_MOUSEBUTTON) after each look. `then` 1 enables
 * Back; 2 puts a new Back under the popup. */
static void drop_case(const char *label, int peek, int then)
{
    MSG m;
    BOOL got;
    drain();
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(100);
    fprintf(out, "%s", label);
    if (peek) {
        got = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_NOREMOVE);
        print_msg("peek=", got, &m);
        fprintf(out, " status=%08lx", GetQueueStatus(QS_MOUSEBUTTON));
    }
    if (then == 1)
        EnableWindow(back, TRUE);
    if (then == 2) {
        back = CreateWindow("Route3", "Back", WS_VISIBLE | WS_POPUP,
            20, 20, 400, 350, NULL, NULL, instance, NULL);
        SetWindowPos(back, front, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    got = PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
    print_msg("read=", got, &m);
    fprintf(out, " status=%08lx state=%04x async=%04x\n",
        GetQueueStatus(QS_MOUSEBUTTON),
        (unsigned)GetKeyState(VK_RBUTTON) & 0xffff,
        (unsigned)GetAsyncKeyState(VK_RBUTTON) & 0x8000);
    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, WM_RBUTTONUP, WM_RBUTTONUP, PM_REMOVE);
    state_line("  then up", VK_RBUTTON, got);
}

static DWORD WINAPI foreign_thread(LPVOID unused)
{
    foreign = CreateWindow("Route3", "Foreign", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, instance, NULL);
    SetWindowPos(foreign, front, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetEvent(ready);
    WaitForSingleObject(quit, 10000);
    DestroyWindow(foreign);
    foreign = NULL;
    return 0;
}

/* A key down, and an up if `up`, queued for the thread's only window,
 * which then goes; the key state before and right after it goes. */
static void last_window_case(const char *label, int up)
{
    root = CreateWindow("Route3", "Last", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, instance, NULL);
    SetForegroundWindow(root);
    SetFocus(root);
    drain();
    keybd_event('A', 30, 0, 0);
    if (up)
        keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(100);
    fprintf(out, "%s fg=%d before=%04x", label, GetForegroundWindow() == root,
        (unsigned)GetKeyState('A') & 0xffff);
    DestroyWindow(root);
    root = NULL;
    fprintf(out, " after=%04x ", (unsigned)GetKeyState('A') & 0xffff);
    key_read("read");
    key_read("  again");
}

static unsigned key_state(void)
{
    return (unsigned)GetKeyState('A') & 0xffff;
}

/* A key read, its window goes as the thread's last, and the up comes
 * with no window to take it; then a new window takes the foreground. */
static void lost_up_case(void)
{
    MSG m;
    root = CreateWindow("Route3", "Lost", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, instance, NULL);
    SetForegroundWindow(root);
    SetFocus(root);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    key_read("lost up, down read");
    DestroyWindow(root);
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(100);
    fprintf(out, "  gone=%04x async=%04x", key_state(),
        (unsigned)GetAsyncKeyState('A') & 0x8000);
    root = CreateWindow("Route3", "New", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, instance, NULL);
    fprintf(out, " created=%04x", key_state());
    SetForegroundWindow(root);
    fprintf(out, " fg=%d now=%04x", GetForegroundWindow() == root,
        key_state());
    PeekMessage(&m, NULL, WM_USER, WM_USER, PM_NOREMOVE);
    fprintf(out, " peeked=%04x\n", key_state());
    DestroyWindow(root);
    root = NULL;
}

/* A key for a window that then is hidden, so the thread has no active
 * window and no focus while the window lives. */
static void hidden_case(void)
{
    root = CreateWindow("Route3", "Hidden", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, instance, NULL);
    SetForegroundWindow(root);
    SetFocus(root);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    ShowWindow(root, SW_HIDE);
    fprintf(out, "hidden active=%c ", who(GetActiveWindow()));
    key_read("key for a hidden window");
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    key_read("  then up");
    DestroyWindow(root);
    root = NULL;
}

static UINT recorded[4];
static int records;

static LRESULT CALLBACK record(int code, WPARAM wp, LPARAM lp)
{
    if (code == HC_ACTION) {
        const EVENTMSG *e = (const EVENTMSG *)lp;
        if (e->message >= WM_KEYFIRST && e->message <= WM_KEYLAST &&
            records < 4)
            recorded[records++] = e->message;
    }
    return CallNextHookEx(NULL, code, wp, lp);
}

/* What WH_JOURNALRECORD records for a key, with the focus on the
 * window or on nothing. */
static void journal_case(const char *label, int focus)
{
    MSG m;
    HHOOK h;
    int i;
    root = CreateWindow("Route3", "Journal", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, instance, NULL);
    SetForegroundWindow(root);
    SetFocus(focus ? root : NULL);
    drain();
    records = 0;
    h = SetWindowsHookEx(WH_JOURNALRECORD, record, instance, 0);
    keybd_event('A', 30, 0, 0);
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    for (i = 0; i < 10; i++) {
        PeekMessage(&m, NULL, WM_USER, WM_USER, PM_NOREMOVE);
        Sleep(20);
    }
    if (h)
        UnhookWindowsHookEx(h);
    fprintf(out, "%s hook=%d records=%d", label, h != NULL, records);
    for (i = 0; i < records; i++)
        fprintf(out, " %04x", recorded[i]);
    fprintf(out, " read");
    while (PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE))
        fprintf(out, " %04x", m.message);
    fputc('\n', out);
    DestroyWindow(root);
    root = NULL;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    instance = inst;
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "Route3";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    root = CreateWindow("Route3", "Root", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 300, NULL, NULL, inst, NULL);
    a = child(0);
    b = child(110);
    c = child(220);
    SetForegroundWindow(root);
    SetCursorPos(450, 320);
    Sleep(240);

    focus_case("live A, focus B", 0);
    focus_case("A destroyed with focus, focus C", 1);
    focus_case("A destroyed with focus", 2);
    focus_case("live A, no focus", 3);
    noremove_focus_case();
    background_case("live A, other thread in front", 0);
    background_case("A destroyed, other thread in front", 1);
    rejected_key();
    rejected_click();

    /* Clicks on an opaque window, then through a transparent popup. */
    SetCursorPos(400, 200);
    buttons_case("opaque root buttons");
    wparam_case("wp opaque, in order", 0);
    wparam_case("wp opaque, left first", 1);
    DestroyWindow(root);
    root = a = b = c = NULL;
    back = CreateWindow("Route3", "Back", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    front = CreateWindow("STATIC", "Front", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetForegroundWindow(back);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetCursorPos(100, 100);
    buttons_case("through popup buttons");
    wparam_case("wp through popup, in order", 0);
    wparam_case("wp through popup, left first", 1);
    EnableWindow(back, FALSE);
    dropped_click();
    drop_case("disabled, peek, read", 1, 0);
    drop_case("disabled, peek, enable, read", 1, 1);
    EnableWindow(back, FALSE);
    top = CreateWindow("Route3", "Pass", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetWindowPos(top, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    drop_case("own transparent over disabled, read", 0, 0);
    drop_case("own transparent over disabled, peek, read", 1, 0);
    DestroyWindow(top);
    top = NULL;
    EnableWindow(back, TRUE);
    DestroyWindow(back);
    back = NULL;

    /* Clicks through the popup with no window of the thread below it,
     * then with another thread's window below it. */
    drop_case("desktop below, read", 0, 0);
    drop_case("desktop below, peek, read", 1, 0);
    drop_case("desktop below, peek, window, read", 1, 2);
    DestroyWindow(back);
    back = NULL;
    ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    quit = CreateEvent(NULL, FALSE, FALSE, NULL);
    {
        DWORD id;
        HANDLE thread = CreateThread(NULL, 0, foreign_thread, NULL, 0, &id);
        WaitForSingleObject(ready, 2000);
        drop_case("foreign below, read", 0, 0);
        drop_case("foreign below, peek, read", 1, 0);
        SetEvent(quit);
        WaitForSingleObject(thread, 3000);
        CloseHandle(thread);
    }
    CloseHandle(ready);
    CloseHandle(quit);
    DestroyWindow(front);
    front = NULL;

    /* Clicks on a caption the program says is client area. */
    cap = CreateWindow("Route3", "Cap", WS_VISIBLE | WS_POPUP | WS_CAPTION,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    SetForegroundWindow(cap);
    SetCursorPos(100, 25);
    wparam_case("wp caption as client, in order", 0);
    wparam_case("wp caption as client, left first", 1);
    DestroyWindow(cap);
    cap = NULL;

    /* Children that pass the hit on. */
    parent = CreateWindow("Route3", "Parent", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    under = CreateWindow("Route3", "Under", WS_VISIBLE | WS_CHILD,
        10, 10, 200, 200, parent, NULL, inst, NULL);
    top = CreateWindow("Route3", "Top", WS_VISIBLE | WS_CHILD,
        10, 10, 200, 200, parent, NULL, inst, NULL);
    SetWindowPos(top, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    SetForegroundWindow(parent);
    SetCursorPos(100, 100);
    hit_case("transparent child over sibling");
    DestroyWindow(under);
    under = NULL;
    hit_case("transparent child, no sibling");
    DestroyWindow(parent);
    parent = top = NULL;

    /* A key queued for the thread's only window, which then goes. */
    root = CreateWindow("Route3", "Last", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 200, NULL, NULL, inst, NULL);
    SetForegroundWindow(root);
    SetFocus(root);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    DestroyWindow(root);
    root = NULL;
    fprintf(out, "last window gone active=%d ", GetActiveWindow() != NULL);
    key_read("key for the last window");
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    key_read("  then up");
    last_window_case("down, last window gone", 0);
    last_window_case("down and up, last window gone", 1);
    lost_up_case();
    hidden_case();
    journal_case("journal, focus", 1);
    journal_case("journal, no focus", 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
