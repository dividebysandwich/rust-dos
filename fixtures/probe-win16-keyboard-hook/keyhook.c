#include <windows.h>
#include <stdio.h>
#include <string.h>

static HHOOK keyboard_hook;
static unsigned phase;
static HTASK owner;

static void append(const char *text)
{
    HFILE log = _lopen("C:\\KEYHOOK.TXT", OF_WRITE | OF_SHARE_DENY_NONE);
    if (log == HFILE_ERROR)
        return;
    _llseek(log, 0, 2);
    _lwrite(log, text, strlen(text));
    _lclose(log);
}

static void record(const char *source, unsigned code, LPARAM bits)
{
    char line[120];
    sprintf(line, "%s phase=%u code=%u task=%s key=%08lX\r\n",
            source, phase, code, GetCurrentTask() == owner ? "owner" : "other",
            (unsigned long)bits);
    append(line);
}

#ifndef KEYHOOK_DLL
LRESULT FAR PASCAL __export observe(int code, WPARAM key, LPARAM bits)
{
    if (code >= 0 && key == VK_F5)
        record("hook", code, bits);
    return CallNextHookEx(keyboard_hook, code, key, bits);
}
#endif

LRESULT FAR PASCAL __export window_proc(
    HWND window, UINT msg, WPARAM key, LPARAM bits)
{
    if (msg == WM_KEYDOWN && key == VK_F2) {
        phase = 2;
        append("hide begin\r\n");
        SetTimer(window, 1, 15000, NULL);
        ShowWindow(window, SW_HIDE);
        append("hide end\r\n");
        return 0;
    }
    if (msg == WM_KEYDOWN && key == VK_F3) {
        phase = 3;
        append("post F5\r\n");
        PostMessage(window, WM_KEYDOWN, VK_F5, 0x003F0001L);
        PostMessage(window, WM_KEYUP, VK_F5, 0xC03F0001L);
        return 0;
    }
    if (msg == WM_KEYDOWN && key == VK_F4) {
        phase = 4;
        append("open Notepad\r\n");
        WinExec("NOTEPAD.EXE", SW_SHOWNORMAL);
        return 0;
    }
    if (msg == WM_TIMER && key == 1) {
        KillTimer(window, 1);
        append("show after hide\r\n");
        ShowWindow(window, SW_SHOWNORMAL);
        return 0;
    }
    if ((msg == WM_KEYDOWN || msg == WM_KEYUP ||
         msg == WM_SYSKEYDOWN || msg == WM_SYSKEYUP) && key == VK_F5)
        record("window", msg, bits);
    if (msg == WM_DESTROY) {
        UnhookWindowsHookEx(keyboard_hook);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProc(window, msg, key, bits);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR tail, int show)
{
    WNDCLASS wc;
    HWND window;
    MSG msg;
    HFILE log;
#ifdef KEYHOOK_DLL
    HINSTANCE hook_module;
    HHOOK (FAR PASCAL *install)(void);
#endif

    (void)previous;
    (void)tail;
    (void)show;
    log = _lcreat("C:\\KEYHOOK.TXT", 0);
    if (log == HFILE_ERROR)
        return 1;
    _lclose(log);

    owner = GetCurrentTask();
    phase = 1;
    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = window_proc;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "KeyHookProbe";
    if (!RegisterClass(&wc))
        return 2;
    window = CreateWindow(wc.lpszClassName,
                          "Hook probe | F2 hide | F3 post | F4 Notepad | F5 key",
                          WS_OVERLAPPEDWINDOW, 50, 50, 480, 160, NULL, NULL,
                          instance, NULL);
    if (!window)
        return 3;
#ifdef KEYHOOK_DLL
    hook_module = LoadLibrary("KEYDLL.DLL");
    if (hook_module < 32) {
        append("load failed\r\n");
        return 4;
    }
    install = (HHOOK (FAR PASCAL *)(void))GetProcAddress(
        hook_module, "INSTALL_HOOK");
    if (!install) {
        append("export missing\r\n");
        return 4;
    }
    keyboard_hook = install();
#else
    keyboard_hook = SetWindowsHookEx(WH_KEYBOARD, (HOOKPROC)observe, instance, 0);
#endif
    if (!keyboard_hook) {
        append("install failed\r\n");
        return 4;
    }
    append("installed\r\n");
    ShowWindow(window, SW_SHOWNORMAL);
    while (GetMessage(&msg, NULL, 0, 0)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
    return 0;
}
