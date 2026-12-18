/* What GDI writes through IDirectDrawSurface::GetDC, and the DIB
   sections GDI reports, for DirectDraw surfaces of many pixel formats.
   Lemmings Revolution fills its A4R4G4B4 textures through GetDC and
   converts what it reads back from X1R5G5B5.

   It logs the display's bits per pixel and the DirectDraw device
   identifier, then runs every format as OFFSCREENPLAIN and as TEXTURE,
   each in system and in video memory (but no 32-bit texture in video
   memory), twice: once at the desktop's
   mode with DDSCL_NORMAL, once in an exclusive 640x480 mode of 16 bits,
   where it also takes the primary surface's DC. For each surface it
   logs CreateSurface, GetDC, the object type of the DC, the DIB section
   behind it (GetObject's size, bit count, compression and bit fields),
   the same for a CreateCompatibleBitmap of the DC, SetPixelV and
   GetPixel of five colors in row 0, a BitBlt of the same five from a
   24-bit DIB section into row 1, and both rows read back through Lock.
   It also logs GetObject of DIB sections that CreateDIBSection makes.
   Writes C:\GETDC16\GETDC16.TXT, then shuts Windows down. */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>

static const GUID iid_dd4 = {0x9c59509a, 0x39bd, 0x11d1,
                             {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static const COLORREF colors[5] = {
    RGB(255, 255, 255), RGB(255, 0, 0), RGB(0, 255, 0), RGB(0, 0, 255),
    RGB(128, 64, 32)};

struct format {
    const char *name;
    DWORD flags, bits, r, g, b, a;
};

#define PAL8 DDPF_PALETTEINDEXED8
#define ALPHA DDPF_ALPHAPIXELS
static const struct format formats[] = {
    {"R5G6B5", DDPF_RGB, 16, 0xF800, 0x07E0, 0x001F, 0},
    {"X1R5G5B5", DDPF_RGB, 16, 0x7C00, 0x03E0, 0x001F, 0},
    {"A1R5G5B5", DDPF_RGB | ALPHA, 16, 0x7C00, 0x03E0, 0x001F, 0x8000},
    {"A4R4G4B4", DDPF_RGB | ALPHA, 16, 0x0F00, 0x00F0, 0x000F, 0xF000},
    {"X4R4G4B4", DDPF_RGB, 16, 0x0F00, 0x00F0, 0x000F, 0},
    {"B5G6R5", DDPF_RGB, 16, 0x001F, 0x07E0, 0xF800, 0},
    {"A8R3G3B2", DDPF_RGB | ALPHA, 16, 0x00E0, 0x001C, 0x0003, 0xFF00},
    {"P8-16", PAL8, 16, 0, 0, 0, 0},
    {"A8P8", PAL8 | ALPHA, 16, 0, 0, 0, 0xFF00},
    {"R8G8B8", DDPF_RGB, 24, 0xFF0000, 0x00FF00, 0x0000FF, 0},
    {"X8R8G8B8", DDPF_RGB, 32, 0xFF0000, 0x00FF00, 0x0000FF, 0},
    {"A8R8G8B8", DDPF_RGB | ALPHA, 32, 0xFF0000, 0x00FF00, 0x0000FF,
     0xFF000000},
};
#define FORMATS (sizeof formats / sizeof formats[0])

static char text[262144];
static char *out;

/* Write the log so far, so that a run that hangs keeps what it found. */
static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\GETDC16", NULL);
    file = CreateFileA("C:\\GETDC16\\GETDC16.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
}

static void log_bitmap(const char *what, HGDIOBJ bm)
{
    DIBSECTION ds;
    int n;
    zero(&ds, sizeof ds);
    n = GetObjectA(bm, sizeof ds, &ds);
    out += wsprintfA(out,
                     "  %s GetObject %d bits %d compression %lu"
                     " fields %08lx %08lx %08lx\r\n",
                     what, n, ds.dsBm.bmBitsPixel, ds.dsBmih.biCompression,
                     ds.dsBitfields[0], ds.dsBitfields[1], ds.dsBitfields[2]);
}

static void rows(IDirectDrawSurface *s, int bytes, BOOL clear)
{
    DDSURFACEDESC d;
    HRESULT hr;
    int x, y, i;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        out += wsprintfA(out, "  Lock %08lx\r\n", hr);
        return;
    }
    for (y = 0; y < 2; y++) {
        BYTE *p = (BYTE *)d.lpSurface + y * d.lPitch;
        if (clear) {
            for (x = 0; x < 8 * bytes; x++)
                p[x] = 0;
            continue;
        }
        out += wsprintfA(out, "  row %d:", y);
        for (x = 0; x < 5; x++) {
            DWORD v = 0;
            for (i = bytes - 1; i >= 0; i--)
                v = v << 8 | p[x * bytes + i];
            out += wsprintfA(out, bytes == 2 ? " %04lx" : " %06lx", v);
        }
        out += wsprintfA(out, "\r\n");
    }
    IDirectDrawSurface_Unlock(s, d.lpSurface);
}

/* GetDC's DC on `s`: what it is, what GDI draws into it. */
static void draw(IDirectDrawSurface *s, int bytes, HDC src)
{
    HDC dc = NULL;
    HRESULT hr;
    int x;
    rows(s, bytes, TRUE);
    hr = IDirectDrawSurface_GetDC(s, &dc);
    out += wsprintfA(out, "  GetDC %08lx\r\n", hr);
    if (FAILED(hr))
        return;
    {
        HBITMAP cb = CreateCompatibleBitmap(dc, 4, 4);
        out += wsprintfA(out, "  DC type %lu BITSPIXEL %d\r\n",
                         GetObjectType(dc), GetDeviceCaps(dc, BITSPIXEL));
        log_bitmap("bitmap", GetCurrentObject(dc, OBJ_BITMAP));
        log_bitmap("compatible", cb);
        DeleteObject(cb);
    }
    out += wsprintfA(out, "  SetPixelV/GetPixel:");
    for (x = 0; x < 5; x++) {
        BOOL ok = SetPixelV(dc, x, 0, colors[x]);
        out += wsprintfA(out, " %d/%06lx", ok, GetPixel(dc, x, 0));
    }
    out += wsprintfA(out, "\r\n  BitBlt %d\r\n",
                     BitBlt(dc, 0, 1, 5, 1, src, 0, 0, SRCCOPY));
    hr = IDirectDrawSurface_ReleaseDC(s, dc);
    out += wsprintfA(out, "  ReleaseDC %08lx\r\n", hr);
    rows(s, bytes, FALSE);
}

static void run(IDirectDraw *dd, const struct format *f, DWORD caps,
                const char *label, HDC src)
{
    IDirectDrawSurface *s = NULL;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = 8;
    d.dwHeight = 2;
    d.ddsCaps.dwCaps = caps;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = f->flags;
    d.ddpfPixelFormat.dwRGBBitCount = f->bits;
    d.ddpfPixelFormat.dwRBitMask = f->r;
    d.ddpfPixelFormat.dwGBitMask = f->g;
    d.ddpfPixelFormat.dwBBitMask = f->b;
    d.ddpfPixelFormat.dwRGBAlphaBitMask = f->a;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    out += wsprintfA(out, "%s %s: CreateSurface %08lx\r\n", f->name, label, hr);
    save();
    if (FAILED(hr))
        return;
    draw(s, (int)f->bits / 8, src);
    IDirectDrawSurface_Release(s);
    save();
}

static void all(IDirectDraw *dd, HDC src)
{
    unsigned i;
    for (i = 0; i < FORMATS; i++) {
        const struct format *f = &formats[i];
        run(dd, f, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
            "OFFSCREENPLAIN SYSTEMMEMORY", src);
        run(dd, f, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY,
            "TEXTURE SYSTEMMEMORY", src);
        run(dd, f, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY,
            "OFFSCREENPLAIN VIDEOMEMORY", src);
        /* The Voodoo3's driver stopped answering at CreateSurface of
           an X8R8G8B8 texture in video memory. */
        if (f->bits != 32)
            run(dd, f, DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY,
                "TEXTURE VIDEOMEMORY", src);
    }
}

static void screen_depth(void)
{
    HDC screen = GetDC(NULL);
    out += wsprintfA(out, "display BITSPIXEL %d\r\n",
                     GetDeviceCaps(screen, BITSPIXEL));
    ReleaseDC(NULL, screen);
}

/* CreateDIBSection's own sections, for comparison with GetDC's. */
static void sections(void)
{
    static const struct {
        const char *name;
        WORD bits;
        DWORD compression, masks[3];
    } dibs[] = {
        {"DIB 16 BI_RGB", 16, BI_RGB, {0, 0, 0}},
        {"DIB 16 BI_BITFIELDS 565", 16, BI_BITFIELDS, {0xF800, 0x07E0, 0x001F}},
        {"DIB 16 BI_BITFIELDS 555", 16, BI_BITFIELDS, {0x7C00, 0x03E0, 0x001F}},
        {"DIB 24 BI_RGB", 24, BI_RGB, {0, 0, 0}},
        {"DIB 32 BI_RGB", 32, BI_RGB, {0, 0, 0}},
        {"DIB 32 BI_BITFIELDS", 32, BI_BITFIELDS, {0xFF0000, 0xFF00, 0xFF}},
    };
    unsigned i;
    for (i = 0; i < sizeof dibs / sizeof dibs[0]; i++) {
        struct {
            BITMAPINFOHEADER h;
            DWORD masks[3];
        } bi;
        void *bits = NULL;
        HDC dc = CreateCompatibleDC(NULL);
        HBITMAP dib, cb;
        zero(&bi, sizeof bi);
        bi.h.biSize = sizeof bi.h;
        bi.h.biWidth = 8;
        bi.h.biHeight = -2;
        bi.h.biPlanes = 1;
        bi.h.biBitCount = dibs[i].bits;
        bi.h.biCompression = dibs[i].compression;
        bi.masks[0] = dibs[i].masks[0];
        bi.masks[1] = dibs[i].masks[1];
        bi.masks[2] = dibs[i].masks[2];
        dib = CreateDIBSection(dc, (BITMAPINFO *)&bi, DIB_RGB_COLORS, &bits,
                               NULL, 0);
        out += wsprintfA(out, "%s: CreateDIBSection %d\r\n", dibs[i].name,
                         dib != NULL);
        if (!dib) {
            DeleteDC(dc);
            continue;
        }
        log_bitmap("section", dib);
        SelectObject(dc, dib);
        cb = CreateCompatibleBitmap(dc, 4, 4);
        log_bitmap("compatible", cb);
        DeleteObject(cb);
        DeleteDC(dc);
        DeleteObject(dib);
    }
}

static void identify(IDirectDraw *dd)
{
    IDirectDraw4 *dd4 = NULL;
    DDDEVICEIDENTIFIER id;
    HRESULT hr = IDirectDraw_QueryInterface(dd, &iid_dd4, (void **)&dd4);
    out += wsprintfA(out, "QueryInterface IDirectDraw4 %08lx\r\n", hr);
    if (FAILED(hr))
        return;
    zero(&id, sizeof id);
    hr = IDirectDraw4_GetDeviceIdentifier(dd4, &id, 0);
    out += wsprintfA(out,
                     "GetDeviceIdentifier %08lx driver \"%s\" description"
                     " \"%s\" version %lu.%lu.%lu.%lu vendor %04lx device"
                     " %04lx\r\n",
                     hr, id.szDriver, id.szDescription,
                     (DWORD)HIWORD(id.liDriverVersion.HighPart),
                     (DWORD)LOWORD(id.liDriverVersion.HighPart),
                     (DWORD)HIWORD(id.liDriverVersion.LowPart),
                     (DWORD)LOWORD(id.liDriverVersion.LowPart),
                     id.dwVendorId, id.dwDeviceId);
    IDirectDraw4_Release(dd4);
}

static void primary(IDirectDraw *dd, HDC src)
{
    IDirectDrawSurface *s = NULL;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    out += wsprintfA(out, "primary: CreateSurface %08lx\r\n", hr);
    if (FAILED(hr))
        return;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_GetSurfaceDesc(s, &d);
    out += wsprintfA(out,
                     "  GetSurfaceDesc %08lx flags %08lx bits %lu masks"
                     " %08lx %08lx %08lx caps %08lx\r\n",
                     hr, d.ddpfPixelFormat.dwFlags,
                     d.ddpfPixelFormat.dwRGBBitCount,
                     d.ddpfPixelFormat.dwRBitMask,
                     d.ddpfPixelFormat.dwGBitMask,
                     d.ddpfPixelFormat.dwBBitMask, d.ddsCaps.dwCaps);
    draw(s, (int)d.ddpfPixelFormat.dwRGBBitCount / 8, src);
    IDirectDrawSurface_Release(s);
}

void entry(void)
{
    IDirectDraw *dd = NULL;
    BITMAPINFO bi;
    BYTE *bits = NULL;
    HBITMAP dib;
    HDC src;
    HWND wnd;
    DWORD v = GetVersion();
    HRESULT hr;
    int i;
    out = text;
    out += wsprintfA(out, "GetVersion %08lx\r\n", v);
    zero(&bi, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = 8;
    bi.bmiHeader.biHeight = -1;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    bi.bmiHeader.biCompression = BI_RGB;
    src = CreateCompatibleDC(NULL);
    dib = CreateDIBSection(src, &bi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    SelectObject(src, dib);
    for (i = 0; i < 5; i++) {
        bits[3 * i] = GetBValue(colors[i]);
        bits[3 * i + 1] = GetGValue(colors[i]);
        bits[3 * i + 2] = GetRValue(colors[i]);
    }
    screen_depth();
    sections();
    hr = DirectDrawCreate(NULL, &dd, NULL);
    out += wsprintfA(out, "DirectDrawCreate %08lx\r\n", hr);
    if (SUCCEEDED(hr)) {
        identify(dd);
        out += wsprintfA(out, "== desktop mode, DDSCL_NORMAL\r\n");
        hr = IDirectDraw_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);
        out += wsprintfA(out, "SetCooperativeLevel %08lx\r\n", hr);
        all(dd, src);
        out += wsprintfA(out, "== exclusive 640x480x16\r\n");
        wnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "GETDC16",
                              WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL,
                              NULL, NULL, NULL);
        hr = IDirectDraw_SetCooperativeLevel(
            dd, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        out += wsprintfA(out, "SetCooperativeLevel %08lx\r\n", hr);
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
        out += wsprintfA(out, "SetDisplayMode %08lx\r\n", hr);
        screen_depth();
        save();
        primary(dd, src);
        save();
        all(dd, src);
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_SetCooperativeLevel(dd, wnd, DDSCL_NORMAL);
        IDirectDraw_Release(dd);
        DestroyWindow(wnd);
    }
    out += wsprintfA(out, "done\r\n");
    save();
    if (!(v & 0x80000000))
        ExitProcess(0);
    ExitWindowsEx(EWX_SHUTDOWN, 0);
    ExitProcess(0);
}
