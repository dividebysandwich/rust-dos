/* DDSRC: which DirectDraw call of Prince of Persia 3D's order leaves its
   window with something to paint (#3321).

   The window is the game's: WS_POPUP | WS_SYSMENU at 0,0 640x480, the
   black stock brush, every message to DefWindowProc, shown and updated.
   After each DirectDraw call the probe writes the window's update
   rectangle (GetUpdateRect), before it takes any message, so the call
   that invalidates the window shows by itself. The order is the game's
   from its menu to a level, as the built-in Windows logs it:

   - the menu's object: exclusive mode (0x413), 640x480x16 through
     IDirectDraw2, messages; RestoreDisplayMode, DDSCL_NORMAL (0x408),
     released;
   - the film's object: a black PatBlt through GetDC, exclusive mode,
     640x480x32, messages; DDSCL_NORMAL, 640x480x32 again; kept;
   - the level's object: DDSCL_NORMAL, exclusive mode, 640x480x16
     through IDirectDraw2, a primary surface with one back buffer; the
     back buffer filled red, a flip, the new back buffer filled red, and
     only then messages. A WM_ERASEBKGND that lands in a buffer leaves
     0000 at its pixels.

   Output: C:\DDSRC.TXT. win98-ddraw-erase-order.txt has what it wrote
   on Windows 98 SE with DirectX 7 and the Voodoo3 driver 1.07.00, booted
   in rust-dos (machine=svga_voodoo3) on an 800x600 desktop of 16 bits.
   The window has nothing to paint after DDSCL_NORMAL; a mode change
   leaves it all to paint; SetWindowPos calls that change the window
   erase it at once (WM_NCPAINT, WM_ERASEBKGND before
   WM_WINDOWPOSCHANGED) when it has an erase to do, and one that changes
   nothing leaves the erase for the next WM_PAINT. The erase there lands
   in the back buffer, which reads 0000 after it.

   Built with Open Watcom: wcl386 -bt=nt -l=nt_win ddsrc.c */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>

#define OUTNAME "C:\\DDSRC.TXT"

typedef HRESULT(WINAPI *CREATE)(GUID *, LPDIRECTDRAW *, IUnknown *);

static const GUID iid2 = {0xB3A6F3E0, 0x2B43, 0x11CF,
                          {0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56}};

static FILE *out;
static HWND win;
static int seq;

static void say(const char *fmt, ...)
{
    va_list a;
    va_start(a, fmt);
    vfprintf(out, fmt, a);
    va_end(a);
    fflush(out);
}

static const char *name(UINT m)
{
    switch (m) {
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_SIZE: return "WM_SIZE";
    case WM_MOVE: return "WM_MOVE";
    case WM_SHOWWINDOW: return "WM_SHOWWINDOW";
    case WM_WINDOWPOSCHANGING: return "WM_WINDOWPOSCHANGING";
    case WM_WINDOWPOSCHANGED: return "WM_WINDOWPOSCHANGED";
    case WM_DISPLAYCHANGE: return "WM_DISPLAYCHANGE";
    case WM_PAINT: return "WM_PAINT";
    case WM_ERASEBKGND: return "WM_ERASEBKGND";
    case WM_NCPAINT: return "WM_NCPAINT";
    case WM_GETMINMAXINFO: return "WM_GETMINMAXINFO";
    case WM_NCCALCSIZE: return "WM_NCCALCSIZE";
    case WM_PALETTECHANGED: return "WM_PALETTECHANGED";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    }
    return NULL;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *n = name(m);
    LRESULT r;
    if (m == WM_SETCURSOR || m == WM_NCHITTEST || m == WM_MOUSEMOVE)
        return DefWindowProc(h, m, w, l);
    r = DefWindowProc(h, m, w, l);
    if (n == NULL)
        say("  %d msg %04X w %08lX l %08lX -> %ld\n", ++seq, m, (long)w, (long)l, (long)r);
    else
        say("  %d %s w %08lX l %08lX -> %ld\n", ++seq, n, (long)w, (long)l, (long)r);
    return r;
}

/* The window's update rectangle, after the call `what` returned `hr`. */
static void after(const char *what, HRESULT hr)
{
    RECT r;
    HDC dc = GetDC(NULL);
    int bits = GetDeviceCaps(dc, BITSPIXEL);
    ReleaseDC(NULL, dc);
    if (GetUpdateRect(win, &r, FALSE))
        say("%s %08lX; %d bits; update %ld,%ld-%ld,%ld\n", what, (long)hr, bits, (long)r.left,
            (long)r.top, (long)r.right, (long)r.bottom);
    else
        say("%s %08lX; %d bits; nothing to paint\n", what, (long)hr, bits);
}

static void pump(DWORD ms)
{
    MSG msg;
    DWORD end = GetTickCount() + ms;
    say("messages\n");
    do {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessage(&msg);
        }
        Sleep(10);
    } while ((long)(end - GetTickCount()) > 0);
    after("after the messages", 0);
}

