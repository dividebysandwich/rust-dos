/* A launcher waits for a new process whose only window is hidden.
 * Check whether activating it moves the foreground to the child. */
#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>

static const char file[] = "C:\\PRB\\FOCUS.TXT";
static const char exe[] = "C:\\PRB\\FOCUS.EXE";
static WNDCLASSA wc;
static STARTUPINFOA si;

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static const char *who(HWND current, HWND mine)
{
    if (!current)
        return "none";
    if (current == mine)
        return "own";
    if (current == FindWindowA("FocusProbe", "launcher"))
        return "launcher";
    if (current == FindWindowA("FocusProbe", "other"))
        return "sibling";
    if (current == GetDesktopWindow() || current == FindWindowA("Progman", NULL))
        return "desktop";
    return "other";
}

static void record(const char *step, HWND w, HRESULT hr)
{
    char buf[192];
    wsprintfA(buf, "%s hr=%08lX fg=%s active=%s focus=%s visible=%d",
        step, hr, who(GetForegroundWindow(), w), who(GetActiveWindow(), w),
        who(GetFocus(), w), IsWindowVisible(w));
    line(buf);
}

static void click(int x);

static void child(char mode)
{
    IDirectDraw7 *dd = NULL;
    HRESULT hr;
    HWND w = CreateWindowExA(mode == 'p' ? 0 : WS_EX_TOPMOST, wc.lpszClassName, "game",
        0, 0, 0, 640, 480, NULL, NULL, wc.hInstance, NULL);
    if (!w) {
        line("no window");
        return;
    }
    record("child", w, 0);
    if (mode == 'b' || mode == 'u' || mode == 'x') {
        if (mode == 'b') {
            SetActiveWindow(w);
            record("before click", w, 0);
        }
        click(400);
        record("after click", w, 0);
        if (mode == 'x') {
            BOOL ok = SetForegroundWindow(w);
            record(ok ? "after yes" : "after no", w, 0);
        } else {
            SetActiveWindow(w);
            record("after SetActiveWindow", w, 0);
        }
    } else if (mode == 'r') {
        BOOL ok = SetForegroundWindow(w);
        record(ok ? "SetForegroundWindow yes" : "SetForegroundWindow no", w, 0);
    } else if (mode == 'c') {
        HWND button = CreateWindowExA(0, "BUTTON", "ok", WS_VISIBLE | WS_CHILD,
            20, 20, 50, 25, w, NULL, wc.hInstance, NULL);
        SetFocus(button);
        record("control SetFocus", w, 0);
        line(GetFocus() == button ? "focus on control" : "no control focus");
    } else if (mode == 's' || mode == 'v') {
        HWND first = CreateWindowExA(0, wc.lpszClassName, "first",
            WS_POPUP | WS_VISIBLE, 0, 0, 50, 50, NULL, NULL, wc.hInstance, NULL);
        record("first", first, 0);
        DestroyWindow(first);
        record("after first", w, 0);
        if (mode == 'v')
            ShowWindow(w, SW_SHOWNOACTIVATE);
        SetActiveWindow(w);
        record("second SetActiveWindow", w, 0);
        if (mode == 'v') {
            SetWindowPos(w, NULL, 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOACTIVATE |
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            record("after hide", w, 0);
        }
        ShowWindow(w, SW_SHOWNORMAL);
        record("after show", w, 0);
    } else if (mode == 'f') {
        SetFocus(w);
        record("SetFocus", w, 0);
    } else if (mode == 'a' || mode == 'p') {
        SetActiveWindow(w);
        record(mode == 'p' ? "plain SetActiveWindow" : "SetActiveWindow", w, 0);
    } else {
        hr = DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
        record("DirectDrawCreateEx", w, hr);
        if (!dd)
            return;
        hr = IDirectDraw7_SetCooperativeLevel(dd, w,
            DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        record("SetCooperativeLevel", w, hr);
        hr = IDirectDraw7_SetDisplayMode(dd, 640, 480, 16, 0, 0);
        record("SetDisplayMode", w, hr);
        IDirectDraw7_Release(dd);
    }
    DestroyWindow(w);
}

#include "timing.h"

static void sibling(void)
{
    HWND w = CreateWindowExA(0, wc.lpszClassName, "other",
        WS_VISIBLE | WS_POPUP, 340, 0, 160, 160, NULL, NULL, wc.hInstance, NULL);
    MSG msg;
    while (IsWindow(w) && GetMessageA(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_APP) {
        input_step(w, (char)wp);
        return 0;
    }
    if (msg == WM_LBUTTONDOWN)
        line(w == FindWindowA("FocusProbe", "other") ?
            "sibling clicked" : "launcher clicked");
    return DefWindowProcA(w, msg, wp, lp);
}

static void click(int x)
{
    MSG msg;
    int i;
    SetCursorPos(x, 80);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    for (i = 0; i < 10; ++i) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(25);
    }
}

static void launch(int keep, char mode)
{
    PROCESS_INFORMATION pi;
    char cmd[80];
    HWND w = CreateWindowExA(0, wc.lpszClassName, "launcher",
        WS_VISIBLE | WS_POPUP, 0, 0, 320, 240, NULL, NULL, wc.hInstance, NULL);
    HWND other = FindWindowA("FocusProbe", "other");
    if (other)
        SetForegroundWindow(other);
    if (keep != 2)
        SetForegroundWindow(w);
    Sleep(100);
    if (other) {
        click(80);
        if (keep == 2) {
            click(400);
            SetActiveWindow(w);
            record("reactivate launcher", w, 0);
            click(400);
        }
    }
    record("launcher", w, 0);
    if (!keep) {
        DestroyWindow(w);
        record("destroyed", w, 0);
    }
    wsprintfA(cmd, "%s %c", exe, mode);
    if (CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0)
            line("timeout");
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    } else {
        line("no child");
    }
    if (keep)
        DestroyWindow(w);
}

void start(void)
{
    const char *cmd = GetCommandLineA();
    while (*cmd && *cmd != ' ')
        ++cmd;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = proc;
    wc.lpszClassName = "FocusProbe";
    RegisterClassA(&wc);
    si.cb = sizeof(si);
    if (*cmd == ' ' && cmd[1] == 'q') {
        line("newer child");
    } else if (*cmd == ' ' && cmd[1] >= '0' && cmd[1] <= 'Z') {
        trial(cmd[1]);
    } else if (*cmd == ' ' && cmd[1] == 'o') {
        sibling();
    } else if (*cmd == ' ' && cmd[1] >= 'a' && cmd[1] <= 'z') {
        child(cmd[1]);
    } else {
        int i;
        HWND welcome;
        for (i = 0; i < 80; ++i) {
            welcome = FindWindowA("WL98CLASS", NULL);
            if (welcome)
                break;
            Sleep(100);
        }
        if (welcome) {
            PostMessageA(welcome, WM_CLOSE, 0, 0);
            for (i = 0; i < 80 && IsWindow(welcome); ++i)
                Sleep(100);
        }
        launch(0, 'a');
        launch(0, 'p');
        launch(0, 'f');
        launch(0, 'd');
        launch(1, 'a');
        launch(1, 'p');
        launch(1, 'f');
        launch(1, 'd');
        launch(1, 's');
        launch(1, 'v');
        launch(1, 'c');
        {
            PROCESS_INFORMATION pi;
            char childcmd[80];
            wsprintfA(childcmd, "%s o", exe);
            if (CreateProcessA(exe, childcmd, NULL, NULL, FALSE, 0, NULL,
                    NULL, &si, &pi)) {
                HWND other;
                for (i = 0; i < 80; ++i) {
                    other = FindWindowA("FocusProbe", "other");
                    if (other)
                        break;
                    Sleep(100);
                }
                line("launcher destroyed with sibling behind");
                launch(0, 'a');
                launch(0, 'f');
                line("background launcher with sibling in front");
                launch(2, 'b');
                launch(2, 'u');
                launch(2, 'x');
                launch(2, 'r');
                launch(2, 'p');
                launch(2, 'a');
                launch(2, 'f');
                launch(2, 'v');
                launch(2, 's');
                launch(2, 'c');
                launch(2, 'd');
                {
                    const char *m;
                    for (m = "0123456789UKYTRNPQFDLABCE"; *m; ++m)
                        launch(2, *m);
                }
                PostMessageA(other, WM_CLOSE, 0, 0);
                WaitForSingleObject(pi.hProcess, 5000);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
            }
        }
        show_again(0);
        show_again(1);
        line("done");
    }
    ExitProcess(0);
}
