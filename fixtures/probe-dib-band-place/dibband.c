/* Which rows SetDIBitsToDevice draws when its band of scan lines starts at
   the DIB's top or past it. Each scan line of the DIB has a value of its
   own, and so have the lines in memory before and after it. */
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>
#include <string.h>

#define W 8
#define H 8
/* Lines before the pointer that the calls get, and after it. */
#define BEFORE 24
#define AFTER 40
/* The destination's rows, and the row that the calls name. */
#define ROWS 64
#define AT 24

static FILE *out;
/* Scan line n, counted from the pointer, holds n + BEFORE + 1 in its
   pixels (never 0). */
static BYTE lines[(BEFORE + AFTER) * W * 4];

/* The depth that stands for RLE8: a scan line's codes are a run of W
   pixels and an end of line, 4 bytes, and the last one there ends the
   bitmap. */
#define RLE 1

static int depth_stride(int depth) { return depth == RLE ? 4 : (W * depth / 8 + 3) & ~3; }

/* A colour that every depth keeps apart: the number's low 3 bits in red's
   top 3, its next 3 in green's. */
static COLORREF colour(int n) { return RGB((n & 7) << 5 | 8, (n >> 3 & 7) << 5 | 8, 0x40); }

static int number(COLORREF c)
{
    if (GetBValue(c) > 0x70)
        return -1;
    return (GetRValue(c) >> 5) | (GetGValue(c) >> 5) << 3;
}

static void fill(int depth)
{
    int stride = depth_stride(depth), n, x;
    for (n = 0; n < BEFORE + AFTER; n++) {
        BYTE *p = lines + n * stride;
        COLORREF c = colour(n);
        if (depth == RLE) {
            p[0] = W, p[1] = (BYTE)n, p[2] = 0, p[3] = n == BEFORE + AFTER - 1;
            continue;
        }
        for (x = 0; x < W; x++) {
            if (depth == 16)
                ((WORD *)p)[x] = (GetRValue(c) >> 3) << 10 | (GetGValue(c) >> 3) << 5 |
                                 GetBValue(c) >> 3;
            else if (depth == 24)
                p[3 * x] = GetBValue(c), p[3 * x + 1] = GetGValue(c),
                        p[3 * x + 2] = GetRValue(c);
            else if (depth == 32)
                ((DWORD *)p)[x] = GetRValue(c) << 16 | GetGValue(c) << 8 | GetBValue(c);
            else if (depth == 4)
                p[x / 2] = (BYTE)((n & 15) * 17);
            else
                p[x] = (BYTE)n;
        }
    }
}

static struct { BITMAPINFOHEADER h; RGBQUAD c[256]; } info;

static void set_info(int depth, int top_down)
{
    int i;
    memset(&info, 0, sizeof info);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = W;
    info.h.biHeight = top_down ? -H : H;
    info.h.biPlanes = 1;
    info.h.biBitCount = (WORD)(depth == RLE ? 8 : depth);
    info.h.biCompression = depth == RLE ? BI_RLE8 : BI_RGB;
    info.h.biSizeImage = depth == RLE ? AFTER * 4 : 0;
    for (i = 0; i < 256; i++) {
        COLORREF c = colour(i);
        info.c[i].rgbRed = GetRValue(c);
        info.c[i].rgbGreen = GetGValue(c);
        info.c[i].rgbBlue = GetBValue(c);
    }
}

/* ys, cy, start, lines. */
static const int CASES[][4] = {
    /* The band and the rows both start at the DIB's top: a film player's. */
    {8, 8, 8, 8}, {8, 4, 8, 8}, {8, 8, 8, 4}, {8, 1, 8, 1}, {8, 16, 8, 8}, {8, 8, 8, 16},
    /* The rows elsewhere, the band at the top. */
    {0, 8, 8, 8}, {4, 8, 8, 8}, {7, 2, 8, 8}, {9, 7, 8, 8}, {10, 4, 8, 8}, {12, 8, 8, 8},
    {16, 4, 8, 8}, {20, 4, 8, 8},
    /* The band past the top. */
    {9, 8, 9, 8}, {12, 4, 12, 4}, {16, 8, 16, 8}, {0, 8, 12, 4}, {8, 8, 12, 4},
    /* The rows past the top, the band below it or across it. */
    {8, 8, 0, 8}, {8, 4, 0, 16}, {8, 8, 0, 16}, {8, 2, 4, 4}, {9, 2, 0, 8}, {8, 8, 4, 8},
    {8, 4, 4, 8}, {10, 2, 4, 8}, {6, 8, 6, 8}, {4, 8, 4, 8}, {4, 4, 4, 8}, {6, 4, 4, 8},
    {0, 8, 0, 16}, {0, 16, 0, 16}, {0, 16, 0, 8}, {2, 8, 2, 8}, {6, 2, 0, 16}, {6, 4, 0, 16},
    {0, 10, 0, 12}, {4, 8, 0, 12}, {3, 4, 2, 20}, {0, 8, 4, 8}, {0, 12, 4, 8}, {0, 2, 6, 8},
    {8, 8, 8, 0},
    /* Nothing past the top. */
    {0, 8, 0, 8}, {0, 4, 0, 8}, {2, 3, 0, 8}, {2, 2, 2, 2}, {0, 8, 0, 4}, {0, 4, 4, 4},
    /* Rows of lines that aren't there in a band that starts past 0, rows
       above a short band and above a tall one, and a band of 16 bits' most
       lines. */
    {0, 16, 4, 16}, {12, 8, 4, 16}, {14, 4, 8, 4}, {20, 4, 0, 16}, {0, 8, 0, 0xFFFF},
};

