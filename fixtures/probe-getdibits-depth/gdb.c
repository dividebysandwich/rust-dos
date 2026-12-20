/* GDB16.EXE and GDB32.EXE: what GetDIBits gives for a bitmap of the
   display's format read back at 8, 4 and 1 bits a pixel: the colour
   table it writes and the index of each pixel. The bitmap is a
   CreateCompatibleBitmap of the screen, 16 by 1, set with SetDIBits from
   an 8-bit DIB whose 16 pixels have 16 test colours, among them the
   magenta FC54FC of NFL Football's sprites and the pure FF00FF and
   FFFFFF that the game looks for in the table. Each read is made twice:
   with the screen DC's default palette, and with a logical palette of
   the DIB's 256 colours selected and realized, as the game does. The
   Win16 build logs C:\GDB.LOG and starts C:\GDB32.EXE, which adds its
   own part and the line "done". Uses wsprintf and integer arithmetic
   only, as fixtures/probe-gdi-blit/blt.c's Win16 build does. */
#include <windows.h>
#include <string.h>

#ifdef _WIN32
#define BUILD "win32"
#else
#define BUILD "win16"
#endif

static HFILE log_file;

static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
}

/* The test colours, as 0xRRGGBB. */
static const DWORD tests[16] = {
    0xFC54FCL, 0xFF00FFL, 0xFFFFFFL, 0xFCFCFCL, 0x000000L, 0x808080L, 0xC0C0C0L, 0xFF66FFL,
    0x00FF00L, 0xFF0000L, 0x0000FFL, 0x123456L, 0xA8A8A8L, 0x545454L, 0xFC5454L, 0x5454FCL};

static struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} in, out;

static struct {
    WORD version, count;
    PALETTEENTRY e[256];
} pal;

static BYTE src_bits[16];
static BYTE dst_bits[16];
static BYTE raw[64];

static void set_quad(RGBQUAD *q, DWORD rgb)
{
    q->rgbRed = (BYTE)(rgb >> 16);
    q->rgbGreen = (BYTE)(rgb >> 8);
    q->rgbBlue = (BYTE)rgb;
    q->rgbReserved = 0;
}

static DWORD quad_rgb(const RGBQUAD *q)
{
    return ((DWORD)q->rgbRed << 16) | ((DWORD)q->rgbGreen << 8) | q->rgbBlue;
}

/* The source DIB: the test colours at 0 to 15, a ramp of greys, and
   the game's palette's end, magenta at 246 to 254 and FCFCFC at 255.
   Pixel k has index k. */
static void make_source(void)
{
    int k;
    memset(&in, 0, sizeof(in));
    in.h.biSize = sizeof(BITMAPINFOHEADER);
    in.h.biWidth = 16;
    in.h.biHeight = 1;
    in.h.biPlanes = 1;
    in.h.biBitCount = 8;
    in.h.biCompression = BI_RGB;
    for (k = 0; k < 256; ++k) {
        DWORD g = (DWORD)(k & 0xFF);
        set_quad(&in.c[k], (g << 16) | (g << 8) | g);
    }
    for (k = 0; k < 16; ++k)
        set_quad(&in.c[k], tests[k]);
    for (k = 246; k < 255; ++k)
        set_quad(&in.c[k], 0xFC54FCL);
    set_quad(&in.c[255], 0xFCFCFCL);
    for (k = 0; k < 16; ++k)
        src_bits[k] = (BYTE)k;
    pal.version = 0x300;
    pal.count = 256;
    for (k = 0; k < 256; ++k) {
        pal.e[k].peRed = in.c[k].rgbRed;
        pal.e[k].peGreen = in.c[k].rgbGreen;
        pal.e[k].peBlue = in.c[k].rgbBlue;
        pal.e[k].peFlags = 0;
    }
}

