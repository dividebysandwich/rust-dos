/* GLCTL.EXE: what Glide 2's grSstControl does on a Voodoo3 or Banshee
   to the display and to a DirectDraw object of the same program, in
   the order Apache Longbow's 3dfx version calls them. The program
   opens Glide on its full-screen window (640x480), deactivates it,
   takes DirectDraw's exclusive mode, sets 640x480 at 8 bits and makes
   a primary surface, activates Glide and draws two frames, then
   deactivates it again and tries to restore the primary. At each step
   it logs the display's mode (DirectDraw's GetDisplayMode and GDI's
   GetDeviceCaps) and what IsLost and Restore return. Last, it closes
   Glide and tries again. Loads glide2x.dll and ddraw.dll itself.
   Writes C:\GLCTL\OUT.TXT. Built without the C runtime (build.sh). */
#define COBJMACROS
#include <windows.h>
#include <ddraw.h>

typedef HRESULT(WINAPI *CREATE)(GUID *, LPDIRECTDRAW *, IUnknown *);
typedef void(__stdcall *V0)(void);
typedef int(__stdcall *I1)(DWORD);
typedef int(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);
typedef void(__stdcall *CLEAR)(DWORD, BYTE, WORD);

static HANDLE log;
static HWND win;
static LPDIRECTDRAW dd;
static LPDIRECTDRAWSURFACE pri;
static HMODULE glide;

void *memset(void *d, int c, unsigned n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    } while ((LONG)(end - GetTickCount()) > 0);
}

static FARPROC fn(const char *name)
{
    FARPROC p = GetProcAddress(glide, name);
    if (!p)
        put("no %s\r\n", name);
    return p;
}

/* The display's mode as DirectDraw and GDI see it, and the primary's
   IsLost. */
static void state(const char *step)
{
    HDC dc = GetDC(0);
    put("%s: gdi %dx%dx%d", step, GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES),
        GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(0, dc);
    if (dd) {
        DDSURFACEDESC d;
        HRESULT r;
        memset(&d, 0, sizeof(d));
        d.dwSize = sizeof(d);
        r = IDirectDraw_GetDisplayMode(dd, &d);
        put(", ddraw %08lX %lux%lux%lu", r, d.dwWidth, d.dwHeight,
            d.ddpfPixelFormat.dwRGBBitCount);
    }
    if (pri)
        put(", IsLost %08lX", IDirectDrawSurface_IsLost(pri));
    put("\r\n");
}

static void restore(const char *step)
{
    put("%s: Restore %08lX\r\n", step, IDirectDrawSurface_Restore(pri));
    state(step);
}

/* The program's own DirectDraw object: exclusive mode on the window,
   640x480 at 8 bits, a primary surface. */
static void ddraw(void)
{
    DDSURFACEDESC d;
    CREATE create;
    HRESULT r;
    create = (CREATE)GetProcAddress(LoadLibraryA("ddraw.dll"), "DirectDrawCreate");
    r = create(0, &dd, 0);
    put("DirectDrawCreate %08lX\r\n", r);
    if (r) {
        dd = 0;
        return;
    }
    put("SetCooperativeLevel %08lX\r\n", IDirectDraw_SetCooperativeLevel(dd, win, 0x51));
    put("SetDisplayMode %08lX\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 8));
    memset(&d, 0, sizeof(d));
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    r = IDirectDraw_CreateSurface(dd, &d, &pri, 0);
    put("CreateSurface %08lX\r\n", r);
    if (r)
        pri = 0;
    pump(300);
    state("ddraw mode");
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_ACTIVATEAPP || m == WM_DISPLAYCHANGE)
        put("  message %04X %08lX %08lX\r\n", m, w, l);
    return DefWindowProcA(h, m, w, l);
}

void start(void)
{
    WNDCLASSA wc;
    OPEN open;
    I1 control, select, swap;
    V0 init, close, shutdown;
    CLEAR clear;
    int i, opened;
    /* Run as GLCTLB.EXE (a B in the command line): DirectDraw's mode
       before Glide opens. */
    const char *cl = GetCommandLineA();
    int first = 0;
    while (*cl)
        if (*cl++ == 'B')
            first = 1;

    CreateDirectoryA("C:\\GLCTL", 0);
    log = CreateFileA(first ? "C:\\GLCTL\\OUTB.TXT" : "C:\\GLCTL\\OUT.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "glctl";
    RegisterClassA(&wc);
    win = CreateWindowExA(WS_EX_TOPMOST, "glctl", "glctl", WS_POPUP | WS_VISIBLE, 0, 0,
                          GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), 0, 0,
                          wc.hInstance, 0);
    SetForegroundWindow(win);
    pump(500);
    state("start");

    glide = LoadLibraryA("glide2x.dll");
    put("glide2x.dll %08lX\r\n", (DWORD)glide);
    if (!glide)
        goto end;
    init = (V0)fn("_grGlideInit@0");
    select = (I1)fn("_grSstSelect@4");
    open = (OPEN)fn("_grSstWinOpen@28");
    control = (I1)fn("_grSstControl@4");
    clear = (CLEAR)fn("_grBufferClear@12");
    swap = (I1)fn("_grBufferSwap@4");
    close = (V0)fn("_grSstWinClose@0");
    shutdown = (V0)fn("_grGlideShutdown@0");
    if (!init || !select || !open || !control || !clear || !swap || !close || !shutdown)
        goto end;
    put("order %s\r\n", first ? "ddraw, then glide" : "glide, then ddraw");
    if (first)
        ddraw();
    init();
    select(0);
    opened = open((DWORD)win, 7, 0, 2, 0, 2, 1);
    put("grSstWinOpen %d\r\n", opened);
    pump(300);
    state("open");
    put("grSstControl(DEACTIVATE) %d\r\n", control(2));
    pump(300);
    state("deactivated");
    if (first && pri)
        restore("restore 0");

    if (!first)
        ddraw();

    put("grSstControl(ACTIVATE) %d\r\n", control(1));
    pump(300);
    /* Glide 2 draws nothing safely on a display it didn't open. */
    for (i = 0; opened && i < 2; i++) {
        clear(0x00FF0000, 0, 0xFFFF);
        swap(1);
    }
    pump(300);
    state("activated");

    put("grSstControl(DEACTIVATE) %d\r\n", control(2));
    pump(300);
    state("deactivated again");
    if (pri) {
        restore("restore 1");
        pump(1000);
        restore("restore 2");
    }

    if (opened) {
        close();
        pump(300);
        put("grSstWinClose\r\n");
    }
    state("closed");
    if (pri)
        restore("restore after close");
    shutdown();
    if (pri)
        IDirectDrawSurface_Release(pri);
    pri = 0;
    if (dd) {
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_NORMAL);
        IDirectDraw_Release(dd);
    }
    dd = 0;
    pump(300);
    state("end");
end:
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
