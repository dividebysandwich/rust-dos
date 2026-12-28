#include <windows.h>
#include <string.h>

typedef UINT (FAR PASCAL *Enable)(LPVOID, WORD, LPSTR, LPSTR, LPVOID);

static BYTE dib[4096];
static WORD info[64];

static void query(HFILE file, Enable enable, WORD style)
{
    char line[160];
    UINT result;
    int n;
    memset(info, 0, sizeof(info));
    result = enable(info, style, NULL, NULL, dib);
    n = wsprintf(line, "style=%u result=%u width=%u height=%u bits=%u planes=%u\r\n",
                 style, result, info[4], info[5], info[6], info[7]);
    _lwrite(file, line, n);
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)dib;
    HINSTANCE lib;
    Enable enable;
    HFILE output;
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
    output = _lcreat("C:\\PRB\\REALQRY.TXT", 0);
    if (output == HFILE_ERROR)
        return 1;
    lib = LoadLibrary("DIB.DRV");
    enable = lib >= 32 ? (Enable)GetProcAddress(lib, "ENABLE") : NULL;
    if (enable) {
        query(output, enable, 1);
        query(output, enable, 0x8001);
    }
    if (lib >= 32)
        FreeLibrary(lib);
    _lwrite(output, "done\r\n", 6);
    _lclose(output);
    return 0;
}
