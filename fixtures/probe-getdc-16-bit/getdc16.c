/* What GDI writes through IDirectDrawSurface::GetDC on 16-bit system
   memory surfaces of five pixel formats: 5-6-5, X1R5G5B5, A1R5G5B5,
   A4R4G4B4 and X4R4G4B4. Lemmings Revolution fills its A4R4G4B4
   textures through GetDC and converts what it reads back from X1R5G5B5.
   For each format and each of OFFSCREENPLAIN and TEXTURE, it logs
   CreateSurface, GetDC, the DIB section behind the DC (bit count and
   bit fields), SetPixelV and GetPixel of five colors in row 0, a BitBlt
   of the same five from a 24-bit DIB section into row 1, and the raw
   16-bit values of both rows read back through Lock. Writes
   C:\GETDC16\GETDC16.TXT, shows each format's row 0 in a message box, then shuts Windows
   down. */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>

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
    DWORD flags, r, g, b, a;
};

static const struct format formats[5] = {
    {"R5G6B5", DDPF_RGB, 0xF800, 0x07E0, 0x001F, 0},
    {"X1R5G5B5", DDPF_RGB, 0x7C00, 0x03E0, 0x001F, 0},
    {"A1R5G5B5", DDPF_RGB | DDPF_ALPHAPIXELS, 0x7C00, 0x03E0, 0x001F, 0x8000},
    {"A4R4G4B4", DDPF_RGB | DDPF_ALPHAPIXELS, 0x0F00, 0x00F0, 0x000F, 0xF000},
    {"X4R4G4B4", DDPF_RGB, 0x0F00, 0x00F0, 0x000F, 0},
};

static HRESULT rows(IDirectDrawSurface *s, char **out, BOOL clear)
{
    DDSURFACEDESC d;
    HRESULT hr;
    int x, y;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        *out += wsprintfA(*out, "  Lock %08lx\r\n", hr);
        return hr;
    }
    for (y = 0; y < 2; y++) {
        WORD *p = (WORD *)((BYTE *)d.lpSurface + y * d.lPitch);
        if (clear) {
            for (x = 0; x < 8; x++)
                p[x] = 0;
            continue;
        }
        *out += wsprintfA(*out, "  row %d:", y);
        for (x = 0; x < 5; x++)
            *out += wsprintfA(*out, " %04x", p[x]);
        *out += wsprintfA(*out, "\r\n");
    }
    return IDirectDrawSurface_Unlock(s, d.lpSurface);
}

static char summary[2048];
static char *sum = summary;

static void run(IDirectDraw *dd, const struct format *f, DWORD caps,
                const char *label, HDC src, char **out)
{
    char *mark;
    IDirectDrawSurface *s = NULL;
    DDSURFACEDESC d;
    HDC dc = NULL;
    HRESULT hr;
    int x;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = 8;
    d.dwHeight = 2;
    d.ddsCaps.dwCaps = caps | DDSCAPS_SYSTEMMEMORY;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = f->flags;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = f->r;
    d.ddpfPixelFormat.dwGBitMask = f->g;
    d.ddpfPixelFormat.dwBBitMask = f->b;
    d.ddpfPixelFormat.dwRGBAlphaBitMask = f->a;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    *out += wsprintfA(*out, "%s %s: CreateSurface %08lx\r\n", f->name, label, hr);
    if (FAILED(hr))
        return;
    rows(s, out, TRUE);
    hr = IDirectDrawSurface_GetDC(s, &dc);
    *out += wsprintfA(*out, "  GetDC %08lx\r\n", hr);
    if (SUCCEEDED(hr)) {
        DIBSECTION ds;
        HGDIOBJ bm = GetCurrentObject(dc, OBJ_BITMAP);
        int n;
        zero(&ds, sizeof ds);
        n = GetObjectA(bm, sizeof ds, &ds);
        *out += wsprintfA(*out,
                          "  bitmap GetObject %d bits %d compression %lu"
                          " fields %08lx %08lx %08lx\r\n",
                          n, ds.dsBm.bmBitsPixel, ds.dsBmih.biCompression,
                          ds.dsBitfields[0], ds.dsBitfields[1],
                          ds.dsBitfields[2]);
        *out += wsprintfA(*out, "  SetPixelV/GetPixel:");
        for (x = 0; x < 5; x++) {
            BOOL ok = SetPixelV(dc, x, 0, colors[x]);
            *out += wsprintfA(*out, " %d/%06lx", ok, GetPixel(dc, x, 0));
        }
        *out += wsprintfA(*out, "\r\n  BitBlt %d\r\n",
                          BitBlt(dc, 0, 1, 5, 1, src, 0, 0, SRCCOPY));
        hr = IDirectDrawSurface_ReleaseDC(s, dc);
        *out += wsprintfA(*out, "  ReleaseDC %08lx\r\n", hr);
    }
    mark = *out;
    rows(s, out, FALSE);
    sum += wsprintfA(sum, "%s %c%s", f->name, label[0], mark + 9);
    IDirectDrawSurface_Release(s);
}

void entry(void)
{
    static char text[16384];
    char *out = text;
    IDirectDraw *dd = NULL;
    BITMAPINFO bi;
    BYTE *bits = NULL;
    HBITMAP dib;
    HDC src;
    HANDLE file;
    DWORD written, v = GetVersion();
    HRESULT hr;
    int i;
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
    hr = DirectDrawCreate(NULL, &dd, NULL);
    out += wsprintfA(out, "DirectDrawCreate %08lx\r\n", hr);
    if (SUCCEEDED(hr)) {
        hr = IDirectDraw_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);
        out += wsprintfA(out, "SetCooperativeLevel %08lx\r\n", hr);
        for (i = 0; i < 5; i++) {
            run(dd, &formats[i], DDSCAPS_OFFSCREENPLAIN, "OFFSCREENPLAIN", src, &out);
            run(dd, &formats[i], DDSCAPS_TEXTURE, "TEXTURE", src, &out);
        }
        IDirectDraw_Release(dd);
    }
    CreateDirectoryA("C:\\GETDC16", NULL);
    file = CreateFileA("C:\\GETDC16\\GETDC16.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
    MessageBoxA(NULL, summary, "GETDC16 rows 0 and 1", MB_OK);
    if (!(v & 0x80000000))
        ExitProcess(0);
    ExitWindowsEx(EWX_SHUTDOWN, 0);
    ExitProcess(0);
}
