#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static HWND front, back, child, foreign;
static HANDLE foreign_ready, foreign_scan, foreign_done;
static int foreign_got;
static HINSTANCE instance;
static LRESULT back_hit = HTCLIENT;
static int log_hits;
static char calls[64];
static int count;
static unsigned hooks;
static int hook_code;
static DWORD in_hook;

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCHITTEST) {
        if (log_hits && count < sizeof(calls) - 1)
            calls[count++] = window == front ? 'F' : window == child ? 'C' :
                window == foreign ? 'T' : 'B';
        return window == child ? HTCLIENT : back_hit;
    }
    if (msg == WM_PAINT) {
        ValidateRect(window, NULL);
        return 0;
    }
    return DefWindowProc(window, msg, wp, lp);
}

static DWORD WINAPI foreign_window(LPVOID unused)
{
    MSG m;
    foreign = CreateWindow("InputProbe", "Foreign", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, instance, NULL);
    SetWindowPos(foreign, front, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetEvent(foreign_ready);
    if (WaitForSingleObject(foreign_scan, 5000) == WAIT_OBJECT_0)
        foreign_got = PeekMessage(&m, foreign, WM_RBUTTONDOWN,
            WM_RBUTTONDOWN, PM_REMOVE);
    SetEvent(foreign_done);
    DestroyWindow(foreign);
    return 0;
}

static LRESULT CALLBACK reject(int code, WPARAM wp, LPARAM lp)
{
    if (code < 0)
        return CallNextHookEx(NULL, code, wp, lp);
    ++hooks;
    hook_code = code;
    in_hook = GetQueueStatus(QS_INPUT);
    return 1;
}

static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    GetQueueStatus(QS_ALLINPUT);
}

