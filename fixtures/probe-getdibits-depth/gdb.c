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

#ifdef _WIN32
/* The M lines: the header fields GetDIBits leaves, for a
   monochrome CreateBitmap (m), a bitmap compatible with the screen (h),
   CreateBitmaps of 4, 8, 24 and 32 bits a pixel (4, 8, 24, 32), and DIB
   sections of 8 bits (s) and of 32 bits with BI_BITFIELDS, masks 0000FF
   00FF00 FF0000 as Wine's bitmap.c makes it (f). Each is 16x2, read at
   8, 4, 1, 16, 24 and 32 bits with DIB_RGB_COLORS and DIB_PAL_COLORS,
   top down and bottom up, without and with the bits, with biClrUsed 1,
   5555 and 0 (with biSizeImage 0 too). The Z lines read each one as
   Wine's bitmap.c:1999 does: a call with biBitCount 0 fills the header,
   and a call with the bits follows with that header. A bitmap not made
   gets "M<x> none". The Y lines make the biBitCount 0 call with
   biClrUsed 5555 and biSizeImage AAAA. The V4 lines (Win32) read each
   bitmap at 8, 24 and 32 bits with a 108-byte BITMAPV4HEADER whose
   fields past the first 40 bytes hold CD bytes, and name each of those
   that changed. The Win16 build makes no M lines: there the matrix
   stopped returning within the reads of m (its first read at 4 bits:
   DIB_RGB_COLORS, bottom up, no bits) and within those of h (#4775). */
static BYTE mbits[512];

/* Closes and reopens the log, so what it holds reaches the disk even if
   a later call faults. */
static void flush_log(void)
{
    _lclose(log_file);
    log_file = _lopen("C:\\GDB.LOG", OF_WRITE);
    _llseek(log_file, 0, 2);
}

static void mark_header(int bpp, int height, DWORD used)
{
    memset(&out, 0xCD, sizeof(out));
    out.h.biSize = sizeof(BITMAPINFOHEADER);
    out.h.biWidth = 16;
    out.h.biHeight = height;
    out.h.biPlanes = 1;
    out.h.biBitCount = (WORD)bpp;
    out.h.biCompression = BI_RGB;
    out.h.biSizeImage = used ? 0xAAAAL : 0;
    out.h.biXPelsPerMeter = 0x7777L;
    out.h.biYPelsPerMeter = 0x8888L;
    out.h.biClrUsed = used;
    out.h.biClrImportant = 0x6666L;
}

static int written(void)
{
    int k, n = 0;
    const BYTE *c = (const BYTE *)out.c;
    for (k = 0; k < 1024; k += 2)
        n += c[k] != 0xCD || c[k + 1] != 0xCD;
    return n;
}

static void header_line(const char *head)
{
    char line[200];
    wsprintf(line, "%s clrused=%lx sizeimage=%lx clrimportant=%lx xpels=%lx ypels=%lx"
             " bitcount=%u compression=%lu written=%d\r\n", (LPSTR)head,
             (unsigned long)out.h.biClrUsed, (unsigned long)out.h.biSizeImage,
             (unsigned long)out.h.biClrImportant, (unsigned long)out.h.biXPelsPerMeter,
             (unsigned long)out.h.biYPelsPerMeter, (unsigned)out.h.biBitCount,
             (unsigned long)out.h.biCompression, written());
    say(line);
}

static DWORD v4[27 + 256];

static void v4_lines(HDC mem, HBITMAP bmp, const char *name)
{
    static const int bpps[3] = {8, 24, 32};
    char line[400];
    int d, with, k, n, got, table;
    for (d = 0; d < 3; ++d)
        for (with = 0; with < 2; ++with) {
            memset(v4, 0xCD, sizeof(v4));
            v4[0] = 108;
            v4[1] = 16;
            v4[2] = (DWORD)-2;
            v4[3] = 1 | ((DWORD)bpps[d] << 16);
            v4[4] = BI_RGB;
            v4[5] = 0xAAAAL;
            v4[6] = 0x7777L;
            v4[7] = 0x8888L;
            v4[8] = 1;
            v4[9] = 0x6666L;
            memset(mbits, 0, sizeof(mbits));
            got = GetDIBits(mem, bmp, 0, 2, with ? mbits : NULL, (BITMAPINFO *)v4,
                            DIB_RGB_COLORS);
            n = wsprintf(line, "%s V4%s %d %s get=%d sizeimage=%lx clrused=%lx"
                         " clrimportant=%lx xpels=%lx ypels=%lx compression=%lu changed=",
                         (LPSTR)BUILD, (LPSTR)name, bpps[d], (LPSTR)(with ? "bits" : "nobits"),
                         got, v4[5], v4[8], v4[9], v4[6], v4[7], v4[4]);
            for (k = 10; k < 27; ++k)
                if (v4[k] != 0xCDCDCDCDUL)
                    n += wsprintf(line + n, "%d:%lx,", k, v4[k]);
            for (table = 0, k = 27; k < 27 + 256; ++k)
                table += v4[k] != 0xCDCDCDCDUL;
            wsprintf(line + n, " table=%d\r\n", table);
            say(line);
        }
}

