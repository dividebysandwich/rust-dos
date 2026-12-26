/* The cases evidence pass 27 on #4509 found unprobed (README,
 * "PASS.EXE"): the extents and scale of each mapping mode on the HP
 * LaserJet Series II, the Canon Bubble-Jet BJC-4000, the screen and a
 * memory DC; whether a StretchDIBits call or STRETCHDIBITS record that
 * fails uses up a memory DC's first stretch; which pixels blits of
 * negative sizes read and draw; ExtCreatePen's answers for pattern
 * brushes and a missing style array; what an EXTCREATEPEN record
 * selects when played and whether 98 SE's recorder writes one; what
 * OpenFile(OF_DELETE) leaves in the OFSTRUCT for an open metafile and
 * the error of a DeleteFile after EmptyClipboard; and what CreatePen's
 * styles from PS_USERSTYLE on draw. Built with MinGW-w64 (build.sh).
 * Writes C:\PASS\PASS.TXT, then "done". Where there is no
 * AddPrinterDriverA (the emulator) it uses the default printer. */
#include <windows.h>
#include <stdarg.h>

void *memset(void *d, int c, unsigned int n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static HANDLE file;

static void put(const char *fmt, ...)
{
    char line[1400];
    int n;
    DWORD got;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(file, line, n, &got, 0);
    FlushFileBuffers(file);
}

/* ---- The printers ---- */

typedef BOOL(WINAPI *ADD_DRIVER)(LPSTR, DWORD, LPBYTE);
typedef HANDLE(WINAPI *ADD_PRINTER)(LPSTR, DWORD, LPBYTE);

static char printers[2][200];
static int printer_count;

static void add_one(ADD_DRIVER add_driver, ADD_PRINTER add_printer, int colour)
{
    DRIVER_INFO_3A info;
    PRINTER_INFO_2A pi;
    HANDLE added;
    memset(&info, 0, sizeof info);
    info.pName = colour ? "Canon Bubble-Jet BJC-4000" : "HP LaserJet Series II";
    info.pDriverPath = colour ? "CANON800.DRV" : "HPPCL.DRV";
    info.pDataFile = info.pDriverPath;
    info.pConfigFile = info.pDriverPath;
    info.pHelpFile = "UNIDRV.HLP";
    info.pDependentFiles = colour ? "UNIDRV.DLL\0DMCOLOR.DLL\0ICONLIB.DLL\0"
                                  : "UNIDRV.DLL\0ICONLIB.DLL\0FINSTALL.DLL\0FINSTALL.HLP\0";
    info.pDefaultDataType = "RAW";
    SetLastError(0);
    put("%s AddPrinterDriver: %d err %lu", info.pName, add_driver(NULL, 3, (LPBYTE)&info),
        GetLastError());
    memset(&pi, 0, sizeof pi);
    pi.pPrinterName = colour ? "Colour probe printer" : "Probe printer";
    pi.pPortName = "FILE:";
    pi.pDriverName = info.pName;
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    SetLastError(0);
    added = add_printer(NULL, 2, (LPBYTE)&pi);
    put("%s AddPrinter: %d err %lu", info.pName, added != 0, GetLastError());
    if (added)
        ClosePrinter(added);
    lstrcpyA(printers[printer_count++], pi.pPrinterName);
}

static void find_printers(void)
{
    HMODULE w = LoadLibraryA("WINSPOOL.DRV");
    ADD_DRIVER add_driver = w ? (ADD_DRIVER)GetProcAddress(w, "AddPrinterDriverA") : NULL;
    ADD_PRINTER add_printer = w ? (ADD_PRINTER)GetProcAddress(w, "AddPrinterA") : NULL;
    char *c;
    if (add_driver && add_printer) {
        add_one(add_driver, add_printer, 0);
        add_one(add_driver, add_printer, 1);
        return;
    }
    GetProfileStringA("windows", "device", "", printers[0], sizeof printers[0]);
    for (c = printers[0]; *c && *c != ','; c++)
        ;
    *c = 0;
    printer_count = printers[0][0] != 0;
}

/* ---- A1: mapping modes ---- */

static void map_modes(const char *name, HDC dc)
{
    static const int modes[7] = {MM_LOMETRIC, MM_HIMETRIC,  MM_LOENGLISH,  MM_HIENGLISH,
                                 MM_TWIPS,    MM_ISOTROPIC, MM_ANISOTROPIC};
    static const char *mode_names[7] = {"lometric", "himetric",  "loenglish",  "hienglish",
                                        "twips",    "isotropic", "anisotropic"};
    SIZE w, v;
    POINT p;
    int m, after, r;
    if (!dc) {
        put("map %s: no DC", name);
        return;
    }
    put("map %s caps: horzsize %d vertsize %d horzres %d vertres %d logpixels %d,%d", name,
        GetDeviceCaps(dc, HORZSIZE), GetDeviceCaps(dc, VERTSIZE), GetDeviceCaps(dc, HORZRES),
        GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, LOGPIXELSX), GetDeviceCaps(dc, LOGPIXELSY));
    /* Each mode from MM_TEXT, then the two that keep extents from
       MM_LOMETRIC. */
    for (after = 0; after < 2; after++)
        for (m = after ? 5 : 0; m < 7; m++) {
            SetMapMode(dc, MM_TEXT);
            if (after)
                SetMapMode(dc, MM_LOMETRIC);
            r = SetMapMode(dc, modes[m]);
            w.cx = w.cy = v.cx = v.cy = -99999;
            GetWindowExtEx(dc, &w);
            GetViewportExtEx(dc, &v);
            p.x = p.y = 1000;
            LPtoDP(dc, &p, 1);
            put("map %s %s%s: set %d window %ld,%ld viewport %ld,%ld 1000,1000 to %ld,%ld",
                name, mode_names[m], after ? " after lometric" : "", r, w.cx, w.cy, v.cx, v.cy,
                p.x, p.y);
        }
    SetMapMode(dc, MM_TEXT);
}