static void run(HDC dc, const char *into, int depth, int top_down)
{
    unsigned i;
    int y;
    fill(depth);
    set_info(depth, top_down);
    for (i = 0; i < sizeof CASES / sizeof *CASES; i++) {
        const int *c = CASES[i];
        int got;
        DWORD err;
        RECT r = {0, 0, W, ROWS};
        FillRect(dc, &r, (HBRUSH)GetStockObject(WHITE_BRUSH));
        GdiFlush();
        SetLastError(0);
        got = SetDIBitsToDevice(dc, 0, AT, W, c[1], 0, c[0], c[2], c[3],
                                lines + BEFORE * depth_stride(depth), (BITMAPINFO *)&info,
                                DIB_RGB_COLORS);
        err = GetLastError();
        GdiFlush();
        fprintf(out, "%s, %d bits%s %s, ys %d cy %d start %d lines %d: %d err %lu,", into,
                depth == RLE ? 8 : depth, depth == RLE ? " RLE" : "", top_down ? "top-down" : "bottom-up", c[0], c[1], c[2], c[3], got, err);
        /* Runs of rows: "row>line..line". */
        for (y = 0; y < ROWS;) {
            int first = number(GetPixel(dc, 1, y)), step = 0, n = 1;
            if (first < 0) {
                y++;
                continue;
            }
            while (y + n < ROWS) {
                int next = number(GetPixel(dc, 1, y + n)), last = first + step * (n - 1);
                if (next < 0 || (n > 1 && next != last + step) ||
                    (n == 1 && next != last + 1 && next != last - 1))
                    break;
                if (n == 1)
                    step = next - last;
                n++;
            }
            fprintf(out, " row %d x%d line %d", y - AT, n, first - BEFORE);
            if (n > 1)
                fprintf(out, " to %d", first + step * (n - 1) - BEFORE);
            y += n;
        }
        fputc('\n', out);
        fflush(out);
    }
}

static void all(HDC dc, const char *into)
{
    static const int depths[] = {16, 24, 8, 4, 32};
    unsigned i;
    for (i = 0; i < sizeof depths / sizeof *depths; i++) {
        run(dc, into, depths[i], 0);
        run(dc, into, depths[i], 1);
    }
    run(dc, into, RLE, 0);
}

/* A film player's call: 640 by 480, 16 bits, the rows and the band both at
   the DIB's top, into the back buffer. */
static void film(HDC dc)
{
    static const int rows[] = {0, 1, 100, 239, 240, 478, 479};
    WORD *px = VirtualAlloc(NULL, 640 * 480 * 2 * 3, MEM_COMMIT, PAGE_READWRITE);
    BITMAPINFOHEADER h = {sizeof h, 640, 480, 1, 16};
    unsigned i;
    int x, y, got;
    for (y = 0; y < 3 * 480; y++)
        for (x = 0; x < 640; x++)
            px[y * 640 + x] = (WORD)(y / 480 << 10 | (y % 480 >> 4) << 5 | (y & 15));
    got = SetDIBitsToDevice(dc, 0, 0, 640, 480, 0, 480, 480, 480, px + 640 * 480,
                            (BITMAPINFO *)&h, DIB_RGB_COLORS);
    fprintf(out, "film into the back buffer: %d,", got);
    for (i = 0; i < sizeof rows / sizeof *rows; i++) {
        COLORREF c = GetPixel(dc, 5, rows[i]);
        fprintf(out, " row %d %02X%02X%02X", rows[i], GetRValue(c), GetGValue(c), GetBValue(c));
    }
    fputc('\n', out);
    VirtualFree(px, 0, MEM_RELEASE);
}

/* A DIB of 16 by 6 into a window, whole and in part, whose width, height
   and rows drawn differ, and its result. */
