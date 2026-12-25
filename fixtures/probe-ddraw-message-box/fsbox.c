/* fsbox.c: a message box over a DirectDraw picture in exclusive
 * full-screen mode with a flipping chain. Is the box in front of the
 * window that DirectDraw made topmost, and is it on the surface that the
 * screen shows? Writes C:\FSBOX.TXT. */
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>

static FILE *out;
static HWND win;
static LPDIRECTDRAW dd;
static LPDIRECTDRAWSURFACE front, back;
static const char *step;
static int count, ticks;
static BOOL gdi_in_box;

static void line(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    vfprintf(out, fmt, args);
    va_end(args);
    fputc('\n', out);
    fflush(out);
}

/* The color at x, y of a surface, in its own format, or what Lock
 * returned. */
static long pixel(LPDIRECTDRAWSURFACE s, int x, int y) {
    DDSURFACEDESC d;
    long color;
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    color = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
    if (color != DD_OK) return color;
    color = *(WORD *)((BYTE *)d.lpSurface + y * d.lPitch + x * 2);
    IDirectDrawSurface_Unlock(s, NULL);
    return color;
}

static void fill(LPDIRECTDRAWSURFACE s, DWORD color) {
    DDBLTFX fx;
    ZeroMemory(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = color;
    IDirectDrawSurface_Blt(s, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

static BOOL CALLBACK order(HWND h, LPARAM l) {
    char name[32];
    (void)l;
    if (IsWindowVisible(h) && count < 4) {
        GetClassName(h, name, sizeof name);
        line("  %d: %s%s", count++, h == win ? "the program's window" : name,
             GetWindowLong(h, GWL_EXSTYLE) & WS_EX_TOPMOST ? ", topmost" : "");
    }
    return TRUE;
}

static void look(const char *when, HWND box) {
    RECT r;
    HDC dc;
    int x, y;
    HWND fg = GetForegroundWindow();
    LPDIRECTDRAWSURFACE gdi = NULL;
    line(" %s", when);
    if (box) {
        GetWindowRect(box, &r);
        x = r.left + 8;
        y = r.bottom - 8;
        line("  box: style %08lX, ex style %08lX, owner %s, %s", GetWindowLong(box, GWL_STYLE),
             GetWindowLong(box, GWL_EXSTYLE),
             !GetWindow(box, GW_OWNER)          ? "none"
             : GetWindow(box, GW_OWNER) == win ? "the program's window"
                                               : "another",
             IsWindowVisible(box) ? "visible" : "not visible");
    } else {
        x = 320;
        y = 240;
    }
    line("  foreground: %s", !fg          ? "none"
                             : fg == win ? "the program's window"
                             : fg == box ? "the box"
                                         : "another");
    count = 0;
    EnumWindows(order, 0);
    dc = GetDC(NULL);
    line("  GetPixel of the screen: %06lX", GetPixel(dc, x, y));
    ReleaseDC(NULL, dc);
    line("  front surface: %04lX, back: %04lX", pixel(front, x, y), pixel(back, x, y));
    IDirectDraw_GetGDISurface(dd, &gdi);
    line("  GDI's surface: %s, screen %dx%d",
         !gdi ? "none" : gdi == front ? "front" : gdi == back ? "back" : "other",
         GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    if (gdi) IDirectDrawSurface_Release(gdi);
}

static VOID CALLBACK tick(HWND h, UINT m, UINT id, DWORD t) {
    HWND box = FindWindow("#32770", "Box");
    (void)h; (void)m; (void)t;
    if ((!box || !IsWindowVisible(box)) && ++ticks < 10) return;
    KillTimer(NULL, id);
    look(step, box);
    if (gdi_in_box) {
        line("  FlipToGDISurface %08lX", IDirectDraw_FlipToGDISurface(dd));
        look("after FlipToGDISurface", box);
    }
    if (box) EndDialog(box, 1);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_ERASEBKGND) return 1;
    return DefWindowProc(h, m, w, l);
}

static void pump(DWORD ms) {
    MSG msg;
    DWORD end = GetTickCount() + ms;
    while ((long)(end - GetTickCount()) > 0) {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessage(&msg);
        }
        Sleep(10);
    }
}

/* A box after `flips` flips from GDI's surface in front, with
 * FlipToGDISurface called while it is open if `gdi`. */
static void box(const char *name, HWND owner, UINT flags, int flips, BOOL gdi) {
    int i, result;
    LPDIRECTDRAWSURFACE shown = NULL;
    line("%s, %d flips%s", name, flips, gdi ? ", FlipToGDISurface in the box" : "");
    SetForegroundWindow(win);
    IDirectDraw_GetGDISurface(dd, &shown);
    if (shown == back) IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
    if (shown) IDirectDrawSurface_Release(shown);
    pump(50);
    fill(front, 0xF800);
    fill(back, 0x001F);
    for (i = 0; i < flips; i++) {
        HRESULT hr = IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
        if (hr != DD_OK) line("  Flip %08lX", hr);
        pump(50);
    }
    look("before", NULL);
    ticks = 0;
    gdi_in_box = gdi;
    step = "with the box";
    SetTimer(NULL, 0, 500, (TIMERPROC)tick);
    result = MessageBox(owner, "Cannot create save game.", "Box", flags);
    line("  MessageBox %d", result);
    pump(200);
    look("after", NULL);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    WNDCLASS wc;
    DDSURFACEDESC d;
    DDSCAPS caps;
    HRESULT hr;
    int i;
    (void)prev; (void)cmd; (void)show;
    out = fopen("C:\\FSBOX.TXT", "w");
    line("GetVersion %08lX", GetVersion());
    ZeroMemory(&wc, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "FsBox";
    RegisterClass(&wc);
    win = CreateWindow("FsBox", "FsBox", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL,
                       NULL, inst, NULL);
    SetForegroundWindow(win);
    pump(3000);
    hr = DirectDrawCreate(NULL, &dd, NULL);
    line("DirectDrawCreate %08lX", hr);
    line("SetCooperativeLevel %08lX",
         IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    line("SetDisplayMode %08lX", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    hr = IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    line("CreateSurface %08lX", hr);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    if (hr == DD_OK) hr = IDirectDrawSurface_GetAttachedSurface(front, &caps, &back);
    line("GetAttachedSurface %08lX", hr);
    if (hr == DD_OK) {
        pump(500);
        for (i = 0; i < 2; i++) {
            box("no owner, MB_ICONHAND", NULL, MB_ICONHAND, i, FALSE);
            box("owned, MB_ICONHAND", win, MB_ICONHAND, i, FALSE);
            box("no owner, MB_TOPMOST", NULL, MB_ICONHAND | MB_TOPMOST, i, FALSE);
            box("no owner, MB_SETFOREGROUND", NULL, MB_ICONHAND | MB_SETFOREGROUND, i, FALSE);
            box("no owner, MB_SYSTEMMODAL", NULL, MB_ICONHAND | MB_SYSTEMMODAL, i, FALSE);
        }
        box("no owner, MB_ICONHAND", NULL, MB_ICONHAND, 1, TRUE);
        box("owned, MB_ICONHAND", win, MB_ICONHAND, 1, TRUE);
        /* Last: the surfaces can't be locked after it. */
        box("no owner, MB_TASKMODAL", NULL, MB_ICONHAND | MB_TASKMODAL, 0, FALSE);
    }
    line("done");
    fclose(out);
    return 0;
}