static void mapping(void)
{
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen), p;
    int i;
    char name[220];
    map_modes("the screen", screen);
    map_modes("a memory DC", mem);
    DeleteDC(mem);
    ReleaseDC(NULL, screen);
    for (i = 0; i < printer_count; i++) {
        p = CreateDCA(NULL, printers[i], NULL, NULL);
        wsprintfA(name, "printer \"%s\"", printers[i]);
        map_modes(name, p);
        if (p)
            DeleteDC(p);
    }
}

/* ---- The metafiles made by hand, as emfprb.c makes them ---- */

#define F1 0x3F800000
static DWORD emf[2048];
static DWORD at, records;

static void rec(DWORD type, DWORD words, ...)
{
    DWORD i;
    va_list ap;
    emf[at++] = type;
    emf[at++] = 8 + 4 * words;
    va_start(ap, words);
    for (i = 0; i < words; i++)
        emf[at++] = va_arg(ap, DWORD);
    va_end(ap);
    records++;
}

static void begin(void)
{
    memset(emf, 0, sizeof emf);
    at = 25;
    records = 1;
}

/* A metafile of 0,0 to 100,100 pixels on a reference device of 640 by
   400 pixels and 320 by 200 mm. */
static HENHMETAFILE made(void)
{
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    rec(14, 3, 0, 16, 20);
    h->iType = 1;
    h->nSize = 100;
    h->rclBounds.right = h->rclBounds.bottom = 99;
    h->rclFrame.right = h->rclFrame.bottom = 5000;
    h->dSignature = 0x464D4520;
    h->nVersion = 0x10000;
    h->nBytes = at * 4;
    h->nRecords = records;
    h->nHandles = 4;
    h->szlDevice.cx = 640;
    h->szlDevice.cy = 400;
    h->szlMillimeters.cx = 320;
    h->szlMillimeters.cy = 200;
    return SetEnhMetaFileBits(at * 4, (BYTE *)emf);
}

/* A STRETCHDIBITS record of a 24-bit DIB of 4 by 2 at 10,10, drawn at 5
   by 2 (emfprb.c's depth_record), its header's biSize `size`. */
