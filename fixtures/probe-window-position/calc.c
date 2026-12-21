#include <windows.h>
static HANDLE file;

static void record(const char *msg, const RECT *r) {
    char buf[128];
    DWORD n;
    int len = wsprintfA(buf, "%s %d %d %d %d\r\n", msg,
                        r->left, r->top, r->right, r->bottom);
    WriteFile(file, buf, len, &n, NULL);
}

static LRESULT CALLBACK observe(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_NCCALCSIZE && !w) {
        RECT r;
        LRESULT result;
        record("input", (RECT *)l);
        if (GetWindowRect(h, &r)) record("during", &r);
        result = DefWindowProcA(h, m, w, l);
        record("output", (RECT *)l);
        return result;
    }
    return DefWindowProcA(h, m, w, l);
}

static void trial(HWND parent, DWORD style, int x, int y, int width, int height) {
    RECT r = {x, y, width, height};
    HWND h;
    record("request", &r);
    h = CreateWindowA("Calc", "", style, x, y, width, height, parent, 0,
                      GetModuleHandleA(NULL), NULL);
    if (!h) return;
    if (GetWindowRect(h, &r)) record("window", &r);
    if (GetClientRect(h, &r)) record("client", &r);
    DestroyWindow(h);
}

void start(void) {
    static WNDCLASSA wc;
    RECT done = {0, 0, 0, 0};
    HWND parent;
    wc.lpfnWndProc = observe;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "Calc";
    RegisterClassA(&wc);
    file = CreateFileA("C:\\CALC.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    trial(NULL, WS_POPUP, 10, 20, 200, 100);
    trial(NULL, WS_POPUP, 32767, 32767, 200, 100);
    trial(NULL, WS_POPUP | WS_BORDER, 32750, 32750, 200, 100);
    trial(NULL, WS_OVERLAPPEDWINDOW, 65531, -21, 648, 506);
    parent = CreateWindowA("STATIC", "", WS_POPUP, 40, 50, 400, 300, NULL, 0,
                           wc.hInstance, NULL);
    if (parent) {
        trial(parent, WS_CHILD, 32767, 32767, 200, 100);
        trial(parent, WS_CHILD | WS_BORDER, 32700, 32700, 200, 100);
        trial(parent, WS_CHILD, 10, 20, 65536 + 200, 65536 + 100);
        DestroyWindow(parent);
    }
    record("done", &done);
    CloseHandle(file);
    ExitProcess(0);
}
