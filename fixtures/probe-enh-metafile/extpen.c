/* What GetObjectType and GetObject give for the pens of Wine's gdi32
 * pen test (tests/conformance/wine/gdi32/pen.c, test_logpen): each style,
 * made by CreatePen, by CreatePenIndirect, by ExtCreatePen as a cosmetic
 * pen 1 wide and as a geometric pen 3 wide with a solid brush, and a few
 * other widths, styles and brushes. Writes C:\EXTPEN\EXTPEN.TXT: for each
 * pen a line of its type and sizes, a line of the LOGPEN GetObject writes
 * (lopnStyle, lopnWidth.x and .y, lopnColor), and a line for each buffer
 * size GetObject is given (what it returns, the error, how many bytes it
 * wrote and those of the first 28 bytes it changed); then "done". */
#include <windows.h>

static HANDLE logf;

static void put(const char *s)
{
    DWORD got;
    WriteFile(logf, s, lstrlenA(s), &got, 0);
    WriteFile(logf, "\r\n", 2, &got, 0);
}

static const struct {
    DWORD style;
    const char *name;
} styles[] = {
    {PS_SOLID, "solid"},
    {PS_DASH, "dash"},
    {PS_DOT, "dot"},
    {PS_DASHDOT, "dashdot"},
    {PS_DASHDOTDOT, "dashdotdot"},
    {PS_NULL, "null"},
    {PS_INSIDEFRAME, "insideframe"},
    {PS_USERSTYLE, "userstyle"},
    {PS_ALTERNATE, "alternate"},
};

/* GetObjectA (or W) of `pen` into a buffer of `size` bytes, twice, the
 * buffer filled first with AA and then with 55 bytes: a byte that differs
 * from its fill in either was written. The line gives the return value,
 * the error, how many of the first 32 bytes were written and the first 28
 * bytes after the AA run, "--" for one left as it was. */
static void sized(HPEN pen, int size, int wide)
{
    BYTE a[64], b[64];
    char line[256], *at;
    int r1, r2, i, n = 0;
    DWORD err;
    for (i = 0; i < 64; i++) {
        a[i] = 0xAA;
        b[i] = 0x55;
    }
    SetLastError(0);
    r1 = wide ? GetObjectW(pen, size, a) : GetObjectA(pen, size, a);
    err = GetLastError();
    r2 = wide ? GetObjectW(pen, size, b) : GetObjectA(pen, size, b);
    for (i = 0; i < 32; i++)
        if (a[i] != 0xAA || b[i] != 0x55)
            n++;
    at = line + wsprintfA(line, "  GetObject%s %d: %d err %lu wrote %d", wide ? "W" : "A", size,
                          r1, err, n);
    if (r2 != r1)
        at += wsprintfA(at, " (again %d)", r2);
    *at++ = ':';
    for (i = 0; i < 28; i++)
        if (a[i] != 0xAA || b[i] != 0x55)
            at += wsprintfA(at, " %02X", a[i]);
        else
            at += wsprintfA(at, " --");
    put(line);
}

static void report(const char *how, const char *name, HPEN pen, DWORD made)
{
    static const int sizes[] = {4, 12, 15, 16, 17, 24, 28};
    char line[256];
    LOGPEN lp;
    DWORD type, size, err;
    int full;
    unsigned i;
    if (!pen) {
        wsprintfA(line, "%s %s: no pen, err %lu", how, name, made);
        put(line);
        return;
    }
    type = GetObjectType(pen);
    SetLastError(0);
    size = GetObjectA(pen, 0, 0);
    err = GetLastError();
    {
        BYTE buf[256];
        full = GetObjectA(pen, sizeof buf, buf);
    }
    wsprintfA(line, "%s %s: type %lu size %lu err %lu full %d stock-null %d", how, name, type,
              size, err, full, pen == (HPEN)GetStockObject(NULL_PEN));
    put(line);
    lp.lopnStyle = 0xAAAAAAAA;
    lp.lopnWidth.x = lp.lopnWidth.y = (LONG)0xAAAAAAAA;
    lp.lopnColor = 0xAAAAAAAA;
    GetObjectA(pen, sizeof lp, &lp);
    wsprintfA(line, "  LOGPEN style %08lX width %ld,%ld color %08lX", lp.lopnStyle, lp.lopnWidth.x,
              lp.lopnWidth.y, lp.lopnColor);
    put(line);
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++)
        sized(pen, sizes[i], 0);
    sized(pen, 16, 1);
    SetLastError(0);
    size = GetObjectW(pen, 0, 0);
    wsprintfA(line, "  GetObjectW 0 without a buffer: %lu err %lu", size, GetLastError());
    put(line);
    DeleteObject(pen);
}

/* An ExtCreatePen pen and its report. */
static void ext(const char *how, const char *name, DWORD style, DWORD width, const LOGBRUSH *lb,
                DWORD count, const DWORD *dashes)
{
    HPEN pen;
    SetLastError(0);
    pen = ExtCreatePen(style, width, lb, count, dashes);
    report(how, name, pen, GetLastError());
}

