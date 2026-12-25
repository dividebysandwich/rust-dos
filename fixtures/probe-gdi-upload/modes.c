/* MODES32.EXE: which bitmaps SetDIBits converts into once the desktop's
   depth changes, and how large a bitmap Windows makes.

   Started at a 16-bit desktop, it makes a bitmap compatible with the
   screen and CreateBitmap ones of 8, 16 and 24 bits, then sets 8 bits
   and back 16 with ChangeDisplaySettings. At each it logs, for each
   bitmap, whether a memory DC takes it, what a SetDIBits of a DIB whose
   pixels are all red returns, and the pixel it left. Two more of 8 bits
   are only given to SetDIBits and only selected at the 8-bit desktop.
   At 8 bits it also makes a new set.

   Then what CreateDIBitmap, CreateCompatibleBitmap, CreateBitmap and
   CreateDIBSection make of a width or a height of 0x7FFF and more, and
   8-pixel wide pictures of 0x7FFF to 0x10028 rows of 8-bit bits and
   RLE8 codes, both top rows green and the others red, through
   CreateDIBitmap(CBM_INIT) and CreateCompatibleBitmap with SetDIBits:
   the size GetObject gives, and the pixels of some rows. Logs
   C:\MODES.LOG. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static FILE *log_file;

static void header(int w, long h, int rle, DWORD size)
{
    memset(&dib, 0, sizeof(dib));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = w;
    dib.header.biHeight = h;
    dib.header.biPlanes = 1;
    dib.header.biBitCount = 8;
    dib.header.biCompression = rle ? BI_RLE8 : BI_RGB;
    dib.header.biSizeImage = size;
    dib.colors[1].rgbRed = 255;
    dib.colors[2].rgbGreen = 255;
}

enum { SETS = 1, SELECTS = 2 };

static void bitmap(const char *when, const char *name, HBITMAP b, int ways)
{
    static BYTE bits[16 * 8];
    HDC screen = GetDC(0), memory = CreateCompatibleDC(screen);
    HGDIOBJ old;
    BITMAP info;
    int set = -1;
    COLORREF pixel = 0;
    memset(&info, 0, sizeof(info));
    GetObject(b, sizeof(info), &info);
    memset(bits, 1, sizeof(bits));
    header(16, 8, 0, 0);
    if (ways & SETS)
        set = SetDIBits(screen, b, 0, 8, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    old = ways & SELECTS ? SelectObject(memory, b) : 0;
    if (old) {
        pixel = GetPixel(memory, 3, 3);
        PatBlt(memory, 0, 0, 16, 8, BLACKNESS);
        SelectObject(memory, old);
    }
    fprintf(log_file, "%s %s bpp=%d:", when, name, info.bmBitsPixel);
    if (ways & SETS)
        fprintf(log_file, " SetDIBits=%d", set);
    if (ways & SELECTS)
        fprintf(log_file, " selects=%d pixel=%06lx", old != 0, pixel);
    fprintf(log_file, "\n");
    fflush(log_file);
    DeleteDC(memory);
    ReleaseDC(0, screen);
}

static void depth(int bits)
{
    DEVMODE mode;
    LONG r;
    HDC screen;
    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    mode.dmPelsWidth = GetSystemMetrics(SM_CXSCREEN);
    mode.dmPelsHeight = GetSystemMetrics(SM_CYSCREEN);
    mode.dmBitsPerPel = bits;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    r = ChangeDisplaySettings(&mode, 0);
    Sleep(3000);
    screen = GetDC(0);
    fprintf(log_file, "ChangeDisplaySettings(%d)=%ld, the desktop has %d bits\n", bits, r,
            GetDeviceCaps(screen, BITSPIXEL));
    ReleaseDC(0, screen);
}

static void set_of(HBITMAP made[4])
{
    HDC screen = GetDC(0);
    made[0] = CreateCompatibleBitmap(screen, 16, 8);
    made[1] = CreateBitmap(16, 8, 1, 8, NULL);
    made[2] = CreateBitmap(16, 8, 1, 16, NULL);
    made[3] = CreateBitmap(16, 8, 1, 24, NULL);
    ReleaseDC(0, screen);
}

static void log_set(const char *when, HBITMAP made[4])
{
    bitmap(when, "compatible", made[0], SETS | SELECTS);
    bitmap(when, "CreateBitmap(8)", made[1], SETS | SELECTS);
    bitmap(when, "CreateBitmap(16)", made[2], SETS | SELECTS);
    bitmap(when, "CreateBitmap(24)", made[3], SETS | SELECTS);
}

static void tall(long rows, int rle, int init)
{
    BYTE *bits = (BYTE *)VirtualAlloc(0, rows * 8 + 4096, MEM_COMMIT, PAGE_READWRITE);
    HDC screen = GetDC(0), memory = CreateCompatibleDC(screen);
    HBITMAP b;
    HGDIOBJ old;
    BITMAP info;
    long r, n = 0;
    int set = 0;
    for (r = 0; r < rows; ++r) {
        BYTE colour = r >= rows - 2 ? 2 : 1;
        if (rle) {
            bits[n++] = 8;
            bits[n++] = colour;
            bits[n++] = 0;
            bits[n++] = 0;
        } else {
            memset(bits + n, colour, 8);
            n += 8;
        }
    }
    if (rle) {
        bits[n++] = 0;
        bits[n++] = 1;
    }
    header(8, rows, rle, n);
    SetLastError(0);
    if (init) {
        b = CreateDIBitmap(screen, &dib.header, CBM_INIT, bits, (BITMAPINFO *)&dib,
                           DIB_RGB_COLORS);
    } else {
        b = CreateCompatibleBitmap(screen, 8, (int)rows);
        if (b)
            set = SetDIBits(screen, b, 0, (UINT)rows, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    }
    memset(&info, 0, sizeof(info));
    if (b)
        GetObject(b, sizeof(info), &info);
    fprintf(log_file, "%s %s rows=0x%lx made=%d error=%lu %ldx%ld set=%d", init ? "init" : "set",
            rle ? "rle8" : "rgb8", rows, b != 0, GetLastError(), info.bmWidth, info.bmHeight, set);
    old = b ? SelectObject(memory, b) : 0;
    if (old) {
        static const long from_top[] = {0, 1, 2, 100};
        unsigned i;
        fprintf(log_file, " top");
        for (i = 0; i < 4; ++i)
            fprintf(log_file, " %06lx", GetPixel(memory, 3, (int)from_top[i]));
        fprintf(log_file, " middle %06lx bottom %06lx %06lx", GetPixel(memory, 3, (int)(rows / 2)),
                GetPixel(memory, 3, (int)rows - 2), GetPixel(memory, 3, (int)rows - 1));
        SelectObject(memory, old);
    }
    fprintf(log_file, "\n");
    fflush(log_file);
    if (b)
        DeleteObject(b);
    DeleteDC(memory);
    ReleaseDC(0, screen);
    VirtualFree(bits, 0, MEM_RELEASE);
}

/* Each maker of bitmaps with `w` x `h`. */
static void sizes(long w, long h)
{
    static const char *const makers[] = {"CreateDIBitmap", "CreateDIBitmap(top down)",
                                         "CreateCompatibleBitmap", "CreateBitmap(1)",
                                         "CreateBitmap(16)", "CreateDIBSection"};
    HDC screen = GetDC(0);
    unsigned i;
    for (i = 0; i < 6; ++i) {
        HBITMAP b = 0;
        BITMAP info;
        void *bits;
        DWORD error;
        header((int)w, i == 1 ? -h : h, 0, 0);
        SetLastError(0);
        switch (i) {
        case 0:
        case 1: b = CreateDIBitmap(screen, &dib.header, 0, NULL, NULL, 0); break;
        case 2: b = CreateCompatibleBitmap(screen, (int)w, (int)h); break;
        case 3: b = CreateBitmap((int)w, (int)h, 1, 1, NULL); break;
        case 4: b = CreateBitmap((int)w, (int)h, 1, 16, NULL); break;
        case 5:
            b = CreateDIBSection(screen, (BITMAPINFO *)&dib, DIB_RGB_COLORS, &bits, NULL, 0);
            break;
        }
        error = GetLastError();
        memset(&info, 0, sizeof(info));
        if (b)
            GetObject(b, sizeof(info), &info);
        fprintf(log_file, "%s 0x%lxx0x%lx made=%d error=%lu %ldx%ld\n", makers[i], w, h, b != 0,
                error, info.bmWidth, info.bmHeight);
        if (b)
            DeleteObject(b);
    }
    fflush(log_file);
    ReleaseDC(0, screen);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const long heights[] = {1000, 0x7FFF, 0x8000, 0x9000, 0xFFFF, 0x10000, 0x10028};
    static const long extents[] = {0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x10028};
    HBITMAP at16[4], at8[4], only_set, only_selected;
    unsigned i;
    int rle;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    Sleep(15000);
    log_file = fopen("C:\\MODES.LOG", "w");
    depth(16);
    set_of(at16);
    only_set = CreateBitmap(16, 8, 1, 8, NULL);
    only_selected = CreateBitmap(16, 8, 1, 8, NULL);
    log_set("made at 16, used at 16:", at16);
    depth(8);
    log_set("made at 16, used at 8:", at16);
    bitmap("made at 16, used at 8:", "only set", only_set, SETS);
    bitmap("made at 16, used at 8:", "only selected", only_selected, SELECTS);
    set_of(at8);
    log_set("made at 8, used at 8:", at8);
    depth(16);
    log_set("made at 16, used at 16 again:", at16);
    bitmap("made at 16, used at 16 again:", "only set", only_set, SETS | SELECTS);
    bitmap("made at 16, used at 16 again:", "only selected", only_selected, SETS | SELECTS);
    log_set("made at 8, used at 16:", at8);
    for (i = 0; i < sizeof(extents) / sizeof(extents[0]); ++i) {
        sizes(8, extents[i]);
        sizes(extents[i], 8);
    }
    for (i = 0; i < sizeof(heights) / sizeof(heights[0]); ++i) {
        for (rle = 0; rle < 2; ++rle) {
            tall(heights[i], rle, 1);
            tall(heights[i], rle, 0);
        }
    }
    fprintf(log_file, "done\n");
    fclose(log_file);
    return 0;
}
