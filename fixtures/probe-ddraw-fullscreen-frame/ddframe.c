/* DDFRAME.EXE: what Windows 98 SE does to a window's frame when a
   program clears WS_CAPTION with SetWindowLong (no SWP_FRAMECHANGED)
   and then takes the screen with DirectDraw, as Buckmasters Deer
   Hunting does. Runs the sequence at a 640x480 desktop and at an
   800x600 one. Writes C:\DDFRAME\DDFRAME.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>
#include <ddraw.h>

typedef HRESULT(WINAPI *create_fn)(GUID *, LPDIRECTDRAW *, IUnknown *);

static HANDLE log;
static int rec;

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

/* ZeroMemory without the C runtime's memset. */
static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static void rect(const char *what, const RECT *r)
{
    put("%s %d,%d %d,%d", what, r->left, r->top, r->right, r->bottom);
}

/* Logs the frame and position messages while `rec` is set. */
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (rec) {
        if (m == WM_NCCALCSIZE) {
            RECT *r = (RECT *)l;
            put("  WM_NCCALCSIZE wparam %d: ", (int)w);
            rect("in", r);
            put("\r\n");
            LRESULT res = DefWindowProcA(h, m, w, l);
            put("    out ");
            rect("", r);
            put("\r\n");
            return res;
        }
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED) {
            WINDOWPOS *p = (WINDOWPOS *)l;
            put("  %s %d,%d %dx%d flags %04X\r\n",
                m == WM_WINDOWPOSCHANGING ? "WM_WINDOWPOSCHANGING" : "WM_WINDOWPOSCHANGED",
                p->x, p->y, p->cx, p->cy, p->flags);
        } else if (m == WM_SIZE) {
            put("  WM_SIZE %d %dx%d\r\n", (int)w, LOWORD(l), HIWORD(l));
        } else if (m == WM_MOVE) {
            put("  WM_MOVE %d,%d\r\n", (short)LOWORD(l), (short)HIWORD(l));
        } else if (m == WM_STYLECHANGING || m == WM_STYLECHANGED) {
            STYLESTRUCT *s = (STYLESTRUCT *)l;
            put("  %s %d %08X -> %08X\r\n",
                m == WM_STYLECHANGING ? "WM_STYLECHANGING" : "WM_STYLECHANGED", (int)w,
                s->styleOld, s->styleNew);
        } else if (m == WM_DISPLAYCHANGE) {
            put("  WM_DISPLAYCHANGE %d bpp %dx%d\r\n", (int)w, LOWORD(l), HIWORD(l));
        }
    }
    return DefWindowProcA(h, m, w, l);
}

/* The window's rectangle, client rectangle and client origin on the
   screen, and its style. */
static void state(const char *after, HWND h)
{
    RECT wr, cr;
    POINT o = {0, 0};
    pump();
    GetWindowRect(h, &wr);
    GetClientRect(h, &cr);
    ClientToScreen(h, &o);
    put("after %s: ", after);
    rect("window", &wr);
    put(", ");
    rect("client", &cr);
    put(", client origin %d,%d, style %08X, screen %dx%d\r\n", o.x, o.y,
        GetWindowLongA(h, GWL_STYLE), GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));
}

static void run(create_fn create, int dw, int dh)
{
    DEVMODEA dm;
    LONG cds;
    HWND h;
    LPDIRECTDRAW dd = 0;
    HRESULT hr;

    put("== desktop %dx%d\r\n", dw, dh);
    zero(&dm, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmPelsWidth = dw;
    dm.dmPelsHeight = dh;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    cds = ChangeDisplaySettingsA(&dm, 0);
    put("ChangeDisplaySettings %d, screen %dx%d\r\n", cds, GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));

    /* The game's window: WS_EX_CLIENTEDGE, caption, system menu and
       minimize box, made with no size and then moved to 0,0 640x480. */
    rec = 1;
    put("CreateWindowEx\r\n");
    h = CreateWindowExA(WS_EX_CLIENTEDGE, "ddframe", "ddframe", 0x04CA0121, 0, 0, 0, 0, 0, 0,
                        GetModuleHandleA(0), 0);
    state("CreateWindowEx", h);
    put("MoveWindow 0,0 640x480\r\n");
    MoveWindow(h, 0, 0, 640, 480, FALSE);
    state("MoveWindow", h);
    put("ShowWindow, SetForegroundWindow\r\n");
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    state("ShowWindow", h);
    put("foreground is ours %d\r\n", GetForegroundWindow() == h);

    put("SetWindowLong GWL_STYLE 14000120\r\n");
    SetWindowLongA(h, GWL_STYLE, 0x14000120);
    state("SetWindowLong", h);

    hr = create(0, &dd, 0);
    put("DirectDrawCreate %08X\r\n", hr);
    if (dd) {
        put("SetCooperativeLevel EXCLUSIVE|FULLSCREEN\r\n");
        hr = IDirectDraw_SetCooperativeLevel(dd, h, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        put("= %08X\r\n", hr);
        state("SetCooperativeLevel", h);
        put("SetDisplayMode 640x480x16\r\n");
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
        put("= %08X\r\n", hr);
        state("SetDisplayMode", h);
        put("Release\r\n");
        IDirectDraw_Release(dd);
        state("Release", h);
    }
    rec = 0;
    DestroyWindow(h);
    pump();
    ChangeDisplaySettingsA(0, 0);
}

void start(void)
{
    WNDCLASSA wc;
    HMODULE ddraw;
    create_fn create;

    CreateDirectoryA("C:\\DDFRAME", 0);
    log = CreateFileA("C:\\DDFRAME\\DDFRAME.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    put("screen at start %dx%d, %d bpp\r\n", GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN), GetDeviceCaps(GetDC(0), BITSPIXEL));

    zero(&wc, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "ddframe";
    RegisterClassA(&wc);

    ddraw = LoadLibraryA("ddraw.dll");
    create = ddraw ? (create_fn)GetProcAddress(ddraw, "DirectDrawCreate") : 0;
    put("ddraw.dll %d, DirectDrawCreate %d\r\n", ddraw != 0, create != 0);
    if (create) {
        run(create, 640, 480);
        run(create, 800, 600);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