static void results(HDC dc)
{
    static const int cases[][4] = {{0, 6, 0, 6}, {0, 2, 0, 6}, {1, 3, 0, 6}, {0, 6, 0, 3}, {0, 3, 3, 3}};
    static BYTE px[16 * 6 * 2];
    BITMAPINFOHEADER h = {sizeof h, 16, 6, 1, 16};
    unsigned i;
    int top, got;
    for (top = 0; top < 2; top++)
        for (i = 0; i < sizeof cases / sizeof *cases; i++) {
            const int *c = cases[i];
            h.biHeight = top ? -6 : 6;
            SetLastError(0);
            got = SetDIBitsToDevice(dc, 0, 0, 16, c[1], 0, c[0], c[2], c[3], px,
                                    (BITMAPINFO *)&h, DIB_RGB_COLORS);
            fprintf(out, "16 by 6 %s into a window, ys %d cy %d start %d lines %d: %d err %lu\n",
                    top ? "top-down" : "bottom-up", c[0], c[1], c[2], c[3], got, GetLastError());
        }
}

/* The same DIB's results at 8, 16 and 24 bits, on desktops of 8, 16, 24 and
   32 bits, into a window. The last two cases ask for rows that aren't
   there. */
static void desktops(HWND w)
{
    static const int cases[][4] = {{0, 6, 0, 6}, {1, 3, 0, 6}, {0, 6, 0, 3}, {0, 6, 6, 6},
                                   {0, 12, 0, 12}, {6, 6, 0, 12}};
    static BYTE px[16 * 18 * 3];
    static const int desktop[] = {8, 16, 24, 32}, depth[] = {8, 16, 24};
    unsigned k, i, j;
    int top;
    for (k = 0; k < sizeof desktop / sizeof *desktop; k++) {
        DEVMODEA m = {0};
        HDC dc;
        LONG changed;
        m.dmSize = sizeof m;
        m.dmBitsPerPel = desktop[k];
        m.dmFields = DM_BITSPERPEL;
        changed = ChangeDisplaySettingsA(&m, 0);
        dc = GetDC(w);
        fprintf(out, "desktop of %d bits: %ld, now %d\n", desktop[k], changed,
                GetDeviceCaps(dc, BITSPIXEL));
        for (j = 0; changed == DISP_CHANGE_SUCCESSFUL && j < 3; j++)
            for (top = 0; top < 2; top++) {
                set_info(depth[j], top);
                info.h.biWidth = 16;
                info.h.biHeight = top ? -6 : 6;
                fprintf(out, "desktop of %d, %d bits %s:", desktop[k], depth[j],
                        top ? "top-down" : "bottom-up");
                for (i = 0; i < sizeof cases / sizeof *cases; i++) {
                    const int *c = cases[i];
                    int got;
                    SetLastError(0);
                    got = SetDIBitsToDevice(dc, 0, 0, 16, c[1], 0, c[0], c[2], c[3], px,
                                            (BITMAPINFO *)&info, DIB_RGB_COLORS);
                    fprintf(out, " %d,%d,%d,%d %d err %lu", c[0], c[1], c[2], c[3], got,
                            GetLastError());
                }
                fputc('\n', out);
                fflush(out);
            }
        ReleaseDC(w, dc);
    }
    ChangeDisplaySettingsA(NULL, 0);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    struct { BITMAPINFOHEADER h; } d = {{sizeof d.h, W, ROWS, 1, 24}};
    void *px;
    HWND w;
    IDirectDraw *dd;
    IDirectDrawSurface *front, *back;
    out = fopen("C:\\DIBBAND.TXT", "w");
    if (!out)
        return 1;
    fprintf(out, "screen: %d bits\n", GetDeviceCaps(screen, BITSPIXEL));
    SelectObject(dc, CreateDIBSection(dc, (BITMAPINFO *)&d, DIB_RGB_COLORS, &px, NULL, 0));
    all(dc, "section");
    w = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL,
                        NULL, inst, NULL);
    if (DirectDrawCreate(NULL, &dd, NULL) == DD_OK &&
        IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN) == DD_OK &&
        IDirectDraw_SetDisplayMode(dd, 640, 480, 16) == DD_OK) {
        DDSURFACEDESC s = {sizeof s};
        DDSCAPS caps = {DDSCAPS_BACKBUFFER};
        HDC to;
        s.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
        s.dwBackBufferCount = 1;
        s.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        if (IDirectDraw_CreateSurface(dd, &s, &front, NULL) == DD_OK &&
            IDirectDrawSurface_GetAttachedSurface(front, &caps, &back) == DD_OK) {
            HDC window = GetDC(w);
            SelectObject(dc, CreateCompatibleBitmap(window, W, ROWS));
            all(dc, "bitmap at 16 bits");
            all(window, "window at 16 bits");
            results(window);
            ReleaseDC(w, window);
            if (IDirectDrawSurface_GetDC(back, &to) == DD_OK) {
                all(to, "back buffer");
                film(to);
                IDirectDrawSurface_ReleaseDC(back, to);
            } else
                fprintf(out, "no back buffer DC\n");
        } else
            fprintf(out, "no surfaces\n");
        IDirectDraw_RestoreDisplayMode(dd);
    } else
        fprintf(out, "no DirectDraw\n");
    desktops(w);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
