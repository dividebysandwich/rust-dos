#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND a, b, c;
static HANDLE event[2];
static DWORD mode;
static unsigned hook_count;
static DWORD inside;

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT) {
        ValidateRect(window, NULL);
        return 0;
    }
    return DefWindowProc(window, msg, wp, lp);
}

static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
}

static void key(int down)
{
    keybd_event('A', 30, down ? 0 : KEYEVENTF_KEYUP, 0);
    Sleep(80);
}

static DWORD WINAPI producer(LPVOID unused)
{
    Sleep(120);
    if (mode == 3)
        return WaitForSingleObject(event[0], INFINITE);
    if (mode == 0 || mode == 2)
        SetEvent(event[0]);
    if (mode == 1 || mode == 2)
        keybd_event('A', 30, 0, 0);
    return 0;
}

static void objects(void)
{
    DWORD id, result, first, second, error;
    HANDLE thread, invalid = (HANDLE)0xdeadbeef;
    int i;
    for (i = 0; i < 2; ++i)
        event[i] = CreateEvent(NULL, FALSE, TRUE, NULL);
    key(1);
    result = MsgWaitForMultipleObjectsEx(2, event, 0, QS_KEY, 0);
    first = WaitForSingleObject(event[0], 0);
    second = WaitForSingleObject(event[1], 0);
    fprintf(out, "two ready result=%lu event=%lu,%lu\n", result, first, second);
    SetLastError(0);
    result = MsgWaitForMultipleObjectsEx(1, &invalid, 0, QS_KEY, 0);
    error = GetLastError();
    fprintf(out, "invalid and ready key result=%08lx error=%lu\n", result, error);
    key(0);
    drain();
    for (mode = 0; mode < 3; ++mode) {
        thread = CreateThread(NULL, 0, producer, NULL, 0, &id);
        result = MsgWaitForMultipleObjectsEx(mode == 2 ? 2 : 1,
            event, 450, QS_KEY, MWMO_WAITALL);
        first = WaitForSingleObject(event[0], 0);
        second = WaitForSingleObject(event[1], 0);
        fprintf(out, "partial all %lu result=%lu event=%lu,%lu\n",
            mode, result, first, second);
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
        key(0);
        drain();
    }
    CloseHandle(event[0]);
    CloseHandle(event[1]);
    event[0] = CreateMutex(NULL, FALSE, NULL);
    mode = 3;
    thread = CreateThread(NULL, 0, producer, NULL, 0, &id);
    WaitForSingleObject(thread, INFINITE);
    key(1);
    result = MsgWaitForMultipleObjectsEx(1, event, 0, QS_KEY, 0);
    first = WaitForSingleObject(event[0], 0);
    fprintf(out, "abandoned and ready key result=%lu mutex=%lu\n", result, first);
    CloseHandle(thread);
    CloseHandle(event[0]);
    key(0);
    drain();
}

static DWORD fresh(UINT mask)
{
    return MsgWaitForMultipleObjectsEx(0, NULL, 0, mask, 0);
}

static void status(const char *name, UINT mask)
{
    DWORD before = fresh(mask);
    DWORD first = GetQueueStatus(mask);
    DWORD second = GetQueueStatus(mask);
    fprintf(out, "%s wait=%lu queue=%08lx,%08lx\n", name, before, first, second);
}

static void freshness(void)
{
    MSG m;
    UINT fast, slow;
    InvalidateRect(a, NULL, FALSE);
    InvalidateRect(b, NULL, FALSE);
    status("two paints", QS_PAINT);
    RedrawWindow(b, NULL, NULL, RDW_INTERNALPAINT);
    status("internal request while dirty", QS_PAINT);
    drain();
    RedrawWindow(b, NULL, NULL, RDW_INTERNALPAINT);
    PeekMessage(&m, b, WM_PAINT, WM_PAINT, PM_NOREMOVE);
    status("internal peek no-remove", QS_PAINT);
    PeekMessage(&m, b, WM_PAINT, WM_PAINT, PM_REMOVE);
    status("internal removed", QS_PAINT);
    InvalidateRect(a, NULL, FALSE);
    PeekMessage(&m, a, WM_PAINT, WM_PAINT, PM_NOREMOVE);
    status("dirty peek no-remove", QS_PAINT);
    InvalidateRect(a, NULL, FALSE);
    status("dirty invalidated again", QS_PAINT);
    drain();

    fast = SetTimer(NULL, 0, 130, NULL);
    slow = SetTimer(NULL, 0, 700, NULL);
    Sleep(250);
    status("first timer", QS_TIMER);
    Sleep(550);
    status("second timer while first pending", QS_TIMER);
    KillTimer(NULL, fast);
    KillTimer(NULL, slow);
    fast = SetTimer(NULL, 0, 130, NULL);
    Sleep(250);
    PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_NOREMOVE);
    status("timer peek no-remove", QS_TIMER);
    PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
    status("timer removed", QS_TIMER);
    Sleep(250);
    status("next timer period", QS_TIMER);
    KillTimer(NULL, fast);
    drain();
}

static LRESULT CALLBACK accept_hook(int code, WPARAM wp, LPARAM lp)
{
    if (code >= 0) {
        ++hook_count;
        inside = GetQueueStatus(QS_INPUT);
    }
    return CallNextHookEx(NULL, code, wp, lp);
}

static void hooks(void)
{
    MSG m;
    HHOOK h;
    int mouse, got;
    DWORD after;
    SetCapture(a);
    for (mouse = 0; mouse < 2; ++mouse) {
        h = SetWindowsHookEx(mouse ? WH_MOUSE : WH_KEYBOARD, accept_hook, NULL,
            GetCurrentThreadId());
        hook_count = 0;
        keybd_event('A', 30, 0, 0);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        Sleep(80);
        got = PeekMessage(&m, NULL, mouse ? WM_LBUTTONDOWN : WM_KEYDOWN,
            mouse ? WM_LBUTTONDOWN : WM_KEYDOWN, PM_REMOVE);
        after = GetQueueStatus(QS_INPUT);
        UnhookWindowsHookEx(h);
        fprintf(out, "accept %s got=%d calls=%u inside=%08lx after=%08lx\n",
            mouse ? "mouse" : "key", !!got, hook_count, inside, after);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        key(0);
        Sleep(GetDoubleClickTime());
        drain();
    }
    ReleaseCapture();
}

static void focus_case(int destroy)
{
    MSG m;
    HWND first;
    ZeroMemory(&m, sizeof(m));
    SetFocus(a);
    key(1);
    SetFocus(b);
    if (destroy)
        DestroyWindow(a);
    SetFocus(c);
    PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    first = m.message == WM_KEYDOWN ? m.hwnd : NULL;
    fprintf(out, "%s destination=%c\n", destroy ? "destroy" : "live",
        first == c ? 'C' : first == b ? 'B' : first == a ? 'A' : '?');
    key(0);
    drain();
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "RepeatInput";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    a = CreateWindow("RepeatInput", "A", WS_VISIBLE | WS_POPUP,
        0, 0, 160, 150, NULL, NULL, inst, NULL);
    b = CreateWindow("RepeatInput", "B", WS_VISIBLE | WS_POPUP,
        180, 0, 160, 150, NULL, NULL, inst, NULL);
    c = CreateWindow("RepeatInput", "C", WS_VISIBLE | WS_POPUP,
        360, 0, 160, 150, NULL, NULL, inst, NULL);
    SetForegroundWindow(a);
    SetFocus(a);
    SetCursorPos(170, 200);
    Sleep(250);
    drain();
    objects();
    freshness();
    hooks();
    focus_case(0);
    focus_case(1);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
