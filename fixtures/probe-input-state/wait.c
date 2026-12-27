#include <windows.h>
#include <stdio.h>
static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
        DispatchMessage(&m);
    }
}
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    MSG m;
    HWND w;
    HANDLE event;
    UINT timer;
    FILE *out = fopen("C:\\CHECK.TXT", "w");
    DWORD result, posted;
    setvbuf(out, NULL, _IONBF, 0);
    Sleep(16000);
    w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetFocus(w);
    SetCapture(w);
    Sleep(200);
    drain();
    GetQueueStatus(QS_ALLINPUT);
    event = CreateEvent(NULL, FALSE, FALSE, NULL);
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    fprintf(out, "fresh=%d\n", !!GetInputState());
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, QS_KEY,
        MWMO_INPUTAVAILABLE | MWMO_WAITALL);
    fprintf(out, "old key unsignaled=%lu\n", result);
    SetEvent(event);
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, QS_KEY,
        MWMO_INPUTAVAILABLE | MWMO_WAITALL);
    fprintf(out, "old key signaled=%lu\n", result);
    fprintf(out, "event afterward=%lu\n", WaitForSingleObject(event, 0));
    timer = SetTimer(NULL, 0, 200, NULL);
    result = WaitMessage();
    posted = PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
    fprintf(out, "wait succeeded=%d posted=%d\n", !!result, !!posted);
    KillTimer(NULL, timer);
    CloseHandle(event);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
