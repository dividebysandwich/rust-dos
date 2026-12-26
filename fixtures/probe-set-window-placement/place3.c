/* PLACE3.EXE: SetWindowPlacement and ShowWindow past what PLACE2.EXE asks:
   SW_SHOWDEFAULT with several startup commands, rectangles that mix 16-bit
   and 32-bit numbers, other window styles, large commands, minimized
   children, and when WPF_RESTORETOMAXIMIZED counts. Writes PLACE3.TXT
   beside itself. */
#include <windows.h>
#include <stdarg.h>
#include <string.h>

static HANDLE out;
static HINSTANCE self;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static void state(const char *what, HWND h)
{
    RECT r;
    WINDOWPLACEMENT p;
    HWND parent = GetParent(h);
    pump();
    GetWindowRect(h, &r);
    if (GetWindowLongA(h, GWL_STYLE) & WS_CHILD)
        MapWindowPoints(0, parent, (POINT *)&r, 2);
    memset(&p, 0, sizeof p);
    p.length = sizeof p;
    GetWindowPlacement(h, &p);
    put("  %s: iconic %d zoomed %d visible %d rect %d,%d %dx%d | flags %d show %d min %d,%d normal %d,%d %dx%d\r\n",
        what, IsIconic(h) != 0, IsZoomed(h) != 0, IsWindowVisible(h) != 0, r.left, r.top,
        r.right - r.left, r.bottom - r.top, p.flags, p.showCmd, p.ptMinPosition.x,
        p.ptMinPosition.y, p.rcNormalPosition.left, p.rcNormalPosition.top,
        p.rcNormalPosition.right - p.rcNormalPosition.left,
        p.rcNormalPosition.bottom - p.rcNormalPosition.top);
}

static HWND make(DWORD ex, DWORD style, HWND parent)
{
    return CreateWindowExA(ex, "Place3", "Probe", style, 50, 60, 200, 150, parent, 0, self, 0);
}

static void place(HWND h, int cmd, int flags, int x, int y, int l, int t, int r, int b)
{
    WINDOWPLACEMENT p;
    p.length = sizeof p;
    p.showCmd = cmd;
    p.flags = flags;
    p.ptMinPosition.x = x;
    p.ptMinPosition.y = y;
    p.ptMaxPosition.x = p.ptMaxPosition.y = -1;
    SetRect(&p.rcNormalPosition, l, t, r, b);
    SetWindowPlacement(h, &p);
}

static void started(void)
{
    HWND h = make(0, WS_OVERLAPPEDWINDOW, 0);
    ShowWindow(h, SW_SHOWDEFAULT);
    state("ShowWindow 10", h);
    ShowWindow(h, SW_SHOWDEFAULT);
    state("ShowWindow 10 again", h);
    DestroyWindow(h);
    h = make(0, WS_OVERLAPPEDWINDOW, 0);
    place(h, SW_SHOWDEFAULT, 0, 0, 0, 30, 40, 230, 190);
    state("SetWindowPlacement 10", h);
    DestroyWindow(h);
}

