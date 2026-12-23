/* DSFULL.EXE: what IVideoWindow::put_FullScreenMode does to the video
   renderer's window on Windows 98 SE when AutoShow is off, when it is on,
   and when the program has shown or hidden the window itself. Plays
   C:\DSFULL\TEST.AVI, which mkavi.py writes, and logs at each step what
   the interface says and which windows of the process are shown, and the
   messages the program's window gets. Writes C:\DSFULL\DSFULL.TXT. Built
   without the C runtime (build.cmd). */
#define COBJMACROS
#include <windows.h>
#include <dshow.h>

#define NOTIFY (WM_USER + 13)

static HANDLE log;
static HWND main_window;
static char seen[4096];
static int seen_len, full_log;
static IGraphBuilder *graph;
static IMediaControl *control;
static IVideoWindow *video;
static IMediaEventEx *events;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (seen_len < (int)sizeof seen - 16)
        seen_len += wsprintfA(seen + seen_len, " %X", m);
    if (full_log && seen_len < (int)sizeof seen - 40)
        seen_len += wsprintfA(seen + seen_len, "(%X,%X)", wp, lp);
    /* DefWindowProc would wait for a button to go up. */
    if (full_log && m > WM_NCMOUSEMOVE && m <= WM_NCMBUTTONDBLCLK)
        return 0;
    if (m == WM_CLOSE)
        return 0;
    if (m == WM_ACTIVATE && seen_len < (int)sizeof seen - 16)
        seen_len += wsprintfA(seen + seen_len, "(%d)", LOWORD(wp));
    return DefWindowProcA(h, m, wp, lp);
}

static void pump(DWORD ms)
{
    DWORD t = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(5);
    } while (GetTickCount() - t < ms);
}

static const char *who(HWND h)
{
    DWORD pid = 0;
    if (!h)
        return "none";
    if (h == main_window)
        return "main";
    GetWindowThreadProcessId(h, &pid);
    return pid == GetCurrentProcessId() ? "ours" : "other";
}

static void one(HWND h, const char *kind)
{
    char name[64];
    RECT r;
    GetClassNameA(h, name, sizeof name);
    GetWindowRect(h, &r);
    put("    %s %s style %08X ex %08X rect %d,%d,%d,%d\r\n", kind, name,
        GetWindowLongA(h, GWL_STYLE), GetWindowLongA(h, GWL_EXSTYLE), r.left, r.top, r.right,
        r.bottom);
}

static BOOL CALLBACK child(HWND h, LPARAM lp)
{
    (void)lp;
    one(h, "child");
    return TRUE;
}

static BOOL CALLBACK top(HWND h, LPARAM lp)
{
    DWORD pid = 0;
    (void)lp;
    GetWindowThreadProcessId(h, &pid);
    if (pid == GetCurrentProcessId() && (IsWindowVisible(h) || h != main_window)) {
        char name[64];
        /* The process has hidden helper windows of OLE, DirectDraw and
           others: only the video renderer's and shown ones are logged. */
        GetClassNameA(h, name, sizeof name);
        if (IsWindowVisible(h) || lstrcmpiA(name, "VideoRenderer") == 0)
            one(h, IsWindowVisible(h) ? "top shown" : "top hidden");
    }
    return TRUE;
}

/* What the window's interface and USER say now. */
static void pointer(void);

static void state(const char *what)
{
    DWORD written;
    put("  %s: active %s foreground %s at the middle %s screen %dx%d\r\n", what,
        who(GetActiveWindow()), who(GetForegroundWindow()), who(WindowFromPoint(
            (POINT){GetSystemMetrics(SM_CXSCREEN) / 2, GetSystemMetrics(SM_CYSCREEN) / 2})),
        GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    if (video) {
        long mode = 9, visible = 9, show = 9, style = 0;
        HRESULT a = IVideoWindow_get_FullScreenMode(video, &mode);
        HRESULT b = IVideoWindow_get_Visible(video, &visible);
        HRESULT c = IVideoWindow_get_AutoShow(video, &show);
        IVideoWindow_get_WindowStyle(video, &style);
        put("    FullScreenMode %d (%X) Visible %d (%X) AutoShow %d (%X) style %08X\r\n", mode,
            a, visible, b, show, c, style);
    }
    pointer();
    EnumWindows(top, 0);
    EnumChildWindows(main_window, child, 0);
    put("    messages");
    WriteFile(log, seen, seen_len, &written, 0);
    FlushFileBuffers(log);
    put("\r\n");
    seen_len = 0;
}

/* Whether the mouse pointer shows, and where it is. */
static void pointer(void)
{
    CURSORINFO c;
    c.cbSize = sizeof c;
    if (GetCursorInfo(&c))
        put("    pointer shown=%d any=%d arrow=%d\r\n", c.flags, c.hCursor != 0,
            c.hCursor == LoadCursorA(0, (LPCSTR)IDC_ARROW));
}

static const WCHAR *film = L"C:\\DSFULL\\TEST.AVI";

static void open(const char *name)
{
    HRESULT hr;
    put("%s\r\n", name);
    graph = 0;
    control = 0;
    video = 0;
    events = 0;
    hr = CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder,
                          (void **)&graph);
    if (FAILED(hr)) {
        put("  CoCreateInstance %X\r\n", hr);
        ExitProcess(1);
    }
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaEventEx, (void **)&events);
    IGraphBuilder_QueryInterface(graph, &IID_IVideoWindow, (void **)&video);
    hr = IGraphBuilder_RenderFile(graph, film, 0);
    put("  RenderFile %X\r\n", hr);
}

