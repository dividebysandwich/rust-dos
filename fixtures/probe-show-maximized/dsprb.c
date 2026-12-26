/* DSPRB.EXE: which window is active on Windows 98 SE after a program
   plays a film in its maximized window through DirectShow, as Formula
   1 (1997) does: the video renderer's window is made a child of the
   program's window, played, then given back to the desktop with
   put_Owner(NULL), the graph is released, and the program calls
   ShowWindow(SW_SHOWMAXIMIZED) on its own window. Logs the active and
   foreground window, whether the renderer's window is there, shown,
   and whose thread it is, at each step. Plays C:\DSPRB\TEST.AVI,
   which mkavi.py writes. Writes C:\DSPRB\DSPRB.TXT. Built without the
   C runtime (build.cmd).
   */
#define COBJMACROS
#include <windows.h>
#include <dshow.h>

static HANDLE log;
static HWND main_window, renderer;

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

static const char *who(HWND h)
{
    if (!h)
        return "none";
    if (h == main_window)
        return "main";
    if (h == renderer)
        return "renderer";
    return "other";
}

static void state(const char *what)
{
    put("%s: active %s foreground %s focus %s", what, who(GetActiveWindow()),
        who(GetForegroundWindow()), who(GetFocus()));
    if (renderer) {
        DWORD tid = GetWindowThreadProcessId(renderer, 0);
        put("; renderer window %d visible %d parent %s thread %s", IsWindow(renderer) != 0,
            IsWindowVisible(renderer) != 0, who(GetParent(renderer)),
            tid == GetCurrentThreadId() ? "mine" : "other");
    }
    put("\r\n");
}

static BOOL CALLBACK find_child(HWND h, LPARAM lp)
{
    (void)lp;
    renderer = h;
    return FALSE;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(h, m, wp, lp);
}

void start(void)
{
    WNDCLASSA wc = {0};
    IGraphBuilder *graph = 0;
    IMediaControl *control = 0;
    IVideoWindow *video = 0;
    HRESULT hr;
    DWORD until;

    log = CreateFileA("C:\\DSPRB\\DSPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "DsPrb";
    RegisterClassA(&wc);
    main_window = CreateWindowExA(0, "DsPrb", "Probe", WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, 0,
                                  0, wc.hInstance, 0);
    ShowWindow(main_window, SW_SHOWMAXIMIZED);
    pump();
    state("shown maximized");

    hr = CoInitialize(0);
    put("CoInitialize %X\r\n", (unsigned)hr);
    hr = CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder,
                          (void **)&graph);
    put("CoCreateInstance %X\r\n", (unsigned)hr);
    if (FAILED(hr))
        goto end;
    hr = IGraphBuilder_RenderFile(graph, L"C:\\DSPRB\\TEST.AVI", 0);
    put("RenderFile %X\r\n", (unsigned)hr);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IVideoWindow, (void **)&video);
    if (FAILED(hr) || !control || !video)
        goto release;
    hr = IVideoWindow_put_Owner(video, (OAHWND)main_window);
    put("put_Owner(main) %X\r\n", (unsigned)hr);
    IVideoWindow_put_WindowStyle(video, WS_CHILD | WS_CLIPSIBLINGS);
    IVideoWindow_SetWindowPosition(video, 0, 0, 200, 150);
    EnumChildWindows(main_window, find_child, 0);
    hr = IMediaControl_Run(control);
    put("Run %X\r\n", (unsigned)hr);
    until = GetTickCount() + 1000;
    while (GetTickCount() < until) {
        pump();
        Sleep(10);
    }
    state("playing");
    hr = IMediaControl_Stop(control);
    put("Stop %X\r\n", (unsigned)hr);
    pump();
    state("stopped");
    hr = IVideoWindow_put_Owner(video, 0);
    put("put_Owner(NULL) %X\r\n", (unsigned)hr);
    state("owner NULL, before the queue is emptied");
    pump();
    state("owner NULL, queue emptied");
release:
    if (video)
        IVideoWindow_Release(video);
    if (control)
        IMediaControl_Release(control);
    put("graph Release %d\r\n", (int)IGraphBuilder_Release(graph));
    state("released, before the queue is emptied");
    Sleep(200);
    state("released, 200 ms later");
end:
    CoUninitialize();
    state("CoUninitialize");
    put("ShowWindow(main, SW_SHOWMAXIMIZED) %d\r\n", ShowWindow(main_window, SW_SHOWMAXIMIZED));
    state("ShowWindow, before the queue is emptied");
    pump();
    state("ShowWindow, queue emptied");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