static void release(void)
{
    if (GetAsyncKeyState('A') & 0x8000)
        keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    if (GetAsyncKeyState('B') & 0x8000)
        keybd_event('B', 48, KEYEVENTF_KEYUP, 0);
    if (GetAsyncKeyState(VK_LBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    if (GetAsyncKeyState(VK_RBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(GetDoubleClickTime() + 80);
    drain();
}

static void describe(const MSG *m)
{
    fprintf(out, " %c/%04x/%04lx/%08lx",
        m->hwnd == front ? 'F' : m->hwnd == child ? 'C' :
        m->hwnd == back ? 'B' : '?', m->message, m->wParam, m->lParam);
}

static void status(const char *test)
{
    fprintf(out, "%s queue=%08lx\n", test, GetQueueStatus(QS_INPUT));
}

static void groups(const char *test, int mixed)
{
    MSG msg;
    int a, b;
    DWORD queue;
    release();
    keybd_event('A', 30, 0, 0);
    if (mixed)
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    else
        keybd_event('B', 48, 0, 0);
    Sleep(100);
    a = !!GetInputState();
    b = !!GetInputState();
    queue = GetQueueStatus(QS_INPUT);
    fprintf(out, "%s input=%d,%d queue=%08lx messages", test, a, b, queue);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        if ((msg.message >= WM_KEYFIRST && msg.message <= WM_KEYLAST) ||
            (msg.message >= WM_MOUSEFIRST && msg.message <= WM_MOUSELAST))
            fprintf(out, " %04x/%04lx", msg.message, msg.wParam);
        DispatchMessage(&msg);
    }
    fputc('\n', out);
}

static void hook_case(const char *test, int mouse, int remove)
{
    MSG m;
    HHOOK h;
    int got, left;
    DWORD before;
    DWORD after;
    release();
    hooks = 0;
    hook_code = -1;
    in_hook = 0;
    h = SetWindowsHookEx(mouse ? WH_MOUSE : WH_KEYBOARD, reject, NULL,
        GetCurrentThreadId());
    if (mouse)
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    else
        keybd_event('A', 30, 0, 0);
    Sleep(100);
    before = MsgWaitForMultipleObjectsEx(0, NULL, 0,
        mouse ? QS_MOUSEBUTTON : QS_KEY, MWMO_INPUTAVAILABLE);
    got = PeekMessage(&m, NULL, mouse ? WM_LBUTTONDOWN : WM_KEYDOWN,
        mouse ? WM_LBUTTONDBLCLK : WM_KEYDOWN, remove ? PM_REMOVE : PM_NOREMOVE);
    after = GetQueueStatus(QS_INPUT);
    UnhookWindowsHookEx(h);
    left = PeekMessage(&m, NULL, mouse ? WM_LBUTTONDOWN : WM_KEYDOWN,
        mouse ? WM_LBUTTONDBLCLK : WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "%s hook=%d pending=%d called=%u code=%d inside=%08lx"
        " got=%d after=%08lx left=%d\n",
        test, !!h, before == 0, hooks, hook_code, in_hook, !!got, after, !!left);
}

static void hit_case(const char *test, UINT flags, UINT filter)
{
    MSG m;
    BOOL got;
    DWORD before, after, final;
    release();
    count = 0;
    log_hits = 1;
    if (flags == MOUSEEVENTF_MOVE)
        SetCursorPos(103, 100);
    else
        mouse_event(flags, 0, 0, 0, 0);
    Sleep(100);
    before = GetQueueStatus(QS_INPUT);
    got = PeekMessage(&m, NULL, filter, filter, PM_REMOVE);
    after = GetQueueStatus(QS_INPUT);
    fprintf(out, "%s before=%08lx after=%08lx got=%d", test, before, after, !!got);
    if (got)
        describe(&m);
    calls[count] = 0;
    fprintf(out, " hits=%s", calls);
    count = 0;
    got = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    if (got)
        describe(&m);
    calls[count] = 0;
    final = GetQueueStatus(QS_INPUT);
    fprintf(out, " next=%d hits=%s final=%08lx\n", !!got, calls, final);
    log_hits = 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    MSG m;
    int got;
    HANDLE worker;
    DWORD id;
    instance = inst;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "InputProbe";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    back = CreateWindow("InputProbe", "Back", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    front = CreateWindow("STATIC", "Front", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetForegroundWindow(front);
    SetFocus(front);
    SetCapture(front);
    SetCursorPos(100, 100);
    Sleep(300);
    drain();
    SetCursorPos(101, 100);
    Sleep(80);
    status("fresh move");
    drain();
    groups("two keys", 0);
    groups("key and button", 1);
    hook_case("key no-remove", 0, 0);
    hook_case("key remove", 0, 1);
    hook_case("mouse no-remove", 1, 0);
    hook_case("mouse remove", 1, 1);
    release();
    SetForegroundWindow(front);
    SetFocus(front);
    Sleep(80);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(80);
    got = PeekMessage(&m, back, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE);
    fprintf(out, "wrong window=%d\n", !!got);
    status("after wrong window");
    got = GetMessage(&m, front, WM_KEYDOWN, WM_KEYDOWN);
    fprintf(out, "get key=%d", !!got);
    if (got)
        describe(&m);
    fputc('\n', out);
    status("after get");
    release();
    ReleaseCapture();
    SetActiveWindow(back);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    Sleep(80);
    drain();
    hit_case("client right", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN);
    hit_case("client move", MOUSEEVENTF_MOVE, WM_MOUSEMOVE);
    back_hit = HTCAPTION;
    hit_case("nc right filter", MOUSEEVENTF_RIGHTDOWN, WM_NCRBUTTONDOWN);
    hit_case("client right filter", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN);
    back_hit = HTCLIENT;
    child = CreateWindow("InputProbe", "Child", WS_VISIBLE | WS_CHILD,
        11, 13, 200, 200, back, NULL, inst, NULL);
    hit_case("child right", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN);
    DestroyWindow(child);
    EnableWindow(back, FALSE);
    hit_case("disabled right", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN);
    EnableWindow(back, TRUE);
    foreign_ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    foreign_scan = CreateEvent(NULL, FALSE, FALSE, NULL);
    foreign_done = CreateEvent(NULL, FALSE, FALSE, NULL);
    worker = CreateThread(NULL, 0, foreign_window, NULL, 0, &id);
    if (worker && WaitForSingleObject(foreign_ready, 1000) == WAIT_OBJECT_0) {
        hit_case("foreign right", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN);
        SetEvent(foreign_scan);
        WaitForSingleObject(foreign_done, 1000);
        fprintf(out, "foreign thread retrieved=%d\n", !!foreign_got);
        WaitForSingleObject(worker, 1000);
        CloseHandle(worker);
    } else {
        fprintf(out, "foreign thread setup failed\n");
    }
    CloseHandle(foreign_ready);
    CloseHandle(foreign_scan);
    CloseHandle(foreign_done);
    SetCursorPos(450, 380);
    release();
    SetFocus(front);
    keybd_event('A', 30, 0, 0);
    Sleep(80);
    SetFocus(back);
    keybd_event('B', 48, 0, 0);
    Sleep(80);
    DestroyWindow(front);
    status("destroy with live focus");
    got = PeekMessage(&m, back, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "after destroy=%d", !!got);
    if (got)
        describe(&m);
    got = PeekMessage(&m, back, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    if (got)
        describe(&m);
    fputc('\n', out);
    status("after destroy drain");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
