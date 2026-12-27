#include <windows.h>
#include <stdio.h>

static HWND front, back;
static volatile DWORD entered;
static volatile BOOL in_wait;
static unsigned hit_count;

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCHITTEST) {
        if (in_wait)
            ++hit_count;
        return HTCAPTION;
    }
    if (msg == WM_PAINT) {
        ValidateRect(window, NULL);
        return 0;
    }
    return DefWindowProc(window, msg, wp, lp);
}

static DWORD WINAPI producer(LPVOID unused)
{
    Sleep(200);
    entered = GetTickCount();
    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
    Sleep(350);
    PostMessage(back, WM_NCRBUTTONDOWN, 99, 0);
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    MSG msg;
    WNDCLASS wc;
    FILE *out;
    DWORD start, id, result, elapsed;
    HANDLE worker;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "InputProbe";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    back = CreateWindow("InputProbe", "Back", WS_VISIBLE | WS_POPUP,
        20, 20, 400, 350, NULL, NULL, inst, NULL);
    front = CreateWindow("STATIC", "Front", WS_VISIBLE | WS_POPUP,
        0, 0, 400, 350, NULL, NULL, inst, NULL);
    SetForegroundWindow(back);
    SetWindowPos(front, HWND_TOP, 0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetCursorPos(100, 100);
    Sleep(200);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    worker = CreateThread(NULL, 0, producer, NULL, 0, &id);
    if (!worker)
        return 1;
    in_wait = TRUE;
    start = GetTickCount();
    result = GetMessage(&msg, back, WM_NCRBUTTONDOWN, WM_NCRBUTTONDOWN);
    elapsed = GetTickCount() - start;
    in_wait = FALSE;
    fprintf(out, "get ok=%d injected-after-entry=%d before-fallback=%d"
        " target=%d msg=%04x wp=%lu lp=%08lx hits=%u\n",
        result == 1, entered - start >= 100 && entered - start <= elapsed,
        elapsed < 480, msg.hwnd == back, msg.message, msg.wParam,
        msg.lParam, hit_count);
    WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
