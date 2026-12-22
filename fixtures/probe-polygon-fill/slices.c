/* SLICES.EXE: which pixels thin and nearly whole pies, chords and arcs
 * take (the cases are in slices.h). Each is drawn black on white from (1,
 * 1) into a 208x208 monochrome bitmap. A line has the case, the number of
 * its pixels, and the pixels alone if they are 60 or fewer, or after
 * "without" those that Ellipse has and it hasn't; then, for a pie or a
 * chord, its fill with NULL_PEN in the same way. After them come rounded
 * rectangles and their regions with corners of 0 and sides of 1, arcs
 * drawn clockwise (SetArcDirection), and Polyline's lines. The log is
 * C:\SLICES.LOG. */
#include <windows.h>
#include "slices.h"

#define SIDE 208

static HANDLE out;
static HDC mem;
static HBITMAP bmp;
static BYTE shape[SIDE * SIDE / 8], whole[SIDE * SIDE / 8];

static void say(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlen(s), &n, NULL);
}

static int black(const BYTE *b, int x, int y)
{
    return !(b[y * SIDE / 8 + x / 8] >> (7 - x % 8) & 1);
}

static void clear(int fill)
{
    PatBlt(mem, 0, 0, SIDE, SIDE, WHITENESS);
    SelectObject(mem, GetStockObject(fill ? NULL_PEN : BLACK_PEN));
    SelectObject(mem, GetStockObject(fill ? BLACK_BRUSH : NULL_BRUSH));
}

static void take(BYTE *to)
{
    GdiFlush();
    GetBitmapBits(bmp, SIDE * SIDE / 8, to);
}

/* The pixels of `a` that `b` hasn't: how many, and up to 60 of them. */
static int list(const BYTE *a, const BYTE *b, int print)
{
    int x, y, n = 0;
    char t[32];
    for (y = 0; y < SIDE; y++)
        for (x = 0; x < SIDE; x++)
            if (black(a, x, y) && !(b && black(b, x, y))) {
                n++;
                if (print) {
                    wsprintf(t, " %d,%d", x, y);
                    say(t);
                }
            }
    return n;
}

static void tell(const char *what)
{
    char t[64];
    int n = list(shape, NULL, 0), m = list(whole, shape, 0);
    wsprintf(t, "%s %d", what, n);
    say(t);
    if (n <= 60)
        list(shape, NULL, 1);
    else if (m <= 60) {
        say(" without");
        list(whole, shape, 1);
    }
    say("\r\n");
}

static void slice(const short *c)
{
    static const char *names[] = {"pie", "chord", "arc"};
    char t[80];
    int fill;
    wsprintf(t, "%s %d %d %d %d %d %d\r\n", names[c[0] - 2], c[1], c[2], c[3], c[4], c[5], c[6]);
    say(t);
    for (fill = 0; fill < (c[0] == 4 ? 1 : 2); fill++) {
        clear(fill);
        Ellipse(mem, 1, 1, 1 + c[1], 1 + c[2]);
        take(whole);
        clear(fill);
        if (c[0] == 2)
            Pie(mem, 1, 1, 1 + c[1], 1 + c[2], c[3], c[4], c[5], c[6]);
        else if (c[0] == 3)
            Chord(mem, 1, 1, 1 + c[1], 1 + c[2], c[3], c[4], c[5], c[6]);
        else
            Arc(mem, 1, 1, 1 + c[1], 1 + c[2], c[3], c[4], c[5], c[6]);
        take(shape);
        tell(fill ? "fill" : "outline");
    }
}

/* The first short arcs again, clockwise: nearly the whole ellipse. */
static void clockwise(void)
{
    char t[64];
    int i, n = 0;
    wsprintf(t, "clockwise from %d\r\n", SetArcDirection(mem, AD_CLOCKWISE));
    say(t);
    for (i = 0; i < sizeof cases / sizeof cases[0] && n < 12; i++)
        if (cases[i][0] == 4 && n++ < 12)
            slice(cases[i]);
    SetArcDirection(mem, AD_COUNTERCLOCKWISE);
}

/* A line that turns at each point, down and then back up. */
static void polyline(void)
{
    static const POINT p[] = {{3, 2}, {13, 7}, {9, 20}, {40, 28}, {30, 5}, {61, 18}, {50, 41},
                              {3, 30}, {8, 47}};
    int back, i;
    POINT q[9];
    for (back = 0; back < 2; back++) {
        for (i = 0; i < 9; i++)
            q[i] = p[back ? 8 - i : i];
        clear(0);
        for (i = 0; i < 8; i++) {
            MoveToEx(mem, q[i].x, q[i].y, NULL);
            LineTo(mem, q[i + 1].x, q[i + 1].y);
        }
        take(whole);
        clear(0);
        Polyline(mem, q, 9);
        take(shape);
        say(list(shape, whole, 0) || list(whole, shape, 0) ? "Polyline isn't LineTo\r\n"
                                                           : "Polyline is LineTo\r\n");
    }
}

static void corners(int w, int h, int ew, int eh)
{
    char t[80];
    HRGN r;
    int fill;
    wsprintf(t, "roundrect %d %d %d %d\r\n", w, h, ew, eh);
    say(t);
    for (fill = 0; fill < 2; fill++) {
        clear(fill);
        Rectangle(mem, 1, 1, 1 + w, 1 + h);
        take(whole);
        clear(fill);
        RoundRect(mem, 1, 1, 1 + w, 1 + h, ew, eh);
        take(shape);
        tell(fill ? "fill" : "outline");
    }
    r = CreateRoundRectRgn(1, 1, 1 + w, 1 + h, ew, eh);
    if (!r) {
        say("no region\r\n");
        return;
    }
    clear(1);
    FillRgn(mem, r, GetStockObject(BLACK_BRUSH));
    DeleteObject(r);
    take(shape);
    tell("region");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int size[][2] = {{12, 9}, {1, 9}, {12, 1}, {2, 9}, {1, 1}};
    static const int corner[][2] = {{0, 0}, {0, 5}, {5, 0}, {1, 1}, {4, 4}, {-6, 5}};
    int i, k;
    out = CreateFile("C:\\SLICES.LOG", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    mem = CreateCompatibleDC(NULL);
    bmp = CreateBitmap(SIDE, SIDE, 1, 1, NULL);
    SelectObject(mem, bmp);
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++)
        slice(cases[i]);
    for (i = 0; i < 5; i++)
        for (k = 0; k < 6; k++)
            corners(size[i][0], size[i][1], corner[k][0], corner[k][1]);
    clockwise();
    polyline();
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
