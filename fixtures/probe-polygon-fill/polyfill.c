/* POLYFILL.EXE: which pixels Polygon, PolyPolygon, CreatePolygonRgn and a
 * polygon's outline, LineTo and LineDDA take. Each case is drawn black on
 * white into a 32x32 monochrome bitmap, and logged as 32 rows of eight
 * hexadecimal digits, the leftmost pixel the highest bit of the first
 * byte, 1 for black, or as "same" where it is what the line before it was.
 * The log is C:\POLYFILL.LOG. */
#include <windows.h>

static HANDLE out;
static HDC mem;
static HBITMAP bmp;
static DWORD seed = 1;
static DWORD before[32], filled[32], drawn[32];

static void say(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlen(s), &n, NULL);
}

static void read_bitmap(DWORD *to)
{
    GdiFlush();
    GetBitmapBits(bmp, 128, to);
}

static int equal(const DWORD *a, const DWORD *b)
{
    int y;
    for (y = 0; y < 32 && a[y] == b[y]; y++)
        ;
    return y == 32;
}

/* The bitmap's pixels, equal rows as one with a count. */
static void rows(const char *what)
{
    DWORD d[32];
    BYTE *b = (BYTE *)d;
    char t[64];
    int y, n;
    read_bitmap(d);
    say(what);
    if (equal(d, before)) {
        say(" same\r\n");
        return;
    }
    CopyMemory(before, d, sizeof d);
    for (y = 0; y < 32; y += n) {
        BYTE *p = b + 4 * y;
        for (n = 1; y + n < 32 && *(DWORD *)(p + 4 * n) == *(DWORD *)p; n++)
            ;
        wsprintf(t, n > 1 ? " %02X%02X%02X%02Xx%d" : " %02X%02X%02X%02X",
                 p[0] ^ 255, p[1] ^ 255, p[2] ^ 255, p[3] ^ 255, n);
        say(t);
    }
    say("\r\n");
}

static void clear(void)
{
    PatBlt(mem, 0, 0, 32, 32, WHITENESS);
}

static void CALLBACK plot(int x, int y, LPARAM data)
{
    SetPixel(mem, x, y, 0);
}

static void shape(POINT *p, int n)
{
    char t[64];
    int i, mode;
    HRGN r;
    ZeroMemory(before, sizeof before);
    say("points");
    for (i = 0; i < n; i++) {
        wsprintf(t, " %d,%d", p[i].x, p[i].y);
        say(t);
    }
    say("\r\n");
    for (mode = ALTERNATE; mode <= WINDING; mode++) {
        SetPolyFillMode(mem, mode);
        SelectObject(mem, GetStockObject(NULL_PEN));
        SelectObject(mem, GetStockObject(BLACK_BRUSH));
        clear();
        Polygon(mem, p, n);
        rows(mode == ALTERNATE ? "fill 1" : "fill 2");
        clear();
        r = CreatePolygonRgn(p, n, mode);
        if (r) {
            FillRgn(mem, r, GetStockObject(BLACK_BRUSH));
            DeleteObject(r);
        }
        rows(mode == ALTERNATE ? "region 1" : "region 2");
    }
    SetPolyFillMode(mem, ALTERNATE);
    clear();
    Polygon(mem, p, n);
    read_bitmap(filled);
    SelectObject(mem, GetStockObject(BLACK_PEN));
    SelectObject(mem, GetStockObject(NULL_BRUSH));
    clear();
    Polygon(mem, p, n);
    read_bitmap(drawn);
    rows("outline");
    clear();
    for (i = 0; i < n; i++) {
        MoveToEx(mem, p[i].x, p[i].y, NULL);
        LineTo(mem, p[(i + 1) % n].x, p[(i + 1) % n].y);
    }
    rows("LineTo");
    clear();
    for (i = 0; i < n; i++)
        LineDDA(p[i].x, p[i].y, p[(i + 1) % n].x, p[(i + 1) % n].y, (LINEDDAPROC)plot, 0);
    rows("LineDDA");
    SelectObject(mem, GetStockObject(BLACK_BRUSH));
    clear();
    Polygon(mem, p, n);
    /* With both, the two together. */
    for (i = 0; i < 32; i++)
        filled[i] &= drawn[i];
    read_bitmap(drawn);
    if (!equal(filled, drawn))
        rows("both");
}

static int next(int n)
{
    seed = seed * 1103515245 + 12345;
    return (int)((seed >> 16) % n);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static POINT up[] = {{12, 3}, {3, 12}, {21, 12}};
    static POINT down[] = {{3, 16}, {21, 16}, {12, 25}};
    static POINT box[] = {{4, 5}, {20, 5}, {20, 17}, {4, 17}};
    static POINT diamond[] = {{15, 2}, {28, 15}, {15, 28}, {2, 15}};
    static POINT flat[] = {{3, 3}, {30, 5}, {3, 7}};
    static POINT thin[] = {{3, 3}, {5, 30}, {7, 3}};
    static POINT star[] = {{16, 1}, {25, 29}, {1, 11}, {31, 11}, {7, 29}};
    static POINT line[] = {{3, 3}, {25, 14}};
    static POINT level[] = {{3, 3}, {25, 3}, {14, 3}};
    static POINT outside[] = {{-9, -5}, {40, 10}, {10, 45}};
    POINT p[8], q[8];
    int counts[2];
    int i, j, n;
    out = CreateFile("C:\\POLYFILL.LOG", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    mem = CreateCompatibleDC(NULL);
    bmp = CreateBitmap(32, 32, 1, 1, NULL);
    SelectObject(mem, bmp);
    shape(up, 3);
    shape(down, 3);
    shape(box, 4);
    shape(diamond, 4);
    shape(flat, 3);
    shape(thin, 3);
    shape(star, 5);
    shape(line, 2);
    shape(level, 3);
    shape(outside, 3);
    for (i = 0; i < 60; i++) {
        n = 3 + i % 4;
        for (j = 0; j < n; j++) {
            p[j].x = next(32);
            p[j].y = next(32);
        }
        shape(p, n);
        /* The same the other way round. */
        if (i < 12) {
            for (j = 0; j < n; j++)
                q[j] = p[n - 1 - j];
            shape(q, n);
        }
    }
    /* Two triangles in one call: a PolyPolygon's figures. */
    for (i = 0; i < 6; i++) {
        char t[64];
        say("two");
        for (j = 0; j < 6; j++) {
            p[j].x = next(32);
            p[j].y = next(32);
            wsprintf(t, " %d,%d", p[j].x, p[j].y);
            say(t);
        }
        say("\r\n");
        counts[0] = counts[1] = 3;
        ZeroMemory(before, sizeof before);
        SelectObject(mem, GetStockObject(NULL_PEN));
        SelectObject(mem, GetStockObject(BLACK_BRUSH));
        for (j = ALTERNATE; j <= WINDING; j++) {
            SetPolyFillMode(mem, j);
            clear();
            PolyPolygon(mem, p, counts, 2);
            rows(j == ALTERNATE ? "fill 1" : "fill 2");
        }
    }
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