static HENHMETAFILE stretch_record(DWORD size)
{
    DWORD i;
    begin();
    rec(81, 23, 10, 10, 14, 11, 10, 10, 0, 0, 4, 2, 80, 40, 120, 24, 0, SRCCOPY, 5, 2, size, 4,
        2, 24 << 16 | 1, 0);
    emf[at - 23 - 2 + 1] += 4 * 11;
    for (i = 0; i < 11; i++)
        emf[at++] = 0;
    return made();
}

/* ---- A2: the first stretch after a failing call ---- */

static HBITMAP first_bitmap;

static HDC first_target(void)
{
    BITMAPINFO bi;
    void *b;
    HDC screen = GetDC(NULL), to = CreateCompatibleDC(screen);
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = 100;
    bi.bmiHeader.biHeight = 100;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    first_bitmap = CreateDIBSection(to, &bi, DIB_RGB_COLORS, &b, 0, 0);
    ReleaseDC(NULL, screen);
    SelectObject(to, first_bitmap);
    return to;
}

static struct {
    BITMAPINFOHEADER h;
    DWORD colours[256];
} dib;
static BYTE pixels[64];

static void dib_reset(void)
{
    int i;
    memset(&dib, 0, sizeof dib);
    dib.h.biSize = 40;
    dib.h.biWidth = 4;
    dib.h.biHeight = 2;
    dib.h.biPlanes = 1;
    dib.h.biBitCount = 24;
    for (i = 0; i < 256; i++)
        dib.colours[i] = i * 0x010101;
}

/* StretchDIBits of the 4 by 2 DIB into `to` at x, y, w by h: its answer
   and error, after SetLastError(0xDEADBEEF). */
static int first_call(HDC to, int x, int y, int w, int h, const void *bits, DWORD *err)
{
    int r;
    SetLastError(0xDEADBEEF);
    r = StretchDIBits(to, x, y, w, h, 0, 0, 4, 2, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS,
                      SRCCOPY);
    *err = GetLastError();
    return r;
}

static void first_after(int how)
{
    static const char *names[8] = {"nothing",         "a bad header",   "off the surface",
                                   "at x 70000",      "at y 32767, 4 high", "RLE8 without a size",
                                   "no bits",         "a 5 by 2 stretch"};
    HDC to = first_target();
    DWORD e0 = 0, e1, e2;
    int r0 = 0, r1, r2;
    const void *bits = pixels;
    int x = 10, y = 10, h = 2;
    dib_reset();
    if (how == 1)
        dib.h.biSize = 0;
    else if (how == 2)
        x = y = 5000;
    else if (how == 3)
        x = 70000;
    else if (how == 4)
        y = 32767, h = 4;
    else if (how == 5) {
        dib.h.biBitCount = 8;
        dib.h.biCompression = BI_RLE8;
        dib.h.biClrUsed = 256;
    } else if (how == 6)
        bits = NULL;
    if (how)
        r0 = first_call(to, x, y, 5, h, bits, &e0);
    dib_reset();
    r1 = first_call(to, 10, 10, 5, 2, pixels, &e1);
    r2 = first_call(to, 10, 10, 5, 2, pixels, &e2);
    put("first after %s: %d err %08lX, then 5 by 2 %d err %08lX, again %d err %08lX", names[how],
        r0, e0, r1, e1, r2, e2);
    DeleteDC(to);
    DeleteObject(first_bitmap);
}

static void first_after_record(DWORD size)
{
    HDC to = first_target();
    HENHMETAFILE m = stretch_record(size);
    RECT all = {0, 0, 100, 100};
    DWORD e0, e1, e2;
    int r0, r1, r2;
    SetLastError(0xDEADBEEF);
    r0 = PlayEnhMetaFile(to, m, &all);
    e0 = GetLastError();
    dib_reset();
    r1 = first_call(to, 10, 10, 5, 2, pixels, &e1);
    r2 = first_call(to, 10, 10, 5, 2, pixels, &e2);
    put("first after a STRETCHDIBITS record of biSize %lu: made %d played %d err %08lX, then 5 "
        "by 2 %d err %08lX, again %d err %08lX",
        size, m != 0, r0, e0, r1, e1, r2, e2);
    if (m)
        DeleteEnhMetaFile(m);
    DeleteDC(to);
    DeleteObject(first_bitmap);
}

