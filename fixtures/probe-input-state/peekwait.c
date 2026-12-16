#include <windows.h>
#include <stdio.h>

/* Does a PM_NOREMOVE peek that returns a posted message make the input,
 * paint or mouse move queued behind it old for MsgWaitForMultipleObjects?
 * Rage Rally's setup waits for INSTMSIA.EXE this way: MsgWait on the
 * process, PeekMessage(PM_NOREMOVE) on any message, and again. */

enum { KEY, PAINT, MOVE, NOTHING, TIMER };
enum { NO_PEEK, PEEK_ALL, PEEK_POSTED, PEEK_KEYS };

static HWND window;
static HANDLE event;
static FILE *out;
static int posting = 1;

static LRESULT CALLBACK probe_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        BeginPaint(hwnd, &ps);
        EndPaint(hwnd, &ps);
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
    GetInputState();
}

static DWORD WINAPI signaler(LPVOID arg)
{
    Sleep(300);
    SetEvent(event);
    return 0;
}

static void peek_case(const char *label, int kind, int peek, int input_first)
{
    MSG m;
    DWORD entered, result, elapsed, status;
    int early = -1;
    BOOL peeked = FALSE;
    HANDLE worker;
    DWORD id;
    drain();
    ResetEvent(event);
    if (kind == KEY)
        keybd_event('A', 30, 0, 0);
    else if (kind == PAINT)
        InvalidateRect(window, NULL, TRUE);
    else if (kind == MOVE)
        mouse_event(MOUSEEVENTF_MOVE, 5, 0, 0, 0);
    else if (kind == TIMER)
        SetTimer(window, 7, 10, NULL);
    Sleep(80);
    if (posting)
        PostMessage(window, WM_APP, 0, 0);
    m.message = 0;
    if (peek == PEEK_ALL)
        peeked = PeekMessage(&m, NULL, 0, 0, PM_NOREMOVE);
    else if (peek == PEEK_POSTED)
        peeked = PeekMessage(&m, NULL, WM_APP, WM_APP, PM_NOREMOVE);
    else if (peek == PEEK_KEYS)
        peeked = PeekMessage(&m, NULL, WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE);
    if (input_first)
        early = GetInputState();
    worker = CreateThread(NULL, 0, signaler, NULL, 0, &id);
    entered = GetTickCount();
    result = MsgWaitForMultipleObjects(1, &event, FALSE, 2000, QS_ALLINPUT);
    elapsed = GetTickCount() - entered;
    status = GetQueueStatus(QS_ALLINPUT);
    fprintf(out, "%s peeked=%d msg=%04x early=%d result=%lu waited=%d",
        label, peeked, m.message, early, result, elapsed >= 200);
    fprintf(out, " status=%08lx", status);
    fprintf(out, " input=%d\n", GetInputState());
    WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
    if (kind == TIMER)
        KillTimer(window, 7);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS cls;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    ZeroMemory(&cls, sizeof(cls));
    cls.lpfnWndProc = probe_proc;
    cls.hInstance = inst;
    cls.lpszClassName = "PeekWait";
    RegisterClass(&cls);
    window = CreateWindow("PeekWait", "Peek", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(window);
    SetFocus(window);
    SetCapture(window);
    event = CreateEvent(NULL, FALSE, FALSE, NULL);
    peek_case("key no peek", KEY, NO_PEEK, 0);
    peek_case("key behind post, peek all", KEY, PEEK_ALL, 0);
    peek_case("key behind post, peek posted", KEY, PEEK_POSTED, 0);
    peek_case("key behind post, peek keys", KEY, PEEK_KEYS, 0);
    peek_case("paint no peek", PAINT, NO_PEEK, 0);
    peek_case("paint behind post, peek all", PAINT, PEEK_ALL, 0);
    peek_case("move no peek", MOVE, NO_PEEK, 0);
    peek_case("move behind post, peek all", MOVE, PEEK_ALL, 0);
    peek_case("key behind post, peek all, input first", KEY, PEEK_ALL, 1);
    peek_case("key behind post, peek posted, input first", KEY, PEEK_POSTED, 1);
    peek_case("key no peek, input first", KEY, NO_PEEK, 1);
    peek_case("post only, input first", NOTHING, NO_PEEK, 1);
    posting = 0;
    peek_case("paint only, input first", PAINT, NO_PEEK, 1);
    peek_case("timer only, input first", TIMER, NO_PEEK, 1);
    peek_case("timer only", TIMER, NO_PEEK, 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
