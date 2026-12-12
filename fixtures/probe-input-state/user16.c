#include <windows.h>
#include <stdio.h>

static void settle(DWORD ms)
{
    DWORD start = GetTickCount();
    do {
        Yield();
    } while (GetTickCount() - start < ms);
}

static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    GetQueueStatus(QS_ALLINPUT);
}

static void sample(FILE *out, const char *name)
{
    MSG msg;
    int first = !!GetInputState();
    int second = !!GetInputState();
    DWORD status = GetQueueStatus(QS_KEY | QS_MOUSE);
    fprintf(out, "%s input=%d,%d queue=%08lx records", name,
        first, second, status);
    while (PeekMessage(&msg, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE))
        fprintf(out, " %04x/%04x", msg.message, msg.wParam);
    while (PeekMessage(&msg, NULL, WM_MOUSEFIRST, WM_MOUSELAST, PM_REMOVE))
        fprintf(out, " %04x/%04x", msg.message, msg.wParam);
    fputc('\n', out);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    DWORD start = GetTickCount();
    HWND w;
    FILE *out;
    while (GetTickCount() - start < 16000)
        settle(100);
    out = fopen("C:\\PROBE.TXT", "w");
    w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetActiveWindow(w);
    SetFocus(w);
    SetCapture(w);
    settle(100);
    drain();
    SetCursorPos(100, 100);
    settle(100);
    sample(out, "move");
    fclose(out);
    out = fopen("C:\\PROBE.TXT", "a");
    fprintf(out, "inject keys=%d\n",
        WinExec("C:\\INJECT.EXE k", SW_HIDE) > 31);
    settle(750);
    sample(out, "two keys");
    WinExec("C:\\INJECT.EXE r", SW_HIDE);
    settle(750);
    drain();
    fprintf(out, "inject mixed=%d\n",
        WinExec("C:\\INJECT.EXE m", SW_HIDE) > 31);
    settle(750);
    sample(out, "key and button");
    WinExec("C:\\INJECT.EXE r", SW_HIDE);
    settle(750);
    drain();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
