/* How many DirectDraw Blt and BltFast calls a machine does in a second,
   by where the source and the destination surfaces live: system memory
   (the HEL's CPU copy), video memory (the card's blitter) and the
   primary. In DirectDraw's exclusive 640x480 mode at 8 and 16 bits a
   pixel, every call with DDBLT_WAIT, counted for one second by
   timeGetTime. Writes C:\DDBLT.TXT and quits. */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>

typedef HRESULT (WINAPI *CREATE)(GUID *, LPDIRECTDRAW *, IUnknown *);

static FILE *out;
static LPDIRECTDRAWSURFACE pri, vid, sys1, sys2;

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_PAINT) {
        ValidateRect(h, NULL);
        return 0;
    }
    return DefWindowProc(h, m, w, l);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

static void say(const char *s)
{
    fputs(s, out);
    fflush(out);
}

enum { BLT, FILL, FAST, KEYED };

/* Calls of kind `kind` of w x h from src to dst in `ms` milliseconds. */
static long count(int kind, LPDIRECTDRAWSURFACE dst, LPDIRECTDRAWSURFACE src, int w, int h,
                  DWORD ms, HRESULT *err)
{
    long n = 0;
    DWORD end, t;
    RECT r;
    DDBLTFX fx;
    HRESULT hr = DD_OK;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x11;
    r.left = 0;
    r.top = 0;
    r.right = w;
    r.bottom = h;
    t = timeGetTime();
    while (timeGetTime() == t)
        ;
    end = timeGetTime() + ms;
    do {
        switch (kind) {
        case BLT:
            hr = IDirectDrawSurface_Blt(dst, &r, src, &r, DDBLT_WAIT, NULL);
            break;
        case KEYED:
            hr = IDirectDrawSurface_Blt(dst, &r, src, &r, DDBLT_WAIT | DDBLT_KEYSRC, NULL);
            break;
        case FILL:
            hr = IDirectDrawSurface_Blt(dst, &r, NULL, NULL, DDBLT_WAIT | DDBLT_COLORFILL, &fx);
            break;
        case FAST:
            hr = IDirectDrawSurface_BltFast(dst, 0, 0, src, &r, DDBLTFAST_WAIT);
            break;
        }
        if (hr != DD_OK)
            break;
        n++;
    } while (timeGetTime() <= end);
    *err = hr;
    return n;
}

static LPDIRECTDRAWSURFACE make(LPDIRECTDRAW dd, DWORD caps, int primary)
{
    DDSURFACEDESC d;
    LPDIRECTDRAWSURFACE s = NULL;
    DDCOLORKEY key;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = caps;
    if (!primary) {
        d.dwFlags |= DDSD_WIDTH | DDSD_HEIGHT;
        d.dwWidth = 640;
        d.dwHeight = 480;
    }
    if (IDirectDraw_CreateSurface(dd, &d, &s, NULL) != DD_OK)
        return NULL;
    key.dwColorSpaceLowValue = 0;
    key.dwColorSpaceHighValue = 0;
    IDirectDrawSurface_SetColorKey(s, DDCKEY_SRCBLT, &key);
    return s;
}

static void where(const char *name, LPDIRECTDRAWSURFACE s)
{
    DDSCAPS c;
    char line[200];
    c.dwCaps = 0;
    if (s)
        IDirectDrawSurface_GetCaps(s, &c);
    sprintf(line, "%s %s caps %08lx\n", name, s ? "ok" : "none", (unsigned long)c.dwCaps);
    say(line);
}

static const int sizes[][2] = {{640, 480}, {320, 240}, {64, 64}, {1, 1}};

static void run(int kind, const char *name, LPDIRECTDRAWSURFACE dst, LPDIRECTDRAWSURFACE src,
                int nsizes)
{
    int i;
    char line[200];
    if (!dst || (kind != FILL && !src))
        return;
    for (i = 0; i < nsizes; i++) {
        HRESULT hr;
        long n = count(kind, dst, src, sizes[i][0], sizes[i][1], 1000, &hr);
        pump();
        sprintf(line, "%s %dx%d %ld hr %08lx\n", name, sizes[i][0], sizes[i][1], n,
                (unsigned long)hr);
        say(line);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND hwnd;
    LPDIRECTDRAW dd = NULL;
    HMODULE lib;
    CREATE create;
    int bpp;
    char line[200];

    out = fopen("C:\\DDBLT.TXT", "w");
    timeBeginPeriod(1);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "DdBltProbe";
    RegisterClass(&wc);
    hwnd = CreateWindowEx(WS_EX_TOPMOST, "DdBltProbe", "DdBltProbe", WS_POPUP | WS_VISIBLE, 0, 0,
                          640, 480, NULL, NULL, inst, NULL);
    lib = LoadLibrary("DDRAW.DLL");
    create = lib ? (CREATE)GetProcAddress(lib, "DirectDrawCreate") : NULL;
    if (!create || create(NULL, &dd, NULL) != DD_OK
        || IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN) != DD_OK) {
        say("no directdraw\n");
        fclose(out);
        return 1;
    }
    for (bpp = 8; bpp <= 16; bpp += 8) {
        if (IDirectDraw_SetDisplayMode(dd, 640, 480, bpp) != DD_OK) {
            sprintf(line, "mode %d failed\n", bpp);
            say(line);
            continue;
        }
        pump();
        Sleep(500);
        pump();
        sprintf(line, "mode %d\n", bpp);
        say(line);
        pri = make(dd, DDSCAPS_PRIMARYSURFACE, 1);
        vid = make(dd, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY, 0);
        sys1 = make(dd, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, 0);
        sys2 = make(dd, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, 0);
        where("pri", pri);
        where("vid", vid);
        where("sys1", sys1);
        where("sys2", sys2);
        run(BLT, "blt sys>pri", pri, sys1, 4);
        run(BLT, "blt sys>vid", vid, sys1, 4);
        run(BLT, "blt sys>sys", sys2, sys1, 4);
        run(BLT, "blt vid>pri", pri, vid, 4);
        run(BLT, "blt pri>sys", sys1, pri, 4);
        run(FILL, "fill pri", pri, NULL, 4);
        run(FILL, "fill sys", sys1, NULL, 4);
        run(FAST, "fast sys>pri", pri, sys1, 4);
        run(FAST, "fast sys>sys", sys2, sys1, 4);
        run(FAST, "fast vid>pri", pri, vid, 4);
        run(KEYED, "key sys>pri", pri, sys1, 2);
        run(KEYED, "key sys>sys", sys2, sys1, 2);
        run(KEYED, "key vid>pri", pri, vid, 2);
        if (sys2)
            IDirectDrawSurface_Release(sys2);
        if (sys1)
            IDirectDrawSurface_Release(sys1);
        if (vid)
            IDirectDrawSurface_Release(vid);
        if (pri)
            IDirectDrawSurface_Release(pri);
    }
    say("done\n");
    fclose(out);
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_Release(dd);
    timeEndPeriod(1);
    DestroyWindow(hwnd);
    return 0;
}
