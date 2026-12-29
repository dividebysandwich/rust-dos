#include <windows.h>
#include <string.h>

static HFILE file;
static BYTE first_image[4096], second_image[4096];
static char text[120];

static void put(const char *s)
{
    _lwrite(file, s, lstrlen(s));
}

static HDC make_dc(const char *driver, BYTE *image)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)image;
    memset(image, 0, 4096);
    h->biSize = sizeof(*h);
    h->biWidth = 32;
    h->biHeight = 32;
    h->biPlanes = 1;
    h->biBitCount = 8;
    h->biSizeImage = 1024;
    h->biClrUsed = 2;
    ((RGBQUAD *)(h + 1))[1].rgbRed = 255;
    return CreateDC(driver, NULL, NULL, image);
}

static void modules(const char *phase)
{
    HINSTANCE dib = GetModuleHandle("DIB.DRV");
    HINSTANCE director = GetModuleHandle("DIRDIB.DRV");
    put(phase);
    wsprintf(text, " dib=%d director=%d same=%d dib-uses=%u director-uses=%u\r\n",
             !!dib, !!director, dib && dib == director,
             dib ? GetModuleUsage(dib) : 0, director ? GetModuleUsage(director) : 0);
    put(text);
}

static void order(const char *first, const char *second)
{
    HDC a, b;
    HINSTANCE lib1, lib2;
    put(first);
    put(" then ");
    put(second);
    put("\r\n");
    a = make_dc(first, first_image);
    b = make_dc(second, second_image);
    wsprintf(text, "first=%d second=%d\r\n", !!a, !!b);
    put(text);
    modules("while active");
    lib1 = LoadLibrary("DIB.DRV");
    lib2 = LoadLibrary("DIRDIB.DRV");
    wsprintf(text, "late load dib=%d director=%d same=%d\r\n",
             lib1 >= 32, lib2 >= 32, lib1 >= 32 && lib1 == lib2);
    put(text);
    if (a)
        DeleteDC(a);
    if (b)
        DeleteDC(b);
    modules("after DCs");
    if (lib1 >= 32)
        FreeLibrary(lib1);
    if (lib2 >= 32)
        FreeLibrary(lib2);
    modules("after libraries");
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    (void)instance; (void)prev; (void)cmd; (void)show;
    file = _lcreat("C:\\PRB\\COEXIST.TXT", 0);
    if (file == HFILE_ERROR)
        return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    modules("initial");
    order("DIRDIB", "DIB");
    order("DIB", "DIRDIB");
    put("done\r\n");
    _lclose(file);
    return 0;
}
