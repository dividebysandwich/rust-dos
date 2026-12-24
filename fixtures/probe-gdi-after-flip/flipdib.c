/* Where GDI's drawing lands while a DirectDraw flip chain is on the screen
 * (#5021). See README.md. Log: C:\PRB\FLIPDIB.TXT, ends with "done". */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <vfw.h>

#define W 800
#define H 600
#define SRC_W 640
#define SRC_H 480

static HANDLE out;
static IDirectDraw7 *dd;
static IDirectDrawSurface7 *front, *back;
static HWND wnd;
static HDRAWDIB dib;
static BITMAPINFOHEADER bih;
static BYTE *bits;
static DWORD first_address;

static void say(const char *format, ...)
{
    char line[256];
    DWORD done;
    va_list args;
    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    lstrcatA(line, "\r\n");
    WriteFile(out, line, lstrlenA(line), &done, NULL);
    FlushFileBuffers(out);
}

static void zero(void *p, DWORD n)
{
    volatile BYTE *b = p;
    while (n--)
        *b++ = 0;
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProcA(w, m, a, b);
}

static void pump(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    } while (GetTickCount() - start < ms);
}

/* The middle pixel of a surface, and where the surface is. */
static WORD look(IDirectDrawSurface7 *s, DWORD *address)
{
    DDSURFACEDESC2 d;
    WORD pixel;
    HRESULT r;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    r = IDirectDrawSurface7_Lock(s, NULL, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
    if (r) {
        say("  Lock = %08lX", r);
        return 0;
    }
    pixel = *(WORD *)((BYTE *)d.lpSurface + H / 2 * d.lPitch + W / 2 * 2);
    *address = (DWORD)d.lpSurface;
    IDirectDrawSurface7_Unlock(s, NULL);
    return pixel;
}

static void fill(IDirectDrawSurface7 *s, DWORD color)
{
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = color;
    IDirectDrawSurface7_Blt(s, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

static const char *name(WORD pixel)
{
    switch (pixel) {
    case 0x001F: return "blue, the fill";
    case 0x07E0: return "green, DrawDibDraw's";
    case 0xF800: return "red, PatBlt's";
    }
    return "another color";
}

static void report(const char *what)
{
    DWORD at_front = 0, at_back = 0;
    WORD f, b;
    HDC dc;
    COLORREF c;
    pump(100);
    f = look(front, &at_front);
    b = look(back, &at_back);
    if (!first_address)
        first_address = at_front;
    dc = GetDC(NULL);
    c = GetPixel(dc, W / 2, H / 2);
    ReleaseDC(NULL, dc);
    say("  %s:", what);
    say("    front, %s buffer: %04X %s",
        at_front == first_address ? "first" : "second", f, name(f));
    say("    back, %s buffer: %04X %s",
        at_back == first_address ? "first" : "second", b, name(b));
    say("    GetPixel of the screen's DC: %06lX", c);
}

static void both_blue(void)
{
    fill(front, 0x001F);
    fill(back, 0x001F);
}

static void film(HDC dc, int frames)
{
    int i;
    BOOL ok = FALSE;
    for (i = 0; i < frames; i++) {
        ok = DrawDibDraw(dib, dc, 0, 0, W, H, &bih, bits, 0, 0, SRC_W, SRC_H,
                         DDF_SAME_HDC | DDF_SAME_DRAW);
        pump(33);
    }
    say("  DrawDibDraw = %d", ok);
}

static void flip(void)
{
    HRESULT r = IDirectDrawSurface7_Flip(front, NULL, DDFLIP_WAIT);
    say("  Flip = %08lX", r);
}

static void run(void)
{
    WNDCLASSA c;
    IDirectDraw *first;
    DDSURFACEDESC2 d;
    DDSCAPS2 caps;
    HRESULT r;
    HDC dc;
    HBRUSH red;
    OSVERSIONINFOA v;
    DWORD i;

    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu platform %lu", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, v.dwPlatformId);

    zero(&c, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = "flipdib";
    c.hbrBackground = GetStockObject(BLACK_BRUSH);
    RegisterClassA(&c);
    wnd = CreateWindowExA(WS_EX_TOPMOST, "flipdib", "flipdib", WS_POPUP, 0, 0, 640, 480,
                          NULL, NULL, c.hInstance, NULL);
    ShowWindow(wnd, SW_SHOWNORMAL);
    UpdateWindow(wnd);
    pump(500);

    r = DirectDrawCreate(NULL, &first, NULL);
    say("DirectDrawCreate = %08lX", r);
    if (r)
        return;
    /* DirectX 6 has IDirectDraw4, whose methods used here are at the
     * same places. */
    r = IDirectDraw_QueryInterface(first, &IID_IDirectDraw7, (void **)&dd);
    say("QueryInterface(IDirectDraw7) = %08lX", r);
    if (r) {
        r = IDirectDraw_QueryInterface(first, &IID_IDirectDraw4, (void **)&dd);
        say("QueryInterface(IDirectDraw4) = %08lX", r);
        if (r)
            return;
    }
    r = IDirectDraw7_SetCooperativeLevel(dd, wnd, 0x813);
    if (r)
        r = IDirectDraw7_SetCooperativeLevel(dd, wnd, 0x13);
    say("SetCooperativeLevel = %08lX", r);
    r = IDirectDraw7_SetDisplayMode(dd, W, H, 16, 0, 0);
    say("SetDisplayMode(800, 600, 16) = %08lX", r);
    if (r)
        return;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    r = IDirectDraw7_CreateSurface(dd, &d, &front, NULL);
    say("CreateSurface = %08lX", r);
    if (r)
        return;
    zero(&caps, sizeof caps);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    r = IDirectDrawSurface7_GetAttachedSurface(front, &caps, &back);
    say("GetAttachedSurface = %08lX", r);
    if (r)
        return;
    pump(500);

    bits = VirtualAlloc(NULL, SRC_W * SRC_H * 3, MEM_COMMIT, PAGE_READWRITE);
    for (i = 0; i < SRC_W * SRC_H; i++)
        bits[i * 3 + 1] = 255;
    zero(&bih, sizeof bih);
    bih.biSize = sizeof bih;
    bih.biWidth = SRC_W;
    bih.biHeight = SRC_H;
    bih.biPlanes = 1;
    bih.biBitCount = 24;

    say("no flip");
    both_blue();
    report("both filled");
    dc = GetDC(wnd);
    dib = DrawDibOpen();
    say("  DrawDibBegin = %d",
        DrawDibBegin(dib, dc, W, H, &bih, SRC_W, SRC_H, DDF_JUSTDRAWIT));
    film(dc, 15);
    report("DrawDibDraw");
    ReleaseDC(wnd, dc);

    red = CreateSolidBrush(RGB(255, 0, 0));
    for (i = 1; i <= 3; i++) {
        say("flip %lu", i);
        flip();
        both_blue();
        dc = GetDC(wnd);
        DrawDibBegin(dib, dc, W, H, &bih, SRC_W, SRC_H, DDF_JUSTDRAWIT);
        film(dc, 15);
        report("DrawDibDraw");
        both_blue();
        SelectObject(dc, red);
        PatBlt(dc, 0, 0, W, H, PATCOPY);
        report("PatBlt");
        ReleaseDC(wnd, dc);
    }

    r = IDirectDraw7_FlipToGDISurface(dd);
    say("FlipToGDISurface = %08lX", r);
    both_blue();
    dc = GetDC(wnd);
    DrawDibBegin(dib, dc, W, H, &bih, SRC_W, SRC_H, DDF_JUSTDRAWIT);
    film(dc, 15);
    report("DrawDibDraw");

    /* One flip more, and the film goes on while guest_probe.py takes its
     * picture of the screen (--shot): blue if it can't be seen. */
    say("flip 4, the film plays on");
    flip();
    both_blue();
    say("done");
    film(dc, 1200);
}

void start(void)
{
    out = CreateFileA("C:\\PRB\\FLIPDIB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    run();
    CloseHandle(out);
    ExitProcess(0);
}
