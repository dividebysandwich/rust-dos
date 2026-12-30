#include <windows.h>
#include <string.h>

static BYTE dib[4096];

static int marker_exists(void)
{
    HFILE marker = _lopen("C:\\PRB\\INIT.OK", OF_READ);
    if (marker == HFILE_ERROR)
        return 0;
    _lclose(marker);
    return 1;
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)dib;
    HDC dc;
    HINSTANCE lib;
    HFILE log;
    char text[120];
    int length;

    (void)current; (void)previous; (void)cmd; (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    memset(dib, 0, sizeof(dib));
    h->biSize = sizeof(*h);
    h->biWidth = 32;
    h->biHeight = 32;
    h->biPlanes = 1;
    h->biBitCount = 8;
    h->biSizeImage = 1024;
    h->biClrUsed = 2;
    log = _lcreat("C:\\PRB\\LIFETIME.TXT", 0);
    if (log == HFILE_ERROR)
        return 1;
    length = wsprintf(text, "before=%d\r\n", marker_exists());
    _lwrite(log, text, length);
    dc = CreateDC("DIB", NULL, NULL, dib);
    length = wsprintf(text, "create=%d marker-after-create=%d\r\n",
                      !!dc, marker_exists());
    _lwrite(log, text, length);
    if (dc)
        DeleteDC(dc);
    lib = LoadLibrary("DIB.DRV");
    length = wsprintf(text, "explicit-load=%d marker-after-load=%d\r\n",
                      lib >= 32, marker_exists());
    _lwrite(log, text, length);
    if (lib >= 32)
        FreeLibrary(lib);
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    return 0;
}
