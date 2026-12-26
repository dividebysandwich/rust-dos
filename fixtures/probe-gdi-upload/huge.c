/* HUGE32.EXE: what SetDIBits does with a line count past the DIB's
   height, 0x8000 and more, when the memory after the DIB's bits is
   known. The bits of a DIB, 64 or 416 wide and 40 or 158 high, lie at
   the end of a region that holds 65536 rows ("full") or only the
   DIB's own rows with no memory after them ("short"). Every row r of
   the region, counted from the bits, says its number in its first four
   pixels, a hex digit each, most significant first, in the 16 colours
   every palette has (the VGA's), so that it reads back the same at
   any desktop depth. The bitmap, compatible with the screen, starts
   white. For each case the log has the return, then each of the
   bitmap's rows, top first: the source row it shows, or w for white
   or ? for anything else; and whether a SetDIBits of the DIB's own
   rows still works afterwards on the same DC, a new memory DC and a
   new process. The full cases run in this process; each short one runs
   in a process of its own (HUGE32.EXE N), which first checks that
   SetDIBits works. Logs C:\HUGE.LOG. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define ROWS 65536UL

static const COLORREF vga[16] = {
    0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0,
    0x808080, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF};

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static FILE *log_file;

struct kase {
    int bpp, top_down, w, h;
    unsigned start, lines;
};
static const struct kase kases[] = {
    {8, 0, 64, 40, 0, 0xFFFF},   {8, 0, 64, 40, 0, 0x9000},  {8, 0, 64, 40, 20, 0xFFFF},
    {8, 1, 64, 40, 20, 0xFFFF},  {24, 0, 64, 40, 0, 0xFFFF}, {24, 0, 64, 40, 20, 0xFFFF},
    {24, 1, 64, 40, 20, 0xFFFF}, {8, 0, 416, 158, 0, 0xFFFF}, {8, 0, 416, 158, 20, 0xFFFF},
    {8, 1, 416, 158, 20, 0xFFFF}, {8, 0, 416, 158, 0, 0x8000}, {8, 0, 64, 40, 0, 1000}};
static int W, H;
/* The region `region` made last, which `run` frees. */
static void *last_region;
#define KASES (sizeof(kases) / sizeof(kases[0]))

static unsigned stride(int bpp)
{
    return (W * bpp / 8 + 3) & ~3u;
}

static void header(int bpp, int top_down)
{
    memset(&dib, 0, sizeof(dib));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = top_down ? -H : H;
    dib.header.biPlanes = 1;
    dib.header.biBitCount = (WORD)bpp;
    dib.header.biCompression = BI_RGB;
    {
        unsigned i;
        for (i = 0; i < 16; ++i) {
            dib.colors[i].rgbRed = GetRValue(vga[i]);
            dib.colors[i].rgbGreen = GetGValue(vga[i]);
            dib.colors[i].rgbBlue = GetBValue(vga[i]);
        }
        dib.header.biClrUsed = bpp == 8 ? 16 : 0;
    }
}

/* The region's bits: `rows` rows that say their number, from the bits'
   first row, ending where committed memory ends. */
static BYTE *region(int bpp, unsigned long rows)
{
    unsigned long size = rows * stride(bpp);
    unsigned long pages = (size + 4095) & ~4095UL;
    BYTE *base = (BYTE *)VirtualAlloc(0, pages + 4096, MEM_RESERVE, PAGE_NOACCESS);
    BYTE *bits;
    unsigned long r;
    last_region = base;
    if (!base || !VirtualAlloc(base, pages, MEM_COMMIT, PAGE_READWRITE))
        return 0;
    bits = base + pages - size;
    for (r = 0; r < rows; ++r) {
        BYTE *row = bits + r * stride(bpp);
        unsigned d;
        memset(row, 0, stride(bpp));
        for (d = 0; d < 4; ++d) {
            unsigned digit = (unsigned)(r >> (12 - 4 * d)) & 15;
            if (bpp == 8) {
                row[d] = (BYTE)digit;
            } else {
                row[d * 3] = GetBValue(vga[digit]);
                row[d * 3 + 1] = GetGValue(vga[digit]);
                row[d * 3 + 2] = GetRValue(vga[digit]);
            }
        }
    }
    return bits;
}

static HBITMAP white(HDC screen)
{
    HBITMAP b = CreateCompatibleBitmap(screen, W, H);
    HDC m = CreateCompatibleDC(screen);
    HGDIOBJ old = SelectObject(m, b);
    PatBlt(m, 0, 0, W, H, WHITENESS);
    SelectObject(m, old);
    DeleteDC(m);
    return b;
}

