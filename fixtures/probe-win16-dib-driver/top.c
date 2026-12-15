/* Win16 DIRDIB with a negative height, plus ordinary DCs as controls. */
#include <windows.h>
#include <string.h>

typedef WORD (FAR PASCAL *TYPEFN)(HANDLE);
static BYTE data[8192];
static char text[256];
static HFILE file;

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    TYPEFN type_of;
    HDC dc, ic, mem;
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)(data + 256);
    RGBQUAD *pal = (RGBQUAD *)(h + 1);
    BYTE *bits = (BYTE *)(pal + 256);
    RECT r;
    int clip;
    COLORREF set, read;
    file = OpenFile("C:\\PRB\\TOP.TXT", &of, OF_CREATE | OF_WRITE);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    type_of = (TYPEFN)GetProcAddress(GetModuleHandle("GDI"), MAKEINTRESOURCE(462));
    dc = CreateDC("DISPLAY", NULL, NULL, NULL);
    ic = CreateIC("DISPLAY", NULL, NULL, NULL);
    mem = CreateCompatibleDC(NULL);
    if (type_of) {
        wsprintf(text, "display=%d info=%d memory=%d\r\n",
                 type_of(dc), type_of(ic), type_of(mem));
        put();
    }
    if (type_of) {
        HBITMAP bmp = CreateBitmap(2, 2, 1, 1, NULL);
        HRGN rgn = CreateRectRgn(0, 0, 2, 2);
        wsprintf(text, "pen=%d brush=%d palette=%d font=%d bitmap=%d region=%d null=%d\r\n",
                 type_of(GetStockObject(BLACK_PEN)),
                 type_of(GetStockObject(WHITE_BRUSH)),
                 type_of(GetStockObject(DEFAULT_PALETTE)),
                 type_of(GetStockObject(SYSTEM_FONT)),
                 type_of(bmp), type_of(rgn), type_of(NULL));
        put();
        DeleteObject(bmp);
        DeleteObject(rgn);
    }
    DeleteDC(mem);
    DeleteDC(ic);
    DeleteDC(dc);
    memset(data, 0, sizeof(data));
    h->biSize = sizeof(*h);
    h->biWidth = 5;
    h->biHeight = -3;
    h->biPlanes = 1;
    h->biBitCount = 8;
    h->biClrUsed = 256;
    pal[1].rgbRed = 255;
    dc = CreateDC("DIRDIB", NULL, NULL, h);
    if (dc) {
        clip = GetClipBox(dc, &r);
        set = SetPixel(dc, 0, 0, RGB(255, 0, 0));
        read = GetPixel(dc, 0, 0);
        wsprintf(text, "clip=%d %dx%d set=%lX read=%lX rows=%u/%u/%u\r\n",
                 clip, r.right, r.bottom, set, read, bits[0], bits[8], bits[16]);
        put();
        DeleteDC(dc);
    }
    _lwrite(file, "done\r\n", 6);
    _lclose(file);
    return 0;
}
