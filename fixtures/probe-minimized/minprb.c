/* MINPRB.EXE: what WM_NCHITTEST gives across the caption of a minimized
   window on Windows 98 SE, a top-level one and an MDI child, and whether
   a double click on the caption of a minimized window restores it (Yoda
   Stories' Hide Me!, a window with a minimize box and no maximize box).
   Writes C:\YODAPRB\MINPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

/* The hit test codes at points across the caption of `h`: 4 pixels in
   from the left, the middle, and 8, 24 and 40 pixels in from the right,
   at the middle of the caption's height. */
static void hits(const char *what, HWND h)
{
    RECT r;
    int y, cap = GetSystemMetrics(SM_CYCAPTION);
    int xs[5], i;
    GetWindowRect(h, &r);
    y = r.top + GetSystemMetrics(SM_CYFRAME) + cap / 2;
    xs[0] = r.left + 4;
    xs[1] = (r.left + r.right) / 2;
    xs[2] = r.right - 8;
    xs[3] = r.right - 24;
    xs[4] = r.right - 40;
    put("%s: iconic %d rect %d,%d %dx%d\r\n", what, IsIconic(h), r.left, r.top,
        r.right - r.left, r.bottom - r.top);
    for (i = 0; i < 5; i++) {
        LRESULT hit = SendMessageA(h, WM_NCHITTEST, 0, MAKELPARAM(xs[i], y));
        put("%s: hit at right-%d: %d\r\n", what, r.right - xs[i], (int)hit);
    }
    /* Every second pixel from 64 in from the right to 1, as letters:
       hit test code + 'A' (C caption, D sysmenu, I min, J max, U close, S border). */
    {
        char line[40];
        int n = 0, x;
        for (x = r.right - 64; x < r.right; x += 2)
            line[n++] = (char)('A' + SendMessageA(h, WM_NCHITTEST, 0, MAKELPARAM(x, y)));
        line[n] = 0;
        put("%s: right-64 to right-2: %s\r\n", what, line);
    }
}

static LRESULT CALLBACK frame_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    static HWND client;
    if (m == WM_CREATE) {
        CLIENTCREATESTRUCT cs = {0, 1000};
        client = CreateWindowExA(0, "MDICLIENT", 0, WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                                 0, 0, 0, 0, h, (HMENU)1, GetModuleHandleA(0), &cs);
        return 0;
    }
    return DefFrameProcA(h, client, m, w, l);
}

static LRESULT CALLBACK child_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefMDIChildProcA(h, m, w, l);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND top, frame, client, child;
    MDICREATESTRUCTA mc = {0};
    RECT r;
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE;
    log = CreateFileA("C:\\YODAPRB\\MINPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.lpszClassName = "MinPrb";
    RegisterClassA(&wc);
    wc.lpfnWndProc = frame_proc;
    wc.lpszClassName = "MinFrame";
    RegisterClassA(&wc);
    wc.lpfnWndProc = child_proc;
    wc.lpszClassName = "MinChild";
    RegisterClassA(&wc);

    /* A top-level window with a minimize box and no maximize box. */
    top = CreateWindowExA(0, "MinPrb", "Probe", style, 50, 50, 300, 200, 0, 0,
                          wc.hInstance, 0);
    pump();
    hits("top normal", top);
    ShowWindow(top, SW_MINIMIZE);
    pump();
    hits("top minimized", top);
    GetWindowRect(top, &r);
    DefWindowProcA(top, WM_NCLBUTTONDBLCLK, HTCAPTION,
                   MAKELPARAM((r.left + r.right) / 2, r.top + 8));
    pump();
    put("top: after a caption double click, iconic %d\r\n", IsIconic(top));
    ShowWindow(top, SW_MINIMIZE);
    pump();
    DefWindowProcA(top, WM_NCLBUTTONDBLCLK, HTCLIENT, 0);
    pump();
    put("top: after an HTCLIENT double click, iconic %d\r\n", IsIconic(top));
    DestroyWindow(top);

    /* An MDI child with every box, minimized in its frame. */
    frame = CreateWindowExA(0, "MinFrame", "Frame", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50,
                            400, 300, 0, 0, wc.hInstance, 0);
    client = GetWindow(frame, GW_CHILD);
    mc.szClass = "MinChild";
    mc.szTitle = "Child";
    mc.hOwner = wc.hInstance;
    mc.x = 10;
    mc.y = 10;
    mc.cx = 200;
    mc.cy = 120;
    mc.style = WS_OVERLAPPEDWINDOW;
    child = (HWND)SendMessageA(client, WM_MDICREATE, 0, (LPARAM)&mc);
    pump();
    hits("mdi normal", child);
    ShowWindow(child, SW_MINIMIZE);
    pump();
    hits("mdi minimized", child);
    DestroyWindow(frame);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