static void owner(void)
{
    put("  put_Owner %X\r\n", IVideoWindow_put_Owner(video, (OAHWND)main_window));
    put("  put_WindowStyle %X\r\n",
        IVideoWindow_put_WindowStyle(video, WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN));
    put("  put_MessageDrain %X\r\n", IVideoWindow_put_MessageDrain(video, (OAHWND)main_window));
    put("  SetNotifyWindow %X\r\n",
        IMediaEventEx_SetNotifyWindow(events, (OAHWND)main_window, NOTIFY, 0));
}

static void auto_show(long on)
{
    put("  put_AutoShow(%d) %X\r\n", on, IVideoWindow_put_AutoShow(video, on));
}

static void visible(long on)
{
    put("  put_Visible(%d) %X\r\n", on, IVideoWindow_put_Visible(video, on));
}

static void full(long on)
{
    put("  put_FullScreenMode(%d) %X\r\n", on, IVideoWindow_put_FullScreenMode(video, on));
}

static void run(void)
{
    HRESULT hr = IMediaControl_Run(control);
    put("  Run %X\r\n", SUCCEEDED(hr) ? 0 : hr);
    pump(700);
}

static void finish(void)
{
    long code = 0;
    HRESULT hr;
    DWORD t = GetTickCount();
    do {
        pump(50);
        hr = IMediaEventEx_WaitForCompletion(events, 0, &code);
    } while (hr != S_OK && GetTickCount() - t < 6000);
    put("  completed with event %d\r\n", code);
}

static void release(void)
{
    if (video)
        IVideoWindow_Release(video);
    video = 0;
    IGraphBuilder_Release(graph);
    IMediaControl_Release(control);
    IMediaEventEx_Release(events);
    state("released, before the queue is emptied");
    pump(400);
    state("released, queue emptied");
}

#define TRY(call) put("    " #call " %X\r\n", call)

/* Every method of IVideoWindow, but SetWindowForeground last. */
static void methods(void)
{
    long a = 0, b = 0, c = 0, d = 0;
    OAHWND w = 0;
    BSTR text = 0;
    IBasicVideo *basic = 0;
    TRY(IVideoWindow_put_Caption(video, L"x"));
    TRY(IVideoWindow_get_Caption(video, &text));
    TRY(IVideoWindow_put_WindowStyle(video, WS_CHILD));
    TRY(IVideoWindow_get_WindowStyle(video, &a));
    TRY(IVideoWindow_put_WindowStyleEx(video, 0));
    TRY(IVideoWindow_get_WindowStyleEx(video, &a));
    TRY(IVideoWindow_put_AutoShow(video, OAFALSE));
    TRY(IVideoWindow_get_AutoShow(video, &a));
    TRY(IVideoWindow_put_WindowState(video, SW_SHOW));
    TRY(IVideoWindow_get_WindowState(video, &a));
    TRY(IVideoWindow_put_BackgroundPalette(video, OAFALSE));
    TRY(IVideoWindow_get_BackgroundPalette(video, &a));
    TRY(IVideoWindow_put_Visible(video, OATRUE));
    TRY(IVideoWindow_get_Visible(video, &a));
    TRY(IVideoWindow_put_Left(video, 1));
    TRY(IVideoWindow_get_Left(video, &a));
    TRY(IVideoWindow_put_Width(video, 100));
    TRY(IVideoWindow_get_Width(video, &a));
    TRY(IVideoWindow_put_Top(video, 1));
    TRY(IVideoWindow_get_Top(video, &a));
    TRY(IVideoWindow_put_Height(video, 100));
    TRY(IVideoWindow_get_Height(video, &a));
    TRY(IVideoWindow_put_Owner(video, 0));
    TRY(IVideoWindow_get_Owner(video, &w));
    TRY(IVideoWindow_put_MessageDrain(video, (OAHWND)main_window));
    w = 0;
    TRY(IVideoWindow_get_MessageDrain(video, &w));
    put("      drain is %s\r\n", who((HWND)w));
    TRY(IVideoWindow_get_BorderColor(video, &a));
    TRY(IVideoWindow_put_BorderColor(video, 0));
    TRY(IVideoWindow_get_FullScreenMode(video, &a));
    TRY(IVideoWindow_put_FullScreenMode(video, OATRUE));
    TRY(IVideoWindow_NotifyOwnerMessage(video, (OAHWND)main_window, WM_PAINT, 0, 0));
    TRY(IVideoWindow_SetWindowPosition(video, 1, 1, 100, 100));
    TRY(IVideoWindow_GetWindowPosition(video, &a, &b, &c, &d));
    TRY(IVideoWindow_GetMinIdealImageSize(video, &a, &b));
    TRY(IVideoWindow_GetMaxIdealImageSize(video, &a, &b));
    TRY(IVideoWindow_GetRestorePosition(video, &a, &b, &c, &d));
    TRY(video->lpVtbl->HideCursor(video, OATRUE));
    a = 9;
    TRY(IVideoWindow_IsCursorHidden(video, &a));
    put("      hidden %d\r\n", a);
    IGraphBuilder_QueryInterface(graph, &IID_IBasicVideo, (void **)&basic);
    if (basic) {
        TRY(IBasicVideo_get_VideoWidth(basic, &a));
        TRY(IBasicVideo_GetVideoSize(basic, &a, &b));
        TRY(IBasicVideo_put_DestinationWidth(basic, 100));
        TRY(IBasicVideo_get_DestinationWidth(basic, &a));
        TRY(IBasicVideo_SetDestinationPosition(basic, 0, 0, 100, 100));
        TRY(IBasicVideo_GetDestinationPosition(basic, &a, &b, &c, &d));
        TRY(IBasicVideo_SetDefaultDestinationPosition(basic));
        TRY(IBasicVideo_IsUsingDefaultDestination(basic));
        TRY(IBasicVideo_SetSourcePosition(basic, 0, 0, 100, 100));
        TRY(IBasicVideo_SetDefaultSourcePosition(basic));
        IBasicVideo_Release(basic);
    }
    TRY(IVideoWindow_SetWindowForeground(video, OATRUE));
}