/* ---- A3: blits of negative sizes ---- */

static HBITMAP neg_bm[2];

/* A memory DC of `kind`: 0 a monochrome bitmap, 1 a 24-bit section,
   `side` square. */
static HDC neg_dc(int kind, int side, int which)
{
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    if (kind == 0)
        neg_bm[which] = CreateBitmap(side, side, 1, 1, NULL);
    else {
        BITMAPINFO bi;
        void *b;
        memset(&bi, 0, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = side;
        bi.bmiHeader.biHeight = side;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        neg_bm[which] = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &b, NULL, 0);
    }
    SelectObject(dc, neg_bm[which]);
    ReleaseDC(NULL, screen);
    return dc;
}

static const int neg_by[6][4] = {{4, 6, 4, 5},     {-4, 6, -4, 5}, {4, -6, 4, -5},
                                 {-4, -6, -4, -5}, {5, 5, 4, 5},   {-5, -5, -4, -5}};

/* The target's pixels 0..9 both ways, a row at a time: with `unique`
   each as the source pixel its colour names ("xy" in hex), ".." for
   white and "??" for another colour; else 1 for white, 0 for black and
   ? for another colour. */
static void neg_rows(HDC t, int unique, char *out)
{
    int x, y, n = 0;
    for (y = 0; y < 10; y++) {
        out[n++] = ' ';
        for (x = 0; x < 10; x++) {
            COLORREF c = GetPixel(t, x, y) & 0xFFFFFF;
            if (unique) {
                int r = GetRValue(c), g = GetGValue(c);
                if (c == 0xFFFFFF)
                    out[n++] = '.', out[n++] = '.';
                else if (GetBValue(c) == 0x80 && (r & 15) == 1 && (g & 15) == 1)
                    n += wsprintfA(out + n, "%X%X", r >> 4, g >> 4);
                else
                    out[n++] = '?', out[n++] = '?';
            } else
                out[n++] = c == 0xFFFFFF ? '1' : c == 0 ? '0' : '?';
        }
    }
    out[n] = 0;
}

static void negatives(void)
{
    static const char *kinds[2] = {"mono", "24-bit section"};
    static const int pairs[4][2] = {{0, 0}, {1, 1}, {1, 0}, {0, 1}};
    char rows[260];
    int p, k, bg, rop, x, y;
    /* The 24-bit section's own pixels, each a colour that names it. */
    for (k = 0; k < 6; k++) {
        HDC s = neg_dc(1, 12, 0), t = neg_dc(1, 16, 1);
        int r;
        for (y = 0; y < 12; y++)
            for (x = 0; x < 12; x++)
                SetPixel(s, x, y, RGB(16 * x + 1, 16 * y + 1, 0x80));
        PatBlt(t, 0, 0, 16, 16, WHITENESS);
        r = StretchBlt(t, neg_by[k][0] < 0 ? 8 : 0, neg_by[k][1] < 0 ? 8 : 0, neg_by[k][0],
                       neg_by[k][1], s, neg_by[k][2] < 0 ? 5 : 1, neg_by[k][3] < 0 ? 6 : 1,
                       neg_by[k][2], neg_by[k][3], SRCCOPY);
        neg_rows(t, 1, rows);
        put("negative unique %dx%d from %dx%d: %d%s", neg_by[k][0], neg_by[k][1], neg_by[k][2],
            neg_by[k][3], r, rows);
        DeleteDC(s);
        DeleteDC(t);
        DeleteObject(neg_bm[0]);
        DeleteObject(neg_bm[1]);
    }
    /* A black source with a white column 2 and row 3, onto white and
       black, through SRCCOPY and NOTSRCCOPY. */
    for (p = 0; p < 4; p++)
        for (k = 0; k < 6; k++)
            for (bg = 0; bg < 2; bg++)
                for (rop = 0; rop < 2; rop++) {
                    HDC s = neg_dc(pairs[p][0], 12, 0), t = neg_dc(pairs[p][1], 16, 1);
                    int r;
                    PatBlt(s, 0, 0, 12, 12, BLACKNESS);
                    PatBlt(s, 2, 0, 1, 12, WHITENESS);
                    PatBlt(s, 0, 3, 12, 1, WHITENESS);
                    PatBlt(t, 0, 0, 16, 16, bg ? BLACKNESS : WHITENESS);
                    r = StretchBlt(t, neg_by[k][0] < 0 ? 8 : 0, neg_by[k][1] < 0 ? 8 : 0,
                                   neg_by[k][0], neg_by[k][1], s, neg_by[k][2] < 0 ? 5 : 1,
                                   neg_by[k][3] < 0 ? 6 : 1, neg_by[k][2], neg_by[k][3],
                                   rop ? NOTSRCCOPY : SRCCOPY);
                    neg_rows(t, 0, rows);
                    put("negative %s to %s %dx%d from %dx%d on %s %s: %d%s", kinds[pairs[p][0]],
                        kinds[pairs[p][1]], neg_by[k][0], neg_by[k][1], neg_by[k][2],
                        neg_by[k][3], bg ? "black" : "white", rop ? "NOTSRCCOPY" : "SRCCOPY", r,
                        rows);
                    DeleteDC(s);
                    DeleteDC(t);
                    DeleteObject(neg_bm[0]);
                    DeleteObject(neg_bm[1]);
                }
}

