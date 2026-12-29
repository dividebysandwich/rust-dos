/* CURVES.EXE: which pixels Ellipse, RoundRect, Pie, Chord, Arc,
 * CreateEllipticRgn and CreateRoundRectRgn take. Each case is drawn black
 * on white from (1, 1) into a 32x32 monochrome bitmap, and logged as
 * POLYFILL.EXE's are. The log is C:\CURVES.LOG. */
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


static int kind;
static int g[8];

static void draw(void)
{
    clear();
    if (kind == 0)
        Ellipse(mem, 1, 1, 1 + g[0], 1 + g[1]);
    else if (kind == 1)
        RoundRect(mem, 1, 1, 1 + g[0], 1 + g[1], g[2], g[3]);
    else if (kind == 2)
        Pie(mem, 1, 1, 1 + g[0], 1 + g[1], g[2], g[3], g[4], g[5]);
    else if (kind == 3)
        Chord(mem, 1, 1, 1 + g[0], 1 + g[1], g[2], g[3], g[4], g[5]);
    else
        Arc(mem, 1, 1, 1 + g[0], 1 + g[1], g[2], g[3], g[4], g[5]);
}

static void curve(int k, int n)
{
    static const char *names[] = {"ellipse", "roundrect", "pie", "chord", "arc"};
    char t[64];
    int i;
    HRGN r = NULL;
    kind = k;
    ZeroMemory(before, sizeof before);
    say(names[k]);
    for (i = 0; i < n; i++) {
        wsprintf(t, " %d", g[i]);
        say(t);
    }
    say("\r\n");
    SelectObject(mem, GetStockObject(BLACK_PEN));
    SelectObject(mem, GetStockObject(NULL_BRUSH));
    draw();
    read_bitmap(drawn);
    rows("outline");
    if (k == 4)
        return;
    SelectObject(mem, GetStockObject(NULL_PEN));
    SelectObject(mem, GetStockObject(BLACK_BRUSH));
    draw();
    read_bitmap(filled);
    rows("fill");
    SelectObject(mem, GetStockObject(BLACK_PEN));
    draw();
    for (i = 0; i < 32; i++)
        filled[i] &= drawn[i];
    read_bitmap(drawn);
    if (!equal(filled, drawn))
        rows("both");
    if (k == 0)
        r = CreateEllipticRgn(1, 1, 1 + g[0], 1 + g[1]);
    if (k == 1)
        r = CreateRoundRectRgn(1, 1, 1 + g[0], 1 + g[1], g[2], g[3]);
    if (r) {
        clear();
        FillRgn(mem, r, GetStockObject(BLACK_BRUSH));
        DeleteObject(r);
        rows("region");
    }
}
static int next(int n)
{
    seed = seed * 1103515245 + 12345;
    return (int)((seed >> 16) % n);
}


int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int i, j, k;
    out = CreateFile("C:\\CURVES.LOG", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    mem = CreateCompatibleDC(NULL);
    bmp = CreateBitmap(32, 32, 1, 1, NULL);
    SelectObject(mem, bmp);
    for (i = 1; i <= 30; i++)
        for (j = 1; j <= 30; j++)
            if (i == j || (i * 7 + j * 3) % 5 == 0) {
                g[0] = i;
                g[1] = j;
                curve(0, 2);
            }
    for (i = 0; i < 40; i++) {
        g[0] = 6 + next(25);
        g[1] = 6 + next(25);
        g[2] = 1 + next(16);
        g[3] = 1 + next(16);
        curve(1, 4);
    }
    for (k = 2; k <= 4; k++)
        for (i = 0; i < 24; i++) {
            g[0] = 10 + next(21);
            g[1] = 10 + next(21);
            for (j = 2; j < 6; j++)
                g[j] = next(32);
            curve(k, 6);
        }
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
