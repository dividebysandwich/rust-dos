/* Further checks of packed bitmaps on the Win16 device driver. */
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

static void check(int ic, int colors, int height, int planes, int size,
                  int compression, int depth)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)data;
    RGBQUAD *pal = (RGBQUAD *)(h + 1);
    BYTE *bits = (BYTE *)(pal + (colors ? colors : 256));
    HDC dc;
    HBITMAP image, prev;
    BITMAP bm;
    RECT rect;
    int i, deleted;
    int caps[] = {0, 4, 6, 16, 18, 20, 22, 26, 28, 30, 32, 34, 36, 38,
                  40, 42, 44, 88, 90, 104, 106, 108, 116, 117, 118};

    memset(data, 0, sizeof(data));
    h->biSize = size;
    h->biWidth = 5;
    h->biHeight = height;
    h->biPlanes = planes;
    h->biBitCount = depth;
    h->biCompression = compression;
    h->biClrUsed = colors;
    pal[1].rgbRed = 255;
    wsprintf(text, "ic=%d used=%d h=%d planes=%d size=%d compression=%d depth=%d ",
             ic, colors, height, planes, size, compression, depth);
    put(text);
    dc = ic ? CreateIC("DIRDIB", NULL, NULL, data)
            : CreateDC("DIRDIB", NULL, NULL, data);
    if (!dc) {
        put("failed\r\n");
        return;
    }
    GetClipBox(dc, &rect);
    wsprintf(text, "type=%u res=%dx%d clip=%dx%d\r\n",
             type_of ? type_of(dc) : 0, GetDeviceCaps(dc, HORZRES),
             GetDeviceCaps(dc, VERTRES), rect.right, rect.bottom);
    put(text);
    if (planes == 1 && size == 40 && !compression && height == 3) {
        for (i = 0; i < sizeof(caps)/sizeof(caps[0]); ++i) {
            wsprintf(text, "%d=%d ", caps[i], GetDeviceCaps(dc, caps[i]));
            put(text);
        }
        put("\r\n");
        image = CreateCompatibleBitmap(dc, 7, 9);
        memset(&bm, 0, sizeof(bm));
        if (image)
            GetObject(image, sizeof(bm), &bm);
        prev = image ? SelectObject(dc, image) : NULL;
        wsprintf(text, "bitmap=%d bpp=%d planes=%d stride=%d selected=%d ",
                 !!image, bm.bmBitsPixel, bm.bmPlanes, bm.bmWidthBytes, !!prev);
        put(text);
        if (prev)
            SelectObject(dc, prev);
        if (image)
            DeleteObject(image);
        if (!ic) {
            SetPixel(dc, 0, 0, RGB(255, 0, 0));
            wsprintf(text, "before=%u/%u/%u ", bits[0], bits[8], bits[16]);
            put(text);
        }
    }
    deleted = DeleteDC(dc);
    wsprintf(text, "deleted=%d after=%u/%u/%u\r\n", deleted,
             bits[0], bits[8], bits[16]);
    put(text);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    file = OpenFile("C:\\PRB\\MORE.TXT", &of, OF_CREATE | OF_WRITE);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    type_of = (TYPEFN)GetProcAddress(GetModuleHandle("GDI"), MAKEINTRESOURCE(462));
    check(0, 256, 3, 1, 40, 0, 8);
    check(1, 256, 3, 1, 40, 0, 8);
    check(0, 0, 3, 1, 40, 0, 8);
    check(0, 2, 3, 1, 40, 0, 1);
    check(0, 16, 3, 1, 40, 0, 4);
    check(0, 256, 3, 2, 40, 0, 8);
    check(0, 256, 3, 1, 40, 1, 8);
    check(0, 256, 3, 1, 12, 0, 8);
    check(0, 256, 3, 1, 44, 0, 8);
    check(0, 256, -3, 1, 40, 0, 8);
    put("done\r\n");
    _lclose(file);
    return 0;
}