static HRESULT mode2(LPDIRECTDRAW dd, DWORD bpp)
{
    LPDIRECTDRAW2 dd2;
    HRESULT hr = IDirectDraw_QueryInterface(dd, &iid2, (void **)&dd2);
    if (hr != DD_OK)
        return hr;
    hr = IDirectDraw2_SetDisplayMode(dd2, 640, 480, bpp, 0, 0);
    IDirectDraw2_Release(dd2);
    return hr;
}

static void fill(LPDIRECTDRAWSURFACE s, DWORD color, const char *what)
{
    DDBLTFX fx;
    HRESULT hr;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = color;
    hr = IDirectDrawSurface_Blt(s, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    say("fill %s with %08lX: %08lX\n", what, (long)color, (long)hr);
}

/* The pixels at 0,240 and 320,240 of `s`, and the address of its memory. */
static void pixel(LPDIRECTDRAWSURFACE s, const char *what)
{
    DDSURFACEDESC d;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr != DD_OK) {
        say("  %s: Lock %08lX\n", what, (long)hr);
        return;
    }
    {
        BYTE *p = (BYTE *)d.lpSurface + 240 * d.lPitch;
        WORD left = *(WORD *)p, mid = *(WORD *)(p + 320 * 2);
        say("  %s: memory %08lX pixel 0,240 %04X pixel 320,240 %04X\n", what,
            (long)d.lpSurface, left, mid);
    }
    IDirectDrawSurface_Unlock(s, NULL);
}

static void level(LPDIRECTDRAW dd)
{
    LPDIRECTDRAWSURFACE pri, back;
    DDSURFACEDESC d;
    DDSCAPS caps;
    HRESULT hr;

    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    hr = IDirectDraw_CreateSurface(dd, &d, &pri, NULL);
    after("CreateSurface primary with a back buffer", hr);
    if (hr != DD_OK)
        return;
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    IDirectDrawSurface_GetAttachedSurface(pri, &caps, &back);
    fill(back, 0xF800, "back (red)");
    hr = IDirectDrawSurface_Flip(pri, NULL, DDFLIP_WAIT);
    after("Flip", hr);
    fill(back, 0xF800, "back (red)");
    pump(1000);
    pixel(pri, "front");
    pixel(back, "back");
    IDirectDrawSurface_Release(pri);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HMODULE lib;
    CREATE create;
    LPDIRECTDRAW menu, film, dd;
    HRESULT hr;
    HDC dc;

    out = fopen(OUTNAME, "w");
    say("GetVersion %08lX\n", (long)GetVersion());
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "ddsrc";
    RegisterClass(&wc);
    win = CreateWindow("ddsrc", "ddsrc", WS_POPUP | WS_SYSMENU, 0, 0, 640, 480, NULL, NULL,
                       inst, NULL);
    ShowWindow(win, SW_SHOWDEFAULT);
    UpdateWindow(win);
    say("window %08lX\n", (long)win);
    pump(500);
    lib = LoadLibrary("DDRAW.DLL");
    create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");

    say("-- menu object\n");
    create(NULL, &menu, NULL);
    hr = IDirectDraw_SetCooperativeLevel(menu, win, 0x413);
    after("SetCooperativeLevel 413", hr);
    hr = mode2(menu, 16);
    after("IDirectDraw2 SetDisplayMode 640x480x16", hr);
    pump(1000);
    hr = IDirectDraw_RestoreDisplayMode(menu);
    after("RestoreDisplayMode", hr);
    hr = IDirectDraw_SetCooperativeLevel(menu, win, 0x408);
    after("SetCooperativeLevel 408", hr);
    IDirectDraw_Release(menu);
    after("released", 0);
    pump(1000);

    say("-- film object\n");
    create(NULL, &film, NULL);
    dc = GetDC(win);
    SelectObject(dc, GetStockObject(BLACK_BRUSH));
    PatBlt(dc, 0, 0, 640, 480, PATCOPY);
    ReleaseDC(win, dc);
    after("PatBlt", 0);
    hr = IDirectDraw_SetCooperativeLevel(film, win, 0x413);
    after("SetCooperativeLevel 413", hr);
    hr = IDirectDraw_SetDisplayMode(film, 640, 480, 32);
    after("SetDisplayMode 640x480x32", hr);
    pump(1000);
    hr = IDirectDraw_SetCooperativeLevel(film, win, 0x408);
    after("SetCooperativeLevel 408", hr);
    hr = IDirectDraw_SetDisplayMode(film, 640, 480, 32);
    after("SetDisplayMode 640x480x32 at the normal level", hr);

    say("-- level object\n");
    create(NULL, &dd, NULL);
    hr = IDirectDraw_SetCooperativeLevel(dd, win, 0x408);
    after("SetCooperativeLevel 408", hr);
    hr = IDirectDraw_SetCooperativeLevel(dd, win, 0x413);
    after("SetCooperativeLevel 413", hr);
    hr = mode2(dd, 16);
    after("IDirectDraw2 SetDisplayMode 640x480x16", hr);
    level(dd);

    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_NORMAL);
    IDirectDraw_Release(dd);
    IDirectDraw_Release(film);
    DestroyWindow(win);
    say("done\n");
    fclose(out);
    return 0;
}
