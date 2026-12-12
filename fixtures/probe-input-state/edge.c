#include <windows.h>
#include <stdio.h>
static int blocked, in_hook;
static LRESULT CALLBACK reject(int code, WPARAM wp, LPARAM lp)
{
    if (code >= 0) {
        ++blocked;
        in_hook = !!GetInputState();
        return 1;
    }
    return CallNextHookEx(NULL, code, wp, lp);
}
static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
}
static void press(void)
{
    keybd_event('A', 30, 0, 0);
    Sleep(70);
}
static void reset(void)
{
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(70);
    drain();
    GetQueueStatus(QS_ALLINPUT);
}
static void sample(FILE *out, const char *name)
{
    int first = !!GetInputState();
    DWORD mask = GetQueueStatus(QS_KEY | QS_MOUSE);
    fprintf(out, "%s input=%d queue=%08lx\n", name, first, mask);
}
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out = fopen("C:\\EDGE.TXT", "w");
    HWND w, below;
    MSG m;
    HHOOK hook;
    int seen;
    Sleep(16000);
    w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCursorPos(100, 100);
    Sleep(500);
    drain();
    mouse_event(MOUSEEVENTF_MOVE, 10, 0, 0, 0);
    Sleep(70);
    sample(out, "move");
    drain();
    press();
    PostMessage(w, WM_APP, 0, 0);
    seen = PeekMessage(&m, NULL, WM_APP, WM_APP, PM_REMOVE);
    fprintf(out, "posted=%d\n", !!seen);
    sample(out, "posted");
    reset();
    press();
    seen = PeekMessage(&m, NULL, WM_APP, WM_APP, PM_REMOVE);
    fprintf(out, "miss=%d\n", !!seen);
    sample(out, "miss");
    reset();
    press();
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE);
    fprintf(out, "peek=%d\n", !!seen);
    sample(out, "peek");
    reset();
    press();
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "removed=%d\n", !!seen);
    sample(out, "removed");
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "again=%d\n", !!seen);
    sample(out, "again");
    reset();
    hook = SetWindowsHookEx(WH_KEYBOARD, reject, NULL, GetCurrentThreadId());
    press();
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "hooked=%d seen=%d blocked=%d\n", !!hook, !!seen, blocked);
    fprintf(out, "in hook=%d\n", in_hook);
    UnhookWindowsHookEx(hook);
    sample(out, "hook");
    reset();
    press();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "key=%d\n", !!seen);
    sample(out, "button");
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "second key=%d\n", !!seen);
    sample(out, "remaining");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "key only=%d\n", !!seen);
    sample(out, "no key");
    seen = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    fprintf(out, "transparent=%d\n", !!seen);
    sample(out, "transparent");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    SetCapture(w);
    drain();
    press();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_LBUTTONDOWN, WM_LBUTTONDOWN, PM_REMOVE);
    fprintf(out, "button=%d\n", !!seen);
    sample(out, "key left");
    drain();
    sample(out, "empty");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    press();
    mouse_event(MOUSEEVENTF_MOVE, 10, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "key=%d\n", !!seen);
    sample(out, "move left");
    drain();
    sample(out, "empty");
    reset();
    press();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "key=%d\n", !!seen);
    sample(out, "captured");
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "key2=%d\n", !!seen);
    sample(out, "still captured");
    seen = PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    fprintf(out, "mouse=%d\n", !!seen);
    sample(out, "last removed");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    PostMessage(w, WM_APP, 0, 0);
    seen = PeekMessage(&m, NULL, WM_APP, WM_APP, PM_REMOVE);
    fprintf(out, "post before button=%d\n", !!seen);
    sample(out, "button after post");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    press();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE);
    fprintf(out, "peek key=%d\n", !!seen);
    sample(out, "peek mixed");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    ReleaseCapture();
    Sleep(70);
    drain();
    press();
    DestroyWindow(w);
    sample(out, "destroy");
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "after destroy=%d\n", !!seen);
    sample(out, "after");
    reset();
    w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCursorPos(100, 100);
    Sleep(200);
    drain();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    press();
    seen = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "click first key=%d\n", !!seen);
    sample(out, "click first");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    reset();
    press();
    GetInputState();
    fprintf(out, "wait for fresh key=%lu\n",
        MsgWaitForMultipleObjects(0, NULL, FALSE, 0, QS_KEY));
    fprintf(out, "wait for queued key=%lu\n",
        MsgWaitForMultipleObjectsEx(0, NULL, 0, QS_KEY, MWMO_INPUTAVAILABLE));
    DestroyWindow(w);
    fprintf(out, "wait for retained key=%lu\n",
        MsgWaitForMultipleObjectsEx(0, NULL, 0, QS_KEY, MWMO_INPUTAVAILABLE));
    reset();
    below = CreateWindow("STATIC", "Below", WS_VISIBLE | WS_POPUP | SS_NOTIFY,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    w = CreateWindow("STATIC", "Above", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCursorPos(100, 100);
    Sleep(200);
    drain();
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(70);
    seen = PeekMessage(&m, NULL, WM_LBUTTONDOWN, WM_LBUTTONDOWN, PM_REMOVE);
    fprintf(out, "click through popup=%d\n", seen && m.hwnd == below);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    drain();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