static HWND renderer;

static BOOL CALLBACK find(HWND h, LPARAM lp)
{
    char name[64];
    (void)lp;
    GetClassNameA(h, name, sizeof name);
    if (lstrcmpiA(name, "VideoRenderer") == 0)
        renderer = h;
    return TRUE;
}

/* Which messages the renderer's window passes on to the message drain:
   each is posted to it, and the program's window logs what comes. */
static void drained(void)
{
    static const UINT list[] = {
        WM_KEYDOWN, WM_KEYUP, WM_CHAR, WM_DEADCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_SYSCHAR,
        WM_SYSDEADCHAR, WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_RBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP,
        WM_MBUTTONDBLCLK, WM_MOUSEWHEEL, WM_NCMOUSEMOVE, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
        WM_NCLBUTTONDBLCLK, WM_NCRBUTTONDOWN, WM_NCRBUTTONUP, WM_NCRBUTTONDBLCLK,
        WM_NCMBUTTONDOWN, WM_NCMBUTTONUP, WM_NCMBUTTONDBLCLK, WM_MOUSEACTIVATE, WM_COMMAND, WM_TIMER, WM_USER + 99};
    int i;
    DWORD w;
    renderer = 0;
    EnumWindows(find, 0);
    EnumChildWindows(main_window, find, 0);
    pump(100);
    for (i = 0; i < sizeof list / sizeof list[0]; i++) {
        seen_len = 0;
        full_log = 1;
        /* A frame's message says HTCLIENT, which starts no sizing. */
        PostMessageA(renderer, list[i], list[i] < WM_KEYDOWN ? HTCLIENT : 0x11, 0x00020003);
        pump(60);
        full_log = 0;
        put("    posted %X:", list[i]);
        WriteFile(log, seen, seen_len, &w, 0);
        FlushFileBuffers(log);
        put("\r\n");
    }
    /* A key that TranslateMessage makes a character of, and a message
       that is sent. */
    seen_len = 0;
    full_log = 1;
    PostMessageA(renderer, WM_KEYDOWN, 'A', 0x001E0001);
    pump(60);
    PostMessageA(renderer, WM_KEYUP, 'A', 0xC01E0001);
    pump(60);
    full_log = 0;
    put("    posted key A:");
    WriteFile(log, seen, seen_len, &w, 0);
    FlushFileBuffers(log);
    put("\r\n");
    seen_len = 0;
    full_log = 1;
    SendMessageA(renderer, WM_KEYUP, 0x11, 0x00020003);
    pump(60);
    full_log = 0;
    put("    sent %X:", WM_KEYUP);
    WriteFile(log, seen, seen_len, &w, 0);
    FlushFileBuffers(log);
    put("\r\n");
    seen_len = 0;
}

/* What a WM_CLOSE posted to the film's window does, such as Alt+F4's: the
   events that come, and whether the graph still runs. */
static void closed(void)
{
    long code, a, b;
    OAFilterState running = 9;
    renderer = 0;
    EnumWindows(find, 0);
    EnumChildWindows(main_window, find, 0);
    while (IMediaEventEx_GetEvent(events, &code, &a, &b, 0) == S_OK)
        ;
    PostMessageA(renderer, WM_CLOSE, 0, 0);
    pump(500);
    put("  WM_CLOSE posted, the window is there: %d\r\n", !!IsWindow(renderer));
    while (IMediaEventEx_GetEvent(events, &code, &a, &b, 0) == S_OK)
        put("    event %X (%X, %d)\r\n", code, a, !!b);
    put("    GetState %X", IMediaControl_GetState(control, 0, &running));
    put(" state %d\r\n", running);
    state("closed");
    full(OAFALSE);
    state("full-screen off");
}

