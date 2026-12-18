/* INV32.EXE: the entries 16-, 24- and 32-bit colours get in 8- and
   4-bit DIB sections. Every colour of 5 bits a channel, 32768 of them
   in a 256x128 DIB, goes by SetDIBits into a section of each table,
   and the log has the entry each pixel got, read from the section's
   bits. Then, against that, each colour with its low 3 bits set,
   4096 random colours, 16-bit (5:5:5) and 32-bit bits, BitBlt from a
   24-bit section and StretchDIBits: the log has how many pixels got
   another entry than the colour's 5-bit cell did, and the first of
   them. So too into 1-bit sections of black and white and of two random
   colours, and from 16-bit bits of 5:6:5 masks, whose entries in the
   1-bit ones it has in full, 32-bit bits whose top byte is
   0xFF, and then CreateDIBitmap without a DC of a 1-bit black and white
   DIB. Logs C:\INV.LOG. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define W 256
#define H 128
#define N (W * H)

static HFILE log_file;
static const char *log_name = "C:\\INV.LOG";

static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
    _lclose(log_file);
    log_file = _lopen(log_name, OF_WRITE);
    _llseek(log_file, 0, 2);
}

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} table, source;

static BYTE grid[N];
static BYTE *src_bits;
static unsigned long seed;
/* make_source's 16-bit bits are of 5:6:5 masks, its 32-bit ones have
   0xFF in their top byte. */
static int masks565, top_byte;

static unsigned rnd(void)
{
    seed = seed * 1103515245UL + 12345UL;
    return (unsigned)(seed >> 16) & 0x7FFF;
}

/* The section's table: `which` 0 a grey ramp but for entry 1 white,
   1 a 6x6x6 cube then greys, 2 random colours, 3 128 random colours
   each twice (i and i + 128), 4 the VGA's 16, 5 16 random, 6 black
   and white, 7 two random, and for INVM32.EXE (-dMORE) 8 white and
   black, 9 7's two the other way, 10 c0c0c0 and 404040, 11 the
   reverse, 12 ffffff and 000080, 13 003c00 and 0000c8, 14 the
   reverse, 15 ff0000 and 006600, 16 the reverse, 17 c80000 and
   006400, 18 the reverse. */
static unsigned make_table(int which)
{
    static const BYTE vga[16][3] = {
        {0, 0, 0}, {128, 0, 0}, {0, 128, 0}, {128, 128, 0}, {0, 0, 128}, {128, 0, 128},
        {0, 128, 128}, {192, 192, 192}, {128, 128, 128}, {255, 0, 0}, {0, 255, 0},
        {255, 255, 0}, {0, 0, 255}, {255, 0, 255}, {0, 255, 255}, {255, 255, 255}};
    unsigned k, n = which >= 6 ? 2 : which >= 4 ? 16 : 256;
    memset(&table, 0, sizeof(table));
    table.header.biSize = sizeof(table.header);
    table.header.biWidth = W;
    table.header.biHeight = H;
    table.header.biPlanes = 1;
    table.header.biBitCount = (WORD)(n == 2 ? 1 : n == 16 ? 4 : 8);
    table.header.biClrUsed = n;
    seed = which == 7 || which == 9 ? 31337 : which == 5 ? 4242 : which == 3 ? 777 : 12345;
    for (k = 0; k < n; ++k) {
        BYTE r, g, b;
        unsigned at = which == 9 ? 1 - k : k;
        switch (which) {
        case 0:
            r = g = b = (BYTE)(k == 1 ? 255 : k);
            break;
        case 1:
            if (k < 216) {
                r = (BYTE)(k / 36 * 51);
                g = (BYTE)(k / 6 % 6 * 51);
                b = (BYTE)(k % 6 * 51);
            } else {
                r = g = b = (BYTE)((k - 216) * 255 / 39);
            }
            break;
        case 6:
            r = g = b = (BYTE)(k ? 255 : 0);
            break;
        case 8:
            r = g = b = (BYTE)(k ? 0 : 255);
            break;
        case 10:
        case 11:
            r = g = b = (BYTE)((k == 0) == (which == 10) ? 192 : 64);
            break;
        case 12:
            r = g = (BYTE)(k ? 0 : 255);
            b = (BYTE)(k ? 128 : 255);
            break;
        case 13:
        case 14:
            r = 0;
            g = (BYTE)((k == 0) == (which == 13) ? 60 : 0);
            b = (BYTE)(g ? 0 : 200);
            break;
        case 15:
        case 16:
            r = (BYTE)((k == 0) == (which == 15) ? 255 : 0);
            g = (BYTE)(r ? 0 : 102);
            b = 0;
            break;
        case 17:
        case 18:
            r = (BYTE)((k == 0) == (which == 17) ? 200 : 0);
            g = (BYTE)(r ? 0 : 100);
            b = 0;
            break;
        case 4:
            r = vga[k][0];
            g = vga[k][1];
            b = vga[k][2];
            break;
        default:
            if (which == 3 && k >= 128) {
                r = table.colors[k - 128].rgbRed;
                g = table.colors[k - 128].rgbGreen;
                b = table.colors[k - 128].rgbBlue;
            } else {
                r = (BYTE)rnd();
                g = (BYTE)rnd();
                b = (BYTE)rnd();
            }
            break;
        }
        table.colors[at].rgbRed = r;
        table.colors[at].rgbGreen = g;
        table.colors[at].rgbBlue = b;
    }
    return n;
}