/* ---- A4: ExtCreatePen's brushes and errors ---- */

static struct {
    BITMAPINFOHEADER h;
    DWORD colours[2];
    DWORD rows[8];
} packed = {{40, 8, 8, 1, 1, 0, 0, 0, 0, 0, 0}, {0, 0xFFFFFF}, {0}};

static void pen_case(const char *name, DWORD style, DWORD width, const LOGBRUSH *lb,
                     DWORD count, const DWORD *styles)
{
    HPEN pen;
    DWORD err;
    LOGPEN lp;
    SetLastError(0xDEADBEEF);
    pen = ExtCreatePen(style, width, lb, count, styles);
    err = GetLastError();
    if (!pen) {
        put("extpen %s: no pen, err %08lX", name, err);
        return;
    }
    memset(&lp, 0xAA, sizeof lp);
    GetObjectA(pen, sizeof lp, &lp);
    put("extpen %s: pen, err %08lX type %lu LOGPEN style %08lX width %ld,%ld color %08lX", name,
        err, GetObjectType(pen), lp.lopnStyle, lp.lopnWidth.x, lp.lopnWidth.y, lp.lopnColor);
    DeleteObject(pen);
}

static void ext_pens(void)
{
    LOGBRUSH lb;
    HBITMAP pattern = CreateBitmap(8, 8, 1, 1, NULL);
    HGLOBAL global = GlobalAlloc(GMEM_MOVEABLE, sizeof packed);
    DWORD dashes[2] = {3, 2};
    void *g = GlobalLock(global);
    int i;
    for (i = 0; i < (int)sizeof packed; i++)
        ((BYTE *)g)[i] = ((BYTE *)&packed)[i];
    GlobalUnlock(global);
    lb.lbStyle = BS_SOLID;
    lb.lbColor = RGB(0x12, 0x34, 0x56);
    lb.lbHatch = 0;
    pen_case("geometric solid", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("geometric userstyle with dashes", PS_GEOMETRIC | PS_USERSTYLE, 3, &lb, 2, dashes);
    pen_case("geometric userstyle, 2 dashes, no array", PS_GEOMETRIC | PS_USERSTYLE, 3, &lb, 2,
             NULL);
    pen_case("cosmetic userstyle, 2 dashes, no array", PS_COSMETIC | PS_USERSTYLE, 1, &lb, 2,
             NULL);
    pen_case("geometric solid, 2 dashes, no array", PS_GEOMETRIC, 3, &lb, 2, NULL);
    pen_case("cosmetic solid, 2 dashes, no array", PS_COSMETIC, 1, &lb, 2, NULL);
    pen_case("geometric width -3", PS_GEOMETRIC, (DWORD)-3, &lb, 0, NULL);
    pen_case("geometric style 9", PS_GEOMETRIC | 9, 3, &lb, 0, NULL);
    pen_case("cosmetic alternate", PS_COSMETIC | PS_ALTERNATE, 1, &lb, 0, NULL);
    lb.lbStyle = BS_HATCHED;
    lb.lbHatch = HS_CROSS;
    pen_case("geometric hatched", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("cosmetic hatched", PS_COSMETIC, 1, &lb, 0, NULL);
    pen_case("geometric null hatched", PS_GEOMETRIC | PS_NULL, 3, &lb, 0, NULL);
    lb.lbStyle = BS_NULL;
    lb.lbHatch = 0;
    pen_case("geometric hollow", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("cosmetic hollow", PS_COSMETIC, 1, &lb, 0, NULL);
    lb.lbStyle = BS_PATTERN;
    lb.lbHatch = (ULONG_PTR)pattern;
    pen_case("geometric pattern", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("cosmetic pattern", PS_COSMETIC, 1, &lb, 0, NULL);
    lb.lbStyle = BS_DIBPATTERN;
    lb.lbColor = DIB_RGB_COLORS;
    lb.lbHatch = (ULONG_PTR)global;
    pen_case("geometric dibpattern", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("cosmetic dibpattern", PS_COSMETIC, 1, &lb, 0, NULL);
    lb.lbStyle = BS_DIBPATTERNPT;
    lb.lbHatch = (ULONG_PTR)&packed;
    pen_case("geometric dibpatternpt", PS_GEOMETRIC, 3, &lb, 0, NULL);
    pen_case("cosmetic dibpatternpt", PS_COSMETIC, 1, &lb, 0, NULL);
    GlobalFree(global);
    DeleteObject(pattern);
}

/* ---- Pixels as letters ---- */

static char letter(COLORREF c)
{
    c &= 0xFFFFFF;
    return c == 0xFFFFFF ? '.' : c == 0 ? 'k' : c == RGB(255, 0, 0) ? 'r'
         : c == RGB(0, 0, 255) ? 'b' : '?';
}

/* Row `y` of `dc` from x 0 to `w` - 1 as letters. */
static void row_of(HDC dc, int y, int w, char *out)
{
    int x;
    for (x = 0; x < w; x++)
        out[x] = letter(GetPixel(dc, x, y));
    out[w] = 0;
}

/* ---- A5: EXTCREATEPEN records ---- */

static void ext_record(const char *name, int ext, DWORD style, DWORD width, DWORD brush)
{
    HDC to = first_target();
    HENHMETAFILE m;
    RECT all = {0, 0, 100, 100};
    char rows[5][101], col[24];
    int r, y;
    begin();
    /* CREATEPEN 1: solid, 1 wide, red; SELECTOBJECT 1. */
    rec(38, 5, 1, PS_SOLID, 1, 0, RGB(255, 0, 0));
    rec(37, 1, 1);
    if (ext) {
        /* EXTCREATEPEN 2, no DIB, blue; SELECTOBJECT 2. */
        rec(95, 12, 2, 0, 0, 0, 0, style, width, brush, RGB(0, 0, 255), 0, 0, 0);
        rec(37, 1, 2);
    }
    rec(27, 2, 10, 50);
    rec(54, 2, 90, 50);
    m = made();
    PatBlt(to, 0, 0, 100, 100, WHITENESS);
    SetLastError(0xDEADBEEF);
    r = PlayEnhMetaFile(to, m, &all);
    for (y = 0; y < 5; y++)
        row_of(to, 48 + y, 100, rows[y]);
    for (y = 0; y < 21; y++)
        col[y] = letter(GetPixel(to, 50, 40 + y));
    col[21] = 0;
    put("EXTCREATEPEN record %s: made %d played %d err %08lX; column 50 from y 40 %s; rows 48 "
        "to 52 %s %s %s %s %s",
        name, m != 0, r, GetLastError(), col, rows[0], rows[1], rows[2], rows[3], rows[4]);
    if (m)
        DeleteEnhMetaFile(m);
    DeleteDC(to);
    DeleteObject(first_bitmap);
}

/* A pen recorded by 98 SE's own recorder: the metafile's record types.
   The emulator has no CreateEnhMetaFileA yet (#4197), so it is looked
   up. */
typedef HDC(WINAPI *CREATE_EMF)(HDC, LPCSTR, const RECT *, LPCSTR);

static void recorded(const char *name, HPEN pen)
{
    CREATE_EMF create =
        (CREATE_EMF)GetProcAddress(GetModuleHandleA("GDI32.DLL"), "CreateEnhMetaFileA");
    HDC m = create ? create(NULL, NULL, NULL, NULL) : NULL;
    HENHMETAFILE e;
    static BYTE buf[4096];
    char list[400];
    UINT n, i;
    int k = 0;
    if (!m) {
        put("recorded %s: no metafile DC", name);
        DeleteObject(pen);
        return;
    }
    SelectObject(m, pen);
    MoveToEx(m, 10, 10, NULL);
    LineTo(m, 50, 10);
    SelectObject(m, GetStockObject(BLACK_PEN));
    e = CloseEnhMetaFile(m);
    n = e ? GetEnhMetaFileBits(e, sizeof buf, buf) : 0;
    list[0] = 0;
    for (i = 0; i + 8 <= n && k < 380;) {
        DWORD type = *(DWORD *)(buf + i), size = *(DWORD *)(buf + i + 4);
        k += wsprintfA(list + k, " %lu", type);
        if (type == 95 && i + 48 <= n)
            k += wsprintfA(list + k, "(style %08lX width %lu brush %lu color %06lX)",
                           *(DWORD *)(buf + i + 28), *(DWORD *)(buf + i + 32),
                           *(DWORD *)(buf + i + 36), *(DWORD *)(buf + i + 40));
        if (size < 8)
            break;
        i += size;
    }
    put("recorded %s: %u bytes, types%s", name, n, list);
    if (e)
        DeleteEnhMetaFile(e);
    DeleteObject(pen);
}

static void ext_records(void)
{
    LOGBRUSH lb = {BS_SOLID, RGB(0, 0, 255), 0};
    ext_record("none (the red pen alone)", 0, 0, 0, 0);
    ext_record("geometric solid 5", 1, PS_GEOMETRIC | PS_SOLID, 5, BS_SOLID);
    ext_record("geometric null 5", 1, PS_GEOMETRIC | PS_NULL, 5, BS_SOLID);
    ext_record("cosmetic null", 1, PS_COSMETIC | PS_NULL, 1, BS_SOLID);
    ext_record("geometric dash 1", 1, PS_GEOMETRIC | PS_DASH, 1, BS_SOLID);
    ext_record("cosmetic dash", 1, PS_COSMETIC | PS_DASH, 1, BS_SOLID);
    ext_record("cosmetic solid", 1, PS_COSMETIC | PS_SOLID, 1, BS_SOLID);
    recorded("ExtCreatePen geometric solid 5", ExtCreatePen(PS_GEOMETRIC, 5, &lb, 0, NULL));
    recorded("ExtCreatePen cosmetic solid", ExtCreatePen(PS_COSMETIC, 1, &lb, 0, NULL));
    recorded("CreatePen solid 5", CreatePen(PS_SOLID, 5, RGB(0, 0, 255)));
}

/* ---- A6: OpenFile(OF_DELETE) and DeleteFile of metafiles ---- */

static void write_metafile(const char *path)
{
    HANDLE f = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    DWORD got;
    HENHMETAFILE m;
    begin();
    m = made();
    WriteFile(f, emf, at * 4, &got, 0);
    CloseHandle(f);
    if (m)
        DeleteEnhMetaFile(m);
}

static void of_delete(const char *name, const char *path)
{
    OFSTRUCT of;
    int k;
    DWORD err;
    memset(&of, 0xAA, sizeof of);
    SetLastError(0xDEADBEEF);
    k = (int)OpenFile(path, &of, OF_DELETE);
    err = GetLastError();
    put("OpenFile OF_DELETE %s: %d err %08lX cBytes %u fFixedDisk %u nErrCode %u reserved "
        "%04X %04X path \"%.40s\" there after %d",
        name, k, err, of.cBytes, of.fFixedDisk, of.nErrCode, of.Reserved1, of.Reserved2,
        of.cBytes == 0xAA ? "" : of.szPathName,
        GetFileAttributesA(path) != 0xFFFFFFFF);
}

static void files(void)
{
    HENHMETAFILE e;
    DWORD got;
    write_metafile("C:\\PASS\\B.EMF");
    e = GetEnhMetaFileA("C:\\PASS\\B.EMF");
    of_delete("while a handle has it", "C:\\PASS\\B.EMF");
    DeleteEnhMetaFile(e);
    of_delete("after DeleteEnhMetaFile", "C:\\PASS\\B.EMF");
    of_delete("of a missing file", "C:\\PASS\\NONE.EMF");
    /* emfprb.c's clipboard case, with the error after each step. */
    write_metafile("C:\\PASS\\B.EMF");
    put("clipboard open: %d", OpenClipboard(0));
    EmptyClipboard();
    e = GetEnhMetaFileA("C:\\PASS\\B.EMF");
    SetLastError(0xDEADBEEF);
    put("SetClipboardData: %d err %08lX", SetClipboardData(CF_ENHMETAFILE, e) != 0,
        GetLastError());
    SetLastError(0);
    got = DeleteFileA("C:\\PASS\\B.EMF");
    put("file on the clipboard, DeleteFile: %lu err %lu", got, GetLastError());
    SetLastError(0xDEADBEEF);
    got = EmptyClipboard();
    put("EmptyClipboard: %lu err %08lX", got, GetLastError());
    SetLastError(0);
    got = DeleteFileA("C:\\PASS\\B.EMF");
    put("file after EmptyClipboard, DeleteFile: %lu err %lu", got, GetLastError());
    SetLastError(0xDEADBEEF);
    got = DeleteFileA("C:\\PASS\\B.EMF");
    put("DeleteFile again: %lu err %08lX", got, GetLastError());
    write_metafile("C:\\PASS\\C.EMF");
    SetLastError(0);
    got = DeleteFileA("C:\\PASS\\C.EMF");
    put("DeleteFile of a closed metafile's file: %lu err %lu", got, GetLastError());
    CloseClipboard();
}

/* ---- B11: what CreatePen's styles draw ---- */

static void pen_styles(void)
{
    static const int styles[] = {PS_SOLID, PS_DOT, PS_INSIDEFRAME, PS_USERSTYLE, PS_ALTERNATE,
                                 9, 10, 15};
    static const int widths[] = {1, 3};
    char rows[3][49];
    unsigned i, w;
    for (w = 0; w < 2; w++)
        for (i = 0; i < sizeof styles / sizeof styles[0]; i++) {
            HDC dc = neg_dc(1, 48, 0);
            HPEN pen = CreatePen(styles[i], widths[w], RGB(255, 0, 0)), old;
            PatBlt(dc, 0, 0, 48, 48, WHITENESS);
            old = SelectObject(dc, pen);
            MoveToEx(dc, 2, 4, NULL);
            LineTo(dc, 42, 4);
            SelectObject(dc, old);
            row_of(dc, 3, 48, rows[0]);
            row_of(dc, 4, 48, rows[1]);
            row_of(dc, 5, 48, rows[2]);
            put("CreatePen style %d width %d: pen %d rows 3 to 5 %s %s %s", styles[i], widths[w],
                pen != 0, rows[0], rows[1], rows[2]);
            DeleteObject(pen);
            DeleteDC(dc);
            DeleteObject(neg_bm[0]);
        }
}

void start(void)
{
    int i;
    CreateDirectoryA("C:\\PASS", NULL);
    file = CreateFileA("C:\\PASS\\PASS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    put("GetVersion %08lX", GetVersion());
    find_printers();
    mapping();
    for (i = 0; i < 8; i++)
        first_after(i);
    first_after_record(40);
    first_after_record(0);
    negatives();
    ext_pens();
    ext_records();
    files();
    pen_styles();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
}