/* SetDIBits of a 64x40 DIB's 40 rows of 8-bit bits on `dc`: its
   return. */
static int works(HDC dc, HDC screen)
{
    static BYTE *ok;
    HBITMAP b;
    int r;
    W = 64;
    H = 40;
    b = white(screen);
    if (!ok) {
        void *keep = last_region;
        ok = region(8, H);
        last_region = keep;
    }
    header(8, 0);
    r = SetDIBits(dc, b, 0, H, ok, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    DeleteObject(b);
    return r;
}

/* What row y of the bitmap selected into `m` shows. */
static const char *row_of(HDC m, int y)
{
    static char out[8];
    unsigned long r = 0;
    int d, i, white = 1;
    for (d = 0; d < 4; ++d) {
        COLORREF c = GetPixel(m, d, y) & 0xFFFFFFL;
        if (c != 0xFFFFFF)
            white = 0;
        for (i = 0; i < 16 && vga[i] != c; ++i)
            ;
        if (i == 16)
            return "?";
        r = r << 4 | i;
    }
    if (white)
        return "w";
    sprintf(out, "%lu", r);
    return out;
}

static void run(const char *name, const struct kase *k, BYTE *bits, HDC screen)
{
    HBITMAP b;
    HDC m;
    HGDIOBJ old;
    int r, y;
    char exe[MAX_PATH], cmd[MAX_PATH + 20];
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    DWORD code = 99;
    W = k->w;
    H = k->h;
    b = white(screen);
    header(k->bpp, k->top_down);
    r = SetDIBits(screen, b, k->start, k->lines, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    fprintf(log_file, "%s bpp=%d top_down=%d %dx%d start=%u lines=%u returned=%d\n rows", name,
            k->bpp, k->top_down, k->w, k->h, k->start, k->lines, r);
    m = CreateCompatibleDC(screen);
    old = SelectObject(m, b);
    for (y = 0; y < k->h; ++y)
        fprintf(log_file, " %s", row_of(m, y));
    fprintf(log_file, "\n");
    SelectObject(m, old);
    fprintf(log_file, " after: same_dc=%d new_dc=%d", works(screen, screen), works(m, screen));
    DeleteDC(m);
    DeleteObject(b);
    fflush(log_file);
    GetModuleFileName(0, exe, sizeof(exe));
    sprintf(cmd, "\"%s\" check", exe);
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    if (CreateProcess(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, 60000);
        GetExitCodeProcess(pi.hProcess, &code);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    fprintf(log_file, " new_process=%lu\n", code);
    fflush(log_file);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HDC screen = GetDC(0);
    unsigned i;
    char name[40];
    (void)instance;
    (void)previous;
    (void)show;
    if (!strcmp(cmd, "check")) {
        int r = works(screen, screen);
        ReleaseDC(0, screen);
        return r;
    }
    if (*cmd) {
        /* One short case, in a process of its own. */
        i = (unsigned)atoi(cmd);
        log_file = fopen("C:\\HUGE.LOG", "a");
        fprintf(log_file, "short %u before: works=%d\n", i, works(screen, screen));
        sprintf(name, "short_%u", i);
        run(name, &kases[i], region(kases[i].bpp, H), screen);
        fclose(log_file);
        ReleaseDC(0, screen);
        return 0;
    }
    Sleep(20000);
    log_file = fopen("C:\\HUGE.LOG", "w");
    fprintf(log_file, "desktop bpp=%d\n", GetDeviceCaps(screen, BITSPIXEL));
    fflush(log_file);
    for (i = 0; i < KASES; ++i) {
        sprintf(name, "full_%u", i);
        run(name, &kases[i], region(kases[i].bpp, ROWS), screen);
        VirtualFree(last_region, 0, MEM_RELEASE);
    }
    fclose(log_file);
    for (i = 0; i < KASES; ++i) {
        char exe[MAX_PATH], line[MAX_PATH + 20];
        STARTUPINFO si;
        PROCESS_INFORMATION pi;
        GetModuleFileName(0, exe, sizeof(exe));
        sprintf(line, "\"%s\" %u", exe, i);
        memset(&si, 0, sizeof(si));
        si.cb = sizeof(si);
        if (CreateProcess(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 120000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }
    log_file = fopen("C:\\HUGE.LOG", "a");
    fprintf(log_file, "done\n");
    fclose(log_file);
    ReleaseDC(0, screen);
    return 0;
}