/* A key and a click of the devices while the program takes only the
   messages of its own window. */
static void only_main(void)
{
    DWORD t, w;
    MSG m;
    seen_len = 0;
    keybd_event(VK_SPACE, 0x39, 0, 0);
    keybd_event(VK_SPACE, 0x39, KEYEVENTF_KEYUP, 0);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    for (t = GetTickCount(); GetTickCount() - t < 500; Sleep(5))
        while (PeekMessageA(&m, main_window, 0, 0, PM_REMOVE)) {
            if (m.message == WM_KEYDOWN || m.message == WM_LBUTTONDOWN)
                put("    took %X, key state %d\r\n", m.message,
                    GetKeyState(m.message == WM_KEYDOWN ? VK_SPACE : VK_LBUTTON) < 0);
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
    put("    main got");
    WriteFile(log, seen, seen_len, &w, 0);
    put("\r\n");
    seen_len = 0;
}

/* Takes the messages of the program's window only, for `ms`, and logs
   them with their parameters. */
static void main_only(const char *what, DWORD ms)
{
    DWORD t, w;
    MSG m;
    for (t = GetTickCount(); GetTickCount() - t < ms; Sleep(5))
        while (PeekMessageA(&m, main_window, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
    put("    %s:", what);
    WriteFile(log, seen, seen_len, &w, 0);
    put("\r\n      key state A %04X shift %04X button %04X\r\n", (WORD)GetKeyState('A'),
        (WORD)GetKeyState(VK_SHIFT), (WORD)GetKeyState(VK_LBUTTON));
    seen_len = 0;
}

/* Keys, moves and clicks of the devices, one at a time. */
static void devices(void)
{
    main_only("before", 300);
    full_log = 1;
    keybd_event('A', 0x1E, 0, 0);
    main_only("A down", 200);
    keybd_event('A', 0x1E, KEYEVENTF_KEYUP, 0);
    main_only("A up", 200);
    keybd_event(VK_SHIFT, 0x2A, 0, 0);
    main_only("shift down", 200);
    keybd_event('A', 0x1E, 0, 0);
    main_only("A down", 200);
    keybd_event('A', 0x1E, KEYEVENTF_KEYUP, 0);
    keybd_event(VK_SHIFT, 0x2A, KEYEVENTF_KEYUP, 0);
    main_only("both up", 200);
    SetCursorPos(150, 150);
    main_only("moved", 200);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    main_only("button down", 200);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    main_only("button up", 200);
    full_log = 0;
    pump(300);
    state("after the devices");
}

static void drain(void)
{
    put("  put_MessageDrain %X\r\n", IVideoWindow_put_MessageDrain(video, (OAHWND)main_window));
}

static void events_now(void)
{
    long code, a, b;
    OAFilterState running = 9;
    while (IMediaEventEx_GetEvent(events, &code, &a, &b, 0) == S_OK)
        put("    event %X (%X, %d)\r\n", code, a, !!b);
    IMediaControl_GetState(control, 0, &running);
    put("    graph state %d\r\n", running);
}

static HWND film_window(void)
{
    renderer = 0;
    EnumWindows(find, 0);
    EnumChildWindows(main_window, find, 0);
    return renderer;
}

static void wait_closed(DWORD timeout)
{
    long code = 0, state_code;
    HRESULT hr;
    DWORD t;
    run();
    PostMessageA(film_window(), WM_CLOSE, 0, 0);
    pump(300);
    t = GetTickCount();
    hr = IMediaEventEx_WaitForCompletion(events, timeout, &code);
    put("    WaitForCompletion(%d) %X code %X, waited over 200 ms: %d\r\n", timeout, hr, code,
        GetTickCount() - t > 200);
    events_now();
    (void)state_code;
}

/* The destination rectangle, and the screen's pixels at the top, a sixth
   down and in the middle: whether each has the film's green. */
static void picture(const char *what)
{
    IBasicVideo *basic = 0;
    long a = -1, b = -1, c = -1, d = -1;
    HDC dc = GetDC(0);
    int w = GetSystemMetrics(SM_CXSCREEN), h = GetSystemMetrics(SM_CYSCREEN);
    IGraphBuilder_QueryInterface(graph, &IID_IBasicVideo, (void **)&basic);
    IBasicVideo_GetDestinationPosition(basic, &a, &b, &c, &d);
    put("    %s: destination %d,%d,%d,%d default %X", what, a, b, c, d,
        IBasicVideo_IsUsingDefaultDestination(basic));
    IBasicVideo_Release(basic);
    put(" film at the top %d, a tenth down %d, middle %d, left edge %d\r\n",
        GetGValue(GetPixel(dc, w / 2, 3)) > 0x20, GetGValue(GetPixel(dc, w / 2, h / 10)) > 0x20,
        GetGValue(GetPixel(dc, w / 2, h / 2)) > 0x20, GetGValue(GetPixel(dc, 3, h / 2)) > 0x20);
    ReleaseDC(0, dc);
}

static void destination(long x, long y, long w, long h)
{
    IBasicVideo *basic = 0;
    IGraphBuilder_QueryInterface(graph, &IID_IBasicVideo, (void **)&basic);
    put("    SetDestinationPosition %X\r\n",
        IBasicVideo_SetDestinationPosition(basic, x, y, w, h));
    IBasicVideo_Release(basic);
}

static void front(HCURSOR cursor)
{
    SetClassLongA(main_window, GCL_HCURSOR, (LONG)cursor);
    SetForegroundWindow(main_window);
    SetCursorPos(320, 240);
    pump(500);
    state("before");
}

static void screen(int w, int h)
{
    static DEVMODEA mode;
    mode.dmSize = sizeof mode;
    mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    mode.dmPelsWidth = w;
    mode.dmPelsHeight = h;
    put("  ChangeDisplaySettings(%d, %d) %d\r\n", w, h, ChangeDisplaySettingsA(&mode, 0));
    pump(1000);
}

static void zero_waits(void)
{
    long code;
    HRESULT hr;
    int i;
    for (i = 0; i < 8; i++) {
        code = 77;
        hr = IMediaEventEx_WaitForCompletion(events, 0, &code);
        put("    WaitForCompletion(0) %X code %X\r\n", hr, code);
    }
    events_now();
}

static DWORD WINAPI closer(void *window)
{
    Sleep(500);
    PostMessageA((HWND)window, WM_CLOSE, 0, 0);
    return 0;
}

static void alt_f4(void)
{
    keybd_event(VK_MENU, 0x38, 0, 0);
    keybd_event(VK_F4, 0x3E, 0, 0);
    keybd_event(VK_F4, 0x3E, KEYEVENTF_KEYUP, 0);
    keybd_event(VK_MENU, 0x38, KEYEVENTF_KEYUP, 0);
}

static void size(const WCHAR *name, const char *text)
{
    film = name;
    open(text);
    run();
    full(OATRUE);
    pump(200);
    picture("full-screen");
    full(OAFALSE);
    release();
}

/* WM_SYSKEYDOWN of F4 for DefWindowProc: which window gets SC_CLOSE. */
static void f4(const char *what, HWND to, HWND other, HWND child, LPARAM lp)
{
    MSG m;
    int n = 0;
    HWND active = GetActiveWindow();
    pump(200);
    DefWindowProcA(to, WM_SYSKEYDOWN, VK_F4, lp);
    while (PeekMessageA(&m, 0, WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE)) {
        put("    %s: active %s, WM_SYSCOMMAND %X to %s\r\n", what,
            active == main_window ? "main" : active == other ? "other" : active ? "?" : "none",
            m.wParam, m.hwnd == main_window ? "main" : m.hwnd == other ? "other"
            : m.hwnd == child ? "child" : "?");
        n++;
    }
    if (!n)
        put("    %s: active %s, nothing\r\n", what,
            active == main_window ? "main" : active == other ? "other" : active ? "?" : "none");
}

static void sys_keys(void)
{
    WNDCLASSA wc = {0};
    HWND other, child, fixed;
    HINSTANCE us = GetModuleHandleA(0);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = us;
    wc.lpszClassName = "DsNoClose";
    wc.style = CS_NOCLOSE;
    RegisterClassA(&wc);
    other = CreateWindowExA(0, "STATIC", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 200,
                            100, 0, 0, us, 0);
    child = CreateWindowExA(0, "STATIC", "Child", WS_CHILD | WS_VISIBLE, 5, 5, 50, 20,
                            main_window, 0, us, 0);
    fixed = CreateWindowExA(0, "DsNoClose", "Fixed", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 90, 90,
                            200, 100, 0, 0, us, 0);
    put("DefWindowProc, WM_SYSKEYDOWN, F4\r\n");
    SetForegroundWindow(main_window);
    f4("to main", main_window, other, child, 0x203E0001);
    f4("to its child", child, other, child, 0x203E0001);
    f4("to other", other, other, child, 0x203E0001);
    f4("to main, without Alt's bit", main_window, other, child, 0x003E0001);
    f4("to CS_NOCLOSE", fixed, other, child, 0x203E0001);
    SetForegroundWindow(other);
    f4("to main", main_window, other, child, 0x203E0001);
    f4("to main's child", child, other, child, 0x203E0001);
    SetForegroundWindow(fixed);
    f4("CS_NOCLOSE active, to main", main_window, other, child, 0x203E0001);
    f4("CS_NOCLOSE active, to itself", fixed, other, child, 0x203E0001);
    ShowWindow(fixed, SW_HIDE);
    ShowWindow(other, SW_HIDE);
    ShowWindow(main_window, SW_HIDE);
    pump(300);
    f4("all hidden, to main", main_window, other, child, 0x203E0001);
    DestroyWindow(fixed);
    DestroyWindow(child);
    DestroyWindow(other);
    ShowWindow(main_window, SW_SHOWMAXIMIZED);
    SetForegroundWindow(main_window);
    pump(500);
}

static void third_run(void)
{
    HWND second;
    DWORD t, id;
    long code;
    HRESULT hr;
    int i;

    sys_keys();

    open("AC: WaitForCompletion(0) eight times after WM_CLOSE");
    run();
    PostMessageA(film_window(), WM_CLOSE, 0, 0);
    pump(300);
    zero_waits();
    release();
    open("AC: the same, the events taken before WM_CLOSE");
    run();
    events_now();
    PostMessageA(film_window(), WM_CLOSE, 0, 0);
    pump(300);
    zero_waits();
    release();

    open("AD: WM_CLOSE from another thread during WaitForCompletion(INFINITE)");
    run();
    film_window();
    CloseHandle(CreateThread(0, 0, closer, renderer, 0, &id));
    t = GetTickCount();
    code = 77;
    hr = IMediaEventEx_WaitForCompletion(events, INFINITE, &code);
    t = GetTickCount() - t;
    put("    WaitForCompletion %X code %X, over 300 ms %d, over 1200 ms %d\r\n", hr, code,
        t > 300, t > 1200);
    events_now();
    release();

    for (i = 0; i < 2; i++) {
        open(i ? "AE: as W, no owner, a loop for main's messages only"
               : "AE: as W, an owner, a loop for main's messages only");
        if (!i)
            owner();
        full(OATRUE);
        run();
        put("  SetForegroundWindow %d\r\n", SetForegroundWindow(main_window));
        main_only("main in front", 500);
        state("main in front");
        events_now();
        release();
    }
    for (i = 0; i < 2; i++) {
        open(i ? "AF: Alt+F4, a drain, no owner, a loop for main's messages only"
               : "AF: Alt+F4, owner and drain, a loop for main's messages only");
        if (i)
            drain();
        else
            owner();
        full(OATRUE);
        run();
        main_only("before", 300);
        alt_f4();
        main_only("Alt+F4", 500);
        state("Alt+F4");
        events_now();
        release();
    }

    open("AG: another window of the program activated, owner");
    owner();
    full(OATRUE);
    run();
    second = CreateWindowExA(0, "STATIC", "Second", WS_POPUP | WS_VISIBLE, 0, 300, 100, 60, 0, 0,
                             GetModuleHandleA(0), 0);
    SetActiveWindow(second);
    pump(300);
    put("    active second %d\r\n", GetActiveWindow() == second);
    events_now();
    DestroyWindow(second);
    release();

    open("AH: full-screen off and on again, no messages taken between, owner");
    owner();
    full(OATRUE);
    run();
    events_now();
    full(OAFALSE);
    full(OATRUE);
    pump(500);
    state("on again");
    events_now();
    release();

    for (i = 0; i < 3; i++) {
        open(i == 0   ? "AI: the pointer over main and not the film as the mode ends, turned off"
             : i == 1 ? "AI: the same, WM_CLOSE"
                      : "AI: the same, main in front");
        SetCursorPos(500, 400);
        owner();
        put("  SetWindowPosition %X\r\n", IVideoWindow_SetWindowPosition(video, 0, 0, 100, 80));
        full(OATRUE);
        run();
        if (i == 0)
            full(OAFALSE);
        else if (i == 1)
            SendMessageA(film_window(), WM_CLOSE, 0, 0);
        else
            SetForegroundWindow(main_window);
        state("at once");
        pump(300);
        state("later");
        release();
    }

    for (i = 0; i < 2; i++) {
        open(i ? "AJ: SetCursor in the mode, no owner" : "AJ: SetCursor in the mode, owner and drain");
        if (i)
            drain();
        else
            owner();
        full(OATRUE);
        run();
        SetCursor(LoadCursorA(0, (LPCSTR)IDC_ARROW));
        state("SetCursor");
        mouse_event(MOUSEEVENTF_MOVE, 9, 9, 0, 0);
        pump(300);
        state("moved");
        release();
    }

    open("AK: owner, no drain, full-screen, devices");
    put("  put_Owner %X\r\n", IVideoWindow_put_Owner(video, (OAHWND)main_window));
    full(OATRUE);
    run();
    devices();
    release();

    open("AL: Caps Lock, owner and drain, full-screen");
    owner();
    full(OATRUE);
    run();
    main_only("before", 200);
    full_log = 1;
    for (i = 0; i < 2; i++) {
        keybd_event(VK_CAPITAL, 0x3A, 0, 0);
        keybd_event(VK_CAPITAL, 0x3A, KEYEVENTF_KEYUP, 0);
        keybd_event('A', 0x1E, 0, 0);
        keybd_event('A', 0x1E, KEYEVENTF_KEYUP, 0);
        main_only(i ? "Caps Lock off, A" : "Caps Lock on, A", 300);
    }
    full_log = 0;
    release();

    size(L"C:\\DSFULL\\TALL.AVI", "AM: a film of 120x200");
    size(L"C:\\DSFULL\\ODD.AVI", "AM: a film of 324x188");
    size(L"C:\\DSFULL\\BIG.AVI", "AM: a film of 800x480");
    screen(800, 600);
    size(L"C:\\DSFULL\\WIDE.AVI", "AM: a film of 320x176 at 800x600");
    screen(640, 480);
    film = L"C:\\DSFULL\\WIDE.AVI";
    open("AM: a film of 320x176, SetSourcePosition, SetDefaultDestinationPosition");
    run();
    {
        IBasicVideo *basic = 0;
        IGraphBuilder_QueryInterface(graph, &IID_IBasicVideo, (void **)&basic);
        put("    SetSourcePosition %X\r\n", IBasicVideo_SetSourcePosition(basic, 0, 0, 160, 176));
        full(OATRUE);
        pump(200);
        picture("half the source");
        put("    SetDefaultSourcePosition %X\r\n", IBasicVideo_SetDefaultSourcePosition(basic));
        IBasicVideo_SetDestinationPosition(basic, 100, 100, 200, 100);
        put("    SetDefaultDestinationPosition %X\r\n",
            IBasicVideo_SetDefaultDestinationPosition(basic));
        picture("the default destination");
        IBasicVideo_Release(basic);
    }
    full(OAFALSE);
    release();
    film = L"C:\\DSFULL\\TEST.AVI";
}

static void more(void)
{
    int i;

    open("P: released full-screen, the program's window in front, no class cursor");
    front(0);
    owner();
    full(OATRUE);
    run();
    release();
    SetCursorPos(330, 250);
    pump(300);
    state("the mouse moved");

    open("Q: as P, with the arrow as the class cursor");
    front(LoadCursorA(0, (LPCSTR)IDC_ARROW));
    owner();
    full(OATRUE);
    run();
    release();

    open("R: as Q, full-screen turned off instead");
    front(LoadCursorA(0, (LPCSTR)IDC_ARROW));
    owner();
    full(OATRUE);
    run();
    full(OAFALSE);
    state("full-screen off");
    release();
    SetClassLongA(main_window, GCL_HCURSOR, 0);

    open("S: owner and drain, full-screen, devices, a loop for main's messages only");
    owner();
    full(OATRUE);
    run();
    devices();
    release();

    open("T: no owner, a drain, full-screen, the same");
    drain();
    full(OATRUE);
    run();
    devices();
    release();

    open("U: owner and drain, not full-screen, the pointer over the film, the same");
    owner();
    run();
    devices();
    release();

    open("V: WaitForCompletion after WM_CLOSE, not full-screen");
    wait_closed(0);
    release();
    open("V: the same, 1500 ms");
    wait_closed(1500);
    release();
    open("V: the same, full-screen");
    full(OATRUE);
    wait_closed(0);
    release();

    open("W: full-screen, the program's window brought in front");
    owner();
    full(OATRUE);
    run();
    put("  SetForegroundWindow %d\r\n", SetForegroundWindow(main_window));
    pump(500);
    state("main in front");
    events_now();
    full(OAFALSE);
    release();

    open("X: WM_CLOSE sent, owner, not full-screen");
    owner();
    run();
    put("  sent %d\r\n", SendMessageA(film_window(), WM_CLOSE, 0, 0));
    pump(300);
    state("closed");
    events_now();
    release();

    open("Y: Alt+F4, no drain, full-screen");
    full(OATRUE);
    run();
    for (i = 0; i < 2; i++) {
        keybd_event(VK_MENU, 0x38, 0, 0);
        keybd_event(VK_F4, 0x3E, 0, 0);
        keybd_event(VK_F4, 0x3E, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_MENU, 0x38, KEYEVENTF_KEYUP, 0);
        pump(500);
        state("Alt+F4");
        events_now();
        release();
        if (i)
            break;
        open("Y: Alt+F4, owner and drain, full-screen");
        owner();
        full(OATRUE);
        run();
    }

    film = L"C:\\DSFULL\\WIDE.AVI";
    open("Z: a film of 320x176 with a destination rectangle set");
    run();
    destination(10, 20, 100, 50);
    picture("windowed");
    full(OATRUE);
    pump(200);
    picture("full-screen");
    full(OAFALSE);
    pump(200);
    picture("full-screen off");
    release();
    open("Z: the same with the default rectangle");
    run();
    picture("windowed");
    full(OATRUE);
    pump(200);
    picture("full-screen");
    destination(100, 100, 200, 100);
    pump(200);
    picture("a rectangle set");
    full(OAFALSE);
    pump(200);
    picture("full-screen off");
    release();
    film = L"C:\\DSFULL\\TEST.AVI";

    open("AA: at 800x600, full-screen, no owner");
    screen(800, 600);
    state("800x600");
    full(OATRUE);
    run();
    state("running");
    full(OAFALSE);
    state("full-screen off");
    release();
    screen(640, 480);

    third_run();

    /* Last: the film's window may take the press for its frame. */
    open("AB: no owner, a drain, the frame's messages");
    drain();
    run();
    film_window();
    full_log = 1;
    PostMessageA(renderer, WM_NCLBUTTONDOWN, HTCLOSE, 0x00020003);
    PostMessageA(renderer, WM_NCLBUTTONUP, HTCLOSE, 0x00020003);
    main_only("close box", 300);
    PostMessageA(renderer, WM_NCLBUTTONDBLCLK, HTCAPTION, 0x00020003);
    main_only("caption, double click", 300);
    full_log = 0;
    put("    shown %d zoomed %d\r\n", !!IsWindowVisible(renderer), !!IsZoomed(renderer));
    events_now();
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND welcome;
    log = CreateFileA("C:\\DSFULL\\DSFULL.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "DsFull";
    RegisterClassA(&wc);
    main_window = CreateWindowExA(0, "DsFull", "Probe", WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, 0,
                                  0, wc.hInstance, 0);
    ShowWindow(main_window, SW_SHOWMAXIMIZED);
    CoInitialize(0);
    pump(500);
    /* Windows 98's Welcome window opens over the probe. */
    welcome = FindWindowA(0, "Welcome to Windows 98");
    if (welcome)
        PostMessageA(welcome, WM_CLOSE, 0, 0);
    pump(3000);
    SetForegroundWindow(main_window);
    pump(300);
    state("start");

    /* Colin McRae Rally's intro film, call for call. */
    open("A: owner, AutoShow off, full-screen on, Run; hidden and released at the end");
    owner();
    auto_show(OAFALSE);
    state("before full-screen");
    full(OATRUE);
    state("full-screen on");
    run();
    state("running");
    finish();
    state("completed");
    visible(OAFALSE);
    state("put_Visible off");
    put("  put_Owner(0) %X\r\n", IVideoWindow_put_Owner(video, 0));
    state("put_Owner(0)");
    release();

    open("B: owner, AutoShow on, full-screen on, Run, full-screen off");
    owner();
    full(OATRUE);
    state("full-screen on");
    run();
    state("running");
    full(OAFALSE);
    state("full-screen off");
    release();

    open("C: owner, AutoShow off, Run, then full-screen on and off");
    owner();
    auto_show(OAFALSE);
    run();
    state("running");
    full(OATRUE);
    state("full-screen on");
    pump(300);
    full(OAFALSE);
    state("full-screen off");
    release();

    open("D: no owner, AutoShow off, full-screen on, Run, full-screen off");
    auto_show(OAFALSE);
    full(OATRUE);
    state("full-screen on");
    run();
    state("running");
    full(OAFALSE);
    state("full-screen off");
    release();

    open("E: no owner, AutoShow off, shown, full-screen on, Run, full-screen off");
    auto_show(OAFALSE);
    visible(OATRUE);
    full(OATRUE);
    run();
    state("running");
    full(OAFALSE);
    state("full-screen off");
    release();

    open("F: no owner, AutoShow on, full-screen on and off before Run");
    full(OATRUE);
    state("full-screen on");
    full(OAFALSE);
    state("full-screen off");
    run();
    state("running");
    release();

    open("G: no owner, AutoShow on, Run, full-screen on, hidden, full-screen off");
    run();
    full(OATRUE);
    pump(300);
    state("full-screen on");
    visible(OAFALSE);
    state("put_Visible off");
    full(OAFALSE);
    state("full-screen off");
    release();

    open("H: owner and message drain, full-screen on, Run, every method, messages, off");
    owner();
    full(OATRUE);
    run();
    /* The pointer at rest, moved, and at rest again. */
    pump(1000);
    pointer();
    SetCursorPos(200, 200);
    pump(200);
    pointer();
    pump(3000);
    pointer();
    methods();
    pump(100);
    state("after the methods");
    drained();
    full(OAFALSE);
    state("full-screen off");
    release();

    open("I: owner, no message drain, full-screen on, Run, messages");
    put("  put_Owner %X\r\n", IVideoWindow_put_Owner(video, (OAHWND)main_window));
    full(OATRUE);
    run();
    drained();
    release();

    open("J: owner and message drain, not full-screen, Run, messages");
    owner();
    run();
    state("running");
    drained();
    release();

    open("K: as A, with the program's window active first, off at the end");
    owner();
    TRY(IVideoWindow_put_AutoShow(video, OAFALSE));
    SetForegroundWindow(main_window);
    pump(300);
    state("before full-screen");
    full(OATRUE);
    state("full-screen on");
    run();
    state("running");
    full(OAFALSE);
    state("full-screen off");
    release();

    open("L: no owner, Run, the film's window told to close");
    run();
    closed();
    release();

    open("M: no owner, full-screen on, Run, the film's window told to close");
    full(OATRUE);
    run();
    closed();
    release();

    open("N: owner and message drain, full-screen on, Run, the film's window told to close");
    owner();
    full(OATRUE);
    run();
    closed();
    release();

    open("O: owner and message drain, full-screen on, Run, a loop that takes only main's messages");
    owner();
    full(OATRUE);
    run();
    only_main();
    release();

    more();

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
