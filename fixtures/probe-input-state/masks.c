#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND window;
static volatile BOOL received;

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_APP + 1) {
        received = TRUE;
        return 9;
    }
    if (msg == WM_PAINT) {
        ValidateRect(w, NULL);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}

static DWORD WINAPI sender(LPVOID unused)
{
    Sleep(200);
    return SendMessage(window, WM_APP + 1, 0, 0);
}

static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    GetQueueStatus(QS_ALLINPUT);
}

static void sample(const char *name, UINT mask)
{
    DWORD fresh = MsgWaitForMultipleObjectsEx(0, NULL, 0, mask, 0);
    DWORD initial = GetQueueStatus(mask);
    DWORD read = MsgWaitForMultipleObjectsEx(0, NULL, 0, mask, 0);
    DWORD available = MsgWaitForMultipleObjectsEx(0, NULL, 0, mask,
        MWMO_INPUTAVAILABLE);
    fprintf(out, "%s fresh=%lu queue=%08lx read=%lu available=%lu\n",
        name, fresh, initial, read, available);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    DWORD id, result, elapsed, queue;
    WNDCLASS wc;
    MSG m;
    UINT timer;
    HANDLE send;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "WaitProbe";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    window = CreateWindow("WaitProbe", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(window);
    SetFocus(window);
    Sleep(200);
    drain();
    PostMessage(window, WM_APP, 0, 0);
    sample("posted", QS_POSTMESSAGE);
    drain();
    InvalidateRect(window, NULL, FALSE);
    sample("paint", QS_PAINT);
    drain();
    timer = SetTimer(NULL, 0, 120, NULL);
    Sleep(300);
    sample("timer", QS_TIMER);
    KillTimer(NULL, timer);
    drain();
    send = CreateThread(NULL, 0, sender, NULL, 0, &id);
    result = MsgWaitForMultipleObjectsEx(0, NULL, 700, QS_SENDMESSAGE, 0);
    fprintf(out, "send worker=%d wait=%lu dispatched=%d",
        !!send, result, !!received);
    PeekMessage(&m, NULL, 0, 0, PM_REMOVE);
    fprintf(out, " after peek=%d\n", !!received);
    if (send) {
        WaitForSingleObject(send, 700);
        CloseHandle(send);
    }
    drain();

    keybd_event('A', 30, 0, 0);
    Sleep(80);
    WaitMessage();
    SetTimer(NULL, 0, 500, NULL);
    elapsed = GetTickCount();
    result = WaitMessage();
    elapsed = GetTickCount() - elapsed;
    queue = GetQueueStatus(QS_KEY | QS_TIMER);
    fprintf(out, "repeat ok=%d immediate=%d queue=%08lx key=%d\n",
        !!result, elapsed < 300, queue,
        !!PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE));
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
