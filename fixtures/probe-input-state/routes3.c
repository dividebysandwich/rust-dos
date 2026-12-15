#include <windows.h>
#include <stdio.h>

/* Where a queued key or click goes when it is read: the focus at read
 * time, a window destroyed with the focus, another thread in the
 * foreground, children that pass the hit on, and the button flags of
 * clicks queued before the first read. GetKeyState after dropped input. */

static FILE *out;
static HINSTANCE instance;
static HWND root, a, b, c, front, back, parent, top, under, other;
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
        hwnd == under ? 'U' : hwnd == other ? 'O' : '?';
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
    background_case("live A, other thread in front", 0);
    background_case("A destroyed, other thread in front", 1);
    rejected_key();
    rejected_click();

    /* Clicks on an opaque window, then through a transparent popup. */
    SetCursorPos(400, 200);
    buttons_case("opaque root buttons");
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
    EnableWindow(back, FALSE);
    dropped_click();
    EnableWindow(back, TRUE);
    DestroyWindow(front);
    DestroyWindow(back);
    front = back = NULL;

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
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