void start(void)
{
    LOGBRUSH lb, hatched, hollow;
    DWORD user[2] = {0xabc, 0xdef};
    unsigned i;
    HPEN pen;
    CreateDirectoryA("C:\\EXTPEN", 0);
    logf = CreateFileA("C:\\EXTPEN\\EXTPEN.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    {
        char line[64];
        wsprintfA(line, "GetVersion %08lX", GetVersion());
        put(line);
    }
    lb.lbStyle = BS_SOLID;
    lb.lbColor = RGB(0x12, 0x34, 0x56);
    lb.lbHatch = 0;
    hatched.lbStyle = BS_HATCHED;
    hatched.lbColor = RGB(0x65, 0x43, 0x21);
    hatched.lbHatch = HS_CROSS;
    for (i = 0; i < sizeof styles / sizeof styles[0]; i++) {
        DWORD s = styles[i].style;
        LOGPEN lp;
        SetLastError(0);
        pen = CreatePen(s, 1, lb.lbColor);
        report("CreatePen", styles[i].name, pen, GetLastError());
        lp.lopnStyle = s;
        lp.lopnWidth.x = 2;
        lp.lopnWidth.y = 7;
        lp.lopnColor = lb.lbColor;
        SetLastError(0);
        pen = CreatePenIndirect(&lp);
        report("CreatePenIndirect 2,7", styles[i].name, pen, GetLastError());
        if (s == PS_USERSTYLE) {
            ext("ExtCreatePen cosmetic", styles[i].name, PS_COSMETIC | s, 1, &lb, 2, user);
            ext("ExtCreatePen geometric", styles[i].name, PS_GEOMETRIC | s, 3, &lb, 2, user);
        } else {
            ext("ExtCreatePen cosmetic", styles[i].name, PS_COSMETIC | s, 1, &lb, 0, 0);
            ext("ExtCreatePen geometric", styles[i].name, PS_GEOMETRIC | s, 3, &lb, 0, 0);
        }
    }
    /* The probe's earlier pen (emfprb.c, "its type"). */
    ext("ExtCreatePen geometric flat", "solid", PS_GEOMETRIC | PS_ENDCAP_FLAT, 5, &lb, 0, 0);
    ext("ExtCreatePen geometric square miter", "dash",
        PS_GEOMETRIC | PS_DASH | PS_ENDCAP_SQUARE | PS_JOIN_MITER, 4, &lb, 0, 0);
    ext("ExtCreatePen geometric hatched", "solid", PS_GEOMETRIC, 3, &hatched, 0, 0);
    ext("ExtCreatePen geometric", "width 0", PS_GEOMETRIC, 0, &lb, 0, 0);
    ext("ExtCreatePen cosmetic", "width 2", PS_COSMETIC, 2, &lb, 0, 0);
    ext("ExtCreatePen cosmetic", "hatched", PS_COSMETIC, 1, &hatched, 0, 0);
    ext("ExtCreatePen", "style 9", PS_GEOMETRIC | 9, 3, &lb, 0, 0);
    ext("ExtCreatePen", "type 2", 0x20000, 3, &lb, 0, 0);
    ext("ExtCreatePen geometric", "dashes without userstyle", PS_GEOMETRIC, 3, &lb, 2, user);
    ext("ExtCreatePen geometric userstyle", "no dashes", PS_GEOMETRIC | PS_USERSTYLE, 3, &lb, 0,
        0);
    hollow.lbStyle = BS_NULL;
    hollow.lbColor = RGB(0x65, 0x43, 0x21);
    hollow.lbHatch = 0;
    ext("ExtCreatePen geometric", "hollow brush", PS_GEOMETRIC, 3, &hollow, 0, 0);
    ext("ExtCreatePen cosmetic", "hollow brush", PS_COSMETIC, 1, &hollow, 0, 0);
    ext("ExtCreatePen geometric null", "hatched", PS_GEOMETRIC | PS_NULL, 3, &hatched, 0, 0);
    ext("ExtCreatePen geometric", "width -3", PS_GEOMETRIC, (DWORD)-3, &lb, 0, 0);
    ext("ExtCreatePen geometric dash", "width 1", PS_GEOMETRIC | PS_DASH, 1, &lb, 0, 0);
    SetLastError(0);
    pen = CreatePen(PS_GEOMETRIC | PS_DASH | PS_ENDCAP_FLAT, 3, lb.lbColor);
    report("CreatePen geometric flat", "dash", pen, GetLastError());
    SetLastError(0);
    pen = CreatePen(PS_SOLID, 0, lb.lbColor);
    report("CreatePen width 0", "solid", pen, GetLastError());
    SetLastError(0);
    pen = CreatePen(PS_SOLID, -3, lb.lbColor);
    report("CreatePen width -3", "solid", pen, GetLastError());
    SetLastError(0);
    pen = CreatePen(PS_DASH, 5, lb.lbColor);
    report("CreatePen width 5", "dash", pen, GetLastError());
    SetLastError(0);
    pen = CreatePen(9, 1, lb.lbColor);
    report("CreatePen", "style 9", pen, GetLastError());
    SetLastError(0);
    pen = CreatePen(PS_SOLID, 1, 0x01000005);
    report("CreatePen paletteindex", "solid", pen, GetLastError());
    /* The stock pen. */
    pen = (HPEN)GetStockObject(NULL_PEN);
    {
        char line[128];
        LOGPEN lp;
        int r = GetObjectA(pen, sizeof lp, &lp);
        wsprintfA(line, "stock NULL_PEN: type %lu size %d style %08lX width %ld,%ld color %08lX",
                  GetObjectType(pen), r, lp.lopnStyle, lp.lopnWidth.x, lp.lopnWidth.y,
                  lp.lopnColor);
        put(line);
    }
    put("done");
    CloseHandle(logf);
    ExitProcess(0);
}
