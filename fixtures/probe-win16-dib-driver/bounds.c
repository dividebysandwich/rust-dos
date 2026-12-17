/* Win16 GDI: boundary sizes, information contexts and driver lifetime. */
#include <windows.h>
#include <string.h>

typedef WORD (FAR PASCAL *TYPEFN)(HANDLE);
static TYPEFN type_of;
static HFILE file;
static char text[256];
static BYTE data[8192];

static void put(const char *s)
{
    _lwrite(file, s, lstrlen(s));
}

static void modules(void)
{
    wsprintf(text, " dib=%d drv=%d", !!GetModuleHandle("DIB"),
             !!GetModuleHandle("DIRDIB.DRV"));
    put(text);
}

static void check(int ic, int width, int height, int depth, int colors,
                  int core)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)data;
    BITMAPCOREHEADER *c = (BITMAPCOREHEADER *)data;
    HDC dc;
    HBITMAP image;
    BITMAP bm;
    RECT rect;
    int i, clip;
    int caps[] = {0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28,
                  30, 32, 34, 36, 38, 40, 42, 44, 88, 90, 104, 106, 108,
                  116, 117, 118};

    memset(data, 0, sizeof(data));
    if (core) {
        c->bcSize = sizeof(*c);
        c->bcWidth = width;
        c->bcHeight = height;
        c->bcPlanes = 1;
        c->bcBitCount = depth;
        ((RGBTRIPLE *)(c + 1))[1].rgbtRed = 255;
    } else {
        h->biSize = sizeof(*h);
        h->biWidth = width;
        h->biHeight = height;
        h->biPlanes = 1;
        h->biBitCount = depth;
        h->biClrUsed = colors;
        ((RGBQUAD *)(h + 1))[1].rgbRed = 255;
    }
    wsprintf(text, "ic=%d %dx%d depth=%d used=%d core=%d",
             ic, width, height, depth, colors, core);
    put(text);
    modules();
    dc = ic ? CreateIC("DIRDIB", NULL, NULL, data)
            : CreateDC("DIRDIB", NULL, NULL, data);
    if (!dc) {
        put(" failed\r\n");
        return;
    }
    modules();
    memset(&rect, 0, sizeof(rect));
    clip = GetClipBox(dc, &rect);
    wsprintf(text, " type=%u clip=%d %dx%d res=%dx%d",
             type_of ? type_of(dc) : 0, clip, rect.right, rect.bottom,
             GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES));
    put(text);
    if (ic) {
        put("\r\n");
        for (i = 0; i < sizeof(caps)/sizeof(caps[0]); ++i) {
            wsprintf(text, "%d=%d ", caps[i], GetDeviceCaps(dc, caps[i]));
            put(text);
        }
        image = CreateCompatibleBitmap(dc, 7, 9);
        memset(&bm, 0, sizeof(bm));
        if (image)
            GetObject(image, sizeof(bm), &bm);
        wsprintf(text, "bitmap=%d bpp=%d stride=%d",
                 !!image, bm.bmBitsPixel, bm.bmWidthBytes);
        put(text);
        if (image)
            DeleteObject(image);
    } else if (width > 0 && height > 0) {
        SetPixel(dc, 0, 0, RGB(255, 0, 0));
        for (i = 48; i < sizeof(data) && data[i] == 0; ++i)
            ;
        wsprintf(text, " first=%d", i);
        put(text);
    }
    DeleteDC(dc);
    modules();
    put("\r\n");
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HINSTANCE lib;
    HDC dc;
    file = OpenFile("C:\\PRB\\BOUNDS.TXT", &of, OF_CREATE | OF_WRITE);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    type_of = (TYPEFN)GetProcAddress(GetModuleHandle("GDI"), MAKEINTRESOURCE(462));
    dc = GetDC(GetDesktopWindow());
    wsprintf(text, "window=%u\r\n", type_of ? type_of(dc) : 0);
    put(text);
    ReleaseDC(GetDesktopWindow(), dc);
    check(0, 5, 3, 8, 256, 0);
    lib = LoadLibrary("C:\\PACKED\\DIRDIB.DRV");
    wsprintf(text, "private=%d", (UINT)lib >= 32);
    put(text);
    modules();
    put("\r\n");
    check(0, 5, 3, 8, 256, 0);
    check(1, 5, 3, 1, 2, 0);
    check(1, 5, 3, 4, 16, 0);
    check(1, 5, -3, 8, 256, 0);
    check(0, 0, 3, 8, 256, 0);
    check(0, 5, 0, 8, 256, 0);
    check(0, -5, 3, 8, 256, 0);
    check(0, 5, 3, 8, 257, 0);
    check(0, 5, 3, 4, 17, 0);
    check(0, 5, 3, 1, 3, 0);
    check(0, 5, 3, 8, 0, 1);
    if ((UINT)lib >= 32)
        FreeLibrary(lib);
    put("released");
    modules();
    put("\r\ndone\r\n");
    _lclose(file);
    return 0;
}
