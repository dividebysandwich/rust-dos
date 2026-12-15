/* Win16 packed DIBs passed to GDI.CreateDC and CreateIC. */
#include <windows.h>
#include <string.h>

static HFILE file;
static char text[256];
static BYTE data[8192];

static void put(const char *s)
{
    _lwrite(file, s, lstrlen(s));
}

static void check(const char *driver, int depth, int colors, int ic)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)data;
    RGBQUAD *pal = (RGBQUAD *)(h + 1);
    BYTE *bits = (BYTE *)(pal + colors);
    HDC dc;
    int side = colors == 2 ? 32 : 16;
    int stride = side * depth / 8;
    RECT rect;
    COLORREF set, read;
    int clip;

    memset(data, 0, sizeof(data));
    h->biSize = sizeof(*h);
    h->biWidth = side;
    h->biHeight = side;
    h->biPlanes = 1;
    h->biBitCount = depth;
    h->biSizeImage = stride * side;
    h->biClrUsed = colors;
    if (colors > 1)
        pal[1].rgbRed = 255;
    wsprintf(text, "%s %s %d/%d ", (LPSTR)driver, (LPSTR)(ic ? "IC" : "DC"),
             depth, colors);
    put(text);
    dc = ic ? CreateIC(driver, NULL, NULL, data)
            : CreateDC(driver, NULL, NULL, data);
    if (!dc) {
        put("failed\r\n");
        return;
    }
    clip = GetClipBox(dc, &rect);
    wsprintf(text, "tech=%d res=%dx%d bpp=%d planes=%d colors=%d clip=%d %dx%d ",
             GetDeviceCaps(dc, TECHNOLOGY), GetDeviceCaps(dc, HORZRES),
             GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, BITSPIXEL),
             GetDeviceCaps(dc, PLANES), GetDeviceCaps(dc, NUMCOLORS),
             clip, rect.right, rect.bottom);
    put(text);
    if (!ic) {
        set = SetPixel(dc, 0, 0, RGB(255, 0, 0));
        read = GetPixel(dc, 0, 0);
        wsprintf(text, "set=%lX read=%lX first=%u last=%u ", set, read,
                 bits[0], bits[stride * (side - 1)]);
        put(text);
    }
    wsprintf(text, "delete=%d\r\n", DeleteDC(dc));
    put(text);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    int i;
    const char *names[] = {"DIB", "DIRDIB", "NODRVR"};
    file = OpenFile("C:\\PRB\\DIB.TXT", &of, OF_CREATE | OF_WRITE);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    for (i = 0; i < 3; ++i) {
        check(names[i], 1, 2, 0);
        check(names[i], 4, 16, 0);
        check(names[i], 8, 2, 0);
        check(names[i], 8, 256, 0);
        check(names[i], 16, 0, 0);
        check(names[i], 24, 0, 0);
        check(names[i], 32, 0, 0);
        check(names[i], 8, 256, 1);
        check(names[i], 16, 0, 1);
    }
    check("DIRDIB.DRV", 8, 256, 0);
    put("done\r\n");
    _lclose(file);
    return 0;
}