static void read_back(HDC screen, HBITMAP bmp, int bits, const char *how)
{
    char line[160];
    int k, n = 1 << bits, got;
    memset(&out, 0, sizeof(out));
    memset(dst_bits, 0xEE, sizeof(dst_bits));
    out.h.biSize = sizeof(BITMAPINFOHEADER);
    out.h.biWidth = 16;
    out.h.biHeight = 1;
    out.h.biPlanes = 1;
    out.h.biBitCount = (WORD)bits;
    out.h.biCompression = BI_RGB;
    /* Markers in the fields GetDIBits could write: what it leaves of
       them shows in the log. */
    out.h.biSizeImage = 0xAAAAL;
    out.h.biXPelsPerMeter = 0x7777L;
    out.h.biYPelsPerMeter = 0x8888L;
    out.h.biClrUsed = 1;
    out.h.biClrImportant = 0x6666L;
    for (k = 0; k < 256; ++k)
        set_quad(&out.c[k], 0xEEEEEEL);
    got = GetDIBits(screen, bmp, 0, 1, dst_bits, (BITMAPINFO FAR *)&out, DIB_RGB_COLORS);
    wsprintf(line, "%s %s get%d=%d clrused=%lx sizeimage=%lx clrimportant=%lx xpels=%lx"
             " ypels=%lx\r\n", (LPSTR)BUILD, (LPSTR)how, bits, got,
             (unsigned long)out.h.biClrUsed, (unsigned long)out.h.biSizeImage,
             (unsigned long)out.h.biClrImportant, (unsigned long)out.h.biXPelsPerMeter,
             (unsigned long)out.h.biYPelsPerMeter);
    say(line);
    for (k = 0; k < n; k += 8) {
        wsprintf(line, "  table %3d: %06lx %06lx %06lx %06lx %06lx %06lx %06lx %06lx\r\n", k,
                 quad_rgb(&out.c[k]), quad_rgb(&out.c[k + 1 < n ? k + 1 : k]),
                 quad_rgb(&out.c[k + 2 < n ? k + 2 : k]), quad_rgb(&out.c[k + 3 < n ? k + 3 : k]),
                 quad_rgb(&out.c[k + 4 < n ? k + 4 : k]), quad_rgb(&out.c[k + 5 < n ? k + 5 : k]),
                 quad_rgb(&out.c[k + 6 < n ? k + 6 : k]), quad_rgb(&out.c[k + 7 < n ? k + 7 : k]));
        say(line);
        if (n == 2)
            break;
    }
    for (k = 0; k < 16; ++k) {
        int index;
        if (bits == 8)
            index = dst_bits[k];
        else if (bits == 4)
            index = (dst_bits[k / 2] >> (k & 1 ? 0 : 4)) & 15;
        else
            index = (dst_bits[k / 8] >> (7 - (k & 7))) & 1;
        wsprintf(line, "  pixel %2d %06lx -> %3d %06lx\r\n", k, tests[k], index,
                 quad_rgb(&out.c[index]));
        say(line);
    }
}

static void one(HDC screen, int with_palette)
{
    char line[160];
    const char *how = with_palette ? "palette" : "default";
    HPALETTE hpal = 0, old = 0;
    HBITMAP bmp;
    int set, k;
    long n;
    if (with_palette) {
        hpal = CreatePalette((LOGPALETTE FAR *)&pal);
        old = SelectPalette(screen, hpal, FALSE);
        wsprintf(line, "%s %s realized=%u\r\n", (LPSTR)BUILD, (LPSTR)how,
                 RealizePalette(screen));
        say(line);
    }
    bmp = CreateCompatibleBitmap(screen, 16, 1);
    set = SetDIBits(screen, bmp, 0, 1, src_bits, (BITMAPINFO FAR *)&in, DIB_RGB_COLORS);
    memset(raw, 0, sizeof(raw));
    n = GetBitmapBits(bmp, sizeof(raw), raw);
    wsprintf(line, "%s %s set=%d bitmapbits=%ld:", (LPSTR)BUILD, (LPSTR)how, set, n);
    say(line);
    for (k = 0; k < n && k < (int)sizeof(raw); ++k) {
        wsprintf(line, " %02x", raw[k]);
        say(line);
    }
    say("\r\n");
    read_back(screen, bmp, 8, how);
    read_back(screen, bmp, 4, how);
    read_back(screen, bmp, 1, how);
    DeleteObject(bmp);
    if (with_palette) {
        SelectPalette(screen, old, FALSE);
        RealizePalette(screen);
        DeleteObject(hpal);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    char line[160];
    HDC screen;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
#ifdef _WIN32
    log_file = _lopen("C:\\GDB.LOG", OF_WRITE);
    if (log_file == HFILE_ERROR)
        return 1;
    _llseek(log_file, 0, 2);
#else
    log_file = _lcreat("C:\\GDB.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 1;
#endif
    make_source();
    screen = GetDC(NULL);
    wsprintf(line, "%s version=%08lx bits=%d planes=%d rastercaps=%04x numcolors=%d "
             "sizepalette=%d\r\n", (LPSTR)BUILD, (unsigned long)GetVersion(),
             GetDeviceCaps(screen, BITSPIXEL), GetDeviceCaps(screen, PLANES),
             GetDeviceCaps(screen, RASTERCAPS), GetDeviceCaps(screen, NUMCOLORS),
             GetDeviceCaps(screen, SIZEPALETTE));
    say(line);
    one(screen, 0);
    one(screen, 1);
    ReleaseDC(NULL, screen);
#ifdef _WIN32
    say("done\r\n");
    _lclose(log_file);
#else
    say("win16 end\r\n");
    _lclose(log_file);
    WinExec("C:\\GDB32.EXE", SW_SHOWNORMAL);
#endif
    return 0;
}
