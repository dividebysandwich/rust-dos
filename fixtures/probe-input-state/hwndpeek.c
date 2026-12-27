#include <windows.h>
#include <stdio.h>

/* Does a peek filtered to window B make window A's pending paint, or a
 * mouse move queued for A, old for MsgWaitForMultipleObjects? Wine's
 * user32 win.c peeks this way for one window, then waits for new input
 * with MsgWaitForMultipleObjects(QS_ALLINPUT) and drains only when the
 * wait says something is new. */

enum { PAINT, MOVE, BUTTON };
enum { NO_PEEK, PEEK_B, PEEK_B_FINDS, PEEK_A };

static HWND a, b;
static HANDLE event;
static FILE *out;
static int moves;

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

/* `again` adds to A's paint, or moves the mouse over A again, after the
 * peek. `seen` reads the queue status before the peek, which makes what
 * is queued old. */
static void hwnd_case(const char *label, int kind, int peek, int again,
    int seen)
{
    MSG m;
    DWORD entered, result, elapsed, status, before = 0;
    int found = 0;
    HANDLE worker;
    DWORD id;
    RECT half = { 0, 0, 100, 100 };
    drain();
    ResetEvent(event);
    if (kind == PAINT) {
        InvalidateRect(a, &half, TRUE);
    } else if (kind == BUTTON) {
        mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
        mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
    } else {
        /* Back and forth, so the cursor stays over A. */
        mouse_event(MOUSEEVENTF_MOVE, (moves++ & 1) ? -5 : 5, 0, 0, 0);
    }
    Sleep(80);
    if (peek == PEEK_B_FINDS)
        PostMessage(b, WM_APP, 0, 0);
    if (seen)
        before = GetQueueStatus(QS_ALLINPUT);
    if (peek == PEEK_B || peek == PEEK_B_FINDS) {
        while (PeekMessage(&m, b, 0, 0, PM_REMOVE)) {
            DispatchMessage(&m);
            found++;
        }
    } else if (peek == PEEK_A) {
        found = PeekMessage(&m, a, WM_APP, WM_APP, PM_NOREMOVE);
    }
    if (again) {
        if (kind == PAINT)
            InvalidateRect(a, NULL, TRUE);
        else
            mouse_event(MOUSEEVENTF_MOVE, (moves++ & 1) ? -5 : 5, 0, 0, 0);
        Sleep(80);
    }
    worker = CreateThread(NULL, 0, signaler, NULL, 0, &id);
    entered = GetTickCount();
    result = MsgWaitForMultipleObjects(1, &event, FALSE, 2000, QS_ALLINPUT);
    elapsed = GetTickCount() - entered;
    status = GetQueueStatus(QS_ALLINPUT);
    fprintf(out, "%s before=%08lx found=%d result=%lu waited=%d status=%08lx\n",
        label, before, found, result, elapsed >= 200, status);
    WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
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
    cls.lpszClassName = "HwndPeek";
    RegisterClass(&cls);
    a = CreateWindow("HwndPeek", "A", WS_VISIBLE | WS_POPUP,
        0, 0, 300, 300, NULL, NULL, inst, NULL);
    b = CreateWindow("HwndPeek", "B", WS_VISIBLE | WS_POPUP,
        400, 0, 200, 200, NULL, NULL, inst, NULL);
    SetForegroundWindow(a);
    SetFocus(a);
    SetCursorPos(150, 150);
    event = CreateEvent(NULL, FALSE, FALSE, NULL);
    hwnd_case("paint A, no peek", PAINT, NO_PEEK, 0, 0);
    hwnd_case("paint A, peek B", PAINT, PEEK_B, 0, 0);
    hwnd_case("paint A, peek B finds post", PAINT, PEEK_B_FINDS, 0, 0);
    hwnd_case("paint A, peek B, paint A again", PAINT, PEEK_B, 1, 0);
    hwnd_case("paint A, peek A posted", PAINT, PEEK_A, 0, 0);
    hwnd_case("move A, no peek", MOVE, NO_PEEK, 0, 0);
    hwnd_case("move A, peek B", MOVE, PEEK_B, 0, 0);
    hwnd_case("move A, peek B finds post", MOVE, PEEK_B_FINDS, 0, 0);
    hwnd_case("move A, peek B, move A again", MOVE, PEEK_B, 1, 0);
    hwnd_case("paint A, seen, peek B", PAINT, PEEK_B, 0, 1);
    hwnd_case("move A, seen, no peek", MOVE, NO_PEEK, 0, 1);
    hwnd_case("move A, seen, peek B", MOVE, PEEK_B, 0, 1);
    hwnd_case("move A, seen, peek A posted", MOVE, PEEK_A, 0, 1);
    hwnd_case("button A, peek B", BUTTON, PEEK_B, 0, 0);
    hwnd_case("button A, seen, peek B", BUTTON, PEEK_B, 0, 1);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