static void start(const char *path, int how)
{
    char line[MAX_PATH + 8];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (how >= 0) {
        si.dwFlags = STARTF_USESHOWWINDOW;
        si.wShowWindow = how;
    }
    wsprintfA(line, "\"%s\" child", path);
    put("started with show command %d\r\n", how);
    if (!CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        put("  CreateProcess failed %d\r\n", GetLastError());
        return;
    }
    WaitForSingleObject(pi.hProcess, 20000);
    SetFilePointer(out, 0, 0, FILE_END);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmdline, int show)
{
    static const int back[] = { 1, 4, 9, 10 };
    static const int large[] = { 0x10001, 0x1000A, 0x1000B, 0x10003, -1, 13, 256 };
    char path[MAX_PATH], text[MAX_PATH];
    WNDCLASSA wc;
    HWND h, o, c[3];
    int i, j, n, child = strstr(cmdline, "child") != 0;

    self = inst;
    n = GetModuleFileNameA(0, path, MAX_PATH);
    lstrcpyA(text, path);
    lstrcpyA(text + n - 3, "TXT");
    out = CreateFileA(text, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      child ? OPEN_EXISTING : CREATE_ALWAYS, 0, 0);
    if (child)
        SetFilePointer(out, 0, 0, FILE_END);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = inst;
    wc.lpszClassName = "Place3";
    RegisterClassA(&wc);
    if (child) {
        started();
        CloseHandle(out);
        return 0;
    }
    start(path, -1);
    for (i = 0; i < 5; i++)
        start(path, i);
    start(path, 7);

    put("mixed rectangle 65531,65515 to 200,150\r\n");
    h = make(0, WS_OVERLAPPEDWINDOW, 0);
    place(h, 1, 0, 0, 0, 65531, 65515, 200, 150);
    state("placed", h);
    put("rectangle 10,20 to 65536+210,65536+170\r\n");
    place(h, 1, 0, 0, 0, 10, 20, 65746, 65706);
    state("placed", h);
    DestroyWindow(h);

    put("styles, placed at 2000,3000\r\n");
    o = make(0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
    h = make(0, WS_POPUP, 0);
    place(h, 1, 0, 0, 0, 2000, 3000, 2200, 3150);
    state("popup", h);
    DestroyWindow(h);
    h = make(0, WS_POPUP | WS_CAPTION, o);
    place(h, 1, 0, 0, 0, 2000, 3000, 2200, 3150);
    state("owned popup", h);
    DestroyWindow(h);
    h = make(WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, 0);
    place(h, 1, 0, 0, 0, 2000, 3000, 2200, 3150);
    state("tool window", h);
    ShowWindow(h, SW_MINIMIZE);
    state("tool window, minimized", h);
    DestroyWindow(h);
    h = make(WS_EX_TOPMOST, WS_POPUP, 0);
    place(h, 1, 0, 0, 0, 2000, 3000, 2200, 3150);
    state("topmost popup", h);
    DestroyWindow(h);
    DestroyWindow(o);

    put("large commands on a hidden window\r\n");
    for (i = 0; i < sizeof large / sizeof large[0]; i++) {
        h = make(0, WS_OVERLAPPEDWINDOW, 0);
        wsprintfA(text, "ShowWindow %X", large[i]);
        ShowWindow(h, large[i]);
        state(text, h);
        DestroyWindow(h);
        h = make(0, WS_OVERLAPPEDWINDOW, 0);
        wsprintfA(text, "SetWindowPlacement %X", large[i]);
        place(h, large[i], 0, 0, 0, 30, 40, 230, 190);
        state(text, h);
        DestroyWindow(h);
    }

    put("the flag of a window minimized from its maximized size\r\n");
    for (i = 0; i < 4; i++)
        for (j = 0; j < 4; j++) {
            h = make(0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
            if (j < 2)
                ShowWindow(h, SW_SHOWMAXIMIZED);
            ShowWindow(h, SW_MINIMIZE);
            place(h, back[i], j & 1 ? 2 : 0, 0, 0, 30, 40, 230, 190);
            wsprintfA(text, "minimized from %s, command %d, flags %d",
                      j < 2 ? "maximized" : "normal", back[i], j & 1 ? 2 : 0);
            state(text, h);
            ShowWindow(h, SW_MINIMIZE);
            ShowWindow(h, SW_RESTORE);
            state("minimized and restored", h);
            DestroyWindow(h);
        }
    put("flags 2 with commands that minimize\r\n");
    for (i = 0; i < 3; i++) {
        static const int down[] = { 2, 6, 7 };
        h = make(0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
        place(h, down[i], 2, 0, 0, 30, 40, 230, 190);
        wsprintfA(text, "command %d", down[i]);
        state(text, h);
        ShowWindow(h, SW_RESTORE);
        state("restored", h);
        DestroyWindow(h);
    }
    put("a window that keeps the flag at its normal size\r\n");
    for (i = 0; i < 3; i += 2) {
        h = make(0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
        ShowWindow(h, SW_SHOWMAXIMIZED);
        ShowWindow(h, SW_RESTORE);
        state("maximized and restored", h);
        place(h, 1, i, 0, 0, 30, 40, 230, 190);
        state(i ? "placed with flags 2" : "placed with flags 0", h);
        place(h, 3, 2, 0, 0, 30, 40, 230, 190);
        ShowWindow(h, SW_RESTORE);
        state("maximized with flags 2 and restored", h);
        DestroyWindow(h);
    }

    put("minimized children\r\n");
    o = make(0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
    SetWindowPos(o, 0, 20, 20, 400, 300, SWP_NOZORDER);
    for (i = 0; i < 3; i++) {
        c[i] = make(0, WS_CHILD | WS_OVERLAPPEDWINDOW | WS_VISIBLE, o);
        ShowWindow(c[i], SW_MINIMIZE);
        wsprintfA(text, "child %d minimized", i);
        state(text, c[i]);
    }
    ShowWindow(c[1], SW_RESTORE);
    state("child 1 restored", c[1]);
    ShowWindow(c[1], SW_MINIMIZE);
    state("child 1 minimized again", c[1]);
    ShowWindow(c[0], SW_RESTORE);
    ShowWindow(c[1], SW_RESTORE);
    ShowWindow(c[0], SW_MINIMIZE);
    ShowWindow(c[1], SW_MINIMIZE);
    state("child 0 restored and minimized", c[0]);
    state("child 1 the same after it", c[1]);
    SetWindowPos(o, 0, 20, 20, 400, 200, SWP_NOZORDER);
    state("child 2 in a lower parent", c[2]);
    ShowWindow(c[2], SW_RESTORE);
    ShowWindow(c[2], SW_MINIMIZE);
    state("child 2 minimized again there", c[2]);
    place(c[2], 2, 1, 15, 25, 5, 6, 105, 86);
    state("minimized child 2 placed at 15,25", c[2]);
    place(c[2], 1, 0, 16, 26, 5, 6, 105, 86);
    state("child 2 normal, flags 0", c[2]);
    ShowWindow(c[2], SW_MINIMIZE);
    state("child 2 minimized after it", c[2]);
    place(c[2], 2, 0, 17, 27, 5, 6, 105, 86);
    state("minimized child 2 placed with flags 0", c[2]);
    ShowWindow(o, SW_MINIMIZE);
    DestroyWindow(c[0]);
    c[0] = make(0, WS_CHILD | WS_OVERLAPPEDWINDOW | WS_VISIBLE, o);
    ShowWindow(c[0], SW_MINIMIZE);
    state("a new child minimized in the minimized parent", c[0]);
    ShowWindow(o, SW_RESTORE);
    state("after the parent's restore", c[0]);
    DestroyWindow(c[1]);
    c[1] = make(0, WS_CHILD | WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MINIMIZE, o);
    state("a child created minimized", c[1]);
    DestroyWindow(o);
    put("done\r\n");
    CloseHandle(out);
    return 0;
}
