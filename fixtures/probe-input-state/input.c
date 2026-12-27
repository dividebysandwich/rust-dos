#include <windows.h>
#include <stdio.h>

static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
}

static void sample(FILE *out, const char *name)
{
    DWORD mask;
    int first, second;
    Sleep(250);
    first = !!GetInputState();
    second = !!GetInputState();
    mask = GetQueueStatus(QS_KEY | QS_MOUSE);
    fprintf(out, "%s input=%d,%d queue=%08lx after=%d\n",
        name, first, second, mask, !!GetInputState());
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out = fopen("C:\\INPUT.TXT", "w");
    HWND w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCapture(w);
    SetCursorPos(100, 100);
    Sleep(15000);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCapture(w);
    drain();
    sample(out, "empty");
    mouse_event(MOUSEEVENTF_MOVE, 10, 0, 0, 0);
    sample(out, "move");
    keybd_event('A', 30, 0, 0);
    sample(out, "move+key");
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    drain();
    mouse_event(MOUSEEVENTF_MOVE, 10, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    sample(out, "move+button");
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    drain();
    ReleaseCapture();
    DestroyWindow(w);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
