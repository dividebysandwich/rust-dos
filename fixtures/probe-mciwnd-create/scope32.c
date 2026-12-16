#define STRICT
#include <windows.h>
#include <stdio.h>

#define GET_DEVICE (WM_USER + 100)
#define STYLE 0x400A
#define ID_CONTROL 7
#define HOST_CLASS "PrbScopeHost"

typedef BOOL (_cdecl *RegisterMci)(void);

static unsigned control_notifies;
static unsigned child_notifies;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PARENTNOTIFY && LOWORD(wp) == WM_CREATE) {
        char name[32] = "";
        GetClassNameA((HWND)lp, name, sizeof(name));
        if (HIWORD(wp) == ID_CONTROL && lstrcmpiA(name, "MCIWndClass") == 0)
            ++control_notifies;
        else
            ++child_notifies;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HWND host, parent, movie = 0;
    HMODULE vfw;
    RegisterMci reg;
    WNDCLASSA wc;
    FILE *log;
    (void)prev; (void)cmd; (void)show;

    host = FindWindowA(HOST_CLASS, HOST_CLASS);
    vfw = LoadLibraryA("MSVFW32.DLL");
    reg = vfw ? (RegisterMci)GetProcAddress(vfw, "MCIWndRegisterClass") : 0;
    if (reg && reg()) {
        ZeroMemory(&wc, sizeof(wc));
        wc.hInstance = inst;
        wc.lpfnWndProc = parent_proc;
        wc.lpszClassName = "PrbDirectParent";
        RegisterClassA(&wc);
        parent = CreateWindowA(wc.lpszClassName, "", WS_POPUP, 0, 0, 100, 100,
                               0, 0, inst, 0);
        movie = CreateWindowA("MCIWndClass", "", WS_CHILD | STYLE,
                              0, 0, 32, 32, parent, (HMENU)ID_CONTROL, 0,
                              (LPVOID)"C:\\PRB\\SECOND.AVI");
    }
    log = fopen("C:\\PRB\\SCOPE.TXT", "ab");
    if (log) {
        fprintf(log, "direct_win32: control=%u other_child=%u device=%d\r\ndone\r\n",
                control_notifies, child_notifies,
                movie && SendMessageA(movie, GET_DEVICE, 0, 0));
        fclose(log);
    }
    if (host)
        PostMessageA(host, WM_CLOSE, 0, 0);
    return 0;
}