static void matrix(HDC screen)
{
    static const int bpps[6] = {8, 4, 1, 16, 24, 32};
    static const DWORD used[3] = {1, 0x5555L, 0};
    static char names[8][3] = {"m", "h", "4", "8", "24", "32", "s", "f"};
    HBITMAP bmps[8];
    HDC mem = CreateCompatibleDC(screen);
    char head[80];
    int b, d, usage, top, with, u, got;
    memset(bmps, 0, sizeof(bmps));
    bmps[0] = CreateBitmap(16, 2, 1, 1, NULL);
    bmps[1] = CreateCompatibleBitmap(screen, 16, 2);
    bmps[2] = CreateBitmap(16, 2, 1, 4, NULL);
    bmps[3] = CreateBitmap(16, 2, 1, 8, NULL);
    bmps[4] = CreateBitmap(16, 2, 1, 24, NULL);
    bmps[5] = CreateBitmap(16, 2, 1, 32, NULL);
    {
        void *bits;
        static const DWORD masks[3] = {0x0000FFL, 0x00FF00L, 0xFF0000L};
        int k;
        mark_header(8, 2, 0);
        for (k = 0; k < 256; ++k)
            set_quad(&out.c[k], tests[k & 15]);
        bmps[6] = CreateDIBSection(screen, (BITMAPINFO *)&out, DIB_RGB_COLORS, &bits, NULL, 0);
        mark_header(32, 2, 0);
        out.h.biCompression = BI_BITFIELDS;
        memcpy(out.c, masks, sizeof(masks));
        bmps[7] = CreateDIBSection(screen, (BITMAPINFO *)&out, DIB_RGB_COLORS, &bits, NULL, 0);
    }
    for (b = 0; b < 8; ++b) {
        flush_log();
        if (!bmps[b]) {
            wsprintf(head, "%s M%s none\r\n", (LPSTR)BUILD, (LPSTR)names[b]);
            say(head);
            continue;
        }
        for (d = 0; d < 6; ++d)
            for (usage = 0; usage < 2; ++usage)
                for (top = 0; top < 2; ++top)
                    for (with = 0; with < 2; ++with)
                        for (u = 0; u < 3; ++u) {
                            mark_header(bpps[d], top ? -2 : 2, used[u]);
                            memset(mbits, 0, sizeof(mbits));
                            got = GetDIBits(mem, bmps[b], 0, 2, with ? mbits : NULL,
                                            (BITMAPINFO FAR *)&out, usage);
                            wsprintf(head, "%s M%s %d %s %s %s mark=%lx get=%d",
                                     (LPSTR)BUILD, (LPSTR)names[b], bpps[d],
                                     (LPSTR)(usage ? "pal" : "rgb"),
                                     (LPSTR)(top ? "down" : "up"),
                                     (LPSTR)(with ? "bits" : "nobits"),
                                     (unsigned long)used[u], got);
                            header_line(head);
                        }
        /* Wine's sequence: biBitCount 0 fills the header, then the bits. */
        mark_header(0, 2, 0);
        memset(&out.c, 0xCD, sizeof(out.c));
        got = GetDIBits(mem, bmps[b], 0, 2, NULL, (BITMAPINFO FAR *)&out, DIB_RGB_COLORS);
        wsprintf(head, "%s Z%s zero get=%d", (LPSTR)BUILD, (LPSTR)names[b], got);
        header_line(head);
        out.h.biSizeImage = 0xAAAAL;
        memset(&out.c, 0xCD, sizeof(out.c));
        memset(mbits, 0, sizeof(mbits));
        got = GetDIBits(mem, bmps[b], 0, 2, mbits, (BITMAPINFO FAR *)&out, DIB_RGB_COLORS);
        wsprintf(head, "%s Z%s bits get=%d", (LPSTR)BUILD, (LPSTR)names[b], got);
        header_line(head);
        mark_header(0, 2, 0x5555L);
        got = GetDIBits(mem, bmps[b], 0, 2, NULL, (BITMAPINFO FAR *)&out, DIB_RGB_COLORS);
        wsprintf(head, "%s Y%s zero get=%d", (LPSTR)BUILD, (LPSTR)names[b], got);
        header_line(head);
        v4_lines(mem, bmps[b], names[b]);
        DeleteObject(bmps[b]);
    }
    DeleteDC(mem);
}
#endif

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
#ifdef _WIN32
    flush_log();
    matrix(screen);
#endif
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
