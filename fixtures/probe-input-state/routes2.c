#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND front, back, foreign, last;
static BOOL pass_hit;
static char order[16];
static HANDLE ready, quit;
static HINSTANCE instance;
static unsigned hits;

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCHITTEST) {
        if (hits < sizeof(order) - 1)
            order[hits] = window == back ? 'B' : window == last ? 'C' : '?';
        ++hits;
        return pass_hit && window == back ? HTTRANSPARENT : HTCLIENT;
    }
    if (msg == WM_PAINT) {
        ValidateRect(window, NULL);
        return 0;
    }
    return DefWindowProc(window, msg, wp, lp);
}

static DWORD WINAPI other_thread(LPVOID unused)
{
    foreign = CreateWindow("RepeatRoute", "Foreign", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, instance, NULL);
    SetWindowPos(foreign, front, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetEvent(ready);
    WaitForSingleObject(quit, 3000);
    DestroyWindow(foreign);
    return 0;
}

static void drain(void)
{
    MSG msg;
    if (GetAsyncKeyState(VK_RBUTTON) & 0x8000)
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    Sleep(GetDoubleClickTime() + 80);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    GetQueueStatus(QS_ALLINPUT);
}

static void unread(const char *name, UINT flags, UINT filter, UINT peek)
{
    MSG m;
    BOOL got;
    DWORD status;
    hits = 0;
    ZeroMemory(order, sizeof(order));
    mouse_event(flags, 0, 0, 0, 0);
    Sleep(100);
    got = PeekMessage(&m, NULL, filter, filter, peek);
    status = GetQueueStatus(QS_MOUSEBUTTON);
    fprintf(out, "%s got=%d hits=%u status=%08lx", name, !!got, hits, status);
    if (got)
        fprintf(out, " target=%d msg=%04x wp=%lu lp=%08lx",
            m.hwnd == back, m.message, m.wParam, m.lParam);
    if (pass_hit)
        fprintf(out, " order=%s below=%d", order, got && m.hwnd == last);
    fputc('\n', out);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    DWORD tid;
    HANDLE thread;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    instance = inst;
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "RepeatRoute";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    back = CreateWindow("RepeatRoute", "Back", WS_VISIBLE | WS_POPUP | WS_CAPTION,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    front = CreateWindow("STATIC", "Front", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetForegroundWindow(back);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetCursorPos(100, 25);
    drain();
    unread("caption becomes client, peek", MOUSEEVENTF_RIGHTDOWN,
        WM_RBUTTONDOWN, PM_NOREMOVE);
    drain();
    unread("caption becomes client, down", MOUSEEVENTF_RIGHTDOWN,
        WM_RBUTTONDOWN, PM_REMOVE);
    drain();
    {
        MSG m;
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        Sleep(100);
        PeekMessage(&m, NULL, WM_RBUTTONDOWN, WM_RBUTTONDOWN, PM_REMOVE);
        GetQueueStatus(QS_ALLINPUT);
    }
    unread("caption becomes client, up", MOUSEEVENTF_RIGHTUP,
        WM_RBUTTONUP, PM_REMOVE);
    EnableWindow(back, FALSE);
    drain();
    unread("disabled unread", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN, PM_REMOVE);
    EnableWindow(back, TRUE);
    drain();
    ready = CreateEvent(NULL, FALSE, FALSE, NULL);
    quit = CreateEvent(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, other_thread, NULL, 0, &tid);
    if (thread && WaitForSingleObject(ready, 1000) == WAIT_OBJECT_0) {
        drain();
        unread("foreign unread", MOUSEEVENTF_RIGHTDOWN, WM_RBUTTONDOWN, PM_REMOVE);
        SetEvent(quit);
        WaitForSingleObject(thread, 3000);
        CloseHandle(thread);
    }
    CloseHandle(ready);
    CloseHandle(quit);
    drain();
    last = CreateWindow("RepeatRoute", "Last", WS_VISIBLE | WS_POPUP,
        20, 20, 390, 350, NULL, NULL, instance, NULL);
    SetWindowPos(last, back, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    drain();
    pass_hit = TRUE;
    unread("custom replacement passes the hit", MOUSEEVENTF_RIGHTDOWN,
        WM_RBUTTONDOWN, PM_REMOVE);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
