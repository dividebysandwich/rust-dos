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
    return !current ? "none" : current == mine ? "own" : "other";
}

static void record(const char *step, HWND w, HRESULT hr)
{
    char buf[192];
    wsprintfA(buf, "%s hr=%08lX fg=%s active=%s focus=%s visible=%d",
        step, hr, who(GetForegroundWindow(), w), who(GetActiveWindow(), w),
        who(GetFocus(), w), IsWindowVisible(w));
    line(buf);
}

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
    if (mode == 'f') {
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

static void launch(int keep, char mode)
{
    PROCESS_INFORMATION pi;
    char cmd[80];
    HWND w = CreateWindowExA(0, wc.lpszClassName, "launcher",
        WS_VISIBLE | WS_POPUP, 0, 0, 320, 240, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(w);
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
    wc.lpfnWndProc = DefWindowProcA;
    wc.lpszClassName = "FocusProbe";
    RegisterClassA(&wc);
    si.cb = sizeof(si);
    if (*cmd == ' ' && (cmd[1] == 'a' || cmd[1] == 'd' || cmd[1] == 'p' || cmd[1] == 'f')) {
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
        line("done");
    }
    ExitProcess(0);
}