/* A source DIB of `bpp` bits: pixel i is the colour of 5-bit cell i
   (red the top 5 bits of i) with `low` in each channel's low 3 bits,
   or with `random`, a random colour. */
static void make_source(unsigned bpp, unsigned low, int random)
{
    unsigned i;
    BYTE *p = src_bits;
    memset(&source, 0, sizeof(source));
    source.header.biSize = sizeof(source.header);
    source.header.biWidth = W;
    source.header.biHeight = H;
    source.header.biPlanes = 1;
    source.header.biBitCount = (WORD)bpp;
    if (bpp == 16 && masks565) {
        DWORD *m = (DWORD *)source.colors;
        source.header.biCompression = BI_BITFIELDS;
        m[0] = 0xF800;
        m[1] = 0x07E0;
        m[2] = 0x001F;
    }
    seed = 99;
    for (i = 0; i < N; ++i) {
        unsigned r = (i >> 10 & 31) << 3 | low, g = (i >> 5 & 31) << 3 | low,
                 b = (i & 31) << 3 | low;
        if (random) {
            r = rnd() & 255;
            g = rnd() & 255;
            b = rnd() & 255;
        }
        if (bpp == 16) {
            WORD v = (WORD)(masks565 ? (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
                                     : (r >> 3) << 10 | (g >> 3) << 5 | b >> 3);
            *p++ = (BYTE)v;
            *p++ = (BYTE)(v >> 8);
        } else {
            *p++ = (BYTE)b;
            *p++ = (BYTE)g;
            *p++ = (BYTE)r;
            if (bpp == 32)
                *p++ = (BYTE)(top_byte ? 0xFF : 0);
        }
    }
}

/* The 5-bit cell of source pixel i. */
static unsigned cell(unsigned bpp, unsigned i)
{
    BYTE *p = src_bits + i * (bpp / 8);
    if (bpp == 16 && masks565) {
        unsigned v = (unsigned)(p[0] | p[1] << 8);
        return (v >> 11) << 10 | (v >> 6 & 31) << 5 | (v & 31);
    }
    if (bpp == 16)
        return (unsigned)(p[0] | p[1] << 8) & 0x7FFF;
    return (unsigned)(p[2] >> 3) << 10 | (unsigned)(p[1] >> 3) << 5 | p[0] >> 3;
}

static HBITMAP section(HDC dc, BYTE **bits)
{
    return CreateDIBSection(dc, (BITMAPINFO *)&table, DIB_RGB_COLORS, (void **)bits, NULL, 0);
}

/* Entry of pixel i in a section's bits (rows bottom up, as the
   source's). */
static unsigned entry(const BYTE *bits, unsigned bpp, unsigned i)
{
    unsigned stride = W * bpp / 8;
    unsigned x = i % W, y = i / W;
    BYTE v = bits[y * stride + x * bpp / 8];
    if (bpp == 1)
        return v >> (7 - x % 8) & 1;
    return bpp == 8 ? v : (x & 1 ? v & 15 : v >> 4);
}

/* Logs how many of the section's pixels differ from `grid` at their
   source's cell, and the first 40. */
static void compare(const char *name, const BYTE *bits, unsigned bpp, unsigned src_bpp)
{
    char line[200];
    unsigned i, wrong = 0, shown = 0;
    for (i = 0; i < N; ++i) {
        unsigned c = cell(src_bpp, i), e = entry(bits, bpp, i);
        if (e != grid[c]) {
            if (shown < 40) {
                BYTE *p = src_bits + i * (src_bpp / 8);
                if (src_bpp == 16)
                    sprintf(line, "  pixel %u cell %04x got %u, cell's %u\r\n", i, c, e, grid[c]);
                else
                    sprintf(line, "  pixel %u colour %02x%02x%02x got %u, cell's %u\r\n", i, p[2],
                            p[1], p[0], e, grid[c]);
                say(line);
                ++shown;
            }
            ++wrong;
        }
    }
    sprintf(line, "%s: %u of %u differ\r\n", name, wrong, N);
    say(line);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const char *const tables[19] = {
        "grey",        "cube",       "random",     "pairs",          "vga16",
        "random16",    "bw2",        "random2",    "wb2",            "random2 swapped",
        "silver dark", "dark silver", "white navy", "green blue",    "blue green",
        "red green",   "green red",   "dim red green", "green dim red"};
    HDC screen, memory, other;
    HGLOBAL mem;
    int t;
    unsigned i, n, bpp;
    char line[300];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    log_file = _lcreat(log_name, 0);
    if (log_file == HFILE_ERROR)
        return 4;
    mem = GlobalAlloc(GMEM_FIXED, (DWORD)N * 4);
    src_bits = mem ? (BYTE *)GlobalLock(mem) : 0;
    if (!src_bits)
        return 5;
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    other = CreateCompatibleDC(screen);
    sprintf(line, "desktop bits=%d\r\n", GetDeviceCaps(screen, BITSPIXEL));
    say(line);
#ifdef MORE
    for (t = 8; t < 19; ++t) {
#else
    for (t = 0; t < 8; ++t) {
#endif
        BYTE *bits, *bits24;
        HBITMAP image, old, from, other_old;
        int r;
        n = make_table(t);
        bpp = table.header.biBitCount;
        sprintf(line, "table %s, %u entries:", tables[t], n);
        say(line);
        for (i = 0; i < n; ++i) {
            sprintf(line + (i % 16) * 7, " %02x%02x%02x", table.colors[i].rgbRed,
                    table.colors[i].rgbGreen, table.colors[i].rgbBlue);
            if (i % 16 == 15 || i == n - 1)
                say(line);
        }
        say("\r\n");

        /* The grid: every 5-bit cell, its low bits 0. */
        image = section(screen, &bits);
        make_source(24, 0, 0);
        r = SetDIBits(screen, image, 0, H, src_bits, (BITMAPINFO *)&source, DIB_RGB_COLORS);
        sprintf(line, "grid returned=%d, entry of cell 0000 on, 64 a line:\r\n", r);
        say(line);
        for (i = 0; i < N; ++i) {
            grid[i] = (BYTE)entry(bits, bpp, i);
            sprintf(line + (i % 64) * 2, "%02x", grid[i]);
            if (i % 64 == 63) {
                strcat(line, "\r\n");
                say(line);
            }
        }
        DeleteObject(image);

#define CASE(name, src_bpp, low, random)                                                         \
    image = section(screen, &bits);                                                              \
    make_source(src_bpp, low, random);                                                           \
    SetDIBits(screen, image, 0, H, src_bits, (BITMAPINFO *)&source, DIB_RGB_COLORS);             \
    GdiFlush();                                                                                  \
    compare(name, bits, bpp, src_bpp);                                                           \
    DeleteObject(image)

        CASE("low bits 7", 24, 7, 0);
        CASE("random colours", 24, 0, 1);
        CASE("16-bit bits", 16, 0, 0);
        CASE("32-bit bits", 32, 0, 0);
        masks565 = 1;
        CASE("16-bit bits of 5:6:5 masks", 16, 0, 0);
        if (bpp == 1) {
            /* All of it: the entry of each cell's colour. */
            image = section(screen, &bits);
            make_source(16, 0, 0);
            SetDIBits(screen, image, 0, H, src_bits, (BITMAPINFO *)&source, DIB_RGB_COLORS);
            GdiFlush();
            say("5:6:5 entries, cell 0000 on, 64 a line:\r\n");
            for (i = 0; i < N; ++i) {
                sprintf(line + (i % 64) * 2, "%02x", entry(bits, bpp, i));
                if (i % 64 == 63) {
                    strcat(line, "\r\n");
                    say(line);
                }
            }
            DeleteObject(image);
        }
        masks565 = 0;
        top_byte = 1;
        CASE("32-bit bits, top byte 0xFF", 32, 0, 0);
        top_byte = 0;

        /* BitBlt from a 24-bit section of the grid. */
        make_source(24, 0, 0);
        from = CreateDIBSection(screen, (BITMAPINFO *)&source, DIB_RGB_COLORS, (void **)&bits24,
                                NULL, 0);
        memcpy(bits24, src_bits, (size_t)N * 3);
        image = section(screen, &bits);
        old = SelectObject(memory, image);
        other_old = SelectObject(other, from);
        BitBlt(memory, 0, 0, W, H, other, 0, 0, SRCCOPY);
        GdiFlush();
        compare("BitBlt from a 24-bit section", bits, bpp, 24);
        SelectObject(other, other_old);
        SelectObject(memory, old);

        /* StretchDIBits of the grid, 1:1, into the section's DC. */
        memset(bits, 0, (size_t)W * H * bpp / 8);
        SelectObject(memory, image);
        StretchDIBits(memory, 0, 0, W, H, 0, 0, W, H, src_bits, (BITMAPINFO *)&source,
                      DIB_RGB_COLORS, SRCCOPY);
        GdiFlush();
        compare("StretchDIBits", bits, bpp, 24);
        SelectObject(memory, old);
        DeleteObject(image);
        DeleteObject(from);
    }
    {
        /* CreateDIBitmap without a DC of a 1-bit black and white DIB. */
        static struct {
            BITMAPINFOHEADER header;
            RGBQUAD colors[2];
        } bw;
        static BYTE ones[32 * 4];
        int init;
        memset(&bw, 0, sizeof(bw));
        bw.header.biSize = sizeof(bw.header);
        bw.header.biWidth = 32;
        bw.header.biHeight = 32;
        bw.header.biPlanes = 1;
        bw.header.biBitCount = 1;
        bw.colors[1].rgbRed = bw.colors[1].rgbGreen = bw.colors[1].rgbBlue = 255;
        memset(ones, 0x55, sizeof(ones));
        for (init = 1; init >= 0; --init) {
            BITMAP info;
            HBITMAP b = CreateDIBitmap(NULL, &bw.header, init ? CBM_INIT : 0, ones,
                                       (BITMAPINFO *)&bw, DIB_RGB_COLORS);
            int bits = b && GetObject(b, sizeof(info), &info) ? info.bmBitsPixel : -1;
            sprintf(line, "no dc, 1-bit black and white, %s: bits=%d\r\n",
                    init ? "CBM_INIT" : "empty", bits);
            say(line);
            if (b)
                DeleteObject(b);
        }
    }
    say("done\r\n");
    return 0;
}
