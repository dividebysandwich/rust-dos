#include <windows.h>
#include <stdio.h>
#include <string.h>

static BYTE dib[4096];
static HFILE output;
static const char init[] = "C:\\PRB\\INIT.OK";
static const char wep[] = "C:\\PRB\\WEP.OK";

static const char attach[] = "C:\\PRB\\DLL.OK";

static const char enabled[] = "C:\\PRB\\ENABLE.OK";

static int has_marker(const char *file)
{
    HFILE in = _lopen(file, OF_READ);
    if (in == HFILE_ERROR)
        return 0;
    _lclose(in);
    return 1;
}

static int read_wep(void)
{
    WORD reason;
    WORD count;
    HFILE in = _lopen(wep, OF_READ);
    if (in == HFILE_ERROR)
        return -1;
    count = _lread(in, &reason, sizeof(reason));
    _lclose(in);
    return count == sizeof(reason) ? reason : -2;
}

static void probe(const char *phase, BOOL info)
{
    char line[120];
    int written;
    HDC dc;
    remove(init);
    remove(wep);
    remove(attach);
    remove(enabled);
    dc = info ? CreateIC("DIB", NULL, NULL, dib)
              : CreateDC("DIB", NULL, NULL, dib);
    written = wsprintf(line, "%s context=%u libmain=%u dllentry=%u enable=%u wep-arg=%d loaded=%u\r\n",
                       (LPCSTR)phase, !!dc, has_marker(init), has_marker(attach), has_marker(enabled), read_wep(),
                       !!GetModuleHandle("DIB.DRV"));
    _lwrite(output, line, written);
    if (dc)
        DeleteDC(dc);
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)dib;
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
    output = _lcreat("C:\\PRB\\DIBFAIL.TXT", 0);
    if (output == HFILE_ERROR)
        return 1;
    probe("CreateDC", FALSE);
    probe("CreateIC", TRUE);
    _lwrite(output, "done\r\n", 6);
    _lclose(output);
    return 0;
}
