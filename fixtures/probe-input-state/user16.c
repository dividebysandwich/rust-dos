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

/* A move and one key or button queued, a PM_NOREMOVE peek filtered to
 * keys or buttons, then GetInputState twice. */
static void filtered(FILE *out, const char *name, const char *inject,
    UINT filter)
{
    MSG msg;
    char line[32];
    int got, first, second;
    DWORD status;
    static int x = 100;
    x = x == 100 ? 104 : 100;
    SetCursorPos(x, 100);
    settle(100);
    wsprintf(line, "C:\\INJECT.EXE %s", (LPSTR)inject);
    WinExec(line, SW_HIDE);
    settle(750);
    got = PeekMessage(&msg, NULL, filter, filter, PM_NOREMOVE);
    first = !!GetInputState();
    second = !!GetInputState();
    status = GetQueueStatus(QS_KEY | QS_MOUSE);
    fprintf(out, "%s got=%d input=%d,%d queue=%08lx\n", name, got,
        first, second, status);
    WinExec("C:\\INJECT.EXE r", SW_HIDE);
    settle(750);
    drain();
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
    filtered(out, "move+key, key peek", "a", WM_KEYDOWN);
    filtered(out, "move+button, button peek", "b", WM_LBUTTONDOWN);
    filtered(out, "move+key, button peek", "a", WM_LBUTTONDOWN);
    filtered(out, "move+button, key peek", "b", WM_KEYDOWN);
    {
        MSG msg;
        int got;
        HWND w2 = CreateWindow("STATIC", "Other", WS_VISIBLE | WS_POPUP,
            0, 410, 100, 50, NULL, NULL, inst, NULL);
        SetActiveWindow(w);
        SetFocus(w);
        drain();
        WinExec("C:\\INJECT.EXE a", SW_HIDE);
        settle(750);
        SetFocus(w2);
        got = PeekMessage(&msg, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE);
        fprintf(out, "key, focus moved got=%d", got);
        if (got)
            fprintf(out, " msg=%04x target=%s", msg.message,
                msg.hwnd == w2 ? "new" : msg.hwnd == w ? "old" : "other");
        fputc('\n', out);
        WinExec("C:\\INJECT.EXE r", SW_HIDE);
        settle(750);
        drain();
        DestroyWindow(w2);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
