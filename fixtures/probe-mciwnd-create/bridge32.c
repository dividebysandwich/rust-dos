#define STRICT
#include <windows.h>
#include <stdio.h>

#define GET_DEVICE (WM_USER + 100)
#define GET_DEST (WM_USER + 142)
#define PUT_DEST (WM_USER + 143)
#define STYLE 0x400A
#define ID_BRIDGE 42
typedef HWND (_cdecl *CreateMci)(HWND, HINSTANCE, DWORD, LPCSTR);

typedef BOOL (WINAPI *RegisterMci)(void);

static HWND nested;
static unsigned child_notifies;
static unsigned control_notifies;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PARENTNOTIFY && LOWORD(wp) == WM_CREATE) {
        char name[32] = "";
        GetClassNameA((HWND)lp, name, sizeof(name));
        if (lstrcmpiA(name, "MCIWndClass") != 0) {
            ++child_notifies;
        } else if (++control_notifies == 1) {
            nested = CreateWindowA("MCIWndClass", "", WS_POPUP | STYLE,
                                   0, 0, 32, 32, 0, 0, 0,
                                   (LPVOID)"C:\\PRB\\SECOND.AVI");
        }
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HWND host, bridge, parent, outer = 0;
    HMODULE vfw;
    RegisterMci reg;
    CreateMci create;
    WNDCLASSA wc;
    FILE *log;
    LRESULT set = -1, get = -1;
    struct {
        unsigned long before;
        RECT rect;
        unsigned long after;
    } area = {0x11223344UL, {1, 2, 17, 14}, 0x55667788UL};
    (void)prev; (void)cmd; (void)show;

    host = FindWindowA("PrbBridgeHost", "PrbBridgeHost");
    log = fopen("C:\\PRB\\BR16.TXT", "ab");
#ifndef PROBE_NEW_CASES_ONLY
    bridge = host ? GetDlgItem(host, ID_BRIDGE) : 0;
    if (bridge) {
        set = SendMessageA(bridge, PUT_DEST, 0, (LPARAM)&area.rect);
        SetRect(&area.rect, 90, 91, 92, 93);
        get = SendMessageA(bridge, GET_DEST, 0, (LPARAM)&area.rect);
    }
    if (log) {
        fprintf(log, "cross_win32: bridge=%d put=%ld get=%ld geometry=%d guards=%d\r\n",
                bridge != 0, (long)set, (long)get,
                area.rect.left == 1 && area.rect.top == 2 &&
                area.rect.right == 17 && area.rect.bottom == 14,
                area.before == 0x11223344UL && area.after == 0x55667788UL);
    }

#endif

    vfw = LoadLibraryA("MSVFW32.DLL");
    reg = vfw ? (RegisterMci)GetProcAddress(vfw, "MCIWndRegisterClass") : 0;
    create = vfw ? (CreateMci)GetProcAddress(vfw, "MCIWndCreateA") : 0;
    if (reg && reg() && create) {
        ZeroMemory(&wc, sizeof(wc));
        wc.hInstance = inst;
        wc.lpfnWndProc = parent_proc;
        wc.lpszClassName = "PrbNestedHost";
        RegisterClassA(&wc);
        parent = CreateWindowA(wc.lpszClassName, "", WS_POPUP, 0, 0, 100, 100,
                               0, 0, inst, 0);
        outer = create(parent, 0, STYLE, "C:\\PRB\\THIRD.AVI");
    }
    if (log) {
        fprintf(log, "nested_win32: video_child=%u control=%u outer_device=%d nested_device=%d\r\n",
                child_notifies, control_notifies,
                outer && SendMessageA(outer, GET_DEVICE, 0, 0),
                nested && SendMessageA(nested, GET_DEVICE, 0, 0));
        fclose(log);
    }
    if (host)
        PostMessageA(host, WM_CLOSE, 0, 0);
    return 0;
}
