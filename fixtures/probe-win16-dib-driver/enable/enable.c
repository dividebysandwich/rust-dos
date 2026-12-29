#include <windows.h>
#include <dos.h>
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

static void enable_args(void)
{
    char line[120];
    unsigned int args[9];
    unsigned int read;
    HFILE in = _lopen(enabled, OF_READ);
    int len;
    if (in == HFILE_ERROR)
        return;
    read = _lread(in, args, sizeof(args));
    _lclose(in);
    if (read != sizeof(args))
        return;
    len = wsprintf(line, "style=%u device=%u type=%u output=%u dib=%u\r\n",
                   args[6], !!(args[7] | args[8]), !!(args[4] | args[5]),
                   !!(args[2] | args[3]),
                   args[0] == FP_OFF((void FAR *)dib)
                       && args[1] == FP_SEG((void FAR *)dib));
    _lwrite(output, line, len);
}

static void probe(const char *phase, BOOL info, LPCSTR device,
                  LPCSTR destination)
{
    char line[120];
    int written;
    HDC dc;
    remove(init);
    remove(wep);
    remove(attach);
    remove(enabled);
    dc = info ? CreateIC("DIB", device, destination, dib)
              : CreateDC("DIB", device, destination, dib);
    written = wsprintf(line, "%s context=%u libmain=%u dllentry=%u enable=%u wep-arg=%d loaded=%u\r\n",
                       (LPCSTR)phase, !!dc, has_marker(init), has_marker(attach), has_marker(enabled), read_wep(),
                       !!GetModuleHandle("DIB.DRV"));
    _lwrite(output, line, written);
    enable_args();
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
#ifdef PROBE_STRINGS
    probe("CreateDC", FALSE, "Sample device", "Sample port");
    probe("CreateIC", TRUE, "Sample device", "Sample port");
#else
    probe("CreateDC", FALSE, NULL, NULL);
    probe("CreateIC", TRUE, NULL, NULL);
#endif
    _lwrite(output, "done\r\n", 6);
    _lclose(output);
    return 0;
}
