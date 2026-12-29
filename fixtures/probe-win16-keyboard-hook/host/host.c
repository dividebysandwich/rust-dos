#define WIN32_LEAN_AND_MEAN
#include <windows.h>

extern DWORD WINAPI LoadLibrary16(LPCSTR);
extern DWORD WINAPI GetProcAddress16(DWORD, LPCSTR);
typedef BOOL (WINAPI *Callback16)(DWORD, DWORD, DWORD, void *, DWORD *);

static LRESULT CALLBACK window_proc(HWND window, UINT msg, WPARAM key, LPARAM bits)
{
    if (msg == WM_KEYDOWN && key == VK_F2) {
        SetTimer(window, 1, 10000, NULL);
        ShowWindow(window, SW_HIDE);
        return 0;
    }
    if (msg == WM_TIMER && key == 1) {
        DestroyWindow(window);
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(window, msg, key, bits);
}

static int run(void)
{
    DWORD written, result = 0;
    HMODULE wow;
    DWORD module, hook;
    Callback16 callback;
    static WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND window;
    MSG msg;
    HANDLE log;

    log = CreateFileA("C:\\KEYHOOK.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log == INVALID_HANDLE_VALUE)
        return 1;
    CloseHandle(log);

    module = LoadLibrary16("C:\\KEYDLL.DLL");
    if (module < 32)
        return 2;
    hook = GetProcAddress16(module, "INSTALL_HOOK");
    wow = LoadLibraryA("WOW32.DLL");
    if (!hook || !wow)
        return 3;
    callback = (Callback16)GetProcAddress(wow, "WOWCallback16Ex");
    if (!callback || !callback(hook, 0, 0, NULL, &result) || !result)
        return 4;
    log = CreateFileA("C:\\KEYHOOK.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log == INVALID_HANDLE_VALUE)
        return 5;
    {
        static const char installed[] = "Win32 host installed hook\r\n";
        WriteFile(log, installed, sizeof(installed) - 1, &written, NULL);
    }
    CloseHandle(log);

    wc.hInstance = instance;
    wc.lpfnWndProc = window_proc;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "KeyHookHost";
    if (!RegisterClassA(&wc))
        return 6;
    window = CreateWindowA(wc.lpszClassName,
                           "Win32 hook host | F2 hides and schedules exit",
                           WS_OVERLAPPEDWINDOW, 50, 50, 420, 160, NULL, NULL,
                           instance, NULL);
    if (!window)
        return 7;
    ShowWindow(window, SW_SHOWNORMAL);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
    return 0;
}

void entry(void)
{
    ExitProcess(run());
}
