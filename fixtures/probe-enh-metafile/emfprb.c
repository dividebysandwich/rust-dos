/* What Windows does with enhanced metafiles it is given: the functions
 * that make a handle from a file or from bytes and read it back, and
 * what PlayEnhMetaFile draws and leaves in the DC (issue #4241). The
 * metafiles are made here, record by record. Each is played on a white
 * 24-bit DIB section, and the log has the box of the pixels that aren't
 * white, their number, a hash of where they are, and the colors at some
 * points. Writes EMFPRB.TXT in C:\EMFPRB. Built without the C library
 * (build.sh). */
#include <stdarg.h>
#define COBJMACROS
#include <windows.h>
#include <olectl.h>
#include <winspool.h>

void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

void *memcpy(void *d, const void *s, unsigned int n)
{
    unsigned char *p = d;
    const unsigned char *q = s;
    while (n--)
        *p++ = *q++;
    return d;
}

#define LOG "C:\\EMFPRB\\EMFPRB.TXT"
#define SIDE 256
#define F1 0x3F800000 /* 1.0 */
#define F2 0x40000000 /* 2.0 */
#define FH 0x3F000000 /* 0.5 */
#define FM1 0xBF800000 /* -1.0 */
#define F10 0x41200000 /* 10.0 */
#define F100 0x42C80000 /* 100.0 */
#define RED 0x0000FF
#define GREEN 0x00FF00
#define BLUE 0xFF0000

static HANDLE file;
/* Where a DIB variant is played. */
enum { TOP_DOWN, BOTTOM_UP, DDB, SCREEN, WINDOW, PRINTER };
/* A printer's DC, for the PRINTER target, while a page is open. */
static HDC printer;
/* Set: stretch_variant plays into a rectangle mirrored across (1) or
 * upside down (2). */
static int mirror;

static void stretch_variant(const char *what, DWORD kind, int mapping, int palette, LONG w,
                            LONG ht, int where, LONG side);

/* Each line is on the disk before the next call, which may not return. */
static void put(const char *fmt, ...)
{
    char line[1024];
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

/* The metafile being made. Its reference device is 640 by 400 pixels and
 * 320 by 200 mm, half a millimetre a pixel and no screen's size, so 50
 * units of rclFrame are a pixel. Windows 9x keeps extents in 16 bits,
 * and fails MM_HIMETRIC on a device wider than 327 mm. */
static DWORD emf[8192];
static DWORD at, records, handles;
static RECTL frame;
static LONG wide_mm = 320, high_mm = 200, device_cx = 640, device_cy = 400;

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

static void begin(LONG l, LONG t, LONG r, LONG b)
{
    memset(emf, 0, sizeof emf);
    frame.left = l * 50;
    frame.top = t * 50;
    frame.right = r * 50;
    frame.bottom = b * 50;
    at = 25; /* 100 bytes of header */
    records = 1;
    handles = 4;
}

static DWORD finish(void)
{
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    rec(14, 3, 0, 16, 20);
    h->iType = 1;
    h->nSize = 100;
    h->rclBounds.right = h->rclBounds.bottom = 99;
    h->rclFrame = frame;
    h->dSignature = 0x464D4520;
    h->nVersion = 0x10000;
    h->nBytes = at * 4;
    h->nRecords = records;
    h->nHandles = (WORD)handles;
    h->szlDevice.cx = device_cx;
    h->szlDevice.cy = device_cy;
    h->szlMillimeters.cx = wide_mm;
    h->szlMillimeters.cy = high_mm;
    return at * 4;
}

static HENHMETAFILE made(void)
{
    DWORD n = finish();
    return SetEnhMetaFileBits(n, (BYTE *)emf);
}

static HDC dc;
static HBITMAP bitmap;
static BYTE *bits;

static void clear(void)
{
    GdiFlush();
    memset(bits, 0xFF, SIDE * SIDE * 3);
}

static DWORD pixel(int x, int y)
{
    BYTE *p = bits + (y * SIDE + x) * 3;
    return p[2] | p[1] << 8 | (DWORD)p[0] << 16;
}

static void drawn(const char *what, int ret, DWORD err)
{
    int x, y, l = SIDE, t = SIDE, r = -1, b = -1, n = 0;
    DWORD hash = 2166136261u;
    GdiFlush();
    for (y = 0; y < SIDE; y++)
        for (x = 0; x < SIDE; x++)
            if (pixel(x, y) != 0xFFFFFF) {
                if (x < l) l = x;
                if (y < t) t = y;
                if (x > r) r = x;
                if (y > b) b = y;
                n++;
                hash = (hash ^ (y * SIDE + x)) * 16777619u;
            }
    if (n)
        put("%s: %d err %lu box %d,%d-%d,%d n %d hash %08lX at30 %06lX mid %06lX",
            what, ret, err, l, t, r, b, n, hash, pixel(30, 30),
            pixel((l + r) / 2, (t + b) / 2));
    else
        put("%s: %d err %lu nothing", what, ret, err);
}

static void state(const char *what)
{
    POINT wo, vo, pos;
    SIZE we, ve;
    RECT clip;
    int kind, level;
    GetWindowOrgEx(dc, &wo);
    GetViewportOrgEx(dc, &vo);
    GetWindowExtEx(dc, &we);
    GetViewportExtEx(dc, &ve);
    GetCurrentPositionEx(dc, &pos);
    kind = GetClipBox(dc, &clip);
    level = SaveDC(dc);
    RestoreDC(dc, level);
    put("%s: level %d map %d wo %ld,%ld we %ld,%ld vo %ld,%ld ve %ld,%ld pos %ld,%ld",
        what, level, GetMapMode(dc), wo.x, wo.y, we.cx, we.cy, vo.x, vo.y, ve.cx,
        ve.cy, pos.x, pos.y);
    put("%s: text %06lX bk %06lX mode %d rop %d fill %d stretch %d align %u clip %d %ld,%ld-%ld,%ld",
        what, GetTextColor(dc), GetBkColor(dc), GetBkMode(dc), GetROP2(dc),
        GetPolyFillMode(dc), GetStretchBltMode(dc), GetTextAlign(dc), kind,
        clip.left, clip.top, clip.right, clip.bottom);
    put("%s: stock pen %d brush %d font %d", what,
        GetCurrentObject(dc, OBJ_PEN) == GetStockObject(BLACK_PEN),
        GetCurrentObject(dc, OBJ_BRUSH) == GetStockObject(WHITE_BRUSH),
        GetCurrentObject(dc, OBJ_FONT) == GetStockObject(SYSTEM_FONT));
}

/* Play the metafile made into `l`,`t`-`r`,`b`. */
static void play(const char *what, LONG l, LONG t, LONG r, LONG b)
{
    HENHMETAFILE h = made();
    RECT rc;
    int ret;
    DWORD err;
    if (!h) {
        put("%s: no handle, err %lu", what, GetLastError());
        return;
    }
    rc.left = l;
    rc.top = t;
    rc.right = r;
    rc.bottom = b;
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(dc, h, &rc);
    err = GetLastError();
    drawn(what, ret, err);
    DeleteEnhMetaFile(h);
}

#define SELECT(i) rec(37, 1, i)
#define NULLPEN SELECT(0x80000008)
#define BLACKBRUSH SELECT(0x80000004)
#define RECTANGLE(l, t, r, b) rec(43, 4, l, t, r, b)
#define BRUSH(i, color) rec(39, 4, i, 0, color, 0)
#define PEN(i, style, width, color) rec(38, 5, i, style, width, 0, color)

static void square(void)
{
    NULLPEN;
    BLACKBRUSH;
    RECTANGLE(10, 10, 51, 51);
}

static void header_tests(void)
{
    ENHMETAHEADER hdr;
    BYTE buf[256];
    HENHMETAFILE h, h2;
    HMETAFILE wmf;
    DWORD n, r, i;
    static const DWORD sizes[] = {0, 8, 40, 87, 88, 100, 104, 108, 200};
    static WORD w[] = {1, 9, 0x300, 12, 0, 0, 3, 0, 0, 3, 0, 0};

    begin(0, 0, 100, 100);
    square();
    h = made();
    n = at * 4;
    put("bytes %lu, GetObjectType %lu", n, GetObjectType(h));
    for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        DWORD k, touched = 0;
        memset(buf, 0xCC, sizeof buf);
        SetLastError(0);
        r = GetEnhMetaFileHeader(h, sizes[i], (ENHMETAHEADER *)buf);
        for (k = 0; k < sizeof buf; k++)
            if (buf[k] != 0xCC)
                touched = k + 1;
        put("header size %lu: %lu err %lu touched %lu", sizes[i], r, GetLastError(), touched);
    }
    SetLastError(0);
    r = GetEnhMetaFileHeader(h, 100, 0);
    put("header no buffer: %lu err %lu", r, GetLastError());
    memset(&hdr, 0xCC, sizeof hdr);
    GetEnhMetaFileHeader(h, sizeof hdr, &hdr);
    put("header: nSize %lu nBytes %lu records %lu handles %u micrometers %ld,%ld frame %ld,%ld",
        hdr.nSize, hdr.nBytes, hdr.nRecords, hdr.nHandles, hdr.szlMicrometers.cx,
        hdr.szlMicrometers.cy, hdr.rclFrame.right, hdr.rclFrame.bottom);
    SetLastError(0);
    r = GetEnhMetaFileBits(h, 0, 0);
    put("bits size: %lu err %lu", r, GetLastError());
    memset(buf, 0xCC, sizeof buf);
    SetLastError(0);
    r = GetEnhMetaFileBits(h, 64, buf);
    put("bits 64: %lu err %lu first %02X last %02X", r, GetLastError(), buf[0], buf[63]);
    memset(buf, 0xCC, sizeof buf);
    r = GetEnhMetaFileBits(h, sizeof buf, buf);
    for (i = 0; i < n && buf[i] == ((BYTE *)emf)[i]; i++)
        ;
    put("bits %u: %lu same %lu", sizeof buf, r, i);
    SetLastError(0);
    r = GetObjectA(h, sizeof buf, buf);
    put("GetObject: %lu err %lu", r, GetLastError());
    SetLastError(0);
    r = DeleteMetaFile((HMETAFILE)h);
    i = GetLastError();
    put("DeleteMetaFile(enhanced): %lu err %lu type %lu", r, i, GetObjectType(h));
    h = made();
    SetLastError(0);
    r = DeleteObject(h);
    i = GetLastError();
    put("DeleteObject(enhanced): %lu err %lu type %lu", r, i, GetObjectType(h));
    h = made();
    SetLastError(0);
    r = DeleteEnhMetaFile(h);
    i = GetLastError();
    put("DeleteEnhMetaFile: %lu err %lu type %lu", r, i, GetObjectType(h));
    SetLastError(0);
    r = DeleteEnhMetaFile(h);
    put("DeleteEnhMetaFile again: %lu err %lu", r, GetLastError());
    SetLastError(0);
    r = DeleteMetaFile(0);
    put("DeleteMetaFile(0): %lu err %lu", r, GetLastError());
    SetLastError(0);
    r = DeleteEnhMetaFile(0);
    put("DeleteEnhMetaFile(0): %lu err %lu", r, GetLastError());
    wmf = SetMetaFileBitsEx(sizeof w, (BYTE *)w);
    SetLastError(0);
    r = DeleteEnhMetaFile((HENHMETAFILE)wmf);
    put("DeleteEnhMetaFile(WMF %d): %lu err %lu", wmf != 0, r, GetLastError());
    h2 = (HENHMETAFILE)CreateSolidBrush(RED);
    SetLastError(0);
    r = DeleteEnhMetaFile(h2);
    i = GetLastError();
    put("DeleteEnhMetaFile(brush): %lu err %lu type %lu", r, i, GetObjectType(h2));
    SetLastError(0);
    r = GetEnhMetaFileHeader(h2, 100, &hdr);
    put("header of a brush: %lu err %lu", r, GetLastError());
    SetLastError(0);
    r = GetEnhMetaFileBits(h2, 0, 0);
    put("bits of a brush: %lu err %lu", r, GetLastError());
    SetLastError(0);
    r = GetEnhMetaFileHeader(0, 100, &hdr);
    put("header of 0: %lu err %lu", r, GetLastError());
}

static void bytes_test(const char *what, DWORD size)
{
    HENHMETAFILE h;
    DWORD err, r = 0;
    SetLastError(0);
    h = SetEnhMetaFileBits(size, (BYTE *)emf);
    err = GetLastError();
    if (h)
        r = GetEnhMetaFileBits(h, 0, 0);
    put("set %s: %d err %lu size %lu", what, h != 0, err, r);
    if (h)
        DeleteEnhMetaFile(h);
}

static void fresh(void)
{
    begin(0, 0, 100, 100);
    square();
    finish();
}

static void set_tests(void)
{
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    fresh();
    bytes_test("whole", at * 4);
    bytes_test("16 bytes more", at * 4 + 16);
    bytes_test("4 bytes less", at * 4 - 4);
    bytes_test("the header only", 100);
    bytes_test("50 bytes", 50);
    bytes_test("none", 0);
    h->dSignature = 1;
    bytes_test("bad signature", at * 4);
    fresh();
    h->iType = 2;
    bytes_test("bad type", at * 4);
    fresh();
    h->nVersion = 0x20000;
    bytes_test("other version", at * 4);
    fresh();
    h->nRecords = 99;
    bytes_test("wrong record count", at * 4);
    fresh();
    h->nBytes += 2;
    bytes_test("odd nBytes", at * 4 + 2);
}

static void file_test(const char *what, const char *name, const void *data, DWORD size)
{
    HENHMETAFILE h;
    DWORD err, got, r = 0;
    if (data) {
        HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
        WriteFile(f, data, size, &got, 0);
        CloseHandle(f);
    }
    SetLastError(0);
    h = GetEnhMetaFileA(name);
    err = GetLastError();
    if (h)
        r = GetEnhMetaFileBits(h, 0, 0);
    put("file %s: %d err %lu size %lu", what, h != 0, err, r);
    if (h) {
        SetLastError(0);
        got = DeleteFileA(name);
        put("file %s: DeleteFile while open %lu err %lu", what, got, GetLastError());
        DeleteEnhMetaFile(h);
    }
    if (data && name)
        DeleteFileA(name);
}

static void file_tests(void)
{
    static char text[200];
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    HENHMETAFILE e;
    HANDLE f;
    fresh();
    file_test("good", "C:\\EMFPRB\\A.EMF", emf, at * 4);
    file_test("longer", "C:\\EMFPRB\\A.EMF", emf, at * 4 + 32);
    file_test("cut", "C:\\EMFPRB\\A.EMF", emf, at * 4 - 8);
    file_test("missing", "C:\\EMFPRB\\NONE.EMF", 0, 0);
    file_test("missing folder", "C:\\NOSUCH\\NONE.EMF", 0, 0);
    file_test("empty name", "", 0, 0);
    file_test("no name", 0, 0, 0);
    memset(text, 'x', sizeof text);
    file_test("text", "C:\\EMFPRB\\A.EMF", text, sizeof text);
    file_test("empty file", "C:\\EMFPRB\\A.EMF", text, 0);
    file_test("cut in half", "C:\\EMFPRB\\A.EMF", emf, at * 2);
    file_test("cut in the header", "C:\\EMFPRB\\A.EMF", emf, 60);
    h->dSignature = 1;
    file_test("bad signature", "C:\\EMFPRB\\A.EMF", emf, at * 4);
    fresh();
    h->iType = 2;
    file_test("bad type", "C:\\EMFPRB\\A.EMF", emf, at * 4);
    fresh();
    h->nVersion = 0x20000;
    file_test("other version", "C:\\EMFPRB\\A.EMF", emf, at * 4);
    fresh();
    h->nRecords = 99;
    file_test("wrong record count", "C:\\EMFPRB\\A.EMF", emf, at * 4);
    /* Whether the handle keeps the file or a copy of it. */
    fresh();
    f = CreateFileA("C:\\EMFPRB\\B.EMF", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, emf, at * 4, &records, 0);
    CloseHandle(f);
    e = GetEnhMetaFileA("C:\\EMFPRB\\B.EMF");
    f = CreateFileA("C:\\EMFPRB\\B.EMF", GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    put("file written while a handle has it: %d err %lu", f != INVALID_HANDLE_VALUE, GetLastError());
    if (f != INVALID_HANDLE_VALUE)
        CloseHandle(f);
    SetLastError(0);
    f = CreateFileA("C:\\EMFPRB\\B.EMF", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    put("file read while a handle has it: %d err %lu", f != INVALID_HANDLE_VALUE, GetLastError());
    if (f != INVALID_HANDLE_VALUE)
        CloseHandle(f);
    DeleteEnhMetaFile(e);
    SetLastError(0);
    put("deleted after DeleteEnhMetaFile: %d", DeleteFileA("C:\\EMFPRB\\B.EMF"));
}

static void mapping_tests(void)
{
    begin(0, 0, 100, 100); square();
    play("same size", 0, 0, 100, 100);
    play("twice", 0, 0, 200, 200);
    play("half", 0, 0, 50, 50);
    play("3:1 by 1:1 at 20,30", 20, 30, 320, 130);
    play("right to left", 100, 0, 0, 100);
    play("upside down", 0, 100, 100, 0);
    play("empty target", 10, 10, 10, 10);
    play("2.21x", 0, 0, 221, 221);
    play("1.5x", 0, 0, 150, 150);
    play("3x", 0, 0, 300, 300);
    play("4x", 0, 0, 400, 400);
    play("0.3x", 0, 0, 30, 30);
    play("1:3 by 1:1", 0, 0, 100, 300);
    play("right to left twice", 200, 0, 0, 200);
    begin(0, 0, 100, 100);
    RECTANGLE(10, 10, 41, 31);
    play("outline", 0, 0, 100, 100);
    play("outline twice", 0, 0, 200, 200);
    play("outline half", 0, 0, 50, 50);
    play("outline right to left", 100, 0, 0, 100);
    begin(0, 0, 100, 100);
    rec(27, 2, 1, 1); rec(54, 2, 51, 1); rec(54, 2, 51, 35);
    play("lines 1,1 51,1 51,35 half", 0, 0, 50, 50);
    play("lines 1,1 51,1 51,35 0.3x", 0, 0, 30, 30);
    play("lines 1,1 51,1 51,35 1.5x", 0, 0, 150, 150);
    begin(5, 10, 105, 110); square();
    play("frame at 5,10", 0, 0, 100, 100);
    play("frame at 5,10 twice", 0, 0, 200, 200);
    begin(0, 0, 0, 0); square();
    play("empty frame", 0, 0, 100, 100);
    begin(0, 0, 100, 100); square();
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 100, 100, 0);
    SetViewportExtEx(dc, 200, 200, 0);
    SetViewportOrgEx(dc, 7, 9, 0);
    play("DC scaled twice at 7,9", 0, 0, 100, 100);
    SetWindowOrgEx(dc, 0, 0, 0);
    SetViewportOrgEx(dc, 0, 0, 0);
    SetMapMode(dc, MM_TEXT);
    /* The metafile's own mapping. */
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 1000, 1000); rec(11, 2, 100, 100);
    NULLPEN; BLACKBRUSH; RECTANGLE(100, 100, 510, 510);
    play("anisotropic 10:1", 0, 0, 100, 100);
    play("anisotropic 10:1 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 100, 100); rec(11, 2, 100, 100);
    rec(10, 2, 5, 5); rec(12, 2, 20, 30);
    square();
    play("window org 5,5 viewport org 20,30", 0, 0, 100, 100);
    play("window org 5,5 viewport org 20,30 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(10, 2, 5, 5); rec(12, 2, 20, 30);
    square();
    play("orgs in MM_TEXT twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 100, 100); rec(11, 2, 100, 100);
    rec(31, 4, 2, 1, 1, 1); rec(32, 4, 1, 2, 2, 1);
    square();
    play("scaled viewport 2:1 and window 1:2 by 2:1", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(17, 1, 3); /* MM_HIMETRIC: 50 units a pixel of the reference */
    NULLPEN; BLACKBRUSH; RECTANGLE(500, -500, 2550, -2550);
    play("himetric", 0, 0, 100, 100);
    play("himetric twice", 0, 0, 200, 200);
    {
        /* How wide the reference device may be. */
        static const DWORD mm[] = {327, 328, 655, 656, 1024};
        DWORD i;
        for (i = 0; i < 5; i++) {
            char what[40];
            wide_mm = mm[i];
            begin(0, 0, 100, 100);
            rec(17, 1, 3);
            NULLPEN; BLACKBRUSH; RECTANGLE(500, -500, 2550, -2550);
            wsprintfA(what, "himetric, device %lu mm", mm[i]);
            play(what, 0, 0, 100, 100);
        }
        wide_mm = 320;
    }
    begin(0, 0, 100, 100);
    rec(17, 1, 2);
    NULLPEN; BLACKBRUSH; RECTANGLE(50, -50, 255, -255);
    play("lometric", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(17, 1, 7); rec(9, 2, 100, 100); rec(11, 2, 100, 50);
    square();
    play("isotropic 100,100 in 100,50", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, F2, 0, 0, F2, 0, 0); square();
    play("world scale 2", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, F1, 0, 0, F1, F10, F10); square();
    play("world move 10,10", 0, 0, 100, 100);
    play("world move 10,10 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(35, 6, F2, 0, 0, F2, 0, 0); rec(36, 7, F1, 0, 0, F1, F10, F10, 2); square();
    play("world scale 2, left multiply move 10", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, F2, 0, 0, F2, 0, 0); rec(36, 7, F1, 0, 0, F1, F10, F10, 3); square();
    play("world scale 2, right multiply move 10", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, F2, 0, 0, F2, 0, 0); rec(36, 7, F1, 0, 0, F1, F10, F10, 1); square();
    play("world scale 2, identity", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, F1, FH, 0, F1, 0, 0);
    NULLPEN; BLACKBRUSH;
    rec(86, 9, 0, 0, 0, 0, 4, 20 << 16 | 10, 20 << 16 | 60, 40 << 16 | 60, 40 << 16 | 10);
    play("world shear half, polygon", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, 0, F1, FM1, 0, F100, 0);
    NULLPEN; BLACKBRUSH; RECTANGLE(10, 20, 61, 41);
    play("world quarter turn, rectangle", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(35, 6, 0, F1, FM1, 0, F100, 0);
    NULLPEN; BLACKBRUSH;
    rec(86, 9, 0, 0, 0, 0, 4, 20 << 16 | 10, 20 << 16 | 60, 40 << 16 | 60, 40 << 16 | 10);
    play("world quarter turn, polygon", 0, 0, 100, 100);
}

static void state_tests(void)
{
    HBRUSH red = CreateSolidBrush(RED), old;
    HRGN rgn;
    RECT rc = {0, 0, 100, 100};
    HENHMETAFILE h;
    int r;

    /* What the metafile starts with: the program's or the defaults. */
    begin(0, 0, 100, 100);
    RECTANGLE(10, 10, 51, 51);
    old = SelectObject(dc, red);
    play("program's red brush selected", 0, 0, 100, 100);
    SelectObject(dc, old);
    begin(0, 0, 100, 100);
    BLACKBRUSH; NULLPEN;
    /* A star whose middle a winding fill fills. */
    rec(86, 10, 0, 0, 0, 0, 5, 10 << 16 | 50, 90 << 16 | 75, 40 << 16 | 10, 40 << 16 | 90,
        90 << 16 | 25);
    SetPolyFillMode(dc, WINDING);
    play("star, program's winding", 0, 0, 100, 100);
    SetPolyFillMode(dc, ALTERNATE);
    play("star, program's alternate", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    square();
    SetROP2(dc, R2_WHITE);
    play("program's R2_WHITE", 0, 0, 100, 100);
    SetROP2(dc, R2_COPYPEN);
    begin(0, 0, 100, 100);
    rec(54, 2, 50, 50);
    MoveToEx(dc, 5, 20, 0);
    play("LineTo from the program's position 5,20", 0, 0, 100, 100);
    MoveToEx(dc, 0, 0, 0);

    /* What it leaves. */
    state("before");
    begin(0, 0, 100, 100);
    BRUSH(1, GREEN); SELECT(1); PEN(2, 0, 3, BLUE); SELECT(2); SELECT(0x8000000A);
    rec(24, 1, RED); rec(25, 1, BLUE); rec(18, 1, 1); rec(20, 1, 7); rec(19, 1, 2);
    rec(21, 1, 3); rec(22, 1, 6); rec(17, 1, 8); rec(9, 2, 50, 50); rec(11, 2, 100, 100);
    rec(10, 2, 1, 2); rec(12, 2, 3, 4); rec(27, 2, 33, 44); rec(33, 0); rec(33, 0);
    rec(30, 4, 0, 0, 20, 20);
    play("leaves everything changed", 0, 0, 100, 100);
    state("after");
    begin(0, 0, 100, 100);
    rec(34, 1, -1); rec(34, 1, -1); square();
    SaveDC(dc);
    SetTextColor(dc, GREEN);
    play("restores more than it saved", 0, 0, 100, 100);
    put("after it: level %d text %06lX", SaveDC(dc) - 1, GetTextColor(dc));
    RestoreDC(dc, 1);
    SetTextColor(dc, 0);

    /* Clipping. */
    rgn = CreateRectRgn(0, 0, 30, 200);
    SelectClipRgn(dc, rgn);
    begin(0, 0, 100, 100); square();
    play("program's clip 0,0-30,200", 0, 0, 100, 100);
    begin(0, 0, 100, 100); rec(75, 2, 0, 5); square();
    play("clip set to none in the program's clip", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(75, 14, 48, 5, 32, 1, 1, 16, 0, 20, 100, 40, 0, 20, 100, 40);
    square();
    play("clip 0,20-100,40 in the program's clip", 0, 0, 100, 100);
    SelectClipRgn(dc, 0);
    play("clip 0,20-100,40", 0, 0, 100, 100);
    play("clip 0,20-100,40 twice", 0, 0, 200, 200);
    play("clip 0,20-100,40 at 50,60", 50, 60, 150, 160);
    begin(0, 0, 100, 100);
    rec(75, 14, 48, 5, 32, 1, 1, 16, 0, 20, 100, 40, 0, 20, 100, 40);
    rec(75, 14, 48, 1, 32, 1, 1, 16, 15, 0, 30, 90, 15, 0, 30, 90);
    square();
    play("clip 0,20-100,40 and 15,0-30,90", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(30, 4, 0, 20, 100, 40); square();
    play("intersect 0,20-100,40 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(29, 4, 0, 20, 100, 40); square();
    play("exclude 0,20-100,40 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(30, 4, 0, 20, 100, 40); rec(26, 2, 5, 5); square();
    play("intersect 0,20-100,40, offset 5,5 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(30, 4, 0, 20, 100, 40); rec(28, 0); rec(75, 2, 0, 5); square();
    play("meta region 0,20-100,40, clip none", 0, 0, 100, 100);
    state("after clips");

    /* The rectangle left out. */
    begin(0, 0, 100, 100); square();
    h = made();
    clear();
    SetLastError(0);
    r = PlayEnhMetaFile(dc, h, 0);
    drawn("no rectangle", r, GetLastError());
    BeginPath(dc);
    SetLastError(0);
    r = PlayEnhMetaFile(dc, h, 0);
    put("no rectangle in a path: %d err %lu", r, GetLastError());
    EndPath(dc);
    put("its path's points: %d", GetPath(dc, 0, 0, 0));
    AbortPath(dc);
    BeginPath(dc);
    SetLastError(0);
    r = PlayEnhMetaFile(dc, h, &rc);
    drawn("rectangle, in a path", r, GetLastError());
    EndPath(dc);
    put("its path's points: %d", GetPath(dc, 0, 0, 0));
    AbortPath(dc);
    SetLastError(0);
    r = PlayEnhMetaFile(0, h, &rc);
    put("no DC: %d err %lu", r, GetLastError());
    SetLastError(0);
    r = PlayEnhMetaFile(dc, 0, &rc);
    put("no metafile: %d err %lu", r, GetLastError());
    SetLastError(0);
    r = PlayEnhMetaFile(dc, (HENHMETAFILE)red, &rc);
    put("a brush for a metafile: %d err %lu", r, GetLastError());
    DeleteEnhMetaFile(h);
    DeleteObject(red);
    DeleteObject(rgn);
}

static void path_tests(void)
{
    begin(0, 0, 100, 100);
    BRUSH(1, RED); SELECT(1);
    rec(59, 0);
    rec(27, 2, 10, 10); rec(54, 2, 60, 10); rec(54, 2, 60, 60); rec(54, 2, 10, 60); rec(61, 0);
    rec(27, 2, 20, 20); rec(54, 2, 40, 20); rec(54, 2, 40, 40); rec(54, 2, 20, 40); rec(61, 0);
    rec(60, 0); rec(62, 4, 10, 10, 60, 60);
    play("filled path, a hole", 0, 0, 100, 100);
    play("filled path, a hole, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(19, 1, 2); BRUSH(1, RED); SELECT(1);
    rec(59, 0);
    rec(27, 2, 10, 10); rec(54, 2, 60, 10); rec(54, 2, 60, 60); rec(54, 2, 10, 60); rec(61, 0);
    rec(27, 2, 20, 20); rec(54, 2, 40, 20); rec(54, 2, 40, 40); rec(54, 2, 20, 40); rec(61, 0);
    rec(60, 0); rec(62, 4, 10, 10, 60, 60);
    play("the same winding", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BRUSH(1, RED); SELECT(1);
    rec(59, 0); rec(27, 2, 10, 50);
    rec(88, 8, 10, 10, 90, 90, 3, 10 << 16 | 10, 10 << 16 | 90, 50 << 16 | 90);
    rec(61, 0); rec(60, 0); rec(63, 4, 10, 10, 90, 90);
    play("curve stroked and filled", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    PEN(1, 0, 4, BLUE); SELECT(1);
    rec(59, 0); rec(27, 2, 10, 50); rec(54, 2, 90, 50); rec(60, 0); rec(64, 4, 10, 50, 90, 50);
    play("stroked path, pen 4", 0, 0, 100, 100);
    play("stroked path, pen 4, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(59, 0);
    rec(86, 9, 20, 20, 41, 41, 4, 20 << 16 | 20, 20 << 16 | 41, 41 << 16 | 41, 41 << 16 | 20);
    rec(60, 0); rec(67, 1, 5); square();
    play("polygon path as the clip", 0, 0, 100, 100);
    play("polygon path as the clip, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(59, 0); RECTANGLE(20, 20, 41, 41); rec(60, 0); rec(62, 4, 0, 0, 0, 0);
    play("rectangle in a path", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(59, 0); rec(42, 4, 20, 20, 41, 41); rec(60, 0); rec(62, 4, 0, 0, 0, 0);
    play("ellipse in a path", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    NULLPEN; BLACKBRUSH; rec(59, 0); RECTANGLE(20, 20, 41, 41); rec(68, 0);
    RECTANGLE(50, 50, 61, 61);
    play("aborted path", 0, 0, 100, 100);
}

static void shape_tests(void)
{
    begin(0, 0, 100, 100);
    rec(54, 2, 50, 30);
    play("LineTo, default pen", 0, 0, 100, 100);
    play("LineTo, default pen, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    PEN(1, 0, 3, BLUE); SELECT(1); rec(27, 2, 20, 40); rec(54, 2, 70, 40);
    play("pen 3", 0, 0, 100, 100);
    play("pen 3 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    /* EXTCREATEPEN: geometric, solid, flat caps, 5 wide. */
    rec(95, 11, 1, 0, 0, 0, 0, 0x00010200, 5, 0, RED, 0, 0);
    SELECT(1); rec(27, 2, 20, 40); rec(54, 2, 70, 40);
    play("extended pen 5 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    NULLPEN; BLACKBRUSH; rec(42, 4, 10, 20, 60, 50);
    play("ellipse twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    NULLPEN; BLACKBRUSH; rec(44, 6, 10, 20, 60, 50, 10, 10);
    play("round rectangle twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(45, 8, 10, 10, 60, 60, 60, 35, 35, 10);
    play("arc", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(57, 1, 2); rec(45, 8, 10, 10, 60, 60, 60, 35, 35, 10);
    play("arc clockwise", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(27, 2, 5, 5); rec(55, 8, 10, 10, 60, 60, 60, 35, 35, 10); rec(54, 2, 90, 90);
    play("ArcTo and LineTo", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH; rec(47, 8, 10, 10, 60, 60, 60, 35, 35, 10);
    play("pie", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH; rec(46, 8, 10, 10, 60, 60, 60, 35, 35, 10);
    play("chord", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(41, 5, 50, 50, 20, 0, F100);
    play("AngleArc 100 degrees", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(3, 11, 0, 0, 0, 0, 3, 10, 10, 60, 10, 10, 60);
    play("Polygon", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(3, 13, 10, 10, 60, 60, 4, 10, 10, 60, 10, 60, 60, 10, 60);
    play("Polygon with bounds", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(86, 8, 0, 0, 0, 0, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10);
    play("Polygon16", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(2, 13, 10, 20, 90, 50, 4, 10, 50, 10, 10, 90, 10, 90, 50);
    play("PolyBezier", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(8, 15, 10, 10, 60, 60, 1, 4, 4, 10, 10, 60, 10, 60, 60, 10, 60);
    play("PolyPolygon", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(4, 11, 0, 0, 0, 0, 3, 10, 10, 60, 10, 10, 60);
    play("Polyline", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(87, 8, 0, 0, 0, 0, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10);
    play("Polyline16", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(27, 2, 80, 80); rec(89, 8, 0, 0, 0, 0, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10);
    rec(54, 2, 90, 90);
    play("PolylineTo16 and LineTo", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(27, 2, 80, 80); rec(6, 9, 0, 0, 0, 0, 2, 10, 10, 60, 10);
    play("PolylineTo", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(85, 9, 0, 0, 0, 0, 4, 50 << 16 | 10, 10 << 16 | 10, 10 << 16 | 90, 50 << 16 | 90);
    play("PolyBezier16", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 14, 0, 0, 0, 0, 2, 6, 3, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10,
        70 << 16 | 70, 70 << 16 | 90, 90 << 16 | 70);
    play("PolyPolygon16", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    NULLPEN; BRUSH(1, RED); SELECT(1);
    rec(91, 14, 10, 10, 90, 90, 2, 6, 3, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10,
        70 << 16 | 70, 70 << 16 | 90, 90 << 16 | 70);
    play("PolyPolygon16 in red without a pen", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(90, 14, 0, 0, 0, 0, 2, 6, 3, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10,
        70 << 16 | 70, 70 << 16 | 90, 90 << 16 | 70);
    play("PolyPolyline16", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(15, 3, 30, 30, RED); rec(15, 3, 40, 40, BLUE);
    play("SetPixelV twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    NULLPEN; SELECT(0x80000000); RECTANGLE(0, 0, 101, 101); SELECT(0x80000007);
    SELECT(0x80000005); RECTANGLE(20, 20, 61, 61); BRUSH(1, RED); SELECT(1);
    rec(53, 4, 30, 30, 0, 0);
    play("ExtFloodFill twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    BRUSH(1, RED);
    rec(71, 18, 10, 10, 30, 30, 48, 1, 32, 1, 1, 16, 10, 10, 30, 30, 10, 10, 30, 30);
    play("FillRgn 10,10-30,30 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(74, 17, 10, 10, 30, 30, 48, 32, 1, 1, 16, 10, 10, 30, 30, 10, 10, 30, 30);
    play("PaintRgn 10,10-30,30 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    BRUSH(1, RED);
    rec(72, 20, 10, 10, 30, 30, 48, 1, 2, 3, 32, 1, 1, 16, 10, 10, 30, 30, 10, 10, 30, 30);
    play("FrameRgn 10,10-30,30 by 2,3 twice", 0, 0, 200, 200);
    play("FrameRgn 10,10-30,30 by 2,3", 0, 0, 100, 100);
    play("FrameRgn 10,10-30,30 by 2,3, 4x", 0, 0, 400, 400);
    begin(0, 0, 100, 100);
    rec(73, 17, 10, 10, 30, 30, 48, 32, 1, 1, 16, 10, 10, 30, 30, 10, 10, 30, 30);
    play("InvertRgn 10,10-30,30 twice", 0, 0, 200, 200);
    {
        /* The extended pen without a metafile. */
        LOGBRUSH lb = {BS_SOLID, RED, 0};
        int k;
        HPEN p = ExtCreatePen(PS_GEOMETRIC | PS_ENDCAP_FLAT, 5, &lb, 0, 0), old;
        clear();
        old = SelectObject(dc, p);
        MoveToEx(dc, 20, 40, 0);
        SetLastError(0);
        k = LineTo(dc, 70, 40);
        drawn("extended pen 5 of the API", k, GetLastError());
        SelectObject(dc, old);
        MoveToEx(dc, 0, 0, 0);
        put("its type %lu", GetObjectType(p));
        DeleteObject(p);
    }
    begin(0, 0, 100, 100);
    rec(95, 12, 1, 0, 0, 0, 0, 0x00010200, 5, 0, RED, 0, 0, 0);
    SELECT(1); rec(27, 2, 20, 40); rec(54, 2, 70, 40);
    play("extended pen 5, one entry", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(95, 12, 1, 0, 0, 0, 0, 0x00010200, 5, 0, RED, 0, 0, 0);
    SELECT(1); rec(59, 0); rec(27, 2, 20, 40); rec(54, 2, 70, 40); rec(60, 0);
    rec(64, 4, 20, 40, 70, 40);
    play("extended pen 5, a path", 0, 0, 100, 100);
}

/* A 4 by 2 DIB of 24 bits: the top row red, the bottom one blue. */
#define DIB_HEADER 40, 4, 2, 24 << 16 | 1, 0, 24, 0, 0, 0, 0
static const DWORD dib_bits[6] = {
    0xFF0000FF, 0x00FF0000, 0x000000FF, /* bottom: blue, as B G R */
    0x00FF0000, 0xFF0000FF, 0x0000FF00, /* top: red */
};
#define BITS dib_bits[0], dib_bits[1], dib_bits[2], dib_bits[3], dib_bits[4], dib_bits[5]

/* CREATEDIBPATTERNBRUSHPT of an 8 by 8 DIB of 1 bit: red and green. */
static void brush8(void)
{
    rec(94, 6 + 10 + 2 + 8, 1, 0, 32, 48, 80, 32, 40, 8, 8, 1 << 16 | 1, 0, 32, 0, 0, 2, 0,
        0x00FF0000, 0x0000FF00, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA);
}

static void bitmap_tests(void)
{
    begin(0, 0, 100, 100);
    SELECT(0x80000003);
    /* STRETCHBLT without a source, as the game's pages start. */
    rec(77, 25, 0, 0, 50, 50, 10, 10, 41, 41, PATCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0);
    play("StretchBlt PATCOPY", 0, 0, 100, 100);
    play("StretchBlt PATCOPY twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    SELECT(0x80000003);
    rec(76, 23, 0, 0, 50, 50, 10, 10, 41, 41, PATCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 0, 0, 0,
        0);
    play("BitBlt PATCOPY twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(81, 34, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 80, 40, 120, 24, 0, SRCCOPY, 40, 60,
        DIB_HEADER, BITS);
    play("StretchDIBits", 0, 0, 100, 100);
    play("StretchDIBits twice", 0, 0, 200, 200);
    play("StretchDIBits upside down", 0, 100, 100, 0);
    begin(0, 0, 100, 100);
    rec(80, 33, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 76, 40, 116, 24, 0, 0, 2, DIB_HEADER, BITS);
    play("SetDIBitsToDevice", 0, 0, 100, 100);
    play("SetDIBitsToDevice twice", 0, 0, 200, 200);
    /* The last error after a DIB at scales that aren't whole, as
     * Skipper & Skito's pictures are played (review of #4241). */
    play("SetDIBitsToDevice 1.04", 0, 0, 104, 104);
    play("SetDIBitsToDevice 1.5", 0, 0, 150, 150);
    begin(0, 0, 100, 100);
    rec(81, 34, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 80, 40, 120, 24, 0, SRCCOPY, 4, 2,
        DIB_HEADER, BITS);
    play("StretchDIBits to its size", 0, 0, 100, 100);
    play("StretchDIBits to its size, 1.04", 0, 0, 104, 104);
    play("StretchDIBits to its size, 1.5", 0, 0, 150, 150);
    play("StretchDIBits to its size, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(81, 34, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 80, 40, 120, 24, 0, SRCCOPY, 5, 3,
        DIB_HEADER, BITS);
    play("StretchDIBits 4 by 2 to 5 by 3", 0, 0, 100, 100);
    /* Skipper & Skito's pictures set the anisotropic mapping and a
     * palette first, are 556 by 786, and are played into a bottom-up
     * section; Windows 98 leaves no error there (review of #4241). */
    stretch_variant("StretchDIBits to its size, 1.04, mapping", 81, 1, 0, 100, 60, TOP_DOWN,
                    104);
    stretch_variant("StretchDIBits to its size, 1.04, palette", 81, 0, 1, 100, 60, TOP_DOWN,
                    104);
    stretch_variant("StretchDIBits to its size, 1.04, 100 by 60", 81, 0, 0, 100, 60, TOP_DOWN,
                    104);
    stretch_variant("StretchDIBits to its size, 1.04, bottom-up", 81, 0, 0, 100, 60, BOTTOM_UP,
                    104);
    stretch_variant("StretchDIBits to its size, 1.04, all", 81, 1, 1, 100, 60, BOTTOM_UP, 104);
    stretch_variant("StretchDIBits to its size, 1.00, all", 81, 1, 1, 100, 60, BOTTOM_UP, 100);
    stretch_variant("StretchDIBits to its size, 1.04, bitmap", 81, 0, 0, 100, 60, DDB, 104);
    stretch_variant("StretchDIBits to its size, 1.04, screen", 81, 0, 0, 100, 60, SCREEN, 104);
    stretch_variant("SetDIBitsToDevice 1.04, top-down", 80, 0, 0, 100, 60, TOP_DOWN, 104);
    stretch_variant("SetDIBitsToDevice 1.04, bottom-up", 80, 0, 0, 100, 60, BOTTOM_UP, 104);
    stretch_variant("SetDIBitsToDevice 1.04, bitmap", 80, 0, 0, 100, 60, DDB, 104);
    stretch_variant("StretchBlt of a DIB 1.04, top-down", 77, 0, 0, 100, 60, TOP_DOWN, 104);
    stretch_variant("StretchBlt of a DIB 1.04, bottom-up", 77, 0, 0, 100, 60, BOTTOM_UP, 104);
    stretch_variant("StretchBlt of a DIB 1.04, bitmap", 77, 0, 0, 100, 60, DDB, 104);
    stretch_variant("StretchDIBits to its size, 2, bottom-up", 81, 0, 0, 100, 60, BOTTOM_UP,
                    200);
    begin(0, 0, 100, 100);
    rec(77, 41, 0, 0, 50, 50, 10, 20, 40, 60, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 108, 40,
        148, 24, 4, 2, DIB_HEADER, BITS);
    play("StretchBlt of a DIB", 0, 0, 100, 100);
    play("StretchBlt of a DIB twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    rec(76, 39, 0, 0, 50, 50, 10, 20, 4, 2, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 100, 40,
        140, 24, DIB_HEADER, BITS);
    play("BitBlt of a DIB twice", 0, 0, 200, 200);
    play("SetDIBitsToDevice half", 0, 0, 50, 50);
    begin(0, 0, 100, 100);
    rec(81, 34, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 80, 40, 120, 24, 0, SRCCOPY, 40, 60,
        DIB_HEADER, BITS);
    play("StretchDIBits right to left", 100, 0, 0, 100);
    begin(0, 0, 100, 100);
    rec(77, 41, 0, 0, 50, 50, 10, 20, 40, 60, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 108, 40,
        148, 24, 4, 2, DIB_HEADER, BITS);
    play("StretchBlt of a DIB upside down", 0, 100, 100, 0);
    play("StretchBlt of a DIB right to left", 100, 0, 0, 100);
    begin(0, 0, 100, 100);
    SELECT(0x80000003);
    rec(77, 25, 0, 0, 50, 50, 10, 10, 41, 41, PATCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0);
    play("StretchBlt PATCOPY upside down", 0, 100, 100, 0);
    {
        /* StretchDIBits itself with a height below 0. */
        static const DWORD head[10] = {DIB_HEADER};
        int k;
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, 80, 40, -60, 0, 0, 4, 2, dib_bits, (const BITMAPINFO *)head,
                          0, SRCCOPY);
        drawn("StretchDIBits of the API, height -60", k, GetLastError());
    }
    begin(0, 0, 100, 100);
    NULLPEN;
    brush8(); SELECT(1); RECTANGLE(10, 10, 51, 51);
    play("DIB pattern brush 8x8", 0, 0, 100, 100);
    play("DIB pattern brush 8x8 twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    NULLPEN;
    rec(94, 6 + 16, 1, 0, 32, 40, 72, 24, DIB_HEADER, BITS);
    SELECT(1); RECTANGLE(10, 10, 51, 51);
    play("DIB pattern brush", 0, 0, 100, 100);
    play("DIB pattern brush twice", 0, 0, 200, 200);
}

static void font_rec(LONG height, LONG escapement)
{
    /* EMREXTCREATEFONTINDIRECTW: ihFont and an EXTLOGFONTW, 332 bytes. */
    static const char face[] = "Arial";
    DWORD start = at, i;
    emf[at] = 82;
    emf[at + 1] = 332;
    emf[at + 2] = 1;
    emf[at + 3] = height;
    emf[at + 5] = emf[at + 6] = escapement;
    emf[at + 7] = 400;
    for (i = 0; i < 5; i++)
        ((WORD *)(emf + at + 10))[i] = face[i];
    at = start + 83;
    records++;
}

static void text_rec(LONG x, LONG y, DWORD options, DWORD mode, DWORD scale, DWORD dx)
{
    /* EMREXTTEXTOUTW of "HHHH". */
    if (dx)
        rec(84, 23, 0, 0, 99, 99, mode, scale, scale, x, y, 4, 76, options, 10, 10, 90, 60, 84,
            'H' << 16 | 'H', 'H' << 16 | 'H', dx, dx, dx, dx);
    else
        rec(84, 19, 0, 0, 99, 99, mode, scale, scale, x, y, 4, 76, options, 10, 10, 90, 60, 0,
            'H' << 16 | 'H', 'H' << 16 | 'H');
}

static void text_tests(void)
{
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); text_rec(10, 10, 0, 1, F1, 18);
    play("text 20 high, dx 18, mode 1, scale 1", 0, 0, 100, 100);
    play("text 20 high, dx 18, mode 1, scale 1, twice", 0, 0, 200, 200);
    play("text 20 high, dx 18, mode 1, scale 1, 2 by 1", 0, 0, 200, 100);
    play("text 20 high, dx 18, upside down", 0, 100, 100, 0);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); text_rec(10, 10, 0, 1, FH, 18);
    play("text 20 high, dx 18, mode 1, scale half", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); text_rec(10, 10, 0, 2, F1, 18);
    play("text 20 high, dx 18, mode 2", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); text_rec(10, 10, 0, 1, F1, 0);
    play("text without dx twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); rec(25, 1, RED); text_rec(10, 10, 6, 1, F1, 18);
    play("text opaque and clipped in 10,10-90,60, twice", 0, 0, 200, 200);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); rec(22, 1, 1); rec(27, 2, 10, 40);
    text_rec(0, 0, 0, 1, F1, 18); text_rec(0, 0, 0, 1, F1, 18);
    play("text at the position, which moves", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1);
    rec(83, 22, 0, 0, 99, 99, 1, F1, F1, 10, 10, 4, 76, 0, 0, 0, 0, 0, 80, 0x48484848, 18, 18, 18,
        18);
    play("ExtTextOutA record", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 900); SELECT(1); text_rec(10, 90, 0, 1, F1, 18);
    play("text turned 90 degrees", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); text_rec(10, 10, 0, 1, F1, 18);
    play("text 1 by 2", 0, 0, 100, 200);
}

/* A record of `words` zeros, then the square: whether it counts as a
 * failure. */
static void lone(DWORD type, DWORD words)
{
    char what[40];
    begin(0, 0, 100, 100);
    emf[at] = type;
    emf[at + 1] = 8 + 4 * words;
    at += 2 + words;
    records++;
    square();
    wsprintfA(what, "record %lu of %lu zeros", type, words);
    play(what, 0, 0, 100, 100);
}

/* What Windows itself records for `what`, word by word, and how it plays
 * that. */
static void recorded(const char *what, HDC meta)
{
    HENHMETAFILE h = CloseEnhMetaFile(meta);
    RECT rc = {0, 0, 100, 100};
    DWORD n, o, k;
    int r;
    n = GetEnhMetaFileBits(h, sizeof emf, (BYTE *)emf);
    for (o = emf[1] / 4; o < n / 4; o += emf[o + 1] / 4) {
        char line[400];
        int len = wsprintfA(line, "%s: record %lu:", what, emf[o]);
        for (k = 2; k < emf[o + 1] / 4 && k < 30; k++)
            len += wsprintfA(line + len, " %lX", emf[o + k]);
        put("%s", line);
        if (emf[o] == 14)
            break;
    }
    /* A hundred pixels of the reference device in the frame. */
    ((ENHMETAHEADER *)emf)->rclFrame.left = ((ENHMETAHEADER *)emf)->rclFrame.top = 0;
    ((ENHMETAHEADER *)emf)->rclFrame.right = 5000;
    ((ENHMETAHEADER *)emf)->rclFrame.bottom = 5000;
    ((ENHMETAHEADER *)emf)->szlDevice.cx = 640;
    ((ENHMETAHEADER *)emf)->szlDevice.cy = 400;
    ((ENHMETAHEADER *)emf)->szlMillimeters.cx = 320;
    ((ENHMETAHEADER *)emf)->szlMillimeters.cy = 200;
    DeleteEnhMetaFile(h);
    h = SetEnhMetaFileBits(n, (BYTE *)emf);
    clear();
    SetLastError(0);
    r = PlayEnhMetaFile(dc, h, &rc);
    drawn(what, r, GetLastError());
    DeleteEnhMetaFile(h);
}

static HDC meta(void)
{
    HDC m = CreateEnhMetaFileA(0, 0, 0, 0);
    SelectObject(m, GetStockObject(BLACK_BRUSH));
    return m;
}

/* Whether `s` has `part` in it (no C library here). */
static int has(const char *s, const char *part)
{
    int i;
    for (; *s; s++) {
        for (i = 0; part[i] && s[i] == part[i]; i++)
            ;
        if (!part[i])
            return 1;
    }
    return 0;
}

static void recorded_tests(void)
{
    static const POINT p[] = {{10, 10}, {60, 10}, {10, 60}, {70, 70}, {70, 90}, {90, 70}};
    static const INT counts[] = {3, 3};
    static const POINT far_[] = {{10, 10}, {40000, 10}, {10, 60}};
    static const BYTE mono[] = {0x55, 0, 0xAA, 0, 0x55, 0, 0xAA, 0, 0x55, 0, 0xAA, 0, 0x55, 0, 0xAA, 0};
    LOGBRUSH lb = {BS_SOLID, RED, 0};
    HGDIOBJ o;
    HRGN rgn;
    HDC m = meta();
    Polygon(m, p, 3);
    recorded("recorded Polygon", m);
    m = meta();
    Polygon(m, far_, 3);
    recorded("recorded Polygon to 40000", m);
    m = meta();
    PolyPolygon(m, p, counts, 2);
    recorded("recorded PolyPolygon", m);
    m = meta();
    Rectangle(m, 10, 10, 51, 51);
    Ellipse(m, 60, 10, 91, 41);
    recorded("recorded Rectangle and Ellipse", m);
    m = meta();
    o = ExtCreatePen(PS_GEOMETRIC | PS_ENDCAP_FLAT, 5, &lb, 0, 0);
    SelectObject(m, o);
    MoveToEx(m, 20, 40, 0);
    LineTo(m, 70, 40);
    recorded("recorded geometric pen", m);
    DeleteObject(o);
    m = meta();
    o = ExtCreatePen(PS_COSMETIC, 1, &lb, 0, 0);
    SelectObject(m, o);
    MoveToEx(m, 20, 40, 0);
    LineTo(m, 70, 40);
    recorded("recorded cosmetic pen", m);
    DeleteObject(o);
    m = meta();
    rgn = CreateRectRgn(10, 10, 30, 30);
    FrameRgn(m, rgn, GetStockObject(BLACK_BRUSH), 2, 3);
    recorded("recorded FrameRgn", m);
    DeleteObject(rgn);
    m = meta();
    {
        HBITMAP b = CreateBitmap(8, 8, 1, 1, mono);
        o = CreatePatternBrush(b);
        SelectObject(m, o);
        SetTextColor(m, RED);
        SetBkColor(m, GREEN);
        PatBlt(m, 10, 10, 41, 41, PATCOPY);
        recorded("recorded mono pattern brush", m);
        DeleteObject(o);
        DeleteObject(b);
    }
    m = meta();
    SetArcDirection(m, AD_CLOCKWISE);
    Arc(m, 10, 10, 61, 61, 60, 35, 35, 10);
    recorded("recorded Arc clockwise", m);
    m = meta();
    {
        POLYTEXTA t = {10, 10, 4, "HHHH", 0, {0, 0, 0, 0}, 0};
        PolyTextOutA(m, &t, 1);
        recorded("recorded PolyTextOutA", m);
    }
}

static void odd_tests(void)
{
    static const BYTE types[][2] = {
        {13, 2}, {16, 1}, {23, 6}, {28, 0}, {52, 0}, {57, 1}, {58, 1}, {65, 0}, {66, 0},
        {68, 0}, {98, 1}, {99, 1}, {100, 1}, {115, 1}, {120, 1}, {121, 1}, {122, 1}, {123, 1},
    };
    static const WORD pal[] = {0x300, 2, 0xFF, 0, 0, 0xFF};
    DWORD i;
    for (i = 0; i < sizeof types / 2; i++)
        lone(types[i][0], types[i][1]);
    begin(0, 0, 100, 100);
    rec(49, 4, 1, ((DWORD *)pal)[0], ((DWORD *)pal)[1], ((DWORD *)pal)[2]);
    rec(48, 1, 1); rec(52, 0); BRUSH(2, 0x01000001); NULLPEN; SELECT(2);
    RECTANGLE(10, 10, 51, 51);
    play("palette and its entry 1", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    /* SMALLTEXTOUT: x, y, 4 characters, 8-bit and no rectangle. */
    font_rec(-20, 0); SELECT(1);
    rec(108, 8, 10, 10, 4, 0x300, 1, F1, F1, 0x48484848);
    play("small text", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    /* GRADIENTFILL: bounds, 2 vertices, 1 rectangle, across. */
    rec(118, 17, 10, 10, 50, 50, 2, 1, 0, 10, 10, 0x0000FF00, 0, 50, 50, 0, 0x0000FF00, 0, 1);
    play("gradient", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    SELECT(3); square();
    play("selects what wasn't made", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(40, 1, 3); square();
    play("deletes what wasn't made", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(119, 2, 1, 2); square();
    play("record 119", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(200, 2, 1, 2); square();
    play("record 200", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(70, 2, 4, 0x41424344); square();
    play("comment", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(62, 4, 0, 0, 0, 0); square();
    play("FillPath without a path", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(34, 1, -1); square();
    play("RestoreDC without a save", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    handles = 2; BRUSH(1, RED); BRUSH(2, GREEN); SELECT(1); RECTANGLE(10, 10, 51, 51);
    play("an object past nHandles", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BRUSH(1, RED); SELECT(1); rec(40, 1, 1); RECTANGLE(10, 10, 51, 51);
    play("deletes the selected brush", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BRUSH(1, RED); BRUSH(1, GREEN); SELECT(1); RECTANGLE(10, 10, 51, 51);
    play("an index made twice", 0, 0, 100, 100);
}

/* EMREXTTEXTOUTW of `n` (even) letters I at 10,10, each `dx` apart. */
static void spaced_rec(DWORD n, DWORD dx)
{
    DWORD i, start = at, *dxs;
    WORD *text;
    memset(emf + at, 0, 76 + 6 * n);
    emf[at] = 84;
    emf[at + 1] = 76 + 6 * n;
    emf[at + 4] = emf[at + 5] = 99;
    emf[at + 6] = 1;
    emf[at + 7] = emf[at + 8] = F1;
    emf[at + 9] = emf[at + 10] = 10;
    emf[at + 11] = n;
    emf[at + 12] = 76;
    emf[at + 18] = 76 + 2 * n;
    text = (WORD *)(emf + at + 19);
    dxs = emf + at + 19 + n / 2;
    for (i = 0; i < n; i++) {
        text[i] = 'I';
        dxs[i] = dx;
    }
    at = start + (76 + 6 * n) / 4;
    records++;
}

/* What the game's worksheets and pages showed: SETBKMODE 0, and the
 * places of text with advances (dx) at a scale that isn't whole. */
/* A w by ht 24-bit DIB drawn to its own size by a STRETCHDIBITS (81),
 * SETDIBITSTODEVICE (80) or STRETCHBLT (77) record, played into a square
 * of side pixels (100 is its size) on the given target, with the mapping
 * and palette records Skipper & Skito's pictures have. */
static void stretch_variant(const char *what, DWORD kind, int mapping, int palette, LONG w,
                            LONG ht, int where, LONG side)
{
    DWORD stride = (w * 3 + 3) & ~3, words = stride * ht / 4, i, *start;
    HENHMETAFILE h;
    HDC target = dc, other = 0;
    HWND window = 0;
    HBITMAP made_bitmap = 0, old = 0;
    BITMAPINFO bi;
    void *b;
    RECT rc;
    int ret;
    DWORD err;
    begin(0, 0, 100, 100);
    if (mapping == 2) {
        /* Upside down: y runs up from the bottom. */
        rec(17, 1, 8);
        rec(10, 2, 0, ht);
        rec(9, 2, w, -ht);
        rec(11, 2, w, ht);
    } else if (mapping) {
        rec(17, 1, 8);
        rec(10, 2, 0, 0);
        rec(9, 2, w, ht);
        rec(11, 2, w, ht);
    }
    if (palette) {
        rec(49, 3, 1, 0x300 | 1 << 16, 0x000000);
        rec(48, 1, 1);
        rec(52, 0);
    }
    start = emf + at;
    if (kind == 81)
        rec(81, 23, 0, 0, w - 1, ht - 1, 0, 0, 0, 0, w, ht, 80, 40, 120, stride * ht, 0,
            SRCCOPY, w, ht, 40, w, ht, 24 << 16 | 1, 0);
    else if (kind == 80)
        rec(80, 22, 0, 0, w - 1, ht - 1, 0, 0, 0, 0, w, ht, 76, 40, 116, stride * ht, 0, 0, ht,
            40, w, ht, 24 << 16 | 1, 0);
    else if (kind == 76)
        rec(76, 28, 0, 0, w - 1, ht - 1, 0, 0, w, ht, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0,
            100, 40, 140, stride * ht, 40, w, ht, 24 << 16 | 1, 0);
    else
        rec(77, 30, 0, 0, w - 1, ht - 1, 0, 0, w, ht, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0,
            108, 40, 148, stride * ht, w, ht, 40, w, ht, 24 << 16 | 1, 0);
    start[1] += stride * ht + 20;
    for (i = 0; i < 5 + words; i++)
        emf[at++] = 0;
    h = made();
    if (!h) {
        put("%s: no handle, err %lu", what, GetLastError());
        return;
    }
    if (where == BOTTOM_UP) {
        memset(&bi, 0, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = 200;
        bi.bmiHeader.biHeight = 200;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        other = target = CreateCompatibleDC(0);
        made_bitmap = CreateDIBSection(other, &bi, DIB_RGB_COLORS, &b, 0, 0);
        old = SelectObject(other, made_bitmap);
    } else if (where == DDB) {
        HDC screen = GetDC(0);
        other = target = CreateCompatibleDC(screen);
        made_bitmap = CreateCompatibleBitmap(screen, 200, 200);
        old = SelectObject(other, made_bitmap);
        ReleaseDC(0, screen);
    } else if (where == SCREEN) {
        target = GetDC(0);
    } else if (where == WINDOW) {
        window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                                 GetModuleHandleA(0), 0);
        target = GetDC(window);
    } else if (where == PRINTER) {
        target = printer;
    }
    if (mirror == 1)
        SetRect(&rc, side, 0, 0, side);
    else if (mirror == 2)
        SetRect(&rc, 0, side, side, 0);
    else
        SetRect(&rc, 0, 0, side, side);
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(target, h, &rc);
    err = GetLastError();
    if (where == TOP_DOWN && (mirror || mapping == 2))
        drawn(what, ret, err);
    else
        put("%s: %d err %lu", what, ret, err);
    if (other) {
        SelectObject(other, old);
        DeleteObject(made_bitmap);
        DeleteDC(other);
    } else if (where == SCREEN) {
        ReleaseDC(0, target);
    } else if (where == WINDOW) {
        ReleaseDC(window, target);
        DestroyWindow(window);
    }
    DeleteEnhMetaFile(h);
}

/* The colours down column 10 from row 18 to 25, after a
 * SETDIBITSTODEVICE record of a 1 by 4 DIB drawn at (10, 20). Its rows
 * in memory are red, green, blue and black; `top_down` gives its height
 * as -4, and the record holds `scans` of them from `start` on. */
static void dib_rows(const char *what, int top_down, DWORD ys, DWORD cy, DWORD start,
                     DWORD scans)
{
    static const DWORD rows[4] = {0x00FF0000, 0x0000FF00, 0x000000FF, 0};
    HENHMETAFILE h;
    RECT rc;
    int ret, y;
    DWORD err, i;
    char line[200];
    begin(0, 0, 100, 100);
    rec(80, 27, 0, 0, 50, 50, 10, 20, 0, ys, 1, cy, 76, 40, 116, 4 * scans, 0, start,
        scans, 40, 1, top_down ? -4 : 4, 24 << 16 | 1, 0, 0, 0, 0, 0, 0);
    emf[at - 29 + 1] += 4 * scans;
    for (i = 0; i < scans; i++)
        emf[at++] = rows[start + i];
    h = made();
    SetRect(&rc, 0, 0, 100, 100);
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(dc, h, &rc);
    err = GetLastError();
    GdiFlush();
    wsprintfA(line, "%s: %d err %lu, rows 18-25", what, ret, err);
    for (y = 18; y < 26; y++)
        wsprintfA(line + lstrlenA(line), " %06lX", pixel(10, y));
    put("%s", line);
    DeleteEnhMetaFile(h);
}

/* IPicture's IID, here so that no uuid library is needed. */
static const GUID picture_iid = {0x7BF80980, 0xBF32, 0x101A,
                                 {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};

/* IPicture::Render of a metafile with the square drawn at 10, 10 in a
 * frame of 100 by 100 pixels, into 0, 0, 100 by 100, from the source
 * rectangle given in HIMETRIC units. */
static void render(const char *what, IPicture *pic, LONG xs, LONG ys, LONG cxs, LONG cys)
{
    HRESULT hr;
    clear();
    hr = IPicture_Render(pic, dc, 0, 0, 100, 100, xs, ys, cxs, cys, 0);
    drawn(what, (int)hr, 0);
}

/* Column 10 from row 18 to 25 after a call: its result and colours. */
static void column(const char *what, int ret, DWORD err)
{
    char line[200];
    int y;
    GdiFlush();
    wsprintfA(line, "%s: %d err %lu, rows 18-25", what, ret, err);
    for (y = 18; y < 26; y++)
        wsprintfA(line + lstrlenA(line), " %06lX", pixel(10, y));
    put("%s", line);
}

/* The same 1 by 4 DIB, top-down, drawn at (10, 20) by GDI's own calls
 * and by STRETCHDIBITS and STRETCHBLT records, the source rectangle
 * from row `ys`, `cy` rows. */
static void top_down_calls(void)
{
    static const DWORD rows[4] = {0x00FF0000, 0x0000FF00, 0x000000FF, 0};
    static const DWORD header[10] = {40, 1, -4, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    const BITMAPINFO *bi = (const BITMAPINFO *)header;
    HENHMETAFILE h;
    RECT rc;
    int ret, k;
    DWORD err, ys, cy, i;
    for (k = 0; k < 2; k++) {
        ys = 0;
        cy = k ? 2 : 4;
        clear();
        SetLastError(0);
        ret = SetDIBitsToDevice(dc, 10, 20, 1, cy, 0, ys, 0, 4, rows, bi, DIB_RGB_COLORS);
        column(k ? "API SetDIBitsToDevice top-down, rows 0-1" : "API SetDIBitsToDevice top-down, all",
               ret, GetLastError());
        clear();
        SetLastError(0);
        ret = StretchDIBits(dc, 10, 20, 1, cy, 0, ys, 1, cy, rows, bi, DIB_RGB_COLORS, SRCCOPY);
        column(k ? "API StretchDIBits top-down, rows 0-1" : "API StretchDIBits top-down, all", ret,
               GetLastError());
        begin(0, 0, 100, 100);
        rec(81, 18, 0, 0, 50, 50, 10, 20, 0, ys, 1, cy, 80, 40, 120, 16, 0, SRCCOPY, 1, cy);
        for (i = 0; i < 10; i++)
            emf[at++] = header[i];
        for (i = 0; i < 4; i++)
            emf[at++] = rows[i];
        emf[at - 34 + 1] += 56;
        h = made();
        SetRect(&rc, 0, 0, 100, 100);
        clear();
        SetLastError(0);
        ret = PlayEnhMetaFile(dc, h, &rc);
        err = GetLastError();
        column(k ? "STRETCHDIBITS top-down, rows 0-1" : "STRETCHDIBITS top-down, all", ret, err);
        DeleteEnhMetaFile(h);
        begin(0, 0, 100, 100);
        rec(77, 25, 0, 0, 50, 50, 10, 20, 1, cy, SRCCOPY, 0, ys, F1, 0, 0, F1, 0, 0, 0, 0, 108,
            40, 148, 16, 1, cy);
        for (i = 0; i < 10; i++)
            emf[at++] = header[i];
        for (i = 0; i < 4; i++)
            emf[at++] = rows[i];
        emf[at - 41 + 1] += 56;
        h = made();
        clear();
        SetLastError(0);
        ret = PlayEnhMetaFile(dc, h, &rc);
        err = GetLastError();
        column(k ? "STRETCHBLT top-down, rows 0-1" : "STRETCHBLT top-down, all", ret, err);
        DeleteEnhMetaFile(h);
    }
}

/* A 1 by 4 DIB at its size by a BITBLT (76) or STRETCHBLT (77) record,
 * top-down or not, on the probe's top-down section or a bottom-up one:
 * the result, the last error and, on the probe's, the colours. */
static void blit_record(const char *what, DWORD kind, int top_down, int bottom_up_target)
{
    static const DWORD rows[4] = {0x00FF0000, 0x0000FF00, 0x000000FF, 0};
    DWORD header[10] = {40, 1, 4, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    HENHMETAFILE h;
    HDC target = dc;
    HBITMAP section = 0, old = 0;
    BITMAPINFO bi;
    void *b;
    RECT rc;
    int ret;
    DWORD err, i, words;
    if (top_down)
        header[2] = -4;
    begin(0, 0, 100, 100);
    if (kind == 76) {
        rec(76, 23, 0, 0, 50, 50, 10, 20, 1, 4, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 100, 40,
            140, 16);
        words = 25;
    } else {
        rec(77, 25, 0, 0, 50, 50, 10, 20, 1, 4, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 108,
            40, 148, 16, 1, 4);
        words = 27;
    }
    for (i = 0; i < 10; i++)
        emf[at++] = header[i];
    for (i = 0; i < 4; i++)
        emf[at++] = rows[i];
    emf[at - words - 14 + 1] += 56;
    h = made();
    if (bottom_up_target) {
        memset(&bi, 0, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = 100;
        bi.bmiHeader.biHeight = 100;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        target = CreateCompatibleDC(0);
        section = CreateDIBSection(target, &bi, DIB_RGB_COLORS, &b, 0, 0);
        old = SelectObject(target, section);
    }
    SetRect(&rc, 0, 0, 100, 100);
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(target, h, &rc);
    err = GetLastError();
    if (bottom_up_target) {
        put("%s: %d err %lu", what, ret, err);
        SelectObject(target, old);
        DeleteObject(section);
        DeleteDC(target);
    } else {
        column(what, ret, err);
    }
    DeleteEnhMetaFile(h);
}

/* Eight colours, one a source pixel, for the stretch lines. */
static DWORD shade(int i)
{
    return (DWORD)(10 + 30 * i) << 16 | (DWORD)(250 - 30 * i) << 8 | (DWORD)(20 * i);
}

/* The source pixel each of `n` destination pixels shows, from (x, y) on,
 * across or down: its number, or its colour where it is none of them. */
static void sampled(const char *what, int x, int y, int n, int down)
{
    char line[900];
    int i, k;
    DWORD c;
    GdiFlush();
    wsprintfA(line, "%s:", what);
    for (i = 0; i < n; i++) {
        c = down ? pixel(x, y + i) : pixel(x + i, y);
        for (k = 0; k < 8 && shade(k) != ((c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16)); k++)
            ;
        if (k < 8)
            wsprintfA(line + lstrlenA(line), " %d", k);
        else
            wsprintfA(line + lstrlenA(line), " %06lX", c);
    }
    put("%s", line);
}

/* Which source pixels StretchDIBits, and StretchBlt from a bitmap, put
 * where when they stretch 8 pixels across or down to other sizes, in
 * both stretch modes; and what SetDIBitsToDevice and StretchDIBits
 * return for bottom-up and top-down DIBs. From the review of #4241. */
static void stretch_tests(void)
{
    static const int sizes[] = {1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 15, 17, 25};
    DWORD across[8], down[8], header[10] = {40, 8, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    DWORD tall[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    DWORD rows[4] = {0x00FF0000, 0x0000FF00, 0x000000FF, 0};
    DWORD dib[10] = {40, 1, 4, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    BYTE *row = (BYTE *)across;
    HDC src;
    HBITMAP section, old;
    BYTE *sbits;
    char what[100];
    int i, m, x, dir, top;
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *mode_names[2] = {"COLORONCOLOR", "BLACKONWHITE"};
    for (i = 0; i < 8; i++) {
        row[3 * i] = (BYTE)(shade(i) & 0xFF);
        row[3 * i + 1] = (BYTE)(shade(i) >> 8);
        row[3 * i + 2] = (BYTE)(shade(i) >> 16);
    }
    /* `down` holds the column bottom-up, a row a doubleword, BGR: the
     * same number as the colour, the first at the top. */
    for (i = 0; i < 8; i++)
        down[i] = shade(7 - i);
    src = CreateCompatibleDC(dc);
    section = CreateDIBSection(src, (BITMAPINFO *)header, DIB_RGB_COLORS, (void **)&sbits, 0, 0);
    old = SelectObject(src, section);
    for (i = 0; i < 24; i++)
        sbits[i] = row[i];
    GdiFlush();
    for (m = 0; m < 2; m++) {
        SetStretchBltMode(dc, modes[m]);
        for (dir = 0; dir < 2; dir++)
            for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++)
                for (x = 10; x < 12; x++) {
                    clear();
                    if (dir == 0)
                        StretchDIBits(dc, x, 40, sizes[i], 1, 0, 0, 8, 1, across,
                                      (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
                    else
                        StretchDIBits(dc, 40, x, 1, sizes[i], 0, 0, 1, 8, down,
                                      (BITMAPINFO *)tall, DIB_RGB_COLORS, SRCCOPY);
                    wsprintfA(what, "StretchDIBits %s 8 to %d %s at %d", mode_names[m], sizes[i],
                              dir ? "down" : "across", x);
                    if (dir == 0)
                        sampled(what, x, 40, sizes[i], 0);
                    else
                        sampled(what, 40, x, sizes[i], 1);
                    if (dir == 0) {
                        clear();
                        StretchBlt(dc, x, 40, sizes[i], 1, src, 0, 0, 8, 1, SRCCOPY);
                        wsprintfA(what, "StretchBlt %s 8 to %d across at %d", mode_names[m],
                                  sizes[i], x);
                        sampled(what, x, 40, sizes[i], 0);
                    }
                }
    }
    SetStretchBltMode(dc, BLACKONWHITE);
    SelectObject(src, old);
    DeleteObject(section);
    DeleteDC(src);
    /* What the calls return: the DIB of 1 by 4, bottom-up and top-down,
     * whole, part of it and banded. */
    for (top = 0; top < 2; top++) {
        dib[2] = top ? -4 : 4;
        clear();
        put("%s SetDIBitsToDevice all: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 4, 0, 0, 0, 4, rows, (BITMAPINFO *)dib, 0));
        put("%s SetDIBitsToDevice ys 0 cy 2: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 2, 0, 0, 0, 4, rows, (BITMAPINFO *)dib, 0));
        put("%s SetDIBitsToDevice ys 1 cy 1: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 1, 0, 1, 0, 4, rows, (BITMAPINFO *)dib, 0));
        put("%s SetDIBitsToDevice ys 0 cy 4, lines 2: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 4, 0, 0, 0, 2, rows, (BITMAPINFO *)dib, 0));
        put("%s SetDIBitsToDevice ys 1 cy 2, start 1 lines 2: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 2, 0, 1, 1, 2, rows + 1, (BITMAPINFO *)dib, 0));
        put("%s SetDIBitsToDevice cy 9: %d", top ? "top-down" : "bottom-up",
            SetDIBitsToDevice(dc, 10, 20, 1, 9, 0, 0, 0, 4, rows, (BITMAPINFO *)dib, 0));
        put("%s StretchDIBits all: %d", top ? "top-down" : "bottom-up",
            StretchDIBits(dc, 10, 20, 1, 4, 0, 0, 1, 4, rows, (BITMAPINFO *)dib, 0, SRCCOPY));
        put("%s StretchDIBits ys 0 cy 2: %d", top ? "top-down" : "bottom-up",
            StretchDIBits(dc, 10, 20, 1, 2, 0, 0, 1, 2, rows, (BITMAPINFO *)dib, 0, SRCCOPY));
        put("%s StretchDIBits ys 1 cy 1 to 3: %d", top ? "top-down" : "bottom-up",
            StretchDIBits(dc, 10, 20, 1, 3, 0, 1, 1, 1, rows, (BITMAPINFO *)dib, 0, SRCCOPY));
        put("%s StretchDIBits cy 9: %d", top ? "top-down" : "bottom-up",
            StretchDIBits(dc, 10, 20, 1, 9, 0, 0, 1, 9, rows, (BITMAPINFO *)dib, 0, SRCCOPY));
    }
}

/* The source pixels each destination pixel shows, as letters (0-9 then
 * a-n), when StretchDIBits stretches `s` pixels to `d`, across or down,
 * from a bottom-up or top-down DIB. Source pixel k is white but for bit
 * k, so a pixel that combines several (BLACKONWHITE) shows them all, in
 * brackets; "-" is a pixel left white. */
/* A bitmap of the screen's format, of `w` by `h`. */
static HBITMAP screen_bitmap(int w, int h)
{
    HDC screen = GetDC(0);
    HBITMAP b = CreateCompatibleBitmap(screen, w, h);
    ReleaseDC(0, screen);
    return b;
}

/* What a bitmap of the screen's format keeps of 64 grey pixels of a
 * 24-bit DIB, 0, 4, ... 252, set with SetDIBitsToDevice, and of the
 * same greys set with SetPixel: as GetPixel reads it, as BitBlt copies
 * it into a 24-bit DIB section, and as GetDIBits gives it in 24 bits. */
static void bitmap_values(void)
{
    static BYTE bits[64 * 3], back[64 * 3 + 4];
    DWORD header[10] = {40, 64, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    char line[600];
    HDC mem = CreateCompatibleDC(dc), dib = CreateCompatibleDC(dc);
    HBITMAP ddb = screen_bitmap(64, 1), section;
    HGDIOBJ was = SelectObject(mem, ddb), was2;
    void *pixels = 0;
    int k, way;
    for (k = 0; k < 64; k++)
        bits[k * 3] = bits[k * 3 + 1] = bits[k * 3 + 2] = (BYTE)(k * 4);
    section = CreateDIBSection(dib, (BITMAPINFO *)header, DIB_RGB_COLORS, &pixels, 0, 0);
    was2 = SelectObject(dib, section);
    for (way = 0; way < 2; way++) {
        const char *how = way ? "SetPixel" : "SetDIBitsToDevice";
        if (way)
            for (k = 0; k < 64; k++)
                SetPixel(mem, k, 0, RGB(k * 4, k * 4, k * 4));
        else
            SetDIBitsToDevice(mem, 0, 0, 64, 1, 0, 0, 0, 1, bits, (BITMAPINFO *)header,
                              DIB_RGB_COLORS);
        GdiFlush();
        line[0] = 0;
        for (k = 0; k < 64; k++)
            wsprintfA(line + lstrlenA(line), " %06lX", (DWORD)GetPixel(mem, k, 0));
        put("bitmap values, %s, GetPixel:%s", how, line);
        BitBlt(dib, 0, 0, 64, 1, mem, 0, 0, SRCCOPY);
        GdiFlush();
        line[0] = 0;
        for (k = 0; k < 64; k++) {
            BYTE *p = (BYTE *)pixels + k * 3;
            wsprintfA(line + lstrlenA(line), " %02X%02X%02X", p[2], p[1], p[0]);
        }
        put("bitmap values, %s, BitBlt to 24 bits:%s", how, line);
        memset(back, 0, sizeof back);
        k = GetDIBits(mem, ddb, 0, 1, back, (BITMAPINFO *)header, DIB_RGB_COLORS);
        header[0] = 40;
        line[0] = 0;
        for (k = 0; k < 64; k++)
            wsprintfA(line + lstrlenA(line), " %02X%02X%02X", back[k * 3 + 2], back[k * 3 + 1],
                      back[k * 3]);
        put("bitmap values, %s, GetDIBits 24 bits:%s", how, line);
    }
    SelectObject(dib, was2);
    DeleteObject(section);
    SelectObject(mem, was);
    DeleteObject(ddb);
    DeleteDC(dib);
    DeleteDC(mem);
}

/* DrawDib's calls, from MSVFW32.DLL. */
typedef HANDLE(WINAPI *DrawDibOpenFn)(void);
typedef BOOL(WINAPI *DrawDibDrawFn)(HANDLE, HDC, int, int, int, int, BITMAPINFOHEADER *, void *,
                                    int, int, int, int, UINT);
typedef BOOL(WINAPI *DrawDibCloseFn)(HANDLE);
static DrawDibOpenFn draw_dib_open;
static DrawDibDrawFn draw_dib_draw;
static DrawDibCloseFn draw_dib_close;
/* On a desktop of 8 bits a pixel, pixel k of a coded sweep is the
 * system's static colour k (0x00BBGGRR as a DIB's bytes give it). */
static int coded8;
static DWORD codes[20];

static void sweep_into(HDC to, int how, const char *what, int s, int d, int down, int top_down)
{
    static DWORD pixels[24 * 24];
    DWORD header[10] = {40, 0, 0, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    BYTE *b = (BYTE *)pixels;
    char line[600];
    int i, k, n, row;
    DWORD m, v;
    /* A bitmap of the screen's 16 bits a pixel keeps only the top bits
     * of each byte: there pixel k is red k * 8, and the line has the
     * pixels' red / 8 (31 for white). */
    int coded = to != dc;
    memset(pixels, 0, sizeof pixels);
#define CODE(k) (coded8 ? codes[k] : 0xF8F8UL | (DWORD)(k) << 19)
    if (down) {
        header[1] = 1;
        header[2] = top_down ? -s : s;
        /* A row a doubleword; row `row` in memory is pixel k from the top. */
        for (k = 0; k < s; k++) {
            row = top_down ? k : s - 1 - k;
            v = coded ? CODE(k) : ~(1UL << k) & 0xFFFFFF;
            b[row * 4] = (BYTE)v;
            b[row * 4 + 1] = (BYTE)(v >> 8);
            b[row * 4 + 2] = (BYTE)(v >> 16);
        }
    } else {
        header[1] = s;
        header[2] = 1;
        for (k = 0; k < s; k++) {
            v = coded ? CODE(k) : ~(1UL << k) & 0xFFFFFF;
            b[k * 3] = (BYTE)v;
            b[k * 3 + 1] = (BYTE)(v >> 8);
            b[k * 3 + 2] = (BYTE)(v >> 16);
        }
    }
    if (to == dc)
        clear();
    else
        PatBlt(to, 0, 0, 100, 100, WHITENESS);
    if (how == 2) {
        /* DrawDibDraw of the DIB, in the target's stretch mode. */
        HANDLE hdd = draw_dib_open();
        if (down)
            draw_dib_draw(hdd, to, 40, 10, 1, d, (BITMAPINFOHEADER *)header, pixels, 0, 0, 1, s,
                          0);
        else
            draw_dib_draw(hdd, to, 10, 40, d, 1, (BITMAPINFOHEADER *)header, pixels, 0, 0, s, 1,
                          0);
        draw_dib_close(hdd);
    } else if (how) {
        /* StretchBlt from a bitmap of the screen's format. */
        HDC from = CreateCompatibleDC(dc);
        HBITMAP ddb = screen_bitmap(down ? 1 : s, down ? s : 1);
        HGDIOBJ was = SelectObject(from, ddb);
        SetDIBitsToDevice(from, 0, 0, down ? 1 : s, down ? s : 1, 0, 0, 0, down ? s : 1, pixels,
                          (BITMAPINFO *)header, DIB_RGB_COLORS);
        if (down)
            StretchBlt(to, 40, 10, 1, d, from, 0, 0, 1, s, SRCCOPY);
        else
            StretchBlt(to, 10, 40, d, 1, from, 0, 0, s, 1, SRCCOPY);
        SelectObject(from, was);
        DeleteObject(ddb);
        DeleteDC(from);
    } else if (down)
        StretchDIBits(to, 40, 10, 1, d, 0, 0, 1, s, pixels, (BITMAPINFO *)header, DIB_RGB_COLORS,
                      SRCCOPY);
    else
        StretchDIBits(to, 10, 40, d, 1, 0, 0, s, 1, pixels, (BITMAPINFO *)header, DIB_RGB_COLORS,
                      SRCCOPY);
    GdiFlush();
    wsprintfA(line, "%s %d to %d:", what, s, d);
    for (i = 0; i < d; i++) {
        if (coded) {
            v = GetPixel(to, down ? 40 : 10 + i, down ? 10 + i : 40);
            if (coded8) {
                for (k = 0; k < 20 && RGB(codes[k] >> 16, codes[k] >> 8 & 0xFF,
                                          codes[k] & 0xFF) != v; k++)
                    ;
                /* A color that isn't one of the static ones, as RRGGBB. */
                if (k < 20)
                    wsprintfA(line + lstrlenA(line), " %d", k);
                else
                    wsprintfA(line + lstrlenA(line), " #%02X%02X%02X", GetRValue(v),
                              GetGValue(v), GetBValue(v));
                continue;
            }
            wsprintfA(line + lstrlenA(line), " %d", (int)(v & 0xFF) >> 3);
            continue;
        }
        {
            BYTE *p = down ? bits + ((10 + i) * SIDE + 40) * 3 : bits + (40 * SIDE + 10 + i) * 3;
            m = ~(p[0] | p[1] << 8 | (DWORD)p[2] << 16) & 0xFFFFFF;
        }
        for (k = 0, n = 0; k < 24; k++)
            n += m >> k & 1;
        if (n == 0)
            lstrcatA(line, " -");
        else if (n == 1) {
            for (k = 0; !(m >> k & 1); k++)
                ;
            wsprintfA(line + lstrlenA(line), " %c", k < 10 ? '0' + k : 'a' + k - 10);
        } else {
            lstrcatA(line, " [");
            for (k = 0; k < 24; k++)
                if (m >> k & 1)
                    wsprintfA(line + lstrlenA(line), "%c", k < 10 ? '0' + k : 'a' + k - 10);
            lstrcatA(line, "]");
        }
    }
    put("%s", line);
}

static void sweep_line(const char *what, int s, int d, int down, int top_down)
{
    sweep_into(dc, 0, what, s, d, down, top_down);
}

/* The same into a bottom-up DIB section and into a bitmap of the
 * screen's format, from a DIB and (StretchBlt) from such a bitmap: is
 * "down" the way the target's rows run in memory, or down the page? */
static int target_from, target_ways = 2;

static void sweep_targets(void)
{
    static const int sources[] = {5, 8, 13};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *names[2] = {"COLORONCOLOR", "BLACKONWHITE"};
    DWORD header[10] = {40, 100, 100, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    HDC to = CreateCompatibleDC(dc);
    HBITMAP up, ddb;
    HGDIOBJ was;
    void *ubits;
    char what[80];
    int t, how, m, i, s, d, dir;
    HDC screen = GetDC(0);
    put("screen bits a pixel: %d", GetDeviceCaps(screen, BITSPIXEL));
    ReleaseDC(0, screen);
    up = CreateDIBSection(dc, (BITMAPINFO *)header, DIB_RGB_COLORS, &ubits, 0, 0);
    ddb = screen_bitmap(100, 100);
    for (t = 0; t < 2; t++) {
        was = SelectObject(to, t ? ddb : up);
        for (how = target_from; how < target_ways; how++)
            for (m = 0; m < 2; m++) {
                SetStretchBltMode(to, modes[m]);
                for (i = 0; i < 3; i++) {
                    s = sources[i];
                    for (d = 1; d <= 3 * s; d++)
                        for (dir = 0; dir < 2; dir++) {
                            wsprintfA(what, "sweep %s %s %s %s", t ? "bitmap" : "bottom-up",
                                      how == 2 ? "DrawDibDraw" : how ? "StretchBlt"
                                                                     : "StretchDIBits",
                                      names[m],
                                      dir ? "down" : "across");
                            sweep_into(to, how, what, s, d, dir, 0);
                        }
                }
            }
        SelectObject(to, was);
    }
    DeleteObject(up);
    DeleteObject(ddb);
    DeleteDC(to);
}

/* Which source pixels a stretch picks, for many sizes: the rule behind
 * the lines of stretch_tests. From the review of #4241. */
static void sweep_tests(void)
{
    static const int sources[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 20, 24};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *names[2] = {"COLORONCOLOR", "BLACKONWHITE"};
    char what[60];
    int m, i, s, d, dir;
    for (m = 0; m < 2; m++) {
        SetStretchBltMode(dc, modes[m]);
        for (i = 0; i < (int)(sizeof sources / sizeof sources[0]); i++) {
            s = sources[i];
            for (d = 1; d <= 3 * s && d <= 60; d++)
                for (dir = 0; dir < 3; dir++) {
                    wsprintfA(what, "sweep %s %s", names[m],
                              dir == 0 ? "across" : dir == 1 ? "down" : "down top-down");
                    sweep_line(what, s, d, dir > 0, dir == 2);
                }
        }
    }
    SetStretchBltMode(dc, BLACKONWHITE);
    sweep_targets();
}

/* A record of `type` with the `n` parameters `words`. */
static void raw(DWORD type, DWORD n, const DWORD *words)
{
    DWORD i;
    emf[at++] = type;
    emf[at++] = 8 + 4 * n;
    for (i = 0; i < n; i++)
        emf[at++] = words[i];
    records++;
}

/* A CREATEDIBPATTERNBRUSHPT record, object 1, of a 1-bit DIB of `w` by
 * `h` (`w` up to 32), then a square filled with it. */
static void pattern(const char *what, DWORD w, DWORD h)
{
    DWORD i;
    begin(0, 0, 100, 100);
    NULLPEN;
    emf[at++] = 94;
    emf[at++] = 8 + 4 * (6 + 10 + 2 + h);
    emf[at++] = 1; emf[at++] = 0; emf[at++] = 32; emf[at++] = 48; emf[at++] = 80;
    emf[at++] = 4 * h;
    emf[at++] = 40; emf[at++] = w; emf[at++] = h; emf[at++] = 1 << 16 | 1; emf[at++] = 0;
    emf[at++] = 4 * h; emf[at++] = 0; emf[at++] = 0; emf[at++] = 2; emf[at++] = 0;
    emf[at++] = 0x00FF0000; emf[at++] = 0x0000FF00;
    for (i = 0; i < h; i++)
        emf[at++] = i & 1 ? 0xAAAAAAAA : 0x55555555;
    records++;
    SELECT(1); RECTANGLE(10, 10, 51, 51);
    play(what, 0, 0, 100, 100);
}

/* A STRETCHDIBITS record of a 24-bit DIB of `sw` by `sh` to `dw` by
 * `dh`, played into a square of `side`: what it returns and sets. */
static void stretch_record(const char *what, LONG sw, LONG sh, LONG dw, LONG dh, LONG side)
{
    DWORD stride = (sw * 3 + 3) & ~3, i, *start;
    HENHMETAFILE h;
    RECT rc;
    int ret;
    begin(0, 0, 100, 100);
    start = emf + at;
    rec(81, 23, 0, 0, dw - 1, dh - 1, 0, 0, 0, 0, sw, sh, 80, 40, 120, stride * sh, 0, SRCCOPY,
        dw, dh, 40, sw, sh, 24 << 16 | 1, 0);
    start[1] += stride * sh + 20;
    for (i = 0; i < 5 + stride * sh / 4; i++)
        emf[at++] = 0;
    h = made();
    SetRect(&rc, 0, 0, side, side);
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(dc, h, &rc);
    put("%s: %d err %lu", what, ret, GetLastError());
    DeleteEnhMetaFile(h);
}

/* ExtTextOutW of `n` I's with the advances `dx`, at 100,10 in Arial 20. */
static void advances(const char *what, int n, const INT *dx)
{
    static const WCHAR text[4] = {'I', 'I', 'I', 'I'};
    HFONT font = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
    HGDIOBJ old = SelectObject(dc, font);
    int a;
    clear();
    SetLastError(0);
    a = ExtTextOutW(dc, 100, 10, 0, 0, text, n, dx);
    drawn(what, a, GetLastError());
    SelectObject(dc, old);
    DeleteObject(font);
}

/* GetEnhMetaFileA of a file of the metafile `fresh` makes with nBytes
 * `bytes` and `size` bytes of it, or 0 for all. */
static void header_file(const char *what, DWORD bytes, DWORD size)
{
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    fresh();
    h->nBytes = bytes;
    file_test(what, "C:\\EMFPRB\\A.EMF", emf, size ? size : at * 4);
}

/* Whether a handle stays a metafile: its size, or 0. */
static DWORD alive(HENHMETAFILE h)
{
    return GetEnhMetaFileBits(h, 0, 0);
}

/* Black pixels in a 16 by 16 square at x, y. */
static int blacks(int x, int y)
{
    int i, j, n = 0;
    GdiFlush();
    for (j = 0; j < 16; j++)
        for (i = 0; i < 16; i++)
            n += pixel(x + i, y + j) == 0;
    return n;
}

/* The cases the second round of reviews asked about. */
static void second_review_tests(void)
{
    static const DWORD set_rle[29] = {0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 76, 44, 120, 4, 0, 0, 1,
                                      40, 1, 1, 8 << 16 | 1, 1, 0, 0, 0, 1, 0, 0x00FF0000,
                                      0x01000001};
    static const DWORD blt_rle[35] = {0, 0, 50, 50, 10, 20, 1, 1, SRCCOPY, 0, 0, 0x3F800000, 0,
                                      0, 0x3F800000, 0, 0, 0, 0, 100, 44, 144, 4, 40, 1, 1,
                                      8 << 16 | 1, 1, 0, 0, 0, 1, 0, 0x00FF0000, 0x01000001};
    static const BYTE mono[4] = {0x90, 0, 0, 0};
    static const BYTE two[4] = {1, 2, 1, 2};
    static const int modes[] = {COLORONCOLOR, BLACKONWHITE, WHITEONBLACK};
    static const char *names[] = {"COLORONCOLOR", "BLACKONWHITE", "WHITEONBLACK"};
    struct { BITMAPINFOHEADER h; RGBQUAD c[4]; } bi;
    BYTE white[128];
    HDC sdc = GetDC(0), mdc = CreateCompatibleDC(sdc), a = CreateCompatibleDC(dc);
    HBITMAP color, mask, src;
    HGDIOBJ old;
    HICON icon, copy;
    ICONINFO ii;
    HENHMETAFILE e1, e2, e3;
    int i, k;
    /* SETDIBITSTODEVICE and BITBLT records of RLE8 without a size. */
    begin(0, 0, 100, 100);
    raw(80, 29, set_rle);
    play("SETDIBITSTODEVICE of RLE8 without a size", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    raw(76, 35, blt_rle);
    play("BITBLT of RLE8 without a size", 0, 0, 100, 100);
    /* Shrinks that merge: a monochrome bitmap's 1001 with red text on a
     * green background, and an 8-bit DIB's indices 1 (red), 2
     * (green), 1, 2, where index 0 is white and 3 gray. */
    src = CreateBitmap(4, 1, 1, 1, mono);
    old = SelectObject(a, src);
    memset(&bi, 0, sizeof bi);
    bi.h.biSize = sizeof bi.h;
    bi.h.biWidth = 4;
    bi.h.biHeight = 1;
    bi.h.biPlanes = 1;
    bi.h.biBitCount = 8;
    bi.h.biClrUsed = 4;
    bi.c[0].rgbRed = bi.c[0].rgbGreen = bi.c[0].rgbBlue = 255;
    bi.c[1].rgbRed = 255;
    bi.c[2].rgbGreen = 255;
    bi.c[3].rgbRed = bi.c[3].rgbGreen = bi.c[3].rgbBlue = 128;
    for (i = 0; i < 3; i++) {
        clear();
        SetStretchBltMode(dc, modes[i]);
        SetTextColor(dc, RGB(255, 0, 0));
        SetBkColor(dc, RGB(0, 255, 0));
        k = StretchBlt(dc, 10, 10, 2, 1, a, 0, 0, 4, 1, SRCCOPY);
        put("mono 1001 to 2 in %s: %d pixels %06lX %06lX", names[i], k, pixel(10, 10),
            pixel(11, 10));
        k = StretchDIBits(dc, 10, 12, 1, 1, 0, 0, 4, 1, two, (BITMAPINFO *)&bi, DIB_RGB_COLORS,
                          SRCCOPY);
        put("8-bit 1 2 1 2 to 1 in %s: %d pixel %06lX", names[i], k, pixel(10, 12));
    }
    SetStretchBltMode(dc, BLACKONWHITE);
    SetTextColor(dc, 0);
    SetBkColor(dc, RGB(255, 255, 255));
    SelectObject(a, old);
    DeleteObject(src);
    /* StretchDIBits to a destination near i32's end. */
    clear();
    SetLastError(0);
    k = StretchDIBits(dc, 0x7FFFFFF0, 10, 32, 10, 0, 0, 2, 1, two, (BITMAPINFO *)&bi,
                      DIB_RGB_COLORS, SRCCOPY);
    drawn("StretchDIBits at x 0x7FFFFFF0, 32 wide", k, GetLastError());
    clear();
    SetLastError(0);
    k = StretchDIBits(dc, 10, 10, 32, 10, 0, 0, 2, 1, two, (BITMAPINFO *)&bi, DIB_RGB_COLORS,
                      SRCCOPY);
    drawn("StretchDIBits at x 10, 32 wide", k, GetLastError());
    /* A monochrome bitmap's 1001 with red text on a green background, at
     * its size and grown to 8. */
    src = CreateBitmap(4, 1, 1, 1, mono);
    old = SelectObject(a, src);
    SetTextColor(dc, RGB(255, 0, 0));
    SetBkColor(dc, RGB(0, 255, 0));
    clear();
    k = BitBlt(dc, 10, 10, 4, 1, a, 0, 0, SRCCOPY);
    put("mono 1001 BitBlt: %d pixels %06lX %06lX", k, pixel(10, 10), pixel(11, 10));
    k = StretchBlt(dc, 10, 12, 8, 1, a, 0, 0, 4, 1, SRCCOPY);
    put("mono 1001 to 8: %d pixels %06lX %06lX", k, pixel(10, 12), pixel(12, 12));
    SetTextColor(dc, 0);
    SetBkColor(dc, RGB(255, 255, 255));
    SelectObject(a, old);
    DeleteObject(src);
    /* An icon of 32 by 32 whose columns go white, black, black, white,
     * drawn at 16 by 16 and copied to 16 by 16. */
    color = CreateCompatibleBitmap(sdc, 32, 32);
    old = SelectObject(mdc, color);
    PatBlt(mdc, 0, 0, 32, 32, WHITENESS);
    for (i = 0; i < 32; i++)
        if (i % 4 == 1 || i % 4 == 2)
            PatBlt(mdc, i, 0, 1, 32, BLACKNESS);
    SelectObject(mdc, old);
    memset(white, 0, sizeof white);
    mask = CreateBitmap(32, 32, 1, 1, white);
    ii.fIcon = TRUE;
    ii.xHotspot = ii.yHotspot = 16;
    ii.hbmMask = mask;
    ii.hbmColor = color;
    icon = CreateIconIndirect(&ii);
    clear();
    k = DrawIconEx(dc, 100, 100, icon, 16, 16, 0, 0, DI_NORMAL);
    put("DrawIconEx 32 to 16: %d black %d of 256", k, blacks(100, 100));
    copy = (HICON)CopyImage(icon, IMAGE_ICON, 16, 16, 0);
    clear();
    k = DrawIconEx(dc, 100, 100, copy, 16, 16, 0, 0, DI_NORMAL);
    put("CopyImage 32 to 16, drawn: %d black %d of 256, pixels %06lX %06lX", k,
        blacks(100, 100), pixel(100, 100), pixel(101, 100));
    DestroyIcon(copy);
    DestroyIcon(icon);
    DeleteObject(color);
    DeleteObject(mask);
    DeleteDC(mdc);
    DeleteDC(a);
    ReleaseDC(0, sdc);
    /* The clipboard: CF_DSPENHMETAFILE after its metafile was replaced
     * in CF_ENHMETAFILE. */
    fresh();
    e1 = made();
    e2 = made();
    OpenClipboard(0);
    EmptyClipboard();
    SetClipboardData(CF_ENHMETAFILE, e1);
    SetClipboardData(CF_DSPENHMETAFILE, e1);
    SetClipboardData(CF_ENHMETAFILE, e2);
    put("replaced: alive %lu, DSP gives the first %d, available %d", alive(e1),
        GetClipboardData(CF_DSPENHMETAFILE) == (HANDLE)e1,
        IsClipboardFormatAvailable(CF_DSPENHMETAFILE));
    e3 = made();
    put("a new metafile has the first's handle: %d", e3 == e1);
    EmptyClipboard();
    put("emptied: the new one alive %lu", alive(e3));
    CloseClipboard();
    DeleteEnhMetaFile(e3);
}

/* The cases the reviews of the evidence fixes asked about. */
static void more_evidence(void)
{
    static const LONG lefts[] = {0, -40000};
    ENHMETAHEADER hd;
    HENHMETAFILE e;
    HANDLE f;
    HRGN r;
    RECT box, rc;
    SIZE sz;
    POINT pt;
    DWORD got, i, err;
    UINT n;
    int k;
    /* Window records past 16 bits. */
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 1000000, 1000000); rec(11, 2, 1, 1); rec(17, 1, 1); square();
    play("window extent 1000000, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(10, 2, (DWORD)-2000000000, 0); square();
    play("window origin -2000000000, then a square", 0, 0, 100, 100);
    /* The same values given to the calls. */
    SetMapMode(dc, MM_ANISOTROPIC);
    SetLastError(0);
    k = SetViewportExtEx(dc, 1000000, 1000000, 0);
    GetViewportExtEx(dc, &sz);
    put("SetViewportExtEx 1000000: %d err %lu ext %ld,%ld", k, GetLastError(), sz.cx, sz.cy);
    SetLastError(0);
    k = SetWindowExtEx(dc, 1000000, 1000000, 0);
    GetWindowExtEx(dc, &sz);
    put("SetWindowExtEx 1000000: %d err %lu ext %ld,%ld", k, GetLastError(), sz.cx, sz.cy);
    SetMapMode(dc, MM_TEXT);
    SetLastError(0);
    k = SetViewportOrgEx(dc, -2000000000, 0, 0);
    GetViewportOrgEx(dc, &pt);
    put("SetViewportOrgEx -2000000000: %d err %lu org %ld,%ld", k, GetLastError(), pt.x, pt.y);
    SetViewportOrgEx(dc, 0, 0, 0);
    SetLastError(0);
    k = SetWindowOrgEx(dc, -2000000000, 0, 0);
    GetWindowOrgEx(dc, &pt);
    put("SetWindowOrgEx -2000000000: %d err %lu org %ld,%ld", k, GetLastError(), pt.x, pt.y);
    SetWindowOrgEx(dc, 0, 0, 0);
    /* Regions made past 16 bits, then moved by 0 and by 10. */
    for (i = 0; i < 2; i++) {
        r = CreateRectRgn(lefts[i], 0, 40000, 10);
        k = GetRgnBox(r, &box);
        put("CreateRectRgn %ld to 40000: %d box %ld,%ld-%ld,%ld", lefts[i], k, box.left, box.top,
            box.right, box.bottom);
        k = OffsetRgn(r, 0, 0);
        GetRgnBox(r, &box);
        put("  OffsetRgn by 0: %d box %ld,%ld-%ld,%ld", k, box.left, box.top, box.right,
            box.bottom);
        k = OffsetRgn(r, 10, 0);
        GetRgnBox(r, &box);
        put("  OffsetRgn by 10: %d box %ld,%ld-%ld,%ld", k, box.left, box.top, box.right,
            box.bottom);
        DeleteObject(r);
    }
    /* The header of a file whose nBytes is 80. */
    begin(0, 0, 100, 100);
    square();
    finish();
    ((ENHMETAHEADER *)emf)->nBytes = 80;
    f = CreateFileA("C:\\EMFPRB\\D.EMF", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, emf, at * 4, &got, 0);
    CloseHandle(f);
    e = GetEnhMetaFileA("C:\\EMFPRB\\D.EMF");
    memset(&hd, 0xAB, sizeof hd);
    SetLastError(0);
    n = GetEnhMetaFileHeader(e, sizeof hd, &hd);
    err = GetLastError();
    put("header of nBytes 80: %u err %lu nSize %lu nBytes %lu records %lu bits %u", n, err,
        hd.nSize, hd.nBytes, hd.nRecords, GetEnhMetaFileBits(e, 0, 0));
    SetRect(&rc, 0, 0, 100, 100);
    clear();
    SetLastError(0);
    k = PlayEnhMetaFile(dc, e, &rc);
    drawn("PlayEnhMetaFile of nBytes 80", k, GetLastError());
    DeleteEnhMetaFile(e);
    DeleteFileA("C:\\EMFPRB\\D.EMF");
    /* WIDENPATH with thin pens: CreatePen widths 1 and 0. */
    for (k = 1; k >= 0; k--) {
        char what[64];
        begin(0, 0, 100, 100);
        PEN(1, 0, k, 0); SELECT(1);
        rec(59, 0); rec(27, 2, 10, 10); rec(54, 2, 60, 60); rec(60, 0); rec(66, 0);
        BLACKBRUSH; rec(62, 4, 0, 0, 0, 0);
        wsprintfA(what, "WIDENPATH with a pen %d wide, filled", k);
        play(what, 0, 0, 100, 100);
    }
    /* WidenPath called with thin pens: its answer and the path's points. */
    {
        static const DWORD styles[] = {PS_SOLID, PS_SOLID, PS_COSMETIC | PS_SOLID,
            PS_GEOMETRIC | PS_SOLID};
        static const DWORD widths[] = {1, 0, 1, 1};
        LOGBRUSH lb = {BS_SOLID, 0, 0};
        HGDIOBJ pen, old_pen;
        for (i = 0; i < 4; i++) {
            pen = i < 2 ? CreatePen(styles[i], widths[i], 0)
                        : ExtCreatePen(styles[i], widths[i], &lb, 0, 0);
            old_pen = SelectObject(dc, pen);
            BeginPath(dc);
            MoveToEx(dc, 10, 10, 0);
            LineTo(dc, 60, 60);
            EndPath(dc);
            SetLastError(0);
            k = WidenPath(dc);
            err = GetLastError();
            put("WidenPath, %s pen %lu wide: %d err %lu points %d", i < 2 ? "CreatePen" :
                i == 2 ? "cosmetic" : "geometric", widths[i], k, err, GetPath(dc, 0, 0, 0));
            AbortPath(dc);
            SelectObject(dc, old_pen);
            DeleteObject(pen);
        }
    }
    /* A shrink between monochrome bitmaps in BLACKONWHITE mode: 1101 1111
     * to 2 pixels, then 0111 1111 to 2 down. */
    {
        static const BYTE across[] = {0xDF, 0, 0, 0};
        static const BYTE down[] = {0x80, 0, 0x00, 0, 0x80, 0, 0x80, 0};
        BYTE out[4];
        HDC a = CreateCompatibleDC(dc), b = CreateCompatibleDC(dc);
        HBITMAP src = CreateBitmap(4, 1, 1, 1, across), dst = CreateBitmap(2, 1, 1, 1, 0);
        HGDIOBJ oa = SelectObject(a, src), ob = SelectObject(b, dst);
        SetStretchBltMode(b, BLACKONWHITE);
        k = StretchBlt(b, 0, 0, 2, 1, a, 0, 0, 4, 1, SRCCOPY);
        memset(out, 0xAB, sizeof out);
        GetBitmapBits(dst, 2, out);
        put("mono BLACKONWHITE 1101 to 2 across: %d bits %02X", k, out[0]);
        SelectObject(a, oa);
        SelectObject(b, ob);
        DeleteObject(src);
        DeleteObject(dst);
        src = CreateBitmap(1, 4, 1, 1, down);
        dst = CreateBitmap(1, 2, 1, 1, 0);
        oa = SelectObject(a, src);
        ob = SelectObject(b, dst);
        SetStretchBltMode(b, BLACKONWHITE);
        k = StretchBlt(b, 0, 0, 1, 2, a, 0, 0, 1, 4, SRCCOPY);
        memset(out, 0xAB, sizeof out);
        GetBitmapBits(dst, 4, out);
        put("mono BLACKONWHITE 1011 to 2 down: %d rows %02X %02X", k, out[0], out[2]);
        SetStretchBltMode(b, COLORONCOLOR);
        k = StretchBlt(b, 0, 0, 1, 2, a, 0, 0, 1, 4, SRCCOPY);
        GetBitmapBits(dst, 4, out);
        put("mono COLORONCOLOR 1011 to 2 down: %d rows %02X %02X", k, out[0], out[2]);
        SelectObject(a, oa);
        SelectObject(b, ob);
        DeleteObject(src);
        DeleteObject(dst);
        DeleteDC(a);
        DeleteDC(b);
    }
    second_review_tests();
}

/* The cases the evidence pass on #4241 asked for. */
static void evidence_tests(void)
{
    static const DWORD rle[30] = {0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 80, 44, 124, 4, 0, SRCCOPY,
                                  1, 1, 40, 1, 1, 8 << 16 | 1, 1, 0, 0, 0, 1, 0, 0x00FF0000,
                                  0x01000001};
    static const DWORD small_core[21] = {0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 76, 12, 88, 4, 0, 0,
                                         1, 12, 1 | 1UL << 16, 1 | 24 << 16, 0x0000FF00};
    static const DWORD small_core_tall[21] = {0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 76, 12, 88, 4, 0,
                                              0, 1, 12, 1 | 2UL << 16, 1 | 24 << 16,
                                              0x0000FF00};
    static const DWORD backs[] = {0x7FFFFFFF, 0x7FFFFFF8, 1, 0, 0x80000000};
    static const BYTE lones[] = {5, 7, 56, 69, 78, 79, 92, 96, 97, 101, 102, 103, 104, 105,
                                 106, 107, 109, 110, 111, 112, 113, 114, 116, 117};
    static const INT back3[3] = {-40, 10, 10};
    static const INT back4[4] = {10, -40, 10, 10};
    static const struct { const char *name; WORD ordinal; } ordinals[] = {
        {"GetEnhMetaFileA", 252}, {"SetEnhMetaFileBits", 387}, {"GetEnhMetaFileBits", 253},
        {"GetEnhMetaFileHeader", 256}, {"PlayEnhMetaFile", 338}, {"DeleteEnhMetaFile", 174},
    };
    static const LONG offsets[] = {30000, 40000, 0x7FFF0000, 0x7FFFFFF0};
    static const int modes[] = {2, 3, 4, 5, 6, 7, 8};
    static const LONG widths[] = {320, 600, 900, 3400};
    char what[120];
    HENHMETAFILE e1, e2, e3;
    HMODULE gdi = GetModuleHandleA("GDI32.DLL");
    HRGN rgn;
    RECT box;
    OFSTRUCT of;
    HBRUSH brush;
    HFONT font;
    DWORD i, j, got;
    int k;
    HANDLE f;
    /* Records the tests expect to fail or draw. */
    for (i = 0; i < sizeof backs / sizeof backs[0]; i++) {
        begin(0, 0, 100, 100);
        rec(34, 1, backs[i]); square();
        wsprintfA(what, "RESTOREDC %ld", (LONG)backs[i]);
        play(what, 0, 0, 100, 100);
    }
    begin(0, 0, 100, 100);
    rec(33, 0); rec(34, 1, 1); square();
    play("SAVEDC, RESTOREDC 1", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    raw(81, 30, rle);
    play("STRETCHDIBITS of RLE8 without a size", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    raw(80, 17 + 3 + 1, small_core);
    play("SETDIBITSTODEVICE core 1 by 1", 0, 0, 100, 100);
    put("  pixel 10,20: %06lX", pixel(10, 20));
    begin(0, 0, 100, 100);
    raw(80, 17 + 3 + 1, small_core_tall);
    play("SETDIBITSTODEVICE core 1 by 2, one line", 0, 0, 100, 100);
    put("  pixel 10,20: %06lX", pixel(10, 20));
    begin(0, 0, 100, 100);
    rec(81, 22, 0, 0, 50, 50, 10, 20, 0, 0, 1, 1, 80, 12, 92, 4, 0, SRCCOPY, 1, 1, 12,
        1 | 1UL << 16, 1 | 24 << 16, 0x0000FF00);
    play("STRETCHDIBITS core 1 by 1", 0, 0, 100, 100);
    put("  pixel 10,20: %06lX", pixel(10, 20));
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 1, 1); rec(11, 2, 1000000, 1000000);
    rec(12, 2, (DWORD)-2000000000, 0); rec(30, 4, 0, 0, 1, 1); rec(26, 2, 10000, 0);
    rec(17, 1, 1); square();
    play("clip moved past the end, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 1, 1); rec(11, 2, 1000000, 1000000); rec(17, 1, 1); square();
    play("viewport extent 1000000, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(17, 1, 8); rec(9, 2, 1, 1); rec(11, 2, 30000, 30000); rec(17, 1, 1); square();
    play("viewport extent 30000, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(12, 2, (DWORD)-2000000000, 0); square();
    play("viewport origin -2000000000, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(30, 4, 0, 0, 100, 100); rec(26, 2, (DWORD)-2000000000, 0); square();
    play("OFFSETCLIPRGN -2000000000, then a square", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(30, 4, 0, 0, 100, 100); rec(26, 2, 40000, 0); square();
    play("OFFSETCLIPRGN 40000, then a square", 0, 0, 100, 100);
    /* Error 87 on the screen and a window's DC, every DIB record. */
    for (k = 0; k < 2; k++) {
        stretch_variant(k ? "BITBLT at its size, window" : "BITBLT at its size, screen", 76, 0, 0,
                        100, 60, k ? WINDOW : SCREEN, 100);
        stretch_variant(k ? "BITBLT 1.04, window" : "BITBLT 1.04, screen", 76, 0, 0, 100, 60,
                        k ? WINDOW : SCREEN, 104);
        stretch_variant(k ? "STRETCHBLT at its size, window" : "STRETCHBLT at its size, screen",
                        77, 0, 0, 100, 60, k ? WINDOW : SCREEN, 100);
        stretch_variant(k ? "STRETCHBLT 1.04, window" : "STRETCHBLT 1.04, screen", 77, 0, 0,
                        100, 60, k ? WINDOW : SCREEN, 104);
        stretch_variant(k ? "SETDIBITSTODEVICE at its size, window"
                          : "SETDIBITSTODEVICE at its size, screen",
                        80, 0, 0, 100, 60, k ? WINDOW : SCREEN, 100);
        stretch_variant(k ? "SETDIBITSTODEVICE 1.04, window" : "SETDIBITSTODEVICE 1.04, screen",
                        80, 0, 0, 100, 60, k ? WINDOW : SCREEN, 104);
        stretch_variant(k ? "STRETCHDIBITS at its size, window"
                          : "STRETCHDIBITS at its size, screen",
                        81, 0, 0, 100, 60, k ? WINDOW : SCREEN, 100);
        stretch_variant(k ? "STRETCHDIBITS 1.04, window" : "STRETCHDIBITS 1.04, screen", 81, 0,
                        0, 100, 60, k ? WINDOW : SCREEN, 104);
    }
    /* What sets error 87: the device size against the source's, or the
     * scale. */
    stretch_record("STRETCHDIBITS 4x2 to 8x4, played at half", 4, 2, 8, 4, 50);
    stretch_record("STRETCHDIBITS 4x2 to 8x4, played at its size", 4, 2, 8, 4, 100);
    stretch_record("STRETCHDIBITS 8x4 to 4x2, played twice", 8, 4, 4, 2, 200);
    stretch_record("STRETCHDIBITS 8x4 to 4x2, played at its size", 8, 4, 4, 2, 100);
    stretch_record("STRETCHDIBITS 4x2 to 4x2, played twice", 4, 2, 4, 2, 200);
    /* Mirrored targets and a mapping upside down. */
    mirror = 1;
    stretch_variant("SETDIBITSTODEVICE into a target mirrored across", 80, 0, 0, 100, 60,
                    TOP_DOWN, 100);
    stretch_variant("STRETCHDIBITS into a target mirrored across", 81, 0, 0, 100, 60, TOP_DOWN,
                    100);
    mirror = 2;
    stretch_variant("SETDIBITSTODEVICE into a target upside down", 80, 0, 0, 100, 60, TOP_DOWN,
                    100);
    mirror = 0;
    stretch_variant("SETDIBITSTODEVICE under a mapping upside down", 80, 2, 0, 100, 60, TOP_DOWN,
                    100);
    stretch_variant("STRETCHDIBITS under a mapping upside down", 81, 2, 0, 100, 60, TOP_DOWN,
                    100);
    stretch_variant("STRETCHBLT under a mapping upside down", 77, 2, 0, 100, 60, TOP_DOWN, 100);
    /* POLYPOLYGON16 figures, closed or open, with bounds or without. */
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 16, 0, 0, 0, 0, 2, 8, 4, 4, 10 << 16 | 10, 60 << 16 | 10, 10 << 16 | 60,
        10 << 16 | 10, 70 << 16 | 70, 90 << 16 | 70, 70 << 16 | 90, 70 << 16 | 70);
    play("PolyPolygon16 closed, no bounds", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 16, 10, 10, 90, 90, 2, 8, 4, 4, 10 << 16 | 10, 60 << 16 | 10, 10 << 16 | 60,
        10 << 16 | 10, 70 << 16 | 70, 90 << 16 | 70, 70 << 16 | 90, 70 << 16 | 70);
    play("PolyPolygon16 closed, bounds", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 12, 0, 0, 0, 0, 1, 4, 4, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 60,
        60 << 16 | 10);
    play("PolyPolygon16 open 4 points, no bounds", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 12, 10, 10, 60, 60, 1, 4, 4, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 60,
        60 << 16 | 10);
    play("PolyPolygon16 open 4 points, bounds", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(91, 11, 10, 10, 60, 60, 1, 3, 3, 10 << 16 | 10, 10 << 16 | 60, 60 << 16 | 10);
    play("PolyPolygon16 open 3 points, bounds", 0, 0, 100, 100);
    /* Negative advances past the second character. */
    advances("ExtTextOutW III at 100, dx -40 10 10", 3, back3);
    advances("ExtTextOutW IIII at 100, dx 10 -40 10 10", 4, back4);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 100, 100, 0);
    SetViewportExtEx(dc, 150, 150, 0);
    advances("ExtTextOutW III at 100, dx -40 10 10, scale 1.5", 3, back3);
    advances("ExtTextOutW IIII at 100, dx 10 -40 10 10, scale 1.5", 4, back4);
    SetMapMode(dc, MM_TEXT);
    /* Pattern brushes of small DIBs. */
    pattern("DIB pattern brush 4x8", 4, 8);
    pattern("DIB pattern brush 8x4", 8, 4);
    pattern("DIB pattern brush 8x8", 8, 8);
    pattern("DIB pattern brush 16x16", 16, 16);
    pattern("DIB pattern brush 7x7", 7, 7);
    /* Mapping modes without extents, on devices of several sizes. */
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++)
        for (j = 0; j < sizeof widths / sizeof widths[0]; j++) {
            begin(0, 0, 100, 100);
            wide_mm = widths[j];
            rec(17, 1, modes[i]);
            NULLPEN; BLACKBRUSH;
            if (modes[i] < 7)
                RECTANGLE(10, -10, 200, -200);
            else
                RECTANGLE(10, 10, 51, 51);
            wsprintfA(what, "map mode %d without extents, %ld mm wide", modes[i], widths[j]);
            play(what, 0, 0, 100, 100);
        }
    wide_mm = 320;
    for (i = 0; i < 2; i++) {
        begin(0, 0, 100, 100);
        high_mm = i ? 400 : 330;
        rec(17, 1, 3); NULLPEN; BLACKBRUSH; RECTANGLE(10, -10, 200, -200);
        wsprintfA(what, "MM_HIMETRIC, device %ld mm high", high_mm);
        play(what, 0, 0, 100, 100);
    }
    high_mm = 200;
    /* Headers whose device is 0 or below. */
    for (i = 0; i < 3; i++) {
        begin(0, 0, 100, 100);
        square();
        device_cx = i == 0 ? 0 : i == 1 ? -640 : 640;
        device_cy = i == 2 ? 0 : 400;
        wsprintfA(what, "device %ld by %ld", device_cx, device_cy);
        play(what, 0, 0, 100, 100);
    }
    device_cx = 640;
    device_cy = 400;
    /* Large TrueType text. */
    for (k = 0; k < 2; k++) {
        begin(0, 0, 100, 100);
        font_rec(k ? -200 : -100, 0); SELECT(1);
        text_rec(0, 0, 0, 1, F1, 0);
        play(k ? "Arial 200 HHHH" : "Arial 100 HHHH", 0, 0, 100, 100);
    }
    /* A font with a width of its own into a rectangle of other shape. */
    begin(0, 0, 100, 100);
    font_rec(-20, 0);
    emf[at - 83 + 4] = 30;
    SELECT(1);
    text_rec(10, 10, 0, 1, F1, 0);
    play("Arial 20 width 30, 1 by 1", 0, 0, 100, 100);
    play("Arial 20 width 30, 2 by 1", 0, 0, 200, 100);
    play("Arial 20 width 30, 1 by 2", 0, 0, 100, 200);
    /* Records the code takes its own way with. */
    begin(0, 0, 100, 100);
    PEN(1, 0, 10, 0); SELECT(1);
    rec(59, 0); rec(27, 2, 10, 10); rec(54, 2, 60, 60); rec(60, 0); rec(66, 0);
    BLACKBRUSH; rec(62, 4, 0, 0, 0, 0);
    play("WIDENPATH of a line, filled", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(59, 0); rec(27, 2, 10, 10);
    rec(88, 8, 0, 0, 0, 0, 3, 90 << 16 | 10, 90 << 16 | 90, 10 << 16 | 90);
    rec(60, 0); rec(65, 0); rec(64, 4, 0, 0, 0, 0);
    play("FLATTENPATH of a curve, stroked", 0, 0, 100, 100);
    for (i = 3; i <= 8; i++) {
        begin(0, 0, 100, 100);
        NULLPEN;
        rec(39, 4, 1, i, RED, 2); SELECT(1); RECTANGLE(10, 10, 51, 51);
        wsprintfA(what, "CREATEBRUSHINDIRECT style %lu", i);
        play(what, 0, 0, 100, 100);
    }
    for (i = 1; i <= 5; i++) {
        begin(0, 0, 100, 100);
        rec(30, 4, 10, 10, 51, 51);
        rec(75, 14, 48, i, 32, 1, 1, 16, 30, 30, 70, 70, 30, 30, 70, 70);
        NULLPEN; BLACKBRUSH; RECTANGLE(0, 0, 100, 100);
        wsprintfA(what, "EXTSELECTCLIPRGN mode %lu", i);
        play(what, 0, 0, 100, 100);
    }
    begin(0, 0, 100, 100);
    BLACKBRUSH;
    rec(81, 18, 0, 0, 50, 50, 10, 20, 0, 0, 4, 2, 0, 0, 0, 0, 0, PATCOPY, 40, 60);
    play("STRETCHDIBITS PATCOPY without a DIB", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(76, 23, 0, 0, 50, 50, 10, 10, 41, 41, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 0, 0, 0,
        0);
    play("BITBLT SRCCOPY without a DIB", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(76, 23, 0, 0, 50, 50, 10, 10, 41, 41, SRCCOPY, 0, 0, 0x40000000, 0, 0, F1, 0, 0, 0, 0,
        0, 0, 0, 0);
    play("BITBLT SRCCOPY without a DIB, source scaled 2", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    NULLPEN; BRUSH(0, RED); SELECT(0); RECTANGLE(10, 10, 51, 51);
    play("a brush made as object 0", 0, 0, 100, 100);
    for (i = 0; i < 4; i++) {
        static const DWORD sizes[4] = {4, 10, 0x1000, 0};
        begin(0, 0, 100, 100);
        NULLPEN; BLACKBRUSH;
        rec(43, 4, 10, 10, 51, 51);
        emf[at - 5] = sizes[i];
        BRUSH(1, RED); SELECT(1); RECTANGLE(60, 60, 91, 91);
        wsprintfA(what, "a RECTANGLE record of size %lu", sizes[i]);
        play(what, 0, 0, 100, 100);
    }
    for (i = 0; i < sizeof lones; i++)
        lone(lones[i], 8);
    /* SetEnhMetaFileBits and GetEnhMetaFileA of short headers and files. */
    fresh();
    SetLastError(0);
    e1 = SetEnhMetaFileBits(80, (BYTE *)emf);
    put("SetEnhMetaFileBits of 80 bytes: %d err %lu", e1 != 0, GetLastError());
    if (e1)
        DeleteEnhMetaFile(e1);
    fresh();
    header_file("nBytes 80", 80, 0);
    fresh();
    got = at * 4;
    header_file("short by 4096", got + 4096, 0);
    header_file("short by 5000", got + 5000, 0);
    header_file("short past the next 4 KB", (got + 4096) & ~4095UL, 0);
    header_file("short to the next 4 KB", ((got + 4095) & ~4095UL) - 4, 0);
    fresh();
    f = CreateFileA("C:\\EMFPRB\\W.EMF", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, emf, at * 4, &got, 0);
    SetLastError(0);
    e1 = GetEnhMetaFileA("C:\\EMFPRB\\W.EMF");
    put("file the program has open to write: %d err %lu", e1 != 0, GetLastError());
    if (e1)
        DeleteEnhMetaFile(e1);
    CloseHandle(f);
    DeleteFileA("C:\\EMFPRB\\W.EMF");
    /* What else a held file can't do. */
    fresh();
    f = CreateFileA("C:\\EMFPRB\\B.EMF", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, emf, at * 4, &got, 0);
    CloseHandle(f);
    e1 = GetEnhMetaFileA("C:\\EMFPRB\\B.EMF");
    SetLastError(0);
    got = MoveFileA("C:\\EMFPRB\\B.EMF", "C:\\EMFPRB\\C.EMF");
    put("MoveFile while a handle has it: %lu err %lu", got, GetLastError());
    if (got)
        MoveFileA("C:\\EMFPRB\\C.EMF", "C:\\EMFPRB\\B.EMF");
    SetLastError(0);
    k = (int)OpenFile("C:\\EMFPRB\\B.EMF", &of, OF_DELETE);
    put("OpenFile OF_DELETE while a handle has it: %d err %lu", k, GetLastError());
    put("  the file is there after it: %d",
        GetFileAttributesA("C:\\EMFPRB\\B.EMF") != 0xFFFFFFFF);
    DeleteEnhMetaFile(e1);
    DeleteFileA("C:\\EMFPRB\\B.EMF");
    /* DeleteMetaFile of other handles. */
    SetLastError(0);
    k = DeleteMetaFile((HMETAFILE)GetStockObject(BLACK_BRUSH));
    put("DeleteMetaFile of a stock brush: %d err %lu", k, GetLastError());
    brush = CreateSolidBrush(RED);
    SetLastError(0);
    k = DeleteMetaFile((HMETAFILE)brush);
    put("DeleteMetaFile of a brush: %d err %lu", k, GetLastError());
    DeleteObject(brush);
    SetLastError(0);
    k = DeleteMetaFile((HMETAFILE)brush);
    put("DeleteMetaFile of a deleted brush: %d err %lu", k, GetLastError());
    /* The clipboard and its metafiles. */
    fresh();
    e1 = made();
    e2 = made();
    e3 = made();
    put("clipboard open: %d", OpenClipboard(0));
    EmptyClipboard();
    SetClipboardData(CF_ENHMETAFILE, e1);
    SetClipboardData(CF_DSPENHMETAFILE, e1);
    SetClipboardData(CF_ENHMETAFILE, e2);
    put("one in both formats, the first replaced: %lu %lu", alive(e1), alive(e2));
    SetClipboardData(CF_DSPENHMETAFILE, e3);
    put("the second replaced too: %lu %lu %lu", alive(e1), alive(e2), alive(e3));
    EmptyClipboard();
    put("emptied: %lu %lu %lu", alive(e1), alive(e2), alive(e3));
    fresh();
    f = CreateFileA("C:\\EMFPRB\\B.EMF", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, emf, at * 4, &got, 0);
    CloseHandle(f);
    e1 = GetEnhMetaFileA("C:\\EMFPRB\\B.EMF");
    SetClipboardData(CF_ENHMETAFILE, e1);
    SetLastError(0);
    got = DeleteFileA("C:\\EMFPRB\\B.EMF");
    put("file on the clipboard, DeleteFile: %lu err %lu", got, GetLastError());
    EmptyClipboard();
    SetLastError(0);
    got = DeleteFileA("C:\\EMFPRB\\B.EMF");
    put("file after EmptyClipboard, DeleteFile: %lu err %lu, alive %lu", got, GetLastError(),
        alive(e1));
    CloseClipboard();
    /* Ordinals. */
    for (i = 0; i < sizeof ordinals / sizeof ordinals[0]; i++)
        put("ordinal %u %s: %d", ordinals[i].ordinal, ordinals[i].name,
            GetProcAddress(gdi, (LPCSTR)(DWORD)ordinals[i].ordinal) ==
                GetProcAddress(gdi, ordinals[i].name));
    /* OffsetRgn and OffsetClipRgn far out. */
    for (i = 0; i < sizeof offsets / sizeof offsets[0]; i++) {
        rgn = CreateRectRgn(0, 0, 10, 10);
        k = OffsetRgn(rgn, offsets[i], 0);
        GetRgnBox(rgn, &box);
        put("OffsetRgn by %ld: %d box %ld,%ld-%ld,%ld", offsets[i], k, box.left, box.top,
            box.right, box.bottom);
        DeleteObject(rgn);
        SelectClipRgn(dc, 0);
        IntersectClipRect(dc, 0, 0, 10, 10);
        k = OffsetClipRgn(dc, offsets[i], 0);
        j = GetClipBox(dc, &box);
        put("OffsetClipRgn by %ld: %d clip %lu %ld,%ld-%ld,%ld", offsets[i], k, j, box.left,
            box.top, box.right, box.bottom);
        SelectClipRgn(dc, 0);
    }
    more_evidence();
    (void)font;
}

/* Rows of a SETDIBITSTODEVICE record's DIB, top-down and banded, and
 * IPicture::Render of a metafile: from the review of #4241. */
static void review_tests(void)
{
    PICTDESC desc;
    IPicture *pic = 0;
    HRESULT hr;
    OLE_XSIZE_HIMETRIC w = 0;
    OLE_YSIZE_HIMETRIC ht = 0;
    dib_rows("SetDIBitsToDevice bottom-up, all", 0, 0, 4, 0, 4);
    dib_rows("SetDIBitsToDevice bottom-up, rows 0-1", 0, 0, 2, 0, 4);
    dib_rows("SetDIBitsToDevice bottom-up, rows 2-3", 0, 2, 2, 0, 4);
    dib_rows("SetDIBitsToDevice bottom-up, band 1-2", 0, 1, 2, 1, 2);
    dib_rows("SetDIBitsToDevice bottom-up, band 1-2, row 1", 0, 1, 1, 1, 2);
    dib_rows("SetDIBitsToDevice top-down, all", 1, 0, 4, 0, 4);
    dib_rows("SetDIBitsToDevice top-down, rows 0-1", 1, 0, 2, 0, 4);
    dib_rows("SetDIBitsToDevice top-down, rows 2-3", 1, 2, 2, 0, 4);
    dib_rows("SetDIBitsToDevice top-down, band 1-2", 1, 1, 2, 1, 2);
    dib_rows("SetDIBitsToDevice top-down, band 1-2, row 1", 1, 1, 1, 1, 2);
    top_down_calls();
    blit_record("STRETCHBLT bottom-up DIB at its size", 77, 0, 0);
    blit_record("STRETCHBLT top-down DIB at its size", 77, 1, 0);
    blit_record("STRETCHBLT bottom-up DIB at its size, bottom-up target", 77, 0, 1);
    blit_record("STRETCHBLT top-down DIB at its size, bottom-up target", 77, 1, 1);
    blit_record("BITBLT bottom-up DIB", 76, 0, 0);
    blit_record("BITBLT top-down DIB", 76, 1, 0);
    blit_record("BITBLT bottom-up DIB, bottom-up target", 76, 0, 1);
    blit_record("BITBLT top-down DIB, bottom-up target", 76, 1, 1);
    begin(0, 0, 100, 100);
    square();
    memset(&desc, 0, sizeof desc);
    desc.cbSizeofstruct = sizeof desc;
    desc.picType = PICTYPE_ENHMETAFILE;
    desc.emf.hemf = made();
    hr = OleCreatePictureIndirect(&desc, &picture_iid, TRUE, (void **)&pic);
    if (hr != S_OK || !pic) {
        put("OleCreatePictureIndirect of a metafile: %08lX", hr);
        return;
    }
    IPicture_get_Width(pic, &w);
    IPicture_get_Height(pic, &ht);
    put("picture of a metafile: %ld by %ld", w, ht);
    render("Render all, y up", pic, 0, ht, w, -ht);
    render("Render all, y down", pic, 0, 0, w, ht);
    render("Render left half, y up", pic, 0, ht, w / 2, -ht);
    render("Render right half, y up", pic, w / 2, ht, w / 2, -ht);
    render("Render top half, y up", pic, 0, ht, w, -ht / 2);
    render("Render twice its size, y up", pic, 0, ht, 2 * w, -2 * ht);
    {
        /* Mirrored targets, prcWBounds and a mapped DC (the evidence
         * pass on #4241). */
        RECT bounds = {0, 0, 100, 100};
        clear();
        hr = IPicture_Render(pic, dc, 100, 0, -100, 100, 0, ht, w, -ht, 0);
        drawn("Render to a width of -100", (int)hr, 0);
        clear();
        hr = IPicture_Render(pic, dc, 0, 100, 100, -100, 0, ht, w, -ht, 0);
        drawn("Render to a height of -100", (int)hr, 0);
        clear();
        hr = IPicture_Render(pic, dc, 0, 0, 100, 100, 0, ht, w, -ht, &bounds);
        drawn("Render with prcWBounds", (int)hr, 0);
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 200, 200, 0);
        SetViewportExtEx(dc, 100, 100, 0);
        clear();
        hr = IPicture_Render(pic, dc, 0, 0, 200, 200, 0, ht, w, -ht, 0);
        drawn("Render into a DC at half", (int)hr, 0);
        SetMapMode(dc, MM_TEXT);
    }
    IPicture_Release(pic);
}

static void game_tests(void)
{
    static const WCHAR is[20] = {'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I',
                                 'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I', 'I'};
    static const INT dx[20] = {7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7};
    int a, b, c;
    HFONT font, old;
    SetLastError(0);
    a = SetBkMode(dc, 0);
    b = SetBkMode(dc, 0);
    c = GetBkMode(dc);
    put("SetBkMode 0 from opaque: %d, again: %d, err %lu, mode %d", a, b, GetLastError(), c);
    SetLastError(0);
    a = SetBkMode(dc, 3);
    put("SetBkMode 3: %d, err %lu, mode %d", a, GetLastError(), GetBkMode(dc));
    {
        static const DWORD modes[] = {3, 5, 0x10002, 0x10001, 0xFFFFFFFF};
        DWORD i;
        for (i = 0; i < sizeof modes / sizeof *modes; i++) {
            SetBkMode(dc, OPAQUE);
            SetLastError(0);
            a = SetBkMode(dc, modes[i]);
            put("SetBkMode %lX from opaque: %d, err %lu, mode %d", modes[i], a, GetLastError(),
                GetBkMode(dc));
        }
    }
    SetBkMode(dc, OPAQUE);
    begin(0, 0, 100, 100);
    rec(18, 1, 0); square();
    play("SETBKMODE 0", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(18, 1, 0); rec(18, 1, 0); square();
    play("SETBKMODE 0 twice", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    rec(18, 1, 3); square();
    play("SETBKMODE 3", 0, 0, 100, 100);
    begin(0, 0, 100, 100);
    font_rec(-20, 0); SELECT(1); spaced_rec(20, 7);
    play("20 letters 7 apart, scale 1", 0, 0, 100, 100);
    play("20 letters 7 apart, scale 1.04", 0, 0, 104, 104);
    play("20 letters 7 apart, scale 1.5", 0, 0, 150, 150);
    font = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
    old = SelectObject(dc, font);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 100, 100, 0);
    SetViewportExtEx(dc, 104, 104, 0);
    clear();
    SetLastError(0);
    a = ExtTextOutW(dc, 10, 10, 0, 0, is, 20, dx);
    drawn("ExtTextOutW of 20 letters 7 apart, scale 1.04", a, GetLastError());
    SetMapMode(dc, MM_TEXT);
    SelectObject(dc, old);
    DeleteObject(font);
}

/* The program's path and the metafile's (review of #4241): whether a path
 * the metafile leaves open stays, and what playback does to a path the
 * program has open. Then ExtTextOutW with a negative advance. */
static void path_and_dx_tests(void)
{
    static const WCHAR ii[2] = {'I', 'I'};
    static const INT back[2] = {-40, 10};
    HFONT font, old;
    int a, n;
    begin(0, 0, 100, 100);
    rec(59, 0); rec(27, 2, 10, 10); rec(54, 2, 60, 60);
    play("path left open", 0, 0, 100, 100);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  GetPath after it: %d err %lu", n, GetLastError());
    SelectObject(dc, GetStockObject(BLACK_BRUSH));
    clear();
    a = Rectangle(dc, 10, 10, 51, 51);
    drawn("  Rectangle after it", a, GetLastError());
    SetLastError(0);
    a = EndPath(dc);
    n = GetPath(dc, 0, 0, 0);
    put("  EndPath after it: %d, GetPath %d err %lu", a, n, GetLastError());
    AbortPath(dc);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("GetPath with no path: %d err %lu", n, GetLastError());
    BeginPath(dc);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("GetPath with an open path: %d err %lu", n, GetLastError());
    AbortPath(dc);
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
    BeginPath(dc);
    MoveToEx(dc, 5, 80, 0);
    LineTo(dc, 95, 80);
    begin(0, 0, 100, 100);
    square();
    play("square while the program's path is open", 0, 0, 100, 100);
    a = EndPath(dc);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  EndPath %d, GetPath %d err %lu", a, n, GetLastError());
    clear();
    a = StrokePath(dc);
    drawn("  StrokePath of it", a, GetLastError());
    BeginPath(dc);
    MoveToEx(dc, 5, 80, 0);
    LineTo(dc, 95, 80);
    begin(0, 0, 100, 100);
    rec(59, 0); rec(27, 2, 10, 10); rec(54, 2, 60, 10); rec(60, 0); rec(68, 0);
    play("BEGINPATH, ENDPATH, ABORTPATH while the program's path is open", 0, 0, 100, 100);
    a = EndPath(dc);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  EndPath %d, GetPath %d err %lu", a, n, GetLastError());
    clear();
    a = StrokePath(dc);
    drawn("  StrokePath of it", a, GetLastError());
    AbortPath(dc);
    font = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
    old = SelectObject(dc, font);
    clear();
    a = ExtTextOutW(dc, 100, 10, 0, 0, ii, 2, back);
    drawn("ExtTextOutW II at 100, dx -40 10", a, GetLastError());
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 100, 100, 0);
    SetViewportExtEx(dc, 150, 150, 0);
    clear();
    a = ExtTextOutW(dc, 100, 10, 0, 0, ii, 2, back);
    drawn("ExtTextOutW II at 100, dx -40 10, scale 1.5", a, GetLastError());
    SetViewportExtEx(dc, 100, 150, 0);
    clear();
    a = ExtTextOutW(dc, 100, 10, 0, 0, ii, 2, back);
    drawn("ExtTextOutW II at 100, dx -40 10, scale 1 by 1.5", a, GetLastError());
    SetViewportExtEx(dc, 100, 100, 0);
    clear();
    a = ExtTextOutW(dc, 100, 10, 0, 0, ii, 2, back);
    drawn("ExtTextOutW II at 100, dx -40 10, anisotropic 1 by 1", a, GetLastError());
    SetViewportExtEx(dc, -100, 100, 0);
    SetViewportOrgEx(dc, 200, 0, 0);
    clear();
    a = ExtTextOutW(dc, 100, 10, 0, 0, ii, 2, back);
    drawn("ExtTextOutW II at 100, dx -40 10, x mirrored", a, GetLastError());
    SetViewportOrgEx(dc, 0, 0, 0);
    SetMapMode(dc, MM_TEXT);
    SelectObject(dc, old);
    DeleteObject(font);
    /* The program's path and the metafile's records that use or add to
     * one. */
    SelectObject(dc, GetStockObject(BLACK_PEN));
    SelectObject(dc, GetStockObject(BLACK_BRUSH));
    BeginPath(dc);
    MoveToEx(dc, 10, 10, 0);
    LineTo(dc, 60, 10);
    LineTo(dc, 60, 60);
    CloseFigure(dc);
    EndPath(dc);
    begin(0, 0, 100, 100);
    rec(62, 4, 0, 0, 100, 100);
    play("FILLPATH of the program's closed path", 0, 0, 100, 100);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  GetPath after it: %d err %lu", n, GetLastError());
    begin(0, 0, 100, 100);
    rec(64, 4, 0, 0, 100, 100);
    play("STROKEPATH of the program's closed path", 0, 0, 100, 100);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  GetPath after it: %d err %lu", n, GetLastError());
    AbortPath(dc);
    BeginPath(dc);
    MoveToEx(dc, 5, 80, 0);
    LineTo(dc, 95, 80);
    begin(0, 0, 100, 100);
    rec(27, 2, 10, 10); rec(54, 2, 60, 60);
    play("MOVETOEX and LINETO while the program's path is open", 0, 0, 100, 100);
    a = EndPath(dc);
    SetLastError(0);
    n = GetPath(dc, 0, 0, 0);
    put("  EndPath %d, GetPath %d err %lu", a, n, GetLastError());
    AbortPath(dc);
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
}

/* ---- The third round: the cases the evidence pass of #4241 asked
 * about. ---- */

/* The answers that differed between runs, five times in one run. */
static void repeats(void)
{
    static const DWORD sizes[4] = {4, 10, 0x1000, 0};
    char what[80];
    HENHMETAFILE h;
    DWORD r, err, n, i;
    for (n = 1; n <= 5; n++) {
        begin(0, 0, 100, 100);
        square();
        h = made();
        SetLastError(0);
        r = GetEnhMetaFileHeader(h, 100, 0);
        err = GetLastError();
        put("run %lu, header no buffer: %lu err %lu", n, r, err);
        SetLastError(0);
        r = GetEnhMetaFileHeader(h, 0, 0);
        err = GetLastError();
        put("run %lu, header of size 0, no buffer: %lu err %lu", n, r, err);
        DeleteEnhMetaFile(h);
        for (i = 0; i < 4; i++) {
            static const DWORD few[4] = {1, 8, 50, 87};
            fresh();
            wsprintfA(what, "run %lu, %lu bytes", n, few[i]);
            bytes_test(what, few[i]);
        }
        for (i = 0; i < 4; i++) {
            begin(0, 0, 100, 100);
            NULLPEN; BLACKBRUSH;
            rec(43, 4, 10, 10, 51, 51);
            emf[at - 5] = sizes[i];
            BRUSH(1, RED); SELECT(1); RECTANGLE(60, 60, 91, 91);
            wsprintfA(what, "run %lu, a RECTANGLE record of size %lu", n, sizes[i]);
            play(what, 0, 0, 100, 100);
        }
    }
}

/* WidenPath of the polyline `line` with `pen`: its answer, every point
 * of the outline with its type, and the pixels FillPath fills. */
static void widen(const char *what, HPEN pen, const POINT *line, int n)
{
    static POINT pts[1000];
    static BYTE types[1000];
    char text[400];
    HGDIOBJ old = SelectObject(dc, pen), brush;
    int i, k, count;
    DWORD err;
    for (k = 0; k < 2; k++) {
        clear();
        BeginPath(dc);
        MoveToEx(dc, line[0].x, line[0].y, 0);
        for (i = 1; i < n; i++)
            LineTo(dc, line[i].x, line[i].y);
        EndPath(dc);
        SetLastError(0);
        i = WidenPath(dc);
        err = GetLastError();
        if (k) {
            brush = SelectObject(dc, GetStockObject(BLACK_BRUSH));
            i = FillPath(dc);
            drawn(what, i, err);
            SelectObject(dc, brush);
            break;
        }
        count = GetPath(dc, pts, types, 1000);
        put("%s: %d err %lu points %d", what, i, err, count);
        for (i = 0; i < count; i += 12) {
            text[0] = 0;
            for (k = i; k < count && k < i + 12; k++)
                wsprintfA(text + lstrlenA(text), " %ld,%ld/%d", pts[k].x, pts[k].y, types[k]);
            put("%s, points from %d:%s", what, i, text);
        }
        AbortPath(dc);
        k = 0;
    }
    SelectObject(dc, old);
}

static void widen_tests(void)
{
    static const POINT lines[4][3] = {
        {{20, 20}, {80, 20}}, {{20, 20}, {80, 50}}, {{20, 20}, {60, 60}},
        {{20, 20}, {80, 20}, {80, 70}}};
    static const char *names[4] = {"across", "slanted", "at 45", "a corner"};
    static const int widths[] = {1, 2, 3, 4, 5, 6, 7, 10, 11, 20};
    static const DWORD ends[3] = {PS_ENDCAP_FLAT | PS_JOIN_MITER, PS_ENDCAP_SQUARE | PS_JOIN_BEVEL,
                                  PS_ENDCAP_ROUND | PS_JOIN_ROUND};
    static const char *end_names[3] = {"flat, mitred", "square, bevelled", "round, round"};
    LOGBRUSH lb = {BS_SOLID, 0, 0};
    char what[100];
    HPEN pen;
    int i, w, e;
    /* More widths of round pens, for the shape of their ends. */
    for (i = 0; i < 3; i += 2)
        for (w = 8; w <= 40; w++) {
            if (w == 10 || w == 11 || w == 20 || (w > 20 && w % 5))
                continue;
            pen = CreatePen(PS_SOLID, w, 0);
            wsprintfA(what, "WidenPath %s, CreatePen %d wide", names[i], w);
            widen(what, pen, lines[i], 2);
            DeleteObject(pen);
        }
    for (i = 0; i < 4; i++) {
        for (w = 0; w < (int)(sizeof widths / sizeof *widths); w++) {
            pen = CreatePen(PS_SOLID, widths[w], 0);
            wsprintfA(what, "WidenPath %s, CreatePen %d wide", names[i], widths[w]);
            widen(what, pen, lines[i], i == 3 ? 3 : 2);
            DeleteObject(pen);
        }
        for (e = 0; e < 3; e++)
            for (w = 1; w <= 10; w += 9) {
                pen = ExtCreatePen(PS_GEOMETRIC | PS_SOLID | ends[e], w, &lb, 0, 0);
                wsprintfA(what, "WidenPath %s, ExtCreatePen %s %d wide", names[i], end_names[e],
                          w);
                widen(what, pen, lines[i], i == 3 ? 3 : 2);
                DeleteObject(pen);
            }
    }
}

/* The first row's and first column's colours at x, y of the target dc,
 * `w` by `h`. */
static void edges(const char *what, int ret, int x, int y, int w, int h)
{
    char text[1000];
    int i;
    GdiFlush();
    wsprintfA(text, "%s: %d, across", what, ret);
    for (i = 0; i < w && i < 64; i++)
        wsprintfA(text + lstrlenA(text), " %06lX", pixel(x + i, y));
    lstrcatA(text, ", down");
    for (i = 0; i < h && i < 64; i++)
        wsprintfA(text + lstrlenA(text), " %06lX", pixel(x, y + i));
    put("%s", text);
}

/* An icon and a bitmap of 32 by 32 whose pixel x, y is red x * 8 and
 * green y * 8, copied, loaded and drawn at other sizes. */
static void icon_tests(void)
{
    static const int sizes[][2] = {{16, 16}, {24, 24}, {20, 20}, {32, 16}, {16, 32}, {48, 48},
                                   {64, 64}, {11, 13}, {8, 8}};
    static const int modes[4] = {BLACKONWHITE, WHITEONBLACK, COLORONCOLOR, HALFTONE};
    static BYTE file[22 + 40 + 32 * 32 * 3 + 32 * 4];
    static BYTE white[32 * 4];
    HDC sdc = GetDC(0), mdc = CreateCompatibleDC(sdc), cdc = CreateCompatibleDC(sdc);
    HBITMAP color, mask, copy;
    HGDIOBJ old, old2;
    ICONINFO ii;
    HICON icon, other;
    HANDLE f;
    DWORD got, *d;
    BYTE *b;
    char what[100];
    int x, y, i, k;
    color = CreateCompatibleBitmap(sdc, 32, 32);
    old = SelectObject(mdc, color);
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++)
            SetPixel(mdc, x, y, RGB(x * 8, y * 8, 0));
    SelectObject(mdc, old);
    memset(white, 0, sizeof white);
    mask = CreateBitmap(32, 32, 1, 1, white);
    ii.fIcon = TRUE;
    ii.xHotspot = ii.yHotspot = 16;
    ii.hbmMask = mask;
    ii.hbmColor = color;
    icon = CreateIconIndirect(&ii);
    clear();
    k = DrawIconEx(dc, 100, 100, icon, 32, 32, 0, 0, DI_NORMAL);
    edges("gradient icon at its size", k, 100, 100, 32, 32);
    for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
        other = (HICON)CopyImage(icon, IMAGE_ICON, sizes[i][0], sizes[i][1], 0);
        clear();
        k = DrawIconEx(dc, 100, 100, other, sizes[i][0], sizes[i][1], 0, 0, DI_NORMAL);
        wsprintfA(what, "CopyImage of the icon to %d by %d", sizes[i][0], sizes[i][1]);
        edges(what, other != 0 && k, 100, 100, sizes[i][0], sizes[i][1]);
        DestroyIcon(other);
        copy = (HBITMAP)CopyImage(color, IMAGE_BITMAP, sizes[i][0], sizes[i][1], 0);
        old = SelectObject(cdc, copy);
        clear();
        k = BitBlt(dc, 100, 100, sizes[i][0], sizes[i][1], cdc, 0, 0, SRCCOPY);
        wsprintfA(what, "CopyImage of the bitmap to %d by %d", sizes[i][0], sizes[i][1]);
        edges(what, copy != 0 && k, 100, 100, sizes[i][0], sizes[i][1]);
        SelectObject(cdc, old);
        DeleteObject(copy);
    }
    for (i = 0; i < 4; i++) {
        SetStretchBltMode(dc, modes[i]);
        clear();
        k = DrawIconEx(dc, 100, 100, icon, 16, 16, 0, 0, DI_NORMAL);
        wsprintfA(what, "DrawIconEx 32 to 16 in stretch mode %d", modes[i]);
        edges(what, k, 100, 100, 16, 16);
        clear();
        k = DrawIconEx(dc, 100, 100, icon, 48, 48, 0, 0, DI_NORMAL);
        wsprintfA(what, "DrawIconEx 32 to 48 in stretch mode %d", modes[i]);
        edges(what, k, 100, 100, 48, 48);
    }
    SetStretchBltMode(dc, BLACKONWHITE);
    /* The same pixels as a file: an icon of 24 bits, then a bitmap. */
    memset(file, 0, sizeof file);
    file[2] = 1;
    file[4] = 1;
    file[6] = 32;
    file[7] = 32;
    file[10] = 1;
    file[12] = 24;
    d = (DWORD *)(file + 14);
    d[0] = 40 + 32 * 32 * 3 + 32 * 4;
    d[1] = 22;
    d = (DWORD *)(file + 22);
    d[0] = 40;
    d[1] = 32;
    d[2] = 64;
    d[3] = 24 << 16 | 1;
    b = file + 62;
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++) {
            /* Bottom-up rows of blue, green, red. */
            b[((31 - y) * 32 + x) * 3 + 1] = (BYTE)(y * 8);
            b[((31 - y) * 32 + x) * 3 + 2] = (BYTE)(x * 8);
        }
    f = CreateFileA("C:\\EMFPRB\\T.ICO", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, file, sizeof file, &got, 0);
    CloseHandle(f);
    /* A BITMAPFILEHEADER of 14 bytes, then the header and pixels. */
    memset(file, 0, 14);
    file[0] = 'B';
    file[1] = 'M';
    *(DWORD *)(file + 2) = 14 + 40 + 32 * 32 * 3;
    *(DWORD *)(file + 10) = 14 + 40;
    memcpy(file + 14, file + 22, 40);
    *(DWORD *)(file + 22) = 32;
    memcpy(file + 54, file + 62, 32 * 32 * 3);
    f = CreateFileA("C:\\EMFPRB\\T.BMP", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, file, 14 + 40 + 32 * 32 * 3, &got, 0);
    CloseHandle(f);
    for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
        other = (HICON)LoadImageA(0, "C:\\EMFPRB\\T.ICO", IMAGE_ICON, sizes[i][0], sizes[i][1],
                                  LR_LOADFROMFILE);
        clear();
        k = DrawIconEx(dc, 100, 100, other, sizes[i][0], sizes[i][1], 0, 0, DI_NORMAL);
        wsprintfA(what, "LoadImage of the icon file at %d by %d", sizes[i][0], sizes[i][1]);
        edges(what, other != 0 && k, 100, 100, sizes[i][0], sizes[i][1]);
        DestroyIcon(other);
        for (k = 0; k < 2; k++) {
            copy = (HBITMAP)LoadImageA(0, "C:\\EMFPRB\\T.BMP", IMAGE_BITMAP, sizes[i][0],
                                       sizes[i][1],
                                       LR_LOADFROMFILE | (k ? LR_CREATEDIBSECTION : 0));
            old2 = SelectObject(cdc, copy);
            clear();
            x = BitBlt(dc, 100, 100, sizes[i][0], sizes[i][1], cdc, 0, 0, SRCCOPY);
            wsprintfA(what, "LoadImage of the bitmap file%s at %d by %d",
                      k ? " as a DIB section" : "", sizes[i][0], sizes[i][1]);
            edges(what, copy != 0 && x, 100, 100, sizes[i][0], sizes[i][1]);
            SelectObject(cdc, old2);
            DeleteObject(copy);
        }
    }
    DestroyIcon(icon);
    DeleteObject(color);
    DeleteObject(mask);
    DeleteDC(cdc);
    DeleteDC(mdc);
    ReleaseDC(0, sdc);
}

/* StretchDIBits of the API at another size and at its own, and
 * SetDIBitsToDevice, on each kind of target: the error each leaves. */
static void stretch_calls(void)
{
    static const char *targets[5] = {"a top-down section", "a bottom-up section", "a bitmap",
                                     "the screen", "a window"};
    static DWORD header[10 + 256] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static const int sizes[][2] = {{4, 2}, {8, 4}, {2, 1}, {4, -2}, {-4, 2}, {5, 2}};
    static BYTE pixels[64];
    BITMAPINFO bi;
    HDC target, other = 0, screen;
    HBITMAP made_bitmap = 0;
    HGDIOBJ old = 0;
    HWND window = 0;
    void *b;
    char what[120];
    int t, i, depth, k, d;
    DWORD err;
    for (i = 0; i < 64; i++)
        pixels[i] = (BYTE)(i * 37);
    for (i = 0; i < 256; i++)
        header[10 + i] = i * 0x010101;
    for (t = 0; t < 5; t++) {
        target = dc;
        other = 0;
        if (t == 1) {
            memset(&bi, 0, sizeof bi);
            bi.bmiHeader.biSize = sizeof bi.bmiHeader;
            bi.bmiHeader.biWidth = 100;
            bi.bmiHeader.biHeight = 100;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 24;
            other = target = CreateCompatibleDC(0);
            made_bitmap = CreateDIBSection(other, &bi, DIB_RGB_COLORS, &b, 0, 0);
            old = SelectObject(other, made_bitmap);
        } else if (t == 2) {
            screen = GetDC(0);
            other = target = CreateCompatibleDC(screen);
            made_bitmap = CreateCompatibleBitmap(screen, 100, 100);
            old = SelectObject(other, made_bitmap);
            ReleaseDC(0, screen);
        } else if (t == 3) {
            target = GetDC(0);
        } else if (t == 4) {
            window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0,
                                     0, GetModuleHandleA(0), 0);
            target = GetDC(window);
        }
        for (d = 0; d < 6; d++) {
            static const int depths[6] = {1, 4, 8, 16, 24, 32};
            depth = depths[d];
            header[3] = depth << 16 | 1;
            header[8] = depth <= 8 ? 1 << depth : 0;
            for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
                SetLastError(0);
                k = StretchDIBits(target, 10, 10, sizes[i][0], sizes[i][1], 0, 0, 4, 2, pixels,
                                  (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
                err = GetLastError();
                wsprintfA(what, "API StretchDIBits into %s, %d bits, 4 by 2 to %d by %d",
                          targets[t], depth, sizes[i][0], sizes[i][1]);
                put("%s: %d err %lu", what, k, err);
            }
            SetLastError(0);
            k = SetDIBitsToDevice(target, 10, 10, 4, 2, 0, 0, 0, 2, pixels, (BITMAPINFO *)header,
                                  DIB_RGB_COLORS);
            err = GetLastError();
            put("API SetDIBitsToDevice into %s, %d bits: %d err %lu", targets[t], depth, k, err);
            header[2] = -2;
            SetLastError(0);
            k = StretchDIBits(target, 10, 10, 8, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                              DIB_RGB_COLORS, SRCCOPY);
            err = GetLastError();
            put("API StretchDIBits of a top-down DIB into %s, %d bits, 4 by 2 to 8 by 4: %d err %lu",
                targets[t], depth, k, err);
            header[2] = 2;
        }
        if (other) {
            SelectObject(other, old);
            DeleteObject(made_bitmap);
            DeleteDC(other);
        } else if (t == 3) {
            ReleaseDC(0, target);
        } else if (t == 4) {
            ReleaseDC(window, target);
            DestroyWindow(window);
        }
    }
    header[3] = 24 << 16 | 1;
    header[8] = 0;
}

static void box_of(const char *what, int ret, HRGN r)
{
    RECT box;
    int kind;
    memset(&box, 0, sizeof box);
    kind = r ? GetRgnBox(r, &box) : -1;
    put("%s: %d kind %d box %ld,%ld-%ld,%ld", what, ret, kind, box.left, box.top, box.right,
        box.bottom);
}

/* Regions and the mapping past 16 bits, by values whose low 16 bits are
 * 0x8000 or more, and the calls that move or scale. */
static void sixteen_bit_tests(void)
{
    static const LONG values[] = {40000, -40000, 0x18000, 0x1000A, 32767, 32768, -32768, -32769,
                                  65535, 70000};
    static const LONG moves[][3] = {{30000, 30010, 5000}, {32000, 32700, 1000},
                                    {-30000, -29990, -5000}, {0, 10, 40000}, {0, 10, 0x18000},
                                    {0, 10, 70000}, {-10, 10, 32767}};
    static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD pixels[8] = {0xFF, 0xFF00, 0xFF0000, 0, 0xFF, 0xFF00, 0xFF0000, 0};
    char what[120];
    POINT pts[4], pt;
    SIZE sz;
    RECT rc;
    HRGN r;
    LONG v;
    int i, k;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i++) {
        v = values[i];
        SetMapMode(dc, MM_ANISOTROPIC);
        SetLastError(0);
        k = SetViewportExtEx(dc, v, v, 0);
        GetViewportExtEx(dc, &sz);
        put("SetViewportExtEx %ld: %d err %lu ext %ld,%ld", v, k, GetLastError(), sz.cx, sz.cy);
        SetLastError(0);
        k = SetWindowExtEx(dc, v, v, 0);
        GetWindowExtEx(dc, &sz);
        put("SetWindowExtEx %ld: %d err %lu ext %ld,%ld", v, k, GetLastError(), sz.cx, sz.cy);
        SetViewportExtEx(dc, 1, 1, 0);
        SetWindowExtEx(dc, 1, 1, 0);
        SetLastError(0);
        k = ScaleViewportExtEx(dc, v, 1, v, 1, 0);
        GetViewportExtEx(dc, &sz);
        put("ScaleViewportExtEx 1 by %ld: %d err %lu ext %ld,%ld", v, k, GetLastError(), sz.cx,
            sz.cy);
        SetLastError(0);
        k = ScaleWindowExtEx(dc, v, 1, v, 1, 0);
        GetWindowExtEx(dc, &sz);
        put("ScaleWindowExtEx 1 by %ld: %d err %lu ext %ld,%ld", v, k, GetLastError(), sz.cx,
            sz.cy);
        SetMapMode(dc, MM_TEXT);
        SetLastError(0);
        k = SetViewportOrgEx(dc, v, v, 0);
        GetViewportOrgEx(dc, &pt);
        put("SetViewportOrgEx %ld: %d err %lu org %ld,%ld", v, k, GetLastError(), pt.x, pt.y);
        SetLastError(0);
        k = SetWindowOrgEx(dc, v, v, 0);
        GetWindowOrgEx(dc, &pt);
        put("SetWindowOrgEx %ld: %d err %lu org %ld,%ld", v, k, GetLastError(), pt.x, pt.y);
        SetViewportOrgEx(dc, 0, 0, 0);
        SetWindowOrgEx(dc, 0, 0, 0);
        SetLastError(0);
        k = OffsetViewportOrgEx(dc, v, v, 0);
        GetViewportOrgEx(dc, &pt);
        put("OffsetViewportOrgEx %ld: %d err %lu org %ld,%ld", v, k, GetLastError(), pt.x, pt.y);
        SetLastError(0);
        k = OffsetWindowOrgEx(dc, v, v, 0);
        GetWindowOrgEx(dc, &pt);
        put("OffsetWindowOrgEx %ld: %d err %lu org %ld,%ld", v, k, GetLastError(), pt.x, pt.y);
        SetViewportOrgEx(dc, 30000, 0, 0);
        k = OffsetViewportOrgEx(dc, 30000, 0, 0);
        GetViewportOrgEx(dc, &pt);
        put("OffsetViewportOrgEx 30000 from 30000: %d org %ld,%ld", k, pt.x, pt.y);
        SetViewportOrgEx(dc, 0, 0, 0);
        SetWindowOrgEx(dc, 0, 0, 0);
        r = CreateRectRgn(0, 0, v, 10);
        wsprintfA(what, "CreateRectRgn 0,0-%ld,10", v);
        box_of(what, r != 0, r);
        if (r)
            DeleteObject(r);
        SetRect(&rc, 0, 0, v, 10);
        r = CreateRectRgnIndirect(&rc);
        wsprintfA(what, "CreateRectRgnIndirect 0,0-%ld,10", v);
        box_of(what, r != 0, r);
        if (r) {
            k = SetRectRgn(r, 5, 0, v, 10);
            wsprintfA(what, "SetRectRgn 5,0-%ld,10", v);
            box_of(what, k, r);
            DeleteObject(r);
        }
        r = CreateEllipticRgn(0, 0, v, 10);
        wsprintfA(what, "CreateEllipticRgn 0,0-%ld,10", v);
        box_of(what, r != 0, r);
        if (r)
            DeleteObject(r);
        r = CreateRoundRectRgn(0, 0, v, 10, 4, 4);
        wsprintfA(what, "CreateRoundRectRgn 0,0-%ld,10", v);
        box_of(what, r != 0, r);
        if (r)
            DeleteObject(r);
        pts[0].x = 0, pts[0].y = 0, pts[1].x = v, pts[1].y = 0;
        pts[2].x = v, pts[2].y = 10, pts[3].x = 0, pts[3].y = 10;
        r = CreatePolygonRgn(pts, 4, ALTERNATE);
        wsprintfA(what, "CreatePolygonRgn to x %ld", v);
        box_of(what, r != 0, r);
        if (r)
            DeleteObject(r);
        /* StretchDIBits' destination y, width and height. */
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, v, 8, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        wsprintfA(what, "StretchDIBits at y %ld, 8 by 4", v);
        drawn(what, k, GetLastError());
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, 10, v, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        wsprintfA(what, "StretchDIBits at 10,10, %ld by 4", v);
        drawn(what, k, GetLastError());
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, 10, 8, v, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        wsprintfA(what, "StretchDIBits at 10,10, 8 by %ld", v);
        drawn(what, k, GetLastError());
        /* The mapping records with the value, then a square. */
        for (k = 9; k <= 12; k++) {
            begin(0, 0, 100, 100);
            rec(17, 1, 8);
            rec(k, 2, v, v);
            square();
            wsprintfA(what, "record %d of %ld, then a square", k, v);
            play(what, 0, 0, 100, 100);
        }
    }
    for (i = 0; i < (int)(sizeof moves / sizeof *moves); i++) {
        r = CreateRectRgn(moves[i][0], 0, moves[i][1], 10);
        k = OffsetRgn(r, moves[i][2], 0);
        wsprintfA(what, "OffsetRgn of %ld,0-%ld,10 by %ld", moves[i][0], moves[i][1],
                  moves[i][2]);
        box_of(what, k, r);
        DeleteObject(r);
        r = CreateEllipticRgn(moves[i][0], 0, moves[i][1], 10);
        k = OffsetRgn(r, moves[i][2], 0);
        wsprintfA(what, "OffsetRgn of an ellipse %ld,0-%ld,10 by %ld", moves[i][0], moves[i][1],
                  moves[i][2]);
        box_of(what, k, r);
        DeleteObject(r);
        r = CreateRectRgn(moves[i][0], 0, moves[i][1], 10);
        SelectClipRgn(dc, r);
        DeleteObject(r);
        k = OffsetClipRgn(dc, moves[i][2], 0);
        GetClipBox(dc, &rc);
        put("OffsetClipRgn of %ld,0-%ld,10 by %ld: %d clip %ld,%ld-%ld,%ld", moves[i][0],
            moves[i][1], moves[i][2], k, rc.left, rc.top, rc.right, rc.bottom);
        SelectClipRgn(dc, 0);
    }
    r = CreateRectRgn(0, 0, 10, 10);
    SelectClipRgn(dc, r);
    DeleteObject(r);
    OffsetClipRgn(dc, 20000, 0);
    k = OffsetClipRgn(dc, 20000, 0);
    GetClipBox(dc, &rc);
    put("OffsetClipRgn by 20000 twice: %d clip %ld,%ld-%ld,%ld", k, rc.left, rc.top, rc.right,
        rc.bottom);
    SelectClipRgn(dc, 0);
}

/* SetDIBitsToDevice of a band of a DIB of 8 rows, 1 wide, at (10, 20):
 * what it returns and the rows it draws. */
static void set_band(const char *what, int top_down, DWORD ys, DWORD cy, DWORD start,
                     DWORD lines)
{
    static const DWORD rows[8] = {0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF, 0xFF00FF, 0xFFFF00,
                                  0x000080, 0x008000};
    DWORD header[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    char line[300];
    int ret, y;
    DWORD err;
    header[2] = top_down ? -8 : 8;
    clear();
    SetLastError(0);
    ret = SetDIBitsToDevice(dc, 10, 20, 1, cy, 0, ys, start, lines, rows + start,
                            (BITMAPINFO *)header, DIB_RGB_COLORS);
    err = GetLastError();
    GdiFlush();
    wsprintfA(line, "%s: %d err %lu, rows 16-31", what, ret, err);
    for (y = 16; y < 32; y++)
        wsprintfA(line + lstrlenA(line), " %06lX", pixel(10, y));
    put("%s", line);
}

static void band_tests(void)
{
    static const DWORD cases[][4] = {{3, 2, 0, 4}, {0, 4, 4, 3}, {2, 6, 4, 4}, {5, 3, 0, 8},
                                     {1, 6, 2, 3}, {0, 8, 2, 2}, {6, 2, 1, 7}, {0, 3, 5, 3}};
    char what[120];
    int i, t;
    for (t = 0; t < 2; t++)
        for (i = 0; i < (int)(sizeof cases / sizeof *cases); i++) {
            wsprintfA(what, "API SetDIBitsToDevice %s, ys %lu cy %lu start %lu lines %lu",
                      t ? "top-down" : "bottom-up", cases[i][0], cases[i][1], cases[i][2],
                      cases[i][3]);
            set_band(what, t, cases[i][0], cases[i][1], cases[i][2], cases[i][3]);
        }
}

/* MSVFW32's DrawDib calls: whether they're all there. */
static int load_draw_dib(void)
{
    HMODULE vfw = LoadLibraryA("MSVFW32.DLL");
    draw_dib_open = (DrawDibOpenFn)GetProcAddress(vfw, "DrawDibOpen");
    draw_dib_draw = (DrawDibDrawFn)GetProcAddress(vfw, "DrawDibDraw");
    draw_dib_close = (DrawDibCloseFn)GetProcAddress(vfw, "DrawDibClose");
    put("MSVFW32: %d", draw_dib_open && draw_dib_draw && draw_dib_close);
    if (!draw_dib_open || !draw_dib_draw || !draw_dib_close) {
        draw_dib_draw = 0;
        return 0;
    }
    return 1;
}

/* DrawDibDraw shrinking and growing, as the sweeps do, into the DIB
 * section in each stretch mode. */
static void draw_dib_tests(void)
{
    static const int sources[] = {4, 5, 8, 13};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *names[2] = {"COLORONCOLOR", "BLACKONWHITE"};
    char what[80];
    int m, i, s, d, dir;
    if (!load_draw_dib())
        return;
    for (m = 0; m < 2; m++) {
        SetStretchBltMode(dc, modes[m]);
        for (i = 0; i < 4; i++) {
            s = sources[i];
            for (d = 1; d <= 2 * s; d++)
                for (dir = 0; dir < 2; dir++) {
                    wsprintfA(what, "DrawDibDraw sweep %s %s", names[m],
                              dir ? "down" : "across");
                    sweep_into(dc, 2, what, s, d, dir, 0);
                }
        }
    }
    SetStretchBltMode(dc, BLACKONWHITE);
}

/* The printer: Windows 98 SE's HP LaserJet Series II driver, printing to
 * a file. Run in a thread of its own, so that a driver that doesn't come
 * back doesn't stop the probe. */
static int printer_ok;

/* The printer the probe installs, or where that can't be done, as in
 * rust-dos, the default printer. */
static char printer_name[64] = "Probe printer";

/* The printer's DC with a page open, or 0. */
static HDC open_printer(void)
{
    DOCINFOA di;
    HDC p = CreateDCA(0, printer_name, 0, 0);
    if (!p)
        return 0;
    memset(&di, 0, sizeof di);
    di.cbSize = sizeof di;
    di.lpszDocName = "probe";
    di.lpszOutput = "C:\\EMFPRB\\P.PRN";
    if (StartDoc(p, &di) <= 0 || StartPage(p) <= 0) {
        DeleteDC(p);
        return 0;
    }
    return p;
}

static void close_printer(HDC p)
{
    if (!p)
        return;
    EndPage(p);
    EndDoc(p);
    DeleteDC(p);
}

static DWORD WINAPI printer_thread(void *unused)
{
    static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD pixels[8] = {0xFF, 0xFF00, 0xFF0000, 0, 0xFF, 0xFF00, 0xFF0000, 0};
    DOCINFOA di;
    HANDLE f;
    DWORD err;
    int k;
    DRIVER_INFO_3A info;
    PRINTER_INFO_2A pi;
    HANDLE added;
    (void)unused;
    /* Installed as Windows 98 SE's Add Printer would: the driver's
     * files are in the system folder (README, "Other desktops and the
     * printer"). */
    memset(&info, 0, sizeof info);
    info.pName = "HP LaserJet Series II";
    info.pDriverPath = "HPPCL.DRV";
    info.pDataFile = "HPPCL.DRV";
    info.pConfigFile = "HPPCL.DRV";
    info.pHelpFile = "UNIDRV.HLP";
    info.pDependentFiles = "UNIDRV.DLL\0ICONLIB.DLL\0FINSTALL.DLL\0FINSTALL.HLP\0";
    info.pDefaultDataType = "RAW";
    {
        HMODULE w = LoadLibraryA("WINSPOOL.DRV");
        if (!w || !GetProcAddress(w, "AddPrinterDriverA")) {
            char *c;
            GetProfileStringA("windows", "device", "", printer_name, sizeof printer_name);
            for (c = printer_name; *c && *c != ','; c++)
                ;
            *c = 0;
            put("printer: no AddPrinterDriverA, the default printer instead");
            goto make;
        }
    }
    put("printer: adding the driver");
    SetLastError(0);
    k = AddPrinterDriverA(0, 3, (BYTE *)&info);
    put("printer AddPrinterDriver: %d err %lu", k, GetLastError());
    memset(&pi, 0, sizeof pi);
    pi.pPrinterName = "Probe printer";
    pi.pPortName = "FILE:";
    pi.pDriverName = "HP LaserJet Series II";
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    SetLastError(0);
    added = AddPrinterA(0, 2, (BYTE *)&pi);
    put("printer AddPrinter: %d err %lu", added != 0, GetLastError());
    if (added)
        ClosePrinter(added);
make:
    put("printer: making its DC");
    SetLastError(0);
    printer = CreateDCA(0, printer_name, 0, 0);
    put("printer CreateDC: %d err %lu", printer != 0, GetLastError());
    if (!printer)
        return 0;
    put("printer caps: technology %d bits %d planes %d raster %X size %d,%d", 
        GetDeviceCaps(printer, TECHNOLOGY), GetDeviceCaps(printer, BITSPIXEL),
        GetDeviceCaps(printer, PLANES), GetDeviceCaps(printer, RASTERCAPS),
        GetDeviceCaps(printer, HORZRES), GetDeviceCaps(printer, VERTRES));
    memset(&di, 0, sizeof di);
    di.cbSize = sizeof di;
    di.lpszDocName = "probe";
    di.lpszOutput = "C:\\EMFPRB\\P.PRN";
    SetLastError(0);
    k = StartDoc(printer, &di);
    put("printer StartDoc: %d err %lu", k, GetLastError());
    if (k <= 0) {
        DeleteDC(printer);
        printer = 0;
        return 0;
    }
    SetLastError(0);
    k = StartPage(printer);
    put("printer StartPage: %d err %lu", k, GetLastError());
    SetLastError(0);
    err = GetPixel(printer, 10, 10);
    put("printer GetPixel: %08lX err %lu", err, GetLastError());
    put("printer stretch mode: %d", GetStretchBltMode(printer));
    SetLastError(0);
    k = StretchDIBits(printer, 10, 10, 4, 2, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                      DIB_RGB_COLORS, SRCCOPY);
    err = GetLastError();
    put("printer API StretchDIBits at its size: %d err %lu", k, err);
    SetLastError(0);
    k = StretchDIBits(printer, 10, 10, 40, 20, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                      DIB_RGB_COLORS, SRCCOPY);
    err = GetLastError();
    put("printer API StretchDIBits 10 times: %d err %lu", k, err);
    stretch_variant("printer BITBLT at its size", 76, 0, 0, 100, 60, PRINTER, 100);
    stretch_variant("printer BITBLT 1.04", 76, 0, 0, 100, 60, PRINTER, 104);
    stretch_variant("printer STRETCHBLT 1.04", 77, 0, 0, 100, 60, PRINTER, 104);
    stretch_variant("printer SETDIBITSTODEVICE at its size", 80, 0, 0, 100, 60, PRINTER, 100);
    stretch_variant("printer STRETCHDIBITS at its size", 81, 0, 0, 100, 60, PRINTER, 100);
    stretch_variant("printer STRETCHDIBITS 1.04", 81, 0, 0, 100, 60, PRINTER, 104);
    stretch_variant("printer STRETCHDIBITS 1.04, mapping and palette", 81, 1, 1, 100, 60,
                    PRINTER, 104);
    k = EndPage(printer);
    put("printer EndPage: %d", k);
    k = EndDoc(printer);
    put("printer EndDoc: %d", k);
    printer_ok = 1;
    DeleteDC(printer);
    printer = 0;
    f = CreateFileA("C:\\EMFPRB\\P.PRN", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    put("printer file: %d bytes %lu", f != INVALID_HANDLE_VALUE, GetFileSize(f, 0));
    CloseHandle(f);
    return 0;
}

/* Pages of the printer `name` with black squares and a blit from the
 * printer into its own DC or another DC of it: the file's size and sum,
 * and each page byte for byte (the Canon's lines "page C"). Three times over. */
static void printer_self_pages(const char *name)
{
    int k, rep;
    for (rep = 0; rep < 3; rep++)
        for (k = 0; k < 20; k++) {
            static const char *page[20] = {
                "a black square", "it copied with BitBlt",
                "it copied with StretchBlt at twice its size",
                "a second square drawn where the copy goes",
                "both squares, white paper copied onto the second with BitBlt",
                "both squares, white paper copied onto the second with StretchBlt mirrored",
                "both squares, another DC of the printer copied onto the second with BitBlt",
                "both squares, white paper copied onto the second with BitBlt NOTSRCCOPY",
                "a square at 0,200 copied to 100,200 in its rows with BitBlt",
                "both squares, white paper stretched onto the second from half its size",
                "both squares, white paper copied onto the second with BitBlt SRCAND",
                "both squares, another DC of the printer stretched onto the second",
                "a square at 0,200, white paper of its rows copied onto it with BitBlt",
                "a square, another DC of the printer copied onto blank paper with BitBlt",
                "a square, another DC of the printer stretched onto blank paper",
                "a square, another DC that drew a square copied onto blank paper",
                "a square, another DC of the printer copied onto blank paper with NOTSRCCOPY",
                "both squares, another DC of the printer copied onto the second with SRCPAINT",
                "a square, another DC of the printer copied onto blank paper with SRCPAINT",
                "a square, another DC of the printer copied onto blank paper mirrored"};
            HDC p = CreateDCA(0, name, 0, 0), other = 0;
            DOCINFOA di;
            HANDLE f;
            DWORD size = 0, sum = 0, got;
            unsigned char buf[512];
            memset(&di, 0, sizeof di);
            di.cbSize = sizeof di;
            di.lpszDocName = "probe";
            di.lpszOutput = "C:\\EMFPRB\\P.PRN";
            if (!p || StartDoc(p, &di) <= 0 || StartPage(p) <= 0) {
                put("printer %s page %d with %s: no printer", name, rep, page[k]);
                if (p)
                    DeleteDC(p);
                continue;
            }
            if (k == 8 || k == 12)
                PatBlt(p, 0, 200, 40, 40, BLACKNESS);
            else
                PatBlt(p, 0, 0, 40, 40, BLACKNESS);
            if ((k >= 3 && k <= 7) || (k >= 9 && k <= 11) || k == 17)
                PatBlt(p, 200, 200, 40, 40, BLACKNESS);
            if (k == 1)
                BitBlt(p, 200, 200, 40, 40, p, 0, 0, SRCCOPY);
            else if (k == 2)
                StretchBlt(p, 200, 200, 80, 80, p, 0, 0, 40, 40, SRCCOPY);
            else if (k == 4)
                BitBlt(p, 200, 200, 40, 40, p, 500, 500, SRCCOPY);
            else if (k == 5)
                StretchBlt(p, 240, 200, -40, 40, p, 500, 500, 40, 40, SRCCOPY);
            else if (k == 6 || k == 11 || (k >= 13 && k <= 19)) {
                other = CreateDCA(0, name, 0, 0);
                if (k == 15 && other)
                    PatBlt(other, 0, 0, 40, 40, BLACKNESS);
                if (k == 6 || k == 13 || k == 15)
                    BitBlt(p, 200, 200, 40, 40, other, 0, 0, SRCCOPY);
                else if (k == 16)
                    BitBlt(p, 200, 200, 40, 40, other, 0, 0, NOTSRCCOPY);
                else if (k == 17 || k == 18)
                    BitBlt(p, 200, 200, 40, 40, other, 0, 0, SRCPAINT);
                else if (k == 19)
                    StretchBlt(p, 240, 200, -40, 40, other, 0, 0, 40, 40, SRCCOPY);
                else
                    StretchBlt(p, 200, 200, 40, 40, other, 0, 0, 20, 20, SRCCOPY);
                if (other)
                    DeleteDC(other);
            } else if (k == 7)
                BitBlt(p, 200, 200, 40, 40, p, 500, 500, NOTSRCCOPY);
            else if (k == 8)
                BitBlt(p, 100, 200, 40, 40, p, 0, 200, SRCCOPY);
            else if (k == 9)
                StretchBlt(p, 200, 200, 40, 40, p, 500, 500, 20, 20, SRCCOPY);
            else if (k == 10)
                BitBlt(p, 200, 200, 40, 40, p, 500, 500, SRCAND);
            else if (k == 12)
                BitBlt(p, 0, 200, 40, 40, p, 300, 200, SRCCOPY);
            EndPage(p);
            EndDoc(p);
            DeleteDC(p);
            f = CreateFileA("C:\\EMFPRB\\P.PRN", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0,
                            0);
            if (f != INVALID_HANDLE_VALUE) {
                static BYTE page_bytes[16384];
                while (ReadFile(f, buf, sizeof buf, &got, 0) && got) {
                    DWORD n;
                    for (n = 0; n < got; n++) {
                        sum = sum * 31 + buf[n];
                        if (size + n < sizeof page_bytes)
                            page_bytes[size + n] = buf[n];
                    }
                    size += got;
                }
                CloseHandle(f);
                /* Each page byte for byte. */
                if (size <= sizeof page_bytes) {
                    DWORD o, n;
                    for (o = 0; o < size; o += 48) {
                        char hex[120];
                        int h = 0;
                        for (n = o; n < size && n < o + 48; n++)
                            h += wsprintfA(hex + h, "%02X", page_bytes[n]);
                        put("page %s%d.%d bytes %04lX: %s",
                            lstrcmpA(name, "Colour probe printer") ? "" : "C", rep, k, o, hex);
                    }
                }
            }
            put("printer %s page %d with %s: file %d bytes %lu sum %08lX", name, rep, page[k],
                f != INVALID_HANDLE_VALUE, size, sum);
        }
}

/* Blits from each printer into the other's DC. */
static void printer_cross(const char *from_name, const char *to_name)
{
    int k;
    for (k = 0; k < 3; k++) {
        HDC from = CreateDCA(0, from_name, 0, 0), to = CreateDCA(0, to_name, 0, 0);
        BOOL r;
        DWORD a;
        SetLastError(0);
        if (k == 0)
            r = BitBlt(to, 10, 10, 4, 4, from, 0, 0, SRCCOPY);
        else if (k == 1)
            r = StretchBlt(to, 10, 10, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
        else
            r = StretchBlt(to, 14, 10, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
        a = GetLastError();
        put("%s from %s into %s (DCs %d %d): %d err %lu",
            k == 0 ? "BitBlt" : k == 1 ? "StretchBlt at another size" : "StretchBlt mirrored",
            from_name, to_name, from != 0, to != 0, r, a);
        if (to)
            DeleteDC(to);
        if (from)
            DeleteDC(from);
    }
}

static void printer_tests(void)
{
    DWORD id;
    HANDLE t = CreateThread(0, 0, printer_thread, 0, 0, &id);
    if (WaitForSingleObject(t, 120000) != WAIT_OBJECT_0) {
        put("printer: no answer in 2 minutes");
        TerminateThread(t, 0);
        printer = 0;
    }
    CloseHandle(t);
}

/* BitBlt from a printer's DC at its size and StretchBlt from it at
 * another size and mirrored into new memory DCs, then StretchDIBits at
 * another size: whether that counts as the DC's first stretch. From the
 * evidence pass of #4509. `name` is the printer's. */
static HDC first_target(int t);
static DWORD first_call(HDC to, int bits, int w, int h);
static void first_done(HDC to);
static HDC section_dc(int bpp, HBITMAP *made);
static void printer_first(const char *name)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const char *what[6] = {"BitBlt from a printer", "StretchBlt from a printer at another size",
                                  "StretchBlt from a printer mirrored",
                                  "StretchBlt from a printer at its size",
                                  "StretchBlt from a printer shrinking",
                                  "StretchBlt from a printer across only"};
    int t, k;
    {
        HDC p = CreateDCA(0, name, 0, 0);
        put("printer %s: DC %d bits %d planes %d", name, p != 0, p ? GetDeviceCaps(p, BITSPIXEL) : 0,
            p ? GetDeviceCaps(p, PLANES) : 0);
        if (p)
            DeleteDC(p);
    }
    for (t = 0; t < 8; t++)
        for (k = 0; k < 6; k++) {
            static const int bpp[4] = {1, 8, 16, 32};
            HDC from = CreateDCA(0, name, 0, 0), to;
            HBITMAP made = 0;
            DWORD a, b;
            BOOL r;
            to = t < 4 ? first_target(t) : section_dc(bpp[t - 4], &made);
            SetLastError(0);
            if (k == 0)
                r = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            else if (k == 1)
                r = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else if (k == 2)
                r = StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else if (k == 3)
                r = StretchBlt(to, 0, 0, 4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else if (k == 4)
                r = StretchBlt(to, 0, 0, 2, 2, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = StretchBlt(to, 0, 0, 8, 4, from, 0, 0, 4, 4, SRCCOPY);
            a = GetLastError();
            if (from)
                DeleteDC(from);
            b = first_call(to, 24, 5, 2);
            if (t < 4)
                put("first %s into %s (its DC %d): %d err %lu, then StretchDIBits 5 by 2 %lu",
                    what[k], targets[t], from != 0, r, a, b);
            else
                put("first %s into a section of %d bits (its DC %d): %d err %lu, then StretchDIBits "
                    "5 by 2 %lu",
                    what[k], bpp[t - 4], from != 0, r, a, b);
            if (t < 4)
                first_done(to);
            else {
                DeleteDC(to);
                DeleteObject(made);
            }
        }
    /* What a blit from the printer leaves in the target: its pixel 1,1
     * after the target was made black and white. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 3; k++) {
            COLORREF px[2];
            BOOL r[2];
            int w;
            for (w = 0; w < 2; w++) {
                HDC from = CreateDCA(0, name, 0, 0), to = first_target(t);
                PatBlt(to, 0, 0, 8, 8, w ? WHITENESS : BLACKNESS);
                if (k == 0)
                    r[w] = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
                else if (k == 1)
                    r[w] = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
                else
                    r[w] = StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
                px[w] = GetPixel(to, 1, 1);
                if (from)
                    DeleteDC(from);
                first_done(to);
            }
            put("pixels after %s into %s: on black %d %06lX, on white %d %06lX", what[k], targets[t],
                r[0], (unsigned long)px[0], r[1], (unsigned long)px[1]);
        }
    /* The one that draws, with other raster operations, and with SRCCOPY
     * after the target's text and background colours were set. */
    for (t = 2; t < 4; t++)
        for (k = 0; k < 4; k++) {
            static const DWORD rops[4] = {NOTSRCCOPY, SRCINVERT, SRCPAINT, SRCCOPY};
            static const char *names[4] = {"NOTSRCCOPY", "SRCINVERT", "SRCPAINT",
                                           "SRCCOPY, text red, background green"};
            COLORREF px[2];
            BOOL r[2];
            int w;
            for (w = 0; w < 2; w++) {
                HDC from = CreateDCA(0, name, 0, 0), to = first_target(t);
                PatBlt(to, 0, 0, 8, 8, w ? WHITENESS : BLACKNESS);
                if (k == 3) {
                    SetTextColor(to, RGB(255, 0, 0));
                    SetBkColor(to, RGB(0, 255, 0));
                }
                r[w] = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, rops[k]);
                px[w] = GetPixel(to, 1, 1);
                if (from)
                    DeleteDC(from);
                first_done(to);
            }
            put("pixels after StretchBlt from a printer at another size, %s, into %s: on black %d "
                "%06lX, on white %d %06lX",
                names[k], targets[t], r[0], (unsigned long)px[0], r[1], (unsigned long)px[1]);
        }
    /* A blit from the printer into a display DC CreateDC makes, another
     * DC of the same printer, and a memory DC made compatible with the
     * printer, its bitmap too. */
    for (t = 0; t < 3; t++)
        for (k = 0; k < 3; k++) {
            static const char *into[3] = {"a display DC", "another DC of it",
                                          "a memory DC compatible with it"};
            HDC from = CreateDCA(0, name, 0, 0), to;
            HBITMAP bm = 0, old = 0;
            BOOL r;
            DWORD a, b = 0;
            if (t == 0)
                to = CreateDCA("DISPLAY", 0, 0, 0);
            else if (t == 1)
                to = CreateDCA(0, name, 0, 0);
            else {
                to = CreateCompatibleDC(from);
                bm = CreateCompatibleBitmap(from, 64, 64);
                old = SelectObject(to, bm);
            }
            SetLastError(0);
            if (k == 0)
                r = BitBlt(to, 10, 10, 4, 4, from, 0, 0, SRCCOPY);
            else if (k == 1)
                r = StretchBlt(to, 10, 10, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = StretchBlt(to, 14, 10, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            a = GetLastError();
            if (t == 2)
                b = first_call(to, 24, 5, 2);
            put("%s from a printer into %s: %d err %lu%s%lu",
                k == 0 ? "BitBlt" : k == 1 ? "StretchBlt at another size" : "StretchBlt mirrored",
                into[t], r, a, t == 2 ? ", then StretchDIBits 5 by 2 " : "", b);
            if (bm) {
                SelectObject(to, old);
                DeleteObject(bm);
            }
            if (to)
                DeleteDC(to);
            if (from)
                DeleteDC(from);
        }
    /* A blit from a printer DC that was deleted. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 3; k++) {
            HDC from = CreateDCA(0, name, 0, 0), to = first_target(t);
            BOOL r;
            DWORD a, b;
            DeleteDC(from);
            SetLastError(0);
            if (k == 2)
                r = StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = k ? StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY)
                      : BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            a = GetLastError();
            b = first_call(to, 24, 5, 2);
            put("first %s from a deleted printer DC into %s: %d err %lu, then StretchDIBits 5 by 2 "
                "%lu",
                k == 2 ? "StretchBlt mirrored" : k ? "StretchBlt at another size" : "BitBlt",
                targets[t], r, a, b);
            first_done(to);
        }
    /* A blit from the printer into the printer's own DC and into a
     * window's. */
    for (k = 0; k < 6; k++) {
        HDC from = CreateDCA(0, name, 0, 0), to = from;
        HWND window = 0;
        BOOL r;
        DWORD a;
        if (k >= 3) {
            window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, 0, 0,
                                     GetModuleHandleA(0), 0);
            to = GetDC(window);
        }
        SetLastError(0);
        if (k % 3 == 0)
            r = BitBlt(to, 10, 10, 4, 4, from, 0, 0, SRCCOPY);
        else if (k % 3 == 1)
            r = StretchBlt(to, 10, 10, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
        else
            r = StretchBlt(to, 14, 10, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
        a = GetLastError();
        put("%s from a printer into %s: %d err %lu",
            k % 3 == 0 ? "BitBlt" : k % 3 == 1 ? "StretchBlt at another size" : "StretchBlt mirrored",
            k < 3 ? "its own DC" : "a window", r, a);
        if (window) {
            ReleaseDC(window, to);
            DestroyWindow(window);
        }
        if (from)
            DeleteDC(from);
    }
}

/* A colour printer, the Canon Bubble-Jet BJC-4000 of Windows 98 SE's
 * own cabinets (CANON800.DRV and the UNIDRV files, README, "Other
 * desktops and the printer"), added as the LaserJet is. */
static void colour_printer(void)
{
    DRIVER_INFO_3A info;
    PRINTER_INFO_2A pi;
    HANDLE added;
    int k;
    {
        HMODULE w = LoadLibraryA("WINSPOOL.DRV");
        if (!w || !GetProcAddress(w, "AddPrinterDriverA")) {
            put("colour printer: no AddPrinterDriverA");
            return;
        }
    }
    memset(&info, 0, sizeof info);
    info.pName = "Canon Bubble-Jet BJC-4000";
    info.pDriverPath = "CANON800.DRV";
    info.pDataFile = "CANON800.DRV";
    info.pConfigFile = "CANON800.DRV";
    info.pHelpFile = "UNIDRV.HLP";
    info.pDependentFiles = "UNIDRV.DLL\0DMCOLOR.DLL\0ICONLIB.DLL\0";
    info.pDefaultDataType = "RAW";
    SetLastError(0);
    k = AddPrinterDriverA(0, 3, (BYTE *)&info);
    put("colour printer AddPrinterDriver: %d err %lu", k, GetLastError());
    memset(&pi, 0, sizeof pi);
    pi.pPrinterName = "Colour probe printer";
    pi.pPortName = "FILE:";
    pi.pDriverName = "Canon Bubble-Jet BJC-4000";
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    SetLastError(0);
    added = AddPrinterA(0, 2, (BYTE *)&pi);
    put("colour printer AddPrinter: %d err %lu", added != 0, GetLastError());
    if (added)
        ClosePrinter(added);
}

static int palette_changed;

static LRESULT CALLBACK probe_proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_PALETTECHANGED)
        palette_changed++;
    return DefWindowProcA(w, m, wp, lp);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
}

/* A foreground window of the probe's, which counts WM_PALETTECHANGED. */
static HWND probe_window(void)
{
    static HWND w;
    WNDCLASSA wc;
    if (w)
        return w;
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = probe_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "EMFPRBW";
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    RegisterClassA(&wc);
    w = CreateWindowExA(0, "EMFPRBW", "probe", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                        wc.hInstance, 0);
    SetForegroundWindow(w);
    UpdateWindow(w);
    pump();
    return w;
}

/* The four colours of the metafile's palette. */
static const DWORD ours[4] = {0x00102030, 0x00405060, 0x00708090, 0x00A0B0C0};

/* Where the system palette has each of ours, and how many of `fill`'s
 * colours are still in it. */
static void system_palette(const char *what, HDC on)
{
    PALETTEENTRY pe[256];
    char line[200];
    int i, j, kept = 0;
    GetSystemPaletteEntries(on, 0, 256, pe);
    for (i = 0; i < 256; i++)
        kept += pe[i].peGreen == 0x55 && pe[i].peRed >= 10 && pe[i].peRed < 246 &&
                pe[i].peRed + pe[i].peBlue == 255;
    wsprintfA(line, "%s: fill colours kept %d, ours at", what, kept);
    for (j = 0; j < 4; j++) {
        for (i = 0; i < 256; i++)
            if (RGB(pe[i].peRed, pe[i].peGreen, pe[i].peBlue) == ours[j])
                break;
        wsprintfA(line + lstrlenA(line), " %d", i < 256 ? i : -1);
    }
    put("%s, messages %d", line, palette_changed);
}

/* On a desktop of 8 bits a pixel: a palette that fills the system's
 * free entries realized in the foreground, then a metafile whose
 * SELECTPALETTE and REALIZEPALETTE records bring four colours of their
 * own, played into the window's DC, the printer's, and a memory DC. */
static void palette_tests(void)
{
    static DWORD fill[2 + 236];
    static DWORD four[3 + 4];
    HWND w = probe_window();
    HDC wdc = GetDC(w), mem;
    HBITMAP ddb;
    HPALETTE p1, p2, old;
    HENHMETAFILE h;
    RECT rc;
    int i, k, kind;
    DWORD err;
    fill[0] = 0x300 | 236 << 16;
    for (i = 0; i < 236; i++)
        fill[1 + i] = (DWORD)(10 + i) | 0x55 << 8 | (DWORD)(245 - i) << 16;
    p1 = CreatePalette((LOGPALETTE *)fill);
    for (kind = 0; kind < 5; kind++) {
        if (kind == 2 && !printer_ok)
            continue;
        palette_changed = 0;
        old = SelectPalette(wdc, p1, FALSE);
        k = RealizePalette(wdc);
        pump();
        system_palette("fill palette realized", wdc);
        palette_changed = 0;
        if (kind < 3) {
            /* The records: CREATEPALETTE of four, SELECTPALETTE,
             * REALIZEPALETTE, a brush of PALETTEINDEX(2), a square. */
            begin(0, 0, 100, 100);
            rec(49, 6, 1, 0x300 | 4 << 16, ours[0], ours[1], ours[2], ours[3]);
            rec(48, 1, 1);
            rec(52, 0);
            BRUSH(2, 0x01000002); SELECT(2); NULLPEN;
            RECTANGLE(10, 10, 51, 51);
            h = made();
            SetRect(&rc, 0, 0, 100, 100);
            mem = kind == 1 ? CreateCompatibleDC(wdc) : kind == 2 ? open_printer() : wdc;
            /* The memory DC draws on a bitmap of the screen's format,
             * whose pixel the line gives; the printer's can't be read. */
            ddb = kind == 1 ? CreateCompatibleBitmap(wdc, 100, 100) : 0;
            if (ddb)
                SelectObject(mem, ddb);
            SetLastError(0);
            k = PlayEnhMetaFile(mem, h, &rc);
            err = GetLastError();
            pump();
            put("palette metafile into %s: %d err %lu pixel %06lX",
                kind == 0 ? "the window" : kind == 1 ? "a memory DC" : "the printer", k, err,
                kind == 2 ? 0xFFFFFFFF : GetPixel(mem, 20, 20));
            system_palette("after it", wdc);
            if (kind == 1) {
                DeleteDC(mem);
                DeleteObject(ddb);
            }
            else if (kind == 2)
                close_printer(mem);
            DeleteEnhMetaFile(h);
        } else {
            /* The API, as reference: in the background, then not. */
            four[0] = 0x300 | 4 << 16;
            for (i = 0; i < 4; i++)
                four[1 + i] = ours[i];
            p2 = CreatePalette((LOGPALETTE *)four);
            SelectPalette(wdc, p2, kind == 3);
            k = RealizePalette(wdc);
            pump();
            put("API SelectPalette %s, RealizePalette: %d", kind == 3 ? "TRUE" : "FALSE", k);
            system_palette("after it", wdc);
            SelectPalette(wdc, old, FALSE);
            DeleteObject(p2);
        }
        SelectPalette(wdc, old, FALSE);
    }
    ReleaseDC(w, wdc);
    DeleteObject(p1);
}

/* Switch the desktop to `bits` a pixel: whether it is so now. */
static int set_depth(int bits)
{
    DEVMODEA dm;
    PALETTEENTRY pe[256];
    LONG r;
    HDC screen;
    int now, k, i;
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmBitsPerPel = bits;
    dm.dmFields = DM_BITSPERPEL;
    r = ChangeDisplaySettingsA(&dm, 0);
    screen = GetDC(0);
    now = GetDeviceCaps(screen, BITSPIXEL);
    put("ChangeDisplaySettings to %d bits: %ld, now %d", bits, r, now);
    coded8 = now == 8;
    if (coded8) {
        GetSystemPaletteEntries(screen, 0, 256, pe);
        for (k = 0; k < 20; k++) {
            i = k < 10 ? k : 236 + k;
            codes[k] = pe[i].peBlue | pe[i].peGreen << 8 | (DWORD)pe[i].peRed << 16;
        }
    }
    ReleaseDC(0, screen);
    return now == bits;
}

/* DrawDib into the targets of sweep_targets on this desktop, then the
 * palette and the sweeps on desktops of 8, 24 and 32 bits. */
/* StretchDIBits into a monochrome bitmap, and a bottom-up DIB of 1 bit
 * at sizes other than twice its own, into each kind of target: where
 * error 87 is left. From the evidence pass of #4509. */
/* Whether StretchDIBits' error 87 depends on what was drawn into the
 * target before: each case makes its targets anew. */
static HGDIOBJ first_made;
static HDC first_target(int t)
{
    BITMAPINFO bi;
    HDC screen = GetDC(0), to = CreateCompatibleDC(screen);
    void *b;
    if (t <= 1) {
        memset(&bi, 0, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = 100;
        bi.bmiHeader.biHeight = t == 0 ? 100 : -100;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        first_made = CreateDIBSection(to, &bi, DIB_RGB_COLORS, &b, 0, 0);
    } else
        first_made = t == 2 ? CreateCompatibleBitmap(screen, 100, 100)
                            : CreateBitmap(100, 100, 1, 1, 0);
    ReleaseDC(0, screen);
    SelectObject(to, first_made);
    return to;
}

static DWORD first_call(HDC to, int bits, int w, int h)
{
    static DWORD header[10 + 256] = {40, 4, 2, 0, 0, 0, 0, 0, 0, 0};
    static BYTE pixels[64];
    int i;
    for (i = 0; i < 256; i++)
        header[10 + i] = i * 0x010101;
    header[3] = bits << 16 | 1;
    header[8] = bits <= 8 ? 1 << bits : 0;
    SetLastError(0);
    StretchDIBits(to, 10, 10, w, h, 0, 0, 4, 2, pixels, (BITMAPINFO *)header, DIB_RGB_COLORS,
                  SRCCOPY);
    return GetLastError();
}

static void first_done(HDC to)
{
    DeleteDC(to);
    DeleteObject(first_made);
}

/* A metafile of one record of a DIB of 4 by 2 of `bpp` bits (8, 16, 24
 * or 32) at 10,10, made by hand as the others here are (the emulator has
 * no CreateEnhMetaFile yet): `kind` 0 a STRETCHDIBITS drawn at 5 by 2,
 * 2 a BITBLT at its size, 3 a STRETCHBLT at 5 by 2 and 4 a
 * SETDIBITSTODEVICE. Played into 0,0 to 100,100, it draws at its own
 * size. */
static HENHMETAFILE depth_record(int kind, int bpp)
{
    DWORD colours = bpp == 8 ? 256 : 0, bits = bpp == 8 ? 2 : bpp == 16 ? 4 : bpp == 24 ? 6 : 8;
    DWORD table = 40 + 4 * colours, *start, i, b = (DWORD)bpp << 16 | 1;
    begin(0, 0, 100, 100);
    start = emf + at;
    if (kind == 0)
        rec(81, 23, 10, 10, 14, 11, 10, 10, 0, 0, 4, 2, 80, table, 80 + table, 4 * bits, 0,
            SRCCOPY, 5, 2, 40, 4, 2, b, 0);
    else if (kind == 2)
        rec(76, 28, 10, 10, 13, 11, 10, 10, 4, 2, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 100,
            table, 100 + table, 4 * bits, 40, 4, 2, b, 0);
    else if (kind == 3)
        rec(77, 30, 10, 10, 14, 11, 10, 10, 5, 2, SRCCOPY, 0, 0, F1, 0, 0, F1, 0, 0, 0, 0, 108,
            table, 108 + table, 4 * bits, 4, 2, 40, 4, 2, b, 0);
    else
        rec(80, 22, 10, 10, 13, 11, 10, 10, 0, 0, 4, 2, 76, table, 76 + table, 4 * bits, 0, 0,
            2, 40, 4, 2, b, 0);
    /* The rest of the header, the colours and the bits, all 0. */
    start[1] += 4 * (5 + colours + bits);
    for (i = 0; i < 5 + colours + bits; i++)
        emf[at++] = 0;
    if (colours)
        emf[at - bits - colours - 5 + 3] = 256;
    return made();
}

/* `kind` 0 a STRETCHDIBITS of 24 bits drawn at 5 by 2, 1 one of 8 bits,
 * 2 a BITBLT at its size and 3 a STRETCHBLT at 5 by 2 (`depth_record`). */
static HENHMETAFILE first_record(int kind)
{
    return depth_record(kind == 1 ? 0 : kind, kind == 1 ? 8 : 24);
}

static void stretch_first(void)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const int depths[6] = {1, 4, 8, 16, 24, 32};
    HDC to, again;
    HGDIOBJ kept, spare;
    DWORD a, b, c;
    int t, d;
    for (t = 0; t < 4; t++) {
        for (d = 0; d < 6; d++) {
            to = first_target(t);
            a = first_call(to, depths[d], 5, 2);
            b = first_call(to, depths[d], 5, 2);
            c = first_call(to, depths[d], 12, 6);
            put("first StretchDIBits into %s, %d bits, to 5 by 2: err %lu, again %lu, "
                "then 12 by 6 %lu", targets[t], depths[d], a, b, c);
            first_done(to);
        }
        to = first_target(t);
        a = first_call(to, 24, 4, 2);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into %s at its size: err %lu, then 5 by 2 %lu", targets[t], a,
            b);
        first_done(to);
        to = first_target(t);
        a = first_call(to, 8, 5, 2);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into %s of 8 bits: err %lu, then 24 bits %lu", targets[t], a, b);
        first_done(to);
        for (d = 0; d < 4; d++) {
            static const char *kinds[4] = {"STRETCHDIBITS", "STRETCHDIBITS of 8 bits", "BITBLT",
                                           "STRETCHBLT"};
            HENHMETAFILE emf = first_record(d);
            RECT r = {0, 0, 100, 100};
            to = first_target(t);
            SetLastError(0);
            PlayEnhMetaFile(to, emf, &r);
            a = GetLastError();
            SetLastError(0);
            PlayEnhMetaFile(to, emf, &r);
            b = GetLastError();
            c = first_call(to, 24, 5, 2);
            put("first %s record into %s: err %lu, again %lu, then the call %lu", kinds[d],
                targets[t], a, b, c);
            first_done(to);
            to = first_target(t);
            a = first_call(to, 24, 5, 2);
            SetLastError(0);
            PlayEnhMetaFile(to, emf, &r);
            b = GetLastError();
            put("first StretchDIBits into %s, then the %s record: err %lu, then %lu", targets[t],
                kinds[d], a, b);
            first_done(to);
            DeleteEnhMetaFile(emf);
        }
        to = first_target(t);
        a = first_call(to, 24, -5, 2);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into %s mirrored: err %lu, then 5 by 2 %lu", targets[t], a, b);
        first_done(to);
        /* The same bitmap or section in a new DC. */
        to = first_target(t);
        a = first_call(to, 24, 5, 2);
        kept = first_made;
        spare = CreateBitmap(1, 1, 1, 1, 0);
        SelectObject(to, spare);
        again = CreateCompatibleDC(0);
        SelectObject(again, kept);
        b = first_call(again, 24, 5, 2);
        put("first StretchDIBits into %s, then into it in another DC: err %lu, then %lu",
            targets[t], a, b);
        DeleteDC(again);
        DeleteDC(to);
        DeleteObject(kept);
        DeleteObject(spare);
        /* A new bitmap or section of the same kind in the same DC. */
        to = first_target(t);
        a = first_call(to, 24, 5, 2);
        kept = first_made;
        spare = CreateBitmap(1, 1, 1, 1, 0);
        again = first_target(t);
        SelectObject(again, spare);
        DeleteDC(again);
        SelectObject(to, first_made);
        DeleteObject(kept);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into %s, then into another in the same DC: err %lu, then %lu",
            targets[t], a, b);
        DeleteObject(spare);
        first_done(to);
        /* Other drawing first, then a StretchDIBits at another size. */
        for (d = 0; d < 20; d++) {
            static const char *kinds[20] = {"SetDIBitsToDevice at its size",
                                           "a RECTANGLE record", "PatBlt", "Rectangle",
                                           "BitBlt from a bitmap",
                                           "StretchBlt from a bitmap at another size",
                                           "DrawDibDraw at its size",
                                           "DrawDibDraw at another size",
                                           "StretchBlt from a bitmap at its size",
                                           "DrawDibDraw of 8 bits at its size",
                                           "a RECTANGLE record of size 4096",
                                           "a RECTANGLE record of size 0",
                                           "SetDIBitsToDevice ys 7 cy 1 start 0 lines 2",
                                           "SetDIBitsToDevice ys 6 cy 2 start 0 lines 4",
                                           "SetDIBitsToDevice ys 0 cy 8 start 0 lines 8",
                                           "SetDIBitsToDevice ys 0 cy 2 start 0 lines 4",
                                           "SetDIBitsToDevice ys 2 cy 2 start 2 lines 2",
                                           "SetDIBitsToDevice ys 0 cy 4 start 0 lines 8",
                                           "a RECTANGLE record of size 4",
                                           "a RECTANGLE record of size 10"};
            static const DWORD one[10] = {40, 1, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
            static const DWORD white = 0xFFFFFF;
            HDC from;
            HBITMAP fb;
            to = first_target(t);
            SetLastError(0);
            if (d == 0) {
                SetDIBitsToDevice(to, 1, 1, 1, 1, 0, 0, 0, 1, &white, (BITMAPINFO *)one,
                                  DIB_RGB_COLORS);
            } else if (d == 1) {
                HENHMETAFILE emf;
                RECT r = {0, 0, 100, 100};
                begin(0, 0, 100, 100);
                square();
                emf = made();
                PlayEnhMetaFile(to, emf, &r);
                DeleteEnhMetaFile(emf);
            } else if (d == 10 || d == 11 || d >= 18) {
                HENHMETAFILE h;
                RECT r = {0, 0, 100, 100};
                begin(0, 0, 100, 100);
                NULLPEN;
                BLACKBRUSH;
                rec(43, 4, 10, 10, 51, 51);
                emf[at - 5] = d == 10 ? 0x1000 : d == 11 ? 0 : d == 18 ? 4 : 10;
                BRUSH(1, RED);
                SELECT(1);
                RECTANGLE(60, 60, 91, 91);
                h = made();
                PlayEnhMetaFile(to, h, &r);
                DeleteEnhMetaFile(h);
            } else if (d >= 12 && d < 18) {
                static const DWORD rows[8] = {0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF,
                                              0xFF00FF, 0xFFFF00, 0x000080, 0x008000};
                static const DWORD eight[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
                static const DWORD bands[6][4] = {{7, 1, 0, 2}, {6, 2, 0, 4}, {0, 8, 0, 8},
                                                  {0, 2, 0, 4}, {2, 2, 2, 2}, {0, 4, 0, 8}};
                const DWORD *c = bands[d - 12];
                SetDIBitsToDevice(to, 10, 20, 1, c[1], 0, c[0], c[2], c[3], rows + c[2],
                                  (BITMAPINFO *)eight, DIB_RGB_COLORS);
            } else if (d == 2) {
                PatBlt(to, 0, 0, 4, 4, WHITENESS);
            } else if (d == 3) {
                Rectangle(to, 1, 1, 5, 5);
            } else if (d == 6 || d == 7 || d == 9) {
                static DWORD pixels4[4];
                static DWORD four[10 + 256] = {40, 2, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
                HANDLE dd;
                int k;
                if (!draw_dib_draw)
                    continue;
                four[3] = (d == 9 ? 8 : 24) << 16 | 1;
                four[8] = d == 9 ? 256 : 0;
                for (k = 0; k < 256; k++)
                    four[10 + k] = k * 0x010101;
                dd = draw_dib_open();
                draw_dib_draw(dd, to, 0, 0, d == 7 ? 5 : 2, d == 7 ? 3 : 2,
                              (BITMAPINFOHEADER *)four, pixels4, 0, 0, 2, 2, 0);
                draw_dib_close(dd);
            } else {
                from = CreateCompatibleDC(0);
                fb = CreateBitmap(4, 4, 1, 1, 0);
                kept = SelectObject(from, fb);
                if (d == 4)
                    BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
                else if (d == 5)
                    StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
                else
                    StretchBlt(to, 0, 0, 4, 4, from, 0, 0, 4, 4, SRCCOPY);
                SelectObject(from, kept);
                DeleteObject(fb);
                DeleteDC(from);
            }
            a = GetLastError();
            b = first_call(to, 24, 5, 2);
            put("first %s into %s: err %lu, then StretchDIBits 5 by 2 %lu", kinds[d],
                targets[t], a, b);
            first_done(to);
        }
    }
}

/* A memory DC with a DIB section of `bpp` bits, 100 by 100, bottom-up. */
/* Shrinks that merge pixels (BLACKONWHITE, WHITEONBLACK) and one that
 * doesn't (COLORONCOLOR), from DIB sections of 16 bits (5:6:5) and 24
 * bits of 8 by 2 pixels into top-down sections of 1, 4 and 8 bits: the
 * values of the first row, 8 to 4 and 8 to 3 across, 2 to 1 down. */
static void merge_deep(void)
{
    static const DWORD colors[8] = {0xFFFFFF, 0x000000, 0xFF0000, 0x00FF00,
                                    0x0000FF, 0x808080, 0xC0C0C0, 0x404040};
    static const int modes[3] = {BLACKONWHITE, WHITEONBLACK, COLORONCOLOR};
    static const char *mode_names[3] = {"BLACKONWHITE", "WHITEONBLACK", "COLORONCOLOR"};
    int sb, db, m, w, x, y, i;
    for (sb = 0; sb < 2; sb++) {
        DWORD sinfo[10 + 3];
        BYTE *sbits;
        HDC from = CreateCompatibleDC(0);
        HBITMAP sbm;
        int sbpp = sb ? 24 : 16, sstride = sb ? 24 : 16;
        memset(sinfo, 0, sizeof sinfo);
        sinfo[0] = 40;
        sinfo[1] = 8;
        sinfo[2] = (DWORD)-2;
        sinfo[3] = (DWORD)sbpp << 16 | 1;
        if (sbpp == 16) {
            sinfo[4] = BI_BITFIELDS;
            sinfo[10] = 0xF800;
            sinfo[11] = 0x07E0;
            sinfo[12] = 0x001F;
        }
        sbm = CreateDIBSection(from, (BITMAPINFO *)sinfo, DIB_RGB_COLORS, (void **)&sbits, 0, 0);
        if (!sbm) {
            put("merge from %d bits: no section", sbpp);
            DeleteDC(from);
            continue;
        }
        for (y = 0; y < 2; y++)
            for (x = 0; x < 8; x++) {
                DWORD c = colors[y ? 7 - x : x];
                BYTE r = (BYTE)(c >> 16), g = (BYTE)(c >> 8), b = (BYTE)c;
                BYTE *at = sbits + y * sstride + x * (sbpp / 8);
                if (sbpp == 16) {
                    WORD v = (WORD)((r >> 3) << 11 | (g >> 2) << 5 | b >> 3);
                    at[0] = (BYTE)v;
                    at[1] = (BYTE)(v >> 8);
                } else {
                    at[0] = b;
                    at[1] = g;
                    at[2] = r;
                }
            }
        SelectObject(from, sbm);
        for (db = 0; db < 3; db++) {
            static const int dbpp[3] = {1, 4, 8};
            for (m = 0; m < 3; m++)
                for (w = 0; w < 2; w++) {
                    DWORD dinfo[10 + 256];
                    BYTE *dbits;
                    HDC to = CreateCompatibleDC(0);
                    HBITMAP dbm;
                    char line[200];
                    int n = 0, width = w ? 3 : 4, bpp = dbpp[db];
                    memset(dinfo, 0, sizeof dinfo);
                    dinfo[0] = 40;
                    dinfo[1] = 8;
                    dinfo[2] = (DWORD)-1;
                    dinfo[3] = (DWORD)bpp << 16 | 1;
                    dinfo[8] = 1u << bpp;
                    for (i = 0; i < (1 << bpp); i++) {
                        if (bpp == 1)
                            dinfo[10 + i] = i ? 0xFFFFFF : 0;
                        else if (bpp == 4)
                            dinfo[10 + i] = i < 8 ? colors[i] : 0x101010 * i;
                        else
                            dinfo[10 + i] = (DWORD)((i >> 5) * 255 / 7) << 16 |
                                            (DWORD)(((i >> 2) & 7) * 255 / 7) << 8 |
                                            (DWORD)((i & 3) * 255 / 3);
                    }
                    dbm = CreateDIBSection(to, (BITMAPINFO *)dinfo, DIB_RGB_COLORS, (void **)&dbits,
                                           0, 0);
                    SelectObject(to, dbm);
                    memset(dbits, 0, 4);
                    SetStretchBltMode(to, modes[m]);
                    i = StretchBlt(to, 0, 0, width, 1, from, 0, 0, 8, 2, SRCCOPY);
                    for (x = 0; x < width; x++) {
                        int v;
                        if (bpp == 1)
                            v = dbits[0] >> (7 - x) & 1;
                        else if (bpp == 4)
                            v = x & 1 ? dbits[x / 2] & 15 : dbits[x / 2] >> 4;
                        else
                            v = dbits[x];
                        n += wsprintfA(line + n, " %02X", v);
                    }
                    put("merge %s from %d bits 8 by 2 to %d by 1 into a %d-bit section: %d,%s",
                        mode_names[m], sbpp, width, bpp, i, line);
                    DeleteDC(to);
                    DeleteObject(dbm);
                }
        }
        DeleteDC(from);
        DeleteObject(sbm);
    }
}

/* Which source pixels a shrink picks and merges, by how it is called
 * (StretchBlt from a DIB section, StretchDIBits from its bits), which
 * way up the source is, whether the other way shrinks too, and the
 * target's depth (a 24-bit DIB section, an 8-bit one with grey entries
 * i = i,i,i). Source pixel k (counted across, then down from the top)
 * is grey ~(1 << k): a target pixel lists the k whose bit is clear. */
static void pick_matrix(void)
{
    static const int lay[][4] = {{1, 2, 1, 1}, {2, 1, 1, 1}, {4, 2, 2, 1}, {2, 2, 1, 1},
                                 {1, 3, 1, 2}, {2, 3, 1, 2}, {4, 2, 2, 2}, {4, 2, 4, 1},
                                 {1, 4, 1, 2}, {2, 4, 1, 2}, {8, 1, 4, 1}};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    int l, m, up, path, tb, x, y, i;
    for (tb = 0; tb < 2; tb++)
        for (path = 0; path < 2; path++)
            for (up = 0; up < 2; up++)
                for (m = 0; m < 2; m++)
                    for (l = 0; l < (int)(sizeof lay / sizeof lay[0]); l++) {
                        int ws = lay[l][0], hs = lay[l][1], wd = lay[l][2], hd = lay[l][3];
                        DWORD sinfo[10], dinfo[10 + 256];
                        BYTE *sb, *db;
                        HDC from = CreateCompatibleDC(0), to = CreateCompatibleDC(0);
                        HBITMAP sbm, dbm;
                        char line[300];
                        int n, stride = (ws * 3 + 3) & ~3, dbits = tb ? 8 : 24;
                        int dstride = ((16 * dbits / 8) + 3) & ~3;
                        memset(sinfo, 0, sizeof sinfo);
                        sinfo[0] = 40;
                        sinfo[1] = ws;
                        sinfo[2] = up ? (DWORD)hs : (DWORD)-hs;
                        sinfo[3] = 24 << 16 | 1;
                        sbm = CreateDIBSection(from, (BITMAPINFO *)sinfo, DIB_RGB_COLORS,
                                               (void **)&sb, 0, 0);
                        for (y = 0; y < hs; y++)
                            for (x = 0; x < ws; x++) {
                                BYTE g = (BYTE)~(1 << (y * ws + x));
                                BYTE *at = sb + (up ? hs - 1 - y : y) * stride + x * 3;
                                at[0] = at[1] = at[2] = g;
                            }
                        SelectObject(from, sbm);
                        memset(dinfo, 0, sizeof dinfo);
                        dinfo[0] = 40;
                        dinfo[1] = 16;
                        dinfo[2] = (DWORD)-16;
                        dinfo[3] = (DWORD)dbits << 16 | 1;
                        dinfo[8] = tb ? 256 : 0;
                        for (i = 0; i < 256; i++)
                            dinfo[10 + i] = i * 0x010101;
                        dbm = CreateDIBSection(to, (BITMAPINFO *)dinfo, DIB_RGB_COLORS,
                                               (void **)&db, 0, 0);
                        SelectObject(to, dbm);
                        memset(db, 0xFF, dstride * 16);
                        SetStretchBltMode(to, modes[m]);
                        GdiFlush();
                        if (path)
                            StretchDIBits(to, 0, 0, wd, hd, 0, 0, ws, hs, sb, (BITMAPINFO *)sinfo,
                                          DIB_RGB_COLORS, SRCCOPY);
                        else
                            StretchBlt(to, 0, 0, wd, hd, from, 0, 0, ws, hs, SRCCOPY);
                        GdiFlush();
                        n = wsprintfA(line, "pick %s %s into %d bits %s %dx%d to %dx%d:",
                                      path ? "StretchDIBits" : "StretchBlt",
                                      up ? "bottom-up" : "top-down", dbits,
                                      m ? "BLACKONWHITE" : "COLORONCOLOR", ws, hs, wd, hd);
                        for (y = 0; y < hd; y++)
                            for (x = 0; x < wd; x++) {
                                BYTE v = db[y * dstride + x * (dbits / 8)];
                                int k, any = 0;
                                n += wsprintfA(line + n, " ");
                                for (k = 0; k < 8; k++)
                                    if (!(v >> k & 1)) {
                                        n += wsprintfA(line + n, "%d", k);
                                        any = 1;
                                    }
                                if (!any)
                                    n += wsprintfA(line + n, "-");
                            }
                        put("%s", line);
                        DeleteDC(from);
                        DeleteDC(to);
                        DeleteObject(sbm);
                        DeleteObject(dbm);
                    }
}

/* pick_matrix's layouts and more, the other way growing too, from and
 * into a DIB section or a bitmap of the screen's format (`kinds` of
 * them: on the 16-bit desktop such a bitmap keeps 5 bits a channel, so
 * only DIB sections there). */
static void pick_more(int kinds)
{
    static const int lay[][4] = {
        {1, 2, 1, 1}, {2, 1, 1, 1}, {4, 2, 2, 1}, {2, 2, 1, 1}, {1, 3, 1, 2}, {2, 3, 1, 2},
        {4, 2, 2, 2}, {4, 2, 4, 1}, {1, 4, 1, 2}, {2, 4, 1, 2}, {8, 1, 4, 1}, {2, 2, 4, 1},
        {2, 2, 3, 1}, {4, 2, 2, 3}, {2, 2, 1, 3}, {3, 2, 2, 1}, {4, 2, 3, 1}, {4, 2, 1, 1},
        {2, 3, 1, 1}, {2, 2, 1, 2}, {4, 2, 2, 4}, {2, 4, 4, 2}, {2, 4, 3, 2}, {2, 3, 3, 2},
        {1, 2, 2, 1}, {2, 1, 1, 2}};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *kind_names[2] = {"section", "bitmap"};
    int l, m, sk, dk, x, y;
    HDC screen = GetDC(0);
    for (sk = 0; sk < kinds; sk++)
        for (dk = 0; dk < kinds; dk++)
            for (m = 0; m < 2; m++)
                for (l = 0; l < (int)(sizeof lay / sizeof lay[0]); l++) {
                    int ws = lay[l][0], hs = lay[l][1], wd = lay[l][2], hd = lay[l][3];
                    DWORD info[10];
                    BYTE pix[8 * 4 * 3 + 64], *sb, *db;
                    HDC from = CreateCompatibleDC(screen), to = CreateCompatibleDC(screen);
                    HBITMAP sbm, dbm;
                    char line[300];
                    int n, stride = (ws * 3 + 3) & ~3;
                    memset(info, 0, sizeof info);
                    info[0] = 40;
                    info[1] = ws;
                    info[2] = (DWORD)-hs;
                    info[3] = 24 << 16 | 1;
                    memset(pix, 0, sizeof pix);
                    for (y = 0; y < hs; y++)
                        for (x = 0; x < ws; x++) {
                            BYTE *at = pix + y * stride + x * 3;
                            at[0] = at[1] = at[2] = (BYTE)~(1 << (y * ws + x));
                        }
                    if (sk) {
                        sbm = CreateCompatibleBitmap(screen, ws, hs);
                        SelectObject(from, sbm);
                        SetDIBitsToDevice(from, 0, 0, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                                          DIB_RGB_COLORS);
                    } else {
                        sbm = CreateDIBSection(from, (BITMAPINFO *)info, DIB_RGB_COLORS,
                                               (void **)&sb, 0, 0);
                        memcpy(sb, pix, stride * hs);
                        SelectObject(from, sbm);
                    }
                    if (dk)
                        dbm = CreateCompatibleBitmap(screen, 16, 16);
                    else {
                        info[1] = 16;
                        info[2] = (DWORD)-16;
                        dbm = CreateDIBSection(to, (BITMAPINFO *)info, DIB_RGB_COLORS,
                                               (void **)&db, 0, 0);
                    }
                    SelectObject(to, dbm);
                    PatBlt(to, 0, 0, 16, 16, WHITENESS);
                    SetStretchBltMode(to, modes[m]);
                    GdiFlush();
                    StretchBlt(to, 0, 0, wd, hd, from, 0, 0, ws, hs, SRCCOPY);
                    GdiFlush();
                    n = wsprintfA(line, "pick more %s to %s %s %dx%d to %dx%d:", kind_names[sk],
                                  kind_names[dk], m ? "BLACKONWHITE" : "COLORONCOLOR", ws, hs, wd,
                                  hd);
                    for (y = 0; y < hd; y++)
                        for (x = 0; x < wd; x++) {
                            BYTE v = GetBValue(GetPixel(to, x, y));
                            int k, any = 0;
                            n += wsprintfA(line + n, " ");
                            for (k = 0; k < 8; k++)
                                if (!(v >> k & 1)) {
                                    n += wsprintfA(line + n, "%d", k);
                                    any = 1;
                                }
                            if (!any)
                                n += wsprintfA(line + n, "-");
                        }
                    put("%s", line);
                    DeleteDC(from);
                    DeleteDC(to);
                    DeleteObject(sbm);
                    DeleteObject(dbm);
                }
    ReleaseDC(0, screen);
}

/* Shrinks between kinds of target at the desktop's depth `bits`: a DIB
 * section, a bitmap of the screen's format and the screen itself, in
 * COLORONCOLOR, BLACKONWHITE and WHITEONBLACK. Source pixel k is grey
 * with only bit k + base set (WHITEONBLACK) or clear (the others); on
 * 16 bits base is 3, so five pixels at most. Each target pixel lists
 * the source pixels it shows. */
static void merge_more(int bits)
{
    /* Source and target size, then how it is mirrored (1 the target
     * across, 2 the target down, 3 the source across, 4 both across)
     * and the ROP (1 NOTSRCCOPY, 2 SRCINVERT): shrinks, one shrinking
     * one way and growing the other, shrinks by one pixel, mirrored and
     * through other ROPs. */
    static const int lay[][6] = {
        {4, 1, 2, 1, 0, 0}, {2, 2, 1, 1, 0, 0}, {4, 1, 1, 1, 0, 0}, {1, 4, 1, 2, 0, 0},
        {5, 1, 2, 1, 0, 0}, {4, 2, 2, 1, 0, 0}, {2, 4, 1, 2, 0, 0}, {8, 1, 4, 1, 0, 0},
        {4, 2, 1, 1, 0, 0}, {4, 2, 3, 1, 0, 0}, {2, 2, 4, 1, 0, 0}, {1, 4, 2, 2, 0, 0},
        {5, 1, 4, 1, 0, 0}, {3, 1, 2, 1, 0, 0}, {4, 1, 2, 1, 1, 0}, {4, 2, 2, 1, 1, 0},
        {4, 1, 2, 1, 0, 1}, {4, 2, 2, 1, 0, 1}, {1, 4, 1, 2, 2, 0}, {4, 1, 2, 1, 3, 0},
        {4, 1, 2, 1, 4, 0}, {4, 1, 2, 1, 0, 2}, {4, 2, 2, 1, 0, 2}};
    static const int modes[3] = {COLORONCOLOR, BLACKONWHITE, WHITEONBLACK};
    static const char *mode_names[3] = {"COLORONCOLOR", "BLACKONWHITE", "WHITEONBLACK"};
    static const char *kind_names[5] = {"section", "bitmap", "screen", "window", "display"};
    static const int pairs[][2] = {{0, 0}, {1, 1}, {2, 2}, {2, 1}, {1, 2}, {3, 3}, {1, 3},
                                   {3, 1}, {2, 3}, {3, 2}, {4, 4}, {3, 4}, {4, 3}, {2, 4},
                                   {4, 2}, {4, 1}, {1, 4}};
    HWND window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300,
                                  300, 0, 0, GetModuleHandleA(0), 0);
    HDC wdc = GetDC(window), ddc = CreateDCA("DISPLAY", 0, 0, 0);
    int base = bits == 16 ? 3 : 0, most = bits == 16 ? 5 : 8;
    int l, m, pr, x, y;
    HDC screen = GetDC(0);
    put("merge more %d bits: screen %d by %d", bits, GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));
    for (pr = 0; pr < (int)(sizeof pairs / sizeof pairs[0]); pr++)
        for (m = 0; m < 3; m++)
            for (l = 0; l < (int)(sizeof lay / sizeof lay[0]); l++) {
                int ws = lay[l][0], hs = lay[l][1], wd = lay[l][2], hd = lay[l][3];
                int sk = pairs[pr][0], dk = pairs[pr][1], mirror = lay[l][4];
                DWORD rop = lay[l][5] == 1 ? NOTSRCCOPY : lay[l][5] ? SRCINVERT : SRCCOPY;
                static const char *mirror_names[5] = {"", " mirrored", " mirrored down",
                                                      " source mirrored", " both mirrored"};
                DWORD info[10];
                BYTE pix[8 * 4 * 3 + 64], *sb, *db;
                HDC from = screen, to = screen;
                HBITMAP sbm = 0, dbm = 0;
                int sx = 0, sy = 0, dx = 0, dy = 0;
                char line[300];
                int n, stride = (ws * 3 + 3) & ~3;
                /* On 8 bits the palette hides the codes: black pixels
                 * and one white, the one COLORONCOLOR shows (the last),
                 * white ones and one black in WHITEONBLACK, so a merge
                 * shows as the other color. */
                if (bits == 8 ? !(hd == 1 && wd == 1 && ws * hs <= 4) || mirror || lay[l][5]
                              : ws * hs > most)
                    continue;
                memset(info, 0, sizeof info);
                info[0] = 40;
                info[1] = ws;
                info[2] = (DWORD)-hs;
                info[3] = 24 << 16 | 1;
                memset(pix, 0, sizeof pix);
                for (y = 0; y < hs; y++)
                    for (x = 0; x < ws; x++) {
                        BYTE *at = pix + y * stride + x * 3;
                        BYTE v = (BYTE)(1 << (y * ws + x + base));
                        if (bits == 8)
                            v = y * ws + x == ws * hs - 1 ? 0xFF : 0;
                        /* On 8 bits the white pixel is the code. */
                        if (bits == 8)
                            at[0] = at[1] = at[2] = m == 2 ? (BYTE)~v : v;
                        else
                            at[0] = at[1] = at[2] = m == 2 ? v : (BYTE)~v;
                    }
                if (sk == 2) {
                    sx = 600;
                    sy = 400;
                    SetDIBitsToDevice(screen, sx, sy, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                                      DIB_RGB_COLORS);
                } else if (sk == 4) {
                    from = ddc;
                    sx = 600;
                    sy = 440;
                    SetDIBitsToDevice(ddc, sx, sy, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                                      DIB_RGB_COLORS);
                } else if (sk == 3) {
                    from = wdc;
                    sx = 100;
                    sy = 10;
                    SetDIBitsToDevice(wdc, sx, sy, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                                      DIB_RGB_COLORS);
                } else {
                    from = CreateCompatibleDC(screen);
                    if (sk == 1) {
                        sbm = CreateCompatibleBitmap(screen, ws, hs);
                        SelectObject(from, sbm);
                        SetDIBitsToDevice(from, 0, 0, ws, hs, 0, 0, 0, hs, pix,
                                          (BITMAPINFO *)info, DIB_RGB_COLORS);
                    } else {
                        sbm = CreateDIBSection(from, (BITMAPINFO *)info, DIB_RGB_COLORS,
                                               (void **)&sb, 0, 0);
                        memcpy(sb, pix, stride * hs);
                        SelectObject(from, sbm);
                    }
                }
                if (dk == 2) {
                    dx = 500;
                    dy = 400;
                } else if (dk == 4) {
                    to = ddc;
                    dx = 500;
                    dy = 440;
                } else if (dk == 3) {
                    to = wdc;
                    dx = 10;
                    dy = 10;
                } else {
                    to = CreateCompatibleDC(screen);
                    if (dk == 1)
                        dbm = CreateCompatibleBitmap(screen, 16, 16);
                    else {
                        info[1] = 16;
                        info[2] = (DWORD)-16;
                        dbm = CreateDIBSection(to, (BITMAPINFO *)info, DIB_RGB_COLORS,
                                               (void **)&db, 0, 0);
                    }
                    SelectObject(to, dbm);
                }
                PatBlt(to, dx, dy, 16, 16, m == 2 ? BLACKNESS : WHITENESS);
                SetStretchBltMode(to, modes[m]);
                GdiFlush();
                /* Windows draws a target running back from dx + wd in
                 * the columns dx + 1 to dx + wd, and one from dy + hd
                 * in the rows dy + 1 to dy + hd; a source running back
                 * from sx + ws - 1 covers sx to sx + ws - 1. */
                if (mirror == 1)
                    StretchBlt(to, dx + wd, dy, -wd, hd, from, sx, sy, ws, hs, rop);
                else if (mirror == 2)
                    StretchBlt(to, dx, dy + hd, wd, -hd, from, sx, sy, ws, hs, rop);
                else if (mirror == 3)
                    StretchBlt(to, dx, dy, wd, hd, from, sx + ws - 1, sy, -ws, hs, rop);
                else if (mirror == 4)
                    StretchBlt(to, dx + wd, dy, -wd, hd, from, sx + ws - 1, sy, -ws, hs, rop);
                else
                    StretchBlt(to, dx, dy, wd, hd, from, sx, sy, ws, hs, rop);
                GdiFlush();
                n = wsprintfA(line, "merge more %d bits %s to %s %s %dx%d to %dx%d%s:", bits,
                              kind_names[sk], kind_names[dk], mode_names[m], ws, hs, wd, hd,
                              lay[l][5] == 1   ? " NOTSRCCOPY"
                              : lay[l][5] == 2 ? " SRCINVERT"
                                               : mirror_names[mirror]);
                if (dk == 2 || dk == 4) {
                    /* The screen read back through a copy into a section. */
                    HDC back = CreateCompatibleDC(screen);
                    HBITMAP bb;
                    info[1] = 16;
                    info[2] = (DWORD)-16;
                    bb = CreateDIBSection(back, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&db,
                                          0, 0);
                    SelectObject(back, bb);
                    BitBlt(back, 0, 0, 16, 16, to, dx, dy, SRCCOPY);
                    GdiFlush();
                    to = back;
                    dbm = bb;
                    dx = dy = 0;
                }
                if (bits == 8) {
                    n += wsprintfA(line + n, " %06lX", GetPixel(to, dx, dy) & 0xFFFFFF);
                    put("%s", line);
                    goto done;
                }
                /* Mirrored, the column or row before the first one
                 * drawn too. */
                for (y = 0; y < hd + (mirror == 2); y++)
                    for (x = 0; x < wd + (mirror == 1 || mirror == 4); x++) {
                        BYTE v = GetBValue(GetPixel(to, dx + x, dy + y));
                        int k, any = 0;
                        n += wsprintfA(line + n, " ");
                        for (k = 0; k < most; k++)
                            if ((v >> (k + base) & 1) == (m == 2)) {
                                n += wsprintfA(line + n, "%d", k);
                                any = 1;
                            }
                        if (!any)
                            n += wsprintfA(line + n, "-");
                    }
                put("%s", line);
            done:
                if (from != screen && from != wdc && from != ddc)
                    DeleteDC(from);
                if (to != screen && to != wdc && to != ddc)
                    DeleteDC(to);
                if (sbm)
                    DeleteObject(sbm);
                if (dbm)
                    DeleteObject(dbm);
            }
    DeleteDC(ddc);
    ReleaseDC(window, wdc);
    DestroyWindow(window);
    ReleaseDC(0, screen);
}

/* One stretch of `mirror_sweep`: from a source of ws by hs pixels,
 * pixel k the k-th of eight VGA colours, to wd by hd, the target and
 * the source running back across or down where tx, ty, sxw or syw is
 * -1, between sections, bitmaps of the screen's format or within a
 * window, read back raw: each target pixel's colour, the column or row
 * before a target running back included (Windows draws one running
 * back from dx + wd in the columns dx + 1 to dx + wd). */
static void mirror_one(int bits, int kind, int mode, DWORD rop, const char *rname, int ws,
                       int hs, int wd, int hd, int tx, int ty, int sxw, int syw, HDC wdc)
{
    static const COLORREF vga[8] = {0x000080, 0x008000, 0x008080, 0x800000,
                                    0x800080, 0x808000, 0xC0C0C0, 0x808080};
    static const char *kind_names[5] = {"section", "bitmap", "window", "bitmap to window",
                                        "window to bitmap"};
    HDC screen = GetDC(0), from = wdc, to = wdc;
    HBITMAP sbm = 0, dbm = 0;
    DWORD info[10];
    BYTE pix[8 * 8 * 3 + 64], *sb, *db;
    int stride = (ws * 3 + 3) & ~3, sx = 100, sy = 10, dx = 10, dy = 10, n, x, y;
    char line[700];
    memset(info, 0, sizeof info);
    info[0] = 40;
    info[1] = ws;
    info[2] = (DWORD)-hs;
    info[3] = 24 << 16 | 1;
    memset(pix, 0, sizeof pix);
    for (y = 0; y < hs; y++)
        for (x = 0; x < ws; x++) {
            COLORREF c = vga[(y * ws + x) % 8];
            BYTE *at = pix + y * stride + x * 3;
            at[0] = GetBValue(c);
            at[1] = GetGValue(c);
            at[2] = GetRValue(c);
        }
    if (kind == 2) {
        SetDIBitsToDevice(wdc, sx, sy, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                          DIB_RGB_COLORS);
    } else if (kind >= 3) {
        /* A bitmap of the screen's format and the window, one way or
         * the other. */
        HDC mem = CreateCompatibleDC(screen);
        HBITMAP bm = CreateCompatibleBitmap(screen, 16, 16);
        SelectObject(mem, bm);
        if (kind == 3) {
            sx = sy = 0;
            from = mem;
            sbm = bm;
            SetDIBitsToDevice(mem, 0, 0, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                              DIB_RGB_COLORS);
        } else {
            dx = dy = 0;
            to = mem;
            dbm = bm;
            SetDIBitsToDevice(wdc, sx, sy, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                              DIB_RGB_COLORS);
        }
    } else {
        sx = sy = dx = dy = 0;
        from = CreateCompatibleDC(screen);
        to = CreateCompatibleDC(screen);
        if (kind == 1) {
            sbm = CreateCompatibleBitmap(screen, ws, hs);
            SelectObject(from, sbm);
            SetDIBitsToDevice(from, 0, 0, ws, hs, 0, 0, 0, hs, pix, (BITMAPINFO *)info,
                              DIB_RGB_COLORS);
            dbm = CreateCompatibleBitmap(screen, 16, 16);
        } else {
            sbm = CreateDIBSection(from, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&sb, 0, 0);
            memcpy(sb, pix, stride * hs);
            SelectObject(from, sbm);
            info[1] = 16;
            info[2] = (DWORD)-16;
            dbm = CreateDIBSection(to, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&db, 0, 0);
        }
        SelectObject(to, dbm);
    }
    PatBlt(to, dx, dy, 16, 16, WHITENESS);
    SetStretchBltMode(to, mode == 0 ? COLORONCOLOR : BLACKONWHITE);
    GdiFlush();
    StretchBlt(to, tx < 0 ? dx + wd : dx, ty < 0 ? dy + hd : dy, tx * wd, ty * hd, from,
               sxw < 0 ? sx + ws - 1 : sx, syw < 0 ? sy + hs - 1 : sy, sxw * ws, syw * hs, rop);
    GdiFlush();
    n = wsprintfA(line, "mirror sweep %d bits %s %s %s %dx%d to %dx%d target %s%s source %s%s:",
                  bits, kind_names[kind], mode == 0 ? "COLORONCOLOR" : "BLACKONWHITE", rname, ws,
                  hs, wd, hd, tx < 0 ? "-x" : "+x", ty < 0 ? "-y" : "+y", sxw < 0 ? "-x" : "+x",
                  syw < 0 ? "-y" : "+y");
    for (y = 0; y < hd + (ty < 0); y++)
        for (x = 0; x < wd + (tx < 0); x++)
            n += wsprintfA(line + n, " %06lX", GetPixel(to, dx + x, dy + y) & 0xFFFFFF);
    put("%s", line);
    if (from != wdc)
        DeleteDC(from);
    if (to != wdc)
        DeleteDC(to);
    if (sbm)
        DeleteObject(sbm);
    if (dbm)
        DeleteObject(dbm);
    ReleaseDC(0, screen);
}

/* Stretches mirrored every way at many sizes, through more raster
 * operations, read back raw (`mirror_one`). */
static void mirror_sweep(int bits)
{
    static const int sizes[][2] = {{2, 3}, {3, 2}, {3, 5}, {5, 3}, {6, 3}, {7, 3},
                                   {8, 3}, {5, 4}, {4, 3}, {8, 5}, {3, 6}, {2, 5}};
    /* Target across, target down, source across, source down. */
    static const int ways[][4] = {{-1, -1, 1, 1}, {-1, 1, 1, -1}, {1, -1, -1, 1},
                                  {1, 1, 1, -1},  {1, -1, 1, -1}, {-1, -1, -1, -1}};
    static const DWORD rops[6] = {SRCAND, SRCPAINT, SRCERASE, NOTSRCERASE, MERGEPAINT,
                                  MERGECOPY};
    static const char *rop_names[6] = {"SRCAND", "SRCPAINT", "SRCERASE", "NOTSRCERASE",
                                       "MERGEPAINT", "MERGECOPY"};
    HWND window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300,
                                  300, 0, 0, GetModuleHandleA(0), 0);
    HDC wdc = GetDC(window);
    int kind, m, i, w;
    for (kind = 0; kind < 3; kind++)
        for (m = 0; m < 2; m++) {
            for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++) {
                int a = sizes[i][0], b = sizes[i][1];
                /* Across: plain, the target, the source, both running
                 * back; then the same down. */
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", a, 1, b, 1, 1, 1, 1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", a, 1, b, 1, -1, 1, 1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", a, 1, b, 1, 1, 1, -1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", a, 1, b, 1, -1, 1, -1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 1, a, 1, b, 1, 1, 1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 1, a, 1, b, 1, -1, 1, 1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 1, a, 1, b, 1, 1, 1, -1, wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 1, a, 1, b, 1, -1, 1, -1, wdc);
            }
            for (w = 0; w < (int)(sizeof ways / sizeof ways[0]); w++) {
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 2, 2, 1, ways[w][0], ways[w][1],
                           ways[w][2], ways[w][3], wdc);
                mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 2, 4, 1, 2, ways[w][0], ways[w][1],
                           ways[w][2], ways[w][3], wdc);
            }
            for (i = 0; i < 6; i++)
                mirror_one(bits, kind, m, rops[i], rop_names[i], 4, 2, 2, 1, 1, 1, 1, 1, wdc);
        }
    ReleaseDC(window, wdc);
    DestroyWindow(window);
}

/* Monochrome bitmap to monochrome bitmap, stretched across with one
 * source pixel set at a time, plainly and the target running back:
 * the target pixels set. */
static void mono_mirror_sweep(void)
{
    static const int sizes[][2] = {{2, 3}, {3, 2}, {5, 3}, {8, 3}, {5, 4}, {8, 5}, {4, 2}};
    int i, k, mir, md, x;
    for (md = 0; md < 2; md++)
        for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++)
            for (mir = 0; mir < 2; mir++) {
                int ws = sizes[i][0], wd = sizes[i][1];
                char line[300];
                int n = wsprintfA(line, "mono mirror %s %d to %d%s:",
                                  md ? "BLACKONWHITE" : "COLORONCOLOR", ws, wd,
                                  mir ? " target back" : "");
                for (k = 0; k < ws; k++) {
                    WORD bits_in[8] = {0};
                    HDC from = CreateCompatibleDC(0), to = CreateCompatibleDC(0);
                    HBITMAP sbm, dbm;
                    /* A set bit is white in a monochrome bitmap: the
                     * pixel k white, the rest black. */
                    bits_in[0] = (WORD)(0x80 >> k);
                    sbm = CreateBitmap(ws, 1, 1, 1, bits_in);
                    dbm = CreateBitmap(16, 1, 1, 1, 0);
                    SelectObject(from, sbm);
                    SelectObject(to, dbm);
                    PatBlt(to, 0, 0, 16, 1, BLACKNESS);
                    SetStretchBltMode(to, md ? BLACKONWHITE : COLORONCOLOR);
                    StretchBlt(to, mir ? wd : 0, 0, mir ? -wd : wd, 1, from, 0, 0, ws, 1,
                               SRCCOPY);
                    n += wsprintfA(line + n, " ");
                    for (x = 0; x < wd + mir; x++)
                        n += wsprintfA(line + n, "%c",
                                       (GetPixel(to, x, 0) & 0xFFFFFF) ? '1' : '0');
                    DeleteDC(from);
                    DeleteDC(to);
                    DeleteObject(sbm);
                    DeleteObject(dbm);
                }
                put("%s", line);
            }
}

/* Monochrome bitmap to monochrome bitmap in COLORONCOLOR,
 * BLACKONWHITE, WHITEONBLACK or HALFTONE (`md` 0 to 3), ws to wd across
 * or down, the target and the source running back or not, through
 * `rop`: for each source pixel k (and k + 1 with `pair`), the target
 * pixels that differ from the target's fill. In WHITEONBLACK the source
 * is white with those pixels black and the target filled white, else
 * black with them white on black. */
static void mono_one(int md, int ws, int wd, int down, int tback, int sback, DWORD rop,
                     const char *rname, int pair)
{
    static const char *modes[4] = {"COLORONCOLOR", "BLACKONWHITE", "WHITEONBLACK", "HALFTONE"};
    static const int mode_ids[4] = {COLORONCOLOR, BLACKONWHITE, WHITEONBLACK, HALFTONE};
    char line[1200];
    int k, x, n = wsprintfA(line, "mono more %s %d to %d%s%s%s%s%s%s:", modes[md], ws, wd,
                            down ? " down" : "", tback ? " target back" : "",
                            sback ? " source back" : "", rop != SRCCOPY ? " " : "",
                            rop != SRCCOPY ? rname : "", pair ? " pair" : "");
    for (k = 0; k < ws - pair; k++) {
        BYTE in[128];
        HDC from = CreateCompatibleDC(0), to = CreateCompatibleDC(0);
        HBITMAP sbm, dbm;
        int t = tback ? wd : 0, tw = tback ? -wd : wd, sp = sback ? ws - 1 : 0,
            sw = sback ? -ws : ws, j;
        COLORREF fill;
        memset(in, md == 2 ? 0xFF : 0, sizeof in);
        /* Across one row, down the first byte of each two-byte row; with
         * `pair` pixel k + 1 too. */
        for (j = k; j <= k + pair; j++)
            if (down)
                in[j * 2] ^= 0x80;
            else
                in[j / 8] ^= (BYTE)(0x80 >> (j % 8));
        sbm = down ? CreateBitmap(1, ws, 1, 1, in) : CreateBitmap(ws, 1, 1, 1, in);
        dbm = down ? CreateBitmap(1, 64, 1, 1, 0) : CreateBitmap(64, 1, 1, 1, 0);
        SelectObject(from, sbm);
        SelectObject(to, dbm);
        PatBlt(to, 0, 0, 64, 64, md == 2 ? WHITENESS : BLACKNESS);
        fill = GetPixel(to, 0, 0) & 0xFFFFFF;
        SetStretchBltMode(to, mode_ids[md]);
        if (down)
            StretchBlt(to, 0, t, 1, tw, from, 0, sp, 1, sw, rop);
        else
            StretchBlt(to, t, 0, tw, 1, from, sp, 0, sw, 1, rop);
        n += wsprintfA(line + n, " ");
        for (x = 0; x < wd + tback; x++)
            n += wsprintfA(line + n, "%c",
                           (GetPixel(to, down ? 0 : x, down ? x : 0) & 0xFFFFFF) != fill ? '1'
                                                                                         : '0');
        DeleteDC(from);
        DeleteDC(to);
        DeleteObject(sbm);
        DeleteObject(dbm);
    }
    put("%s", line);
}

/* Monochrome bitmap to monochrome bitmap both ways at once, ws by hs to
 * wd by hd, the target running back across (`tbx`) or the source down
 * (`sby`): for each source pixel set alone, white on black, the target
 * pixels it lights as x and y in hex, "-" for none. */
static void mono_two(int md, int ws, int hs, int wd, int hd, int tbx, int sby)
{
    char line[2000];
    int kx, ky, x, y, n = wsprintfA(line, "mono two %s %dx%d to %dx%d%s%s:",
                                     md ? "BLACKONWHITE" : "COLORONCOLOR", ws, hs, wd, hd,
                                     tbx ? " target back across" : "",
                                     sby ? " source back down" : "");
    for (ky = 0; ky < hs; ky++)
        for (kx = 0; kx < ws; kx++) {
            BYTE in[64];
            HDC from = CreateCompatibleDC(0), to = CreateCompatibleDC(0);
            HBITMAP sbm, dbm;
            int lit = 0;
            memset(in, 0, sizeof in);
            in[ky * 2 + kx / 8] = (BYTE)(0x80 >> (kx % 8));
            sbm = CreateBitmap(ws, hs, 1, 1, in);
            dbm = CreateBitmap(16, 16, 1, 1, 0);
            SelectObject(from, sbm);
            SelectObject(to, dbm);
            PatBlt(to, 0, 0, 16, 16, BLACKNESS);
            SetStretchBltMode(to, md ? BLACKONWHITE : COLORONCOLOR);
            StretchBlt(to, tbx ? wd : 0, 0, tbx ? -wd : wd, hd, from, 0, sby ? hs - 1 : 0, ws,
                       sby ? -hs : hs, SRCCOPY);
            n += wsprintfA(line + n, " ");
            for (y = 0; y < hd; y++)
                for (x = 0; x < wd + tbx; x++)
                    if (GetPixel(to, x, y) & 0xFFFFFF) {
                        n += wsprintfA(line + n, "%X%X", x, y);
                        lit = 1;
                    }
            if (!lit)
                n += wsprintfA(line + n, "-");
            DeleteDC(from);
            DeleteDC(to);
            DeleteObject(sbm);
            DeleteObject(dbm);
        }
    put("%s", line);
}

/* 1-bit DIB sections, black and white, ws to wd across in COLORONCOLOR
 * and BLACKONWHITE: from one to another, and from a monochrome bitmap
 * into one, as `mono_one` prints them. */
static void mono_dib(int md, int ws, int wd, int from_bitmap)
{
    char line[600];
    int k, x, n = wsprintfA(line, "mono dib %s %d to %d%s:", md ? "BLACKONWHITE" : "COLORONCOLOR",
                            ws, wd, from_bitmap ? " from a bitmap" : "");
    for (k = 0; k < ws; k++) {
        DWORD info[12];
        BYTE *sb, *db, in[8];
        HDC from = CreateCompatibleDC(0), to = CreateCompatibleDC(0);
        HBITMAP sbm, dbm;
        memset(info, 0, sizeof info);
        info[0] = 40;
        info[1] = 64;
        info[2] = 1;
        info[3] = 1 << 16 | 1;
        info[10] = 0x000000;
        info[11] = 0xFFFFFF;
        memset(in, 0, sizeof in);
        in[k / 8] = (BYTE)(0x80 >> (k % 8));
        if (from_bitmap) {
            sbm = CreateBitmap(ws, 1, 1, 1, in);
        } else {
            sbm = CreateDIBSection(from, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&sb, 0, 0);
            memset(sb, 0, 8);
            sb[k / 8] = (BYTE)(0x80 >> (k % 8));
        }
        dbm = CreateDIBSection(to, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&db, 0, 0);
        SelectObject(from, sbm);
        SelectObject(to, dbm);
        PatBlt(to, 0, 0, 64, 1, BLACKNESS);
        SetStretchBltMode(to, md ? BLACKONWHITE : COLORONCOLOR);
        StretchBlt(to, 0, 0, wd, 1, from, 0, 0, ws, 1, SRCCOPY);
        GdiFlush();
        n += wsprintfA(line + n, " ");
        for (x = 0; x < wd; x++)
            n += wsprintfA(line + n, "%c", (GetPixel(to, x, 0) & 0xFFFFFF) ? '1' : '0');
        DeleteDC(from);
        DeleteDC(to);
        DeleteObject(sbm);
        DeleteObject(dbm);
    }
    put("%s", line);
}

/* `mono_one` at sizes from 33 to one pixel and growing, every way, and
 * through ROPs, in HALFTONE and with pairs; `mono_two` both ways at
 * once; `mono_dib` between 1-bit DIB sections. */
static void mono_more(void)
{
    static const int sizes[][2] = {{3, 1}, {8, 1}, {4, 1}, {2, 1}, {13, 6}, {9, 7},
                                   {11, 4}, {7, 6}, {5, 3}, {8, 5}, {3, 5}, {2, 5},
                                   {4, 7}, {5, 5}, {20, 7}, {33, 10}, {5, 21}};
    static const int two[][4] = {{9, 5, 7, 3}, {5, 9, 3, 7}, {3, 2, 5, 4}, {8, 3, 5, 6}};
    static const int pairs[][2] = {{8, 5}, {13, 6}, {9, 7}};
    int md, i, way, down;
    for (md = 0; md < 3; md++)
        for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++)
            for (down = 0; down < 2; down++)
                for (way = 0; way < 4; way++)
                    mono_one(md, sizes[i][0], sizes[i][1], down, way & 1, way >> 1, SRCCOPY,
                             "SRCCOPY", 0);
    for (down = 0; down < 2; down++) {
        for (md = 0; md < 3; md++) {
            mono_one(md, 8, 5, down, 0, 0, NOTSRCCOPY, "NOTSRCCOPY", 0);
            mono_one(md, 8, 5, down, 0, 0, SRCINVERT, "SRCINVERT", 0);
            mono_one(md, 3, 5, down, 0, 0, NOTSRCCOPY, "NOTSRCCOPY", 0);
            mono_one(md, 8, 5, down, 1, 0, NOTSRCCOPY, "NOTSRCCOPY", 0);
        }
        mono_one(3, 9, 7, down, 0, 0, SRCCOPY, "SRCCOPY", 0);
        mono_one(3, 3, 5, down, 0, 0, SRCCOPY, "SRCCOPY", 0);
        for (md = 1; md < 3; md++)
            for (i = 0; i < 3; i++)
                mono_one(md, pairs[i][0], pairs[i][1], down, 0, 0, SRCCOPY, "SRCCOPY", 1);
    }
    for (md = 0; md < 2; md++) {
        for (i = 0; i < 4; i++)
            for (way = 0; way < 4; way++)
                mono_two(md, two[i][0], two[i][1], two[i][2], two[i][3], way & 1, way >> 1);
        mono_dib(md, 9, 7, 0);
        mono_dib(md, 3, 5, 0);
        mono_dib(md, 9, 7, 1);
    }
}

/* The printer `kept_printer` makes DCs compatible with, or 0. */
static HDC gen_printer;
/* For `mono_gen2`: a clip region on the target, x 0 to 3. */
static int gen_clip;
/* Set where `gen_bitmap`'s SelectObject failed. */
static int gen_unselected;
/* For `mono_gen2`: the target white, and the pixels listed those not
 * white. */
static int gen_white;

/* A memory DC for a bitmap of `kind` (`gen_bitmap`). */
static HDC gen_dc(int kind)
{
    return CreateCompatibleDC(kind >= 8 ? gen_printer : 0);
}

/* A bitmap for `mono_gen` in `dc`, black: monochrome (`kind` 0), of
 * the screen's format (1), a DIB section of 1, 24, 4, 8, 16 or 32 bits
 * (2 to 7), black and white in its table where it has one, one
 * compatible with `gen_printer` (8), a 24-bit DIB section in a DC
 * compatible with it (9), one of `CreateBitmap` at 8 or 32 bits (10,
 * 11), or a top-down 24-bit DIB section (12). */
static HBITMAP gen_bitmap(int kind, int w, int h, HDC dc)
{
    HBITMAP bm;
    if (kind == 9)
        kind = 3;
    if (kind == 12)
        kind = 3, h = -h;
    if (kind == 10 || kind == 11) {
        bm = CreateBitmap(w, h, 1, kind == 10 ? 8 : 32, 0);
    } else if (kind == 8) {
        bm = CreateCompatibleBitmap(gen_printer, w, h);
    } else if (kind == 1) {
        HDC screen = GetDC(0);
        bm = CreateCompatibleBitmap(screen, w, h);
        ReleaseDC(0, screen);
    } else if (kind >= 2) {
        static const int bits_of[6] = {1, 24, 4, 8, 16, 32};
        DWORD info[12];
        void *bits;
        memset(info, 0, sizeof info);
        info[0] = 40;
        info[1] = w;
        info[2] = h;
        info[3] = bits_of[kind - 2] << 16 | 1;
        info[8] = bits_of[kind - 2] <= 8 ? 2 : 0;
        info[11] = 0xFFFFFF;
        bm = CreateDIBSection(dc, (BITMAPINFO *)info, DIB_RGB_COLORS, &bits, 0, 0);
    } else {
        bm = CreateBitmap(w, h, 1, 1, 0);
    }
    if (h < 0)
        h = -h;
    if (!SelectObject(dc, bm))
        gen_unselected = 1;
    PatBlt(dc, 0, 0, w, h, BLACKNESS);
    return bm;
}

/* From a bitmap of kind `sk` (`gen_bitmap`), ws by hs, (sx, sy, sw, sh)
 * to (dx, dy, dw, dh) of a 16 by 16 one of kind `tk`, by StretchBlt, or
 * by BitBlt where `bitblt` (its size dw by dh), through `rop`, with both
 * DCs mirrored across by their mapping where `flip`, a logical pixel
 * `flip` device ones (logical x to ws - 1 - flip * x in the source and
 * 15 - flip * x in the target), the target's alone where `flip` is -1,
 * clipped to x 0 to 3 where `gen_clip`: for each source pixel set alone, white
 * on black, the device pixels of the target it lights, as x and y in
 * hex, "-" for none ("not selected" where a bitmap couldn't be
 * selected; a pixel `GetPixel` can't read isn't lit). The depth logs' "flipped" lines come from an
 * earlier form of the mapping cases. */
static void mono_gen2(const char *label, int md, DWORD rop, int sk, int tk, int ws, int hs,
                      int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int bitblt,
                      int flip)
{
    static const int mode_ids[4] = {COLORONCOLOR, BLACKONWHITE, WHITEONBLACK, HALFTONE};
    char line[2000];
    int kx, ky, x, y, n = wsprintfA(line, "mono gen %s:", label);
    gen_unselected = 0;
    for (ky = 0; ky < hs; ky++)
        for (kx = 0; kx < ws; kx++) {
            HDC from = gen_dc(sk), to = gen_dc(tk);
            HBITMAP sbm = gen_bitmap(sk, ws, hs, from), dbm = gen_bitmap(tk, 16, 16, to);
            int lit = 0;
            SetPixel(from, kx, ky, 0xFFFFFF);
            if (gen_white)
                PatBlt(to, 0, 0, 16, 16, WHITENESS);
            SetStretchBltMode(to, mode_ids[md]);
            if (gen_clip) {
                HRGN r = CreateRectRgn(0, 0, 3, 16);
                SelectClipRgn(to, r);
                DeleteObject(r);
            }
            if (flip == -1) {
                SetMapMode(to, MM_ANISOTROPIC);
                SetWindowExtEx(to, 1, 1, 0);
                SetViewportExtEx(to, -1, 1, 0);
                SetViewportOrgEx(to, 15, 0, 0);
            } else if (flip) {
                SetMapMode(from, MM_ANISOTROPIC);
                SetMapMode(to, MM_ANISOTROPIC);
                SetWindowExtEx(from, 1, 1, 0);
                SetWindowExtEx(to, 1, 1, 0);
                SetViewportExtEx(from, -flip, flip, 0);
                SetViewportExtEx(to, -flip, flip, 0);
                SetViewportOrgEx(from, ws - 1, 0, 0);
                SetViewportOrgEx(to, 15, 0, 0);
            }
            if (bitblt)
                BitBlt(to, dx, dy, dw, dh, from, sx, sy, rop);
            else
                StretchBlt(to, dx, dy, dw, dh, from, sx, sy, sw, sh, rop);
            if (flip) {
                SetMapMode(to, MM_TEXT);
                SetViewportOrgEx(to, 0, 0, 0);
            }
            n += wsprintfA(line + n, " ");
            for (y = 0; y < 16; y++)
                for (x = 0; x < 16; x++) {
                    COLORREF c = GetPixel(to, x, y);
                    if (c != CLR_INVALID && !(c & 0xFFFFFF) == gen_white &&
                        n < (int)sizeof line - 40) {
                        n += wsprintfA(line + n, "%X%X", x, y);
                        lit = 1;
                    }
                }
            if (!lit)
                n += wsprintfA(line + n, "-");
            DeleteDC(from);
            DeleteDC(to);
            DeleteObject(sbm);
            DeleteObject(dbm);
        }
    if (gen_unselected)
        wsprintfA(line + n, " not selected");
    put("%s", line);
}

/* `mono_gen2` between monochrome bitmaps. */
static void mono_gen(const char *label, int md, DWORD rop, int ws, int hs, int dx, int dy,
                     int dw, int dh, int sx, int sy, int sw, int sh, int bitblt, int flip)
{
    mono_gen2(label, md, rop, 0, 0, ws, hs, dx, dy, dw, dh, sx, sy, sw, sh, bitblt, flip);
}

/* A size kept on an axis, mirrored both ways there, between monochrome
 * bitmaps: at other sizes, beside the other axis stretched, mirrored one
 * way or kept too, through ROPs, in HALFTONE, and by BitBlt with negative
 * sizes or a mapping that mirrors both DCs, at one and two device pixels
 * a logical one. Then the same copy between every pair of a monochrome
 * bitmap, one of the screen's format, and DIB sections of 1 and 24 bits;
 * between sections of every depth; and from a 24-bit section to a 1-bit
 * one, plain, mirrored one way, both ways, and shrunk. */
static void kept_more(void)
{
    mono_gen("3 to 3 both back", 0, SRCCOPY, 3, 1, 3, 0, -3, 1, 2, 0, -3, 1, 0, 0);
    mono_gen("8 to 8 both back", 0, SRCCOPY, 8, 1, 8, 0, -8, 1, 7, 0, -8, 1, 0, 0);
    mono_gen("5x3 to 5x3 both back across", 0, SRCCOPY, 5, 3, 5, 0, -5, 3, 4, 0, -5, 3, 0, 0);
    mono_gen("5x3 to 5x3 both back both ways", 0, SRCCOPY, 5, 3, 5, 3, -5, -3, 4, 2, -5, -3, 0,
             0);
    mono_gen("5x3 to 5x5 both back across", 0, SRCCOPY, 5, 3, 5, 0, -5, 5, 4, 0, -5, 3, 0, 0);
    mono_gen("5x3 to 5x3 both back across, target back down", 0, SRCCOPY, 5, 3, 5, 3, -5, -3, 4,
             0, -5, 3, 0, 0);
    mono_gen("5 to 5 both back NOTSRCCOPY", 0, NOTSRCCOPY, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("5 to 5 both back HALFTONE", 3, SRCCOPY, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("5 to 5 both back BLACKONWHITE", 1, SRCCOPY, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("BitBlt 5 back", 0, SRCCOPY, 5, 1, 5, 0, -5, 1, 4, 0, 0, 0, 1, 0);
    mono_gen("BitBlt 5x3 back down", 0, SRCCOPY, 5, 3, 0, 3, 5, -3, 0, 2, 0, 0, 1, 0);
    mono_gen("BitBlt 5 mirrored by the mapping", 0, SRCCOPY, 5, 1, 0, 0, 5, 1, 0, 0, 0, 0, 1, 1);
    mono_gen("StretchBlt 5 to 5 mirrored by the mapping", 0, SRCCOPY, 5, 1, 0, 0, 5, 1, 0, 0, 5,
             1, 0, 1);
    mono_gen("StretchBlt 5 to 3 mirrored by the mapping", 0, SRCCOPY, 5, 1, 0, 0, 3, 1, 0, 0, 5,
             1, 0, 1);
    mono_gen("5 to 5 both back SRCINVERT", 0, SRCINVERT, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("5 to 5 both back SRCPAINT", 0, SRCPAINT, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("5 to 5 both back MERGECOPY", 0, MERGECOPY, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen("BitBlt 3 mirrored by the mapping at twice the size", 0, SRCCOPY, 8, 1, 0, 0, 3, 1,
             0, 0, 0, 0, 1, 2);
    mono_gen2("5 to 5 both back mono to colour", 0, SRCCOPY, 0, 1, 5, 1, 5, 0, -5, 1, 4, 0, -5,
              1, 0, 0);
    mono_gen2("5 to 5 both back colour to mono", 0, SRCCOPY, 1, 0, 5, 1, 5, 0, -5, 1, 4, 0, -5,
              1, 0, 0);
    mono_gen2("5 to 5 both back 1-bit DIB sections", 0, SRCCOPY, 2, 2, 5, 1, 5, 0, -5, 1, 4, 0,
              -5, 1, 0, 0);
    mono_gen2("5 to 5 both back mono to 1-bit DIB section", 0, SRCCOPY, 0, 2, 5, 1, 5, 0, -5, 1,
              4, 0, -5, 1, 0, 0);
    {
        static const char *names[4] = {"mono", "screen-format", "1-bit section",
                                       "24-bit section"};
        char label[100];
        int a, b;
        for (a = 0; a < 4; a++)
            for (b = 0; b < 4; b++) {
                wsprintfA(label, "pair %s to %s 5 to 5 both back", names[a], names[b]);
                mono_gen2(label, 0, SRCCOPY, a, b, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
                wsprintfA(label, "pair %s to %s BitBlt 5 back", names[a], names[b]);
                mono_gen2(label, 0, SRCCOPY, a, b, 5, 1, 5, 0, -5, 1, 4, 0, 0, 0, 1, 0);
            }
    }
    {
        static const char *bits[6] = {"1", "24", "4", "8", "16", "32"};
        char label[100];
        int a, b;
        for (a = 2; a < 8; a++)
            for (b = 2; b < 8; b++) {
                wsprintfA(label, "sections %s to %s bits 5 to 5 both back", bits[a - 2],
                          bits[b - 2]);
                mono_gen2(label, 0, SRCCOPY, a, b, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
            }
        mono_gen2("sections 24 to 1 bits 5 to 5", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5, 1,
                  0, 0);
        mono_gen2("sections 24 to 1 bits 5 to 5 target back", 0, SRCCOPY, 3, 2, 5, 1, 5, 0, -5,
                  1, 0, 0, 5, 1, 0, 0);
        mono_gen2("sections 24 to 1 bits 5 to 5 source back", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1,
                  4, 0, -5, 1, 0, 0);
        mono_gen2("sections 24 to 1 bits 5x3 to 5x3 both back both ways", 0, SRCCOPY, 3, 2, 5, 3,
                  5, 3, -5, -3, 4, 2, -5, -3, 0, 0);
        mono_gen2("sections 24 to 1 bits 5 to 3 both back", 0, SRCCOPY, 3, 2, 5, 1, 3, 0, -3, 1,
                  4, 0, -5, 1, 0, 0);
    }
}

/* Within one bitmap of `kind` (`gen_bitmap`), 16 by 1: source pixel k of
 * 4 back to 0 set alone, copied at its size mirrored both ways with the
 * target given from `at` back to at - 4 (10 apart from the source, 6 on
 * top of it); the pixels lit. */
static void kept_within_at(const char *label, int kind, int at)
{
    char line[600];
    int k, x, n = wsprintfA(line, "kept within %s 5 both back:", label);
    gen_unselected = 0;
    for (k = 0; k < 5; k++) {
        HDC dc = gen_dc(kind);
        HBITMAP bm = gen_bitmap(kind, 16, 1, dc);
        SetPixel(dc, k, 0, 0xFFFFFF);
        StretchBlt(dc, at, 0, -5, 1, dc, 4, 0, -5, 1, SRCCOPY);
        n += wsprintfA(line + n, " ");
        for (x = 0; x < 16; x++)
            if (GetPixel(dc, x, 0) != CLR_INVALID && GetPixel(dc, x, 0) & 0xFFFFFF)
                n += wsprintfA(line + n, "%X", x);
        DeleteDC(dc);
        DeleteObject(bm);
    }
    if (gen_unselected)
        wsprintfA(line + n, " not selected");
    put("%s", line);
}

static void kept_within(const char *label, int kind)
{
    kept_within_at(label, kind, 10);
}

/* `kept_more`'s turning round on the desktop as it is: between kinds of
 * bitmap across and down, through ROPs and modes, through a mapping at
 * twice the size, within one bitmap; a 24-bit section into a 1-bit one
 * at other places and sizes, and a 32-bit one into a 1-bit one. */
static void kept_wide(void)
{
    static const int kinds[5] = {0, 1, 2, 3, 5};
    static const char *names[10] = {"mono", "screen-format", "1-bit section", "24-bit section",
                                    "4-bit section", "8-bit section", "16-bit section",
                                    "32-bit section", "printer-format", "printer-dc section"};
    static const DWORD rops[3] = {SRCINVERT, NOTSRCCOPY, SRCAND};
    static const char *rop_names[3] = {"SRCINVERT", "NOTSRCCOPY", "SRCAND"};
    char label[120];
    HDC screen = GetDC(0);
    int a, b, r, d = GetDeviceCaps(screen, BITSPIXEL);
    ReleaseDC(0, screen);
    for (a = 0; a < 5; a++)
        for (b = 0; b < 5; b++) {
            int ka = kinds[a], kb = kinds[b];
            wsprintfA(label, "wide %d %s to %s 5x3 both back both ways", d, names[ka], names[kb]);
            mono_gen2(label, 0, SRCCOPY, ka, kb, 5, 3, 5, 3, -5, -3, 4, 2, -5, -3, 0, 0);
        }
    for (a = 1; a < 4; a += 2) {
        for (r = 0; r < 3; r++) {
            wsprintfA(label, "wide %d %s 5 to 5 both back %s", d, names[a], rop_names[r]);
            mono_gen2(label, 0, rops[r], a, a, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        }
        wsprintfA(label, "wide %d %s 5 to 5 both back BLACKONWHITE", d, names[a]);
        mono_gen2(label, 1, SRCCOPY, a, a, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        wsprintfA(label, "wide %d %s 5 to 5 both back HALFTONE", d, names[a]);
        mono_gen2(label, 3, SRCCOPY, a, a, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        wsprintfA(label, "wide %d %s BitBlt 3 mirrored by the mapping at twice the size", d,
                  names[a]);
        mono_gen2(label, 0, SRCCOPY, a, a, 8, 1, 0, 0, 3, 1, 0, 0, 0, 0, 1, 2);
        wsprintfA(label, "wide %d %s", d, names[a]);
        kept_within(label, a);
    }
    wsprintfA(label, "wide %d mono", d);
    kept_within(label, 0);
    wsprintfA(label, "wide %d sections 24 to 1 bits 8 to 8 at 3 from 0", d);
    mono_gen2(label, 0, SRCCOPY, 3, 2, 8, 1, 3, 0, 8, 1, 0, 0, 8, 1, 0, 0);
    wsprintfA(label, "wide %d sections 24 to 1 bits 8 to 8 at 3 from 0 BitBlt", d);
    mono_gen2(label, 0, SRCCOPY, 3, 2, 8, 1, 3, 0, 8, 1, 0, 0, 0, 0, 1, 0);
    wsprintfA(label, "wide %d sections 24 to 1 bits 4 to 4 at 0 from 2", d);
    mono_gen2(label, 0, SRCCOPY, 3, 2, 8, 1, 0, 0, 4, 1, 2, 0, 4, 1, 0, 0);
    wsprintfA(label, "wide %d sections 24 to 1 bits 5 to 5 down", d);
    mono_gen2(label, 0, SRCCOPY, 3, 2, 1, 5, 0, 1, 1, 5, 0, 0, 1, 5, 0, 0);
    wsprintfA(label, "wide %d sections 24 to 1 bits 5 to 10", d);
    mono_gen2(label, 0, SRCCOPY, 3, 2, 5, 1, 0, 0, 10, 1, 0, 0, 5, 1, 0, 0);
    wsprintfA(label, "wide %d sections 32 to 1 bits 5 to 5", d);
    mono_gen2(label, 0, SRCCOPY, 7, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5, 1, 0, 0);
}

/* More of `kept_wide`'s cases on the 16-bit desktop: bitmaps of
 * `CreateBitmap` at 8 and 32 bits, a copy within one bitmap on top of
 * itself, the target mirrored by its mapping and the source by its
 * size, the target clipped by the bitmap's edge and by a region, and
 * 24-bit sources 1 to 9 pixels wide into a 1-bit section. */
static void kept_gaps(void)
{
    static const int kinds[5] = {0, 1, 10, 11, 3};
    static const char *names[5] = {"mono", "screen-format", "8-bit CreateBitmap",
                                   "32-bit CreateBitmap", "24-bit section"};
    char label[120];
    int a, b, w;
    for (a = 0; a < 5; a++)
        for (b = 0; b < 5; b++) {
            wsprintfA(label, "gaps %s to %s 5 to 5 both back", names[a], names[b]);
            mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[b], 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0,
                      0);
        }
    for (a = 0; a < 5; a++) {
        wsprintfA(label, "gaps %s on top", names[a]);
        kept_within_at(label, kinds[a], 6);
    }
    for (a = 0; a < 2; a++) {
        wsprintfA(label, "gaps %s 5 to 5 target mirrored by the mapping, source back", names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 0, 0, 5, 1, 4, 0, -5, 1, 0, -1);
        wsprintfA(label, "gaps %s 5 to 5 both back past the target's edge", names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 2, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        gen_clip = 1;
        wsprintfA(label, "gaps %s 5 to 5 both back clipped to 0 to 3", names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        gen_clip = 0;
    }
    for (w = 1; w <= 9; w++) {
        wsprintfA(label, "gaps sections 24 to 1 bits %d to %d at 1", w, w);
        mono_gen2(label, 0, SRCCOPY, 3, 2, w, 1, 1, 0, w, 1, 0, 0, w, 1, 0, 0);
    }
    for (w = 1; w <= 9; w++) {
        wsprintfA(label, "gaps 24-bit section to mono %d to %d at 1", w, w);
        mono_gen2(label, 0, SRCCOPY, 3, 0, w, 1, 1, 0, w, 1, 0, 0, w, 1, 0, 0);
    }
}

/* Within one bitmap of `kind`, 16 by 1, pixels 0 to 4 set to 1 0 1 1 0
 * (white black white white black): StretchBlt (or BitBlt where `bitblt`)
 * from (sx, sw) to (dx, dw); its result and the pixels then white. */
static void within_rule(int kind, int dx, int dw, int sx, int sw, int bitblt)
{
    static const char *names[4] = {"mono", "screen-format", "24-bit section", "1-bit section"};
    static const int kinds[4] = {0, 1, 3, 2};
    char line[300];
    HDC dc = gen_dc(kinds[kind]);
    HBITMAP bm = gen_bitmap(kinds[kind], 16, 1, dc);
    int x, r, n;
    SetPixel(dc, 0, 0, 0xFFFFFF);
    SetPixel(dc, 2, 0, 0xFFFFFF);
    SetPixel(dc, 3, 0, 0xFFFFFF);
    if (bitblt)
        r = BitBlt(dc, dx, 0, dw, 1, dc, sx, 0, SRCCOPY);
    else
        r = StretchBlt(dc, dx, 0, dw, 1, dc, sx, 0, sw, 1, SRCCOPY);
    n = wsprintfA(line, "rule within %s %s %d,%d from %d,%d: %d,", names[kind],
                  bitblt ? "BitBlt" : "StretchBlt", dx, dw, sx, sw, r);
    for (x = 0; x < 16; x++)
        n += wsprintfA(line + n, "%d", (GetPixel(dc, x, 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(dc);
    DeleteObject(bm);
}

/* A memory DC with no bitmap of the probe's, its stock one: GetPixel and
 * SetPixel on it, and copies from it and into it with bitmaps 16 by 1 of
 * `kind`, white or black, plain and mirrored both ways. */
static void stock_rule(int kind)
{
    static const char *names[3] = {"mono", "screen-format", "24-bit section"};
    static const int kinds[3] = {0, 1, 3};
    char line[300];
    int x, n, r, white, mirrored;
    for (white = 0; white < 2; white++)
        for (mirrored = 0; mirrored < 2; mirrored++) {
            HDC stock = CreateCompatibleDC(0), other = gen_dc(kinds[kind]);
            HBITMAP bm = gen_bitmap(kinds[kind], 16, 1, other);
            COLORREF g0 = GetPixel(stock, 0, 0), g1 = GetPixel(stock, 1, 0);
            int set = SetPixel(stock, 0, 0, white ? 0xFFFFFF : 0) != CLR_INVALID;
            if (mirrored)
                r = StretchBlt(other, 5, 0, -5, 1, stock, 4, 0, -5, 1, SRCCOPY);
            else
                r = BitBlt(other, 1, 0, 14, 1, stock, 0, 0, SRCCOPY);
            n = wsprintfA(line, "rule stock %s %s %s: get %lX %lX set %d from it %d,", names[kind],
                          white ? "white" : "black", mirrored ? "mirrored" : "plain",
                          (unsigned long)g0, (unsigned long)g1, set, r);
            for (x = 0; x < 16; x++)
                n += wsprintfA(line + n, "%d", (GetPixel(other, x, 0) & 0xFFFFFF) != 0);
            PatBlt(other, 0, 0, 16, 1, white ? WHITENESS : BLACKNESS);
            SetPixel(stock, 0, 0, white ? 0 : 0xFFFFFF);
            if (mirrored)
                r = StretchBlt(stock, 5, 0, -5, 1, other, 4, 0, -5, 1, SRCCOPY);
            else
                r = BitBlt(stock, 0, 0, 14, 1, other, 1, 0, SRCCOPY);
            n += wsprintfA(line + n, " into it %d,", r);
            for (x = 0; x < 3; x++)
                n += wsprintfA(line + n, " %lX", (unsigned long)GetPixel(stock, x, 0));
            put("%s", line);
            DeleteDC(stock);
            DeleteDC(other);
            DeleteObject(bm);
        }
}

/* Within one monochrome bitmap 16 by 4, rows 0 and 1 set to 1 0 1 1 0
 * and 0 1 1 0 1: StretchBlt from (sx, sy, sw, sh) to (dx, dy, dw, dh);
 * its result and the rows after. */
static void within_rows(int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh)
{
    char line[300];
    HDC dc = gen_dc(0);
    HBITMAP bm = gen_bitmap(0, 16, 4, dc);
    int x, y, r, n;
    SetPixel(dc, 0, 0, 0xFFFFFF);
    SetPixel(dc, 2, 0, 0xFFFFFF);
    SetPixel(dc, 3, 0, 0xFFFFFF);
    SetPixel(dc, 1, 1, 0xFFFFFF);
    SetPixel(dc, 2, 1, 0xFFFFFF);
    SetPixel(dc, 4, 1, 0xFFFFFF);
    r = StretchBlt(dc, dx, dy, dw, dh, dc, sx, sy, sw, sh, SRCCOPY);
    n = wsprintfA(line, "rule2 within mono %d,%d,%d,%d from %d,%d,%d,%d: %d,", dx, dy, dw, dh,
                  sx, sy, sw, sh, r);
    for (y = 0; y < 4; y++) {
        n += wsprintfA(line + n, " ");
        for (x = 0; x < 8; x++)
            n += wsprintfA(line + n, "%d", (GetPixel(dc, x, y) & 0xFFFFFF) != 0);
    }
    put("%s", line);
    DeleteDC(dc);
    DeleteObject(bm);
}

/* The pixels 0 to 7 of `dc`'s row 0 as 0 and 1, "?" where GetPixel
 * can't read one. */
static int row_bits(char *out, HDC dc)
{
    int x, n = 0;
    for (x = 0; x < 8; x++) {
        COLORREF c = GetPixel(dc, x, 0);
        out[n++] = c == CLR_INVALID ? '?' : (c & 0xFFFFFF) ? '1' : '0';
    }
    out[n] = 0;
    return n;
}

/* A memory DC's stock bitmap: whether DCs share it, and what copies read
 * from it and write into it past its one pixel. */
static void stock_rule2(void)
{
    char line[400], bits[16];
    HDC a = CreateCompatibleDC(0), b = CreateCompatibleDC(0), c, w, k;
    HBITMAP wb, kb;
    int n, r;
    n = wsprintfA(line, "rule2 stock shared: same object %d,",
                  GetCurrentObject(a, OBJ_BITMAP) == GetCurrentObject(b, OBJ_BITMAP));
    SetPixel(a, 0, 0, 0xFFFFFF);
    n += wsprintfA(line + n, " b after a set white %lX,", (unsigned long)GetPixel(b, 0, 0));
    SetPixel(b, 0, 0, 0);
    n += wsprintfA(line + n, " a after b set black %lX,", (unsigned long)GetPixel(a, 0, 0));
    SetPixel(a, 0, 0, 0xFFFFFF);
    DeleteDC(a);
    c = CreateCompatibleDC(0);
    n += wsprintfA(line + n, " new DC after %lX", (unsigned long)GetPixel(c, 0, 0));
    put("%s", line);
    /* White and black bitmaps 16 by 1 of each kind to copy from. */
    w = gen_dc(0);
    wb = gen_bitmap(0, 16, 1, w);
    PatBlt(w, 0, 0, 16, 1, WHITENESS);
    k = gen_dc(0);
    kb = gen_bitmap(0, 16, 1, k);
    /* Into it, 8 wide from white, then read through copies. */
    SetPixel(c, 0, 0, 0);
    r = BitBlt(c, 0, 0, 8, 1, w, 0, 0, SRCCOPY);
    row_bits(bits, c);
    n = wsprintfA(line, "rule2 stock into it 8 wide from white mono: %d, get %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = BitBlt(k, 0, 0, 8, 1, c, 0, 0, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " BitBlt 8 from it %d %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 0, 0, 8, 1, c, 0, 0, 8, 1, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " StretchBlt 8 %d %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 8, 0, -8, 1, c, 7, 0, -8, 1, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " both back 8 %d %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 0, 0, 8, 1, c, 0, 0, 4, 1, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " 4 to 8 %d %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 7, 0, -8, 1, c, 0, 0, 8, 1, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " target back 8 %d %s", r, bits);
    put("%s", line);
    /* The same after a black copy into it. */
    SetPixel(c, 0, 0, 0xFFFFFF);
    r = BitBlt(c, 0, 0, 8, 1, k, 8, 0, SRCCOPY);
    row_bits(bits, c);
    n = wsprintfA(line, "rule2 stock into it 8 wide from black mono: %d, get %s,", r, bits);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 8, 0, -8, 1, c, 7, 0, -8, 1, SRCCOPY);
    row_bits(bits, k);
    n += wsprintfA(line + n, " both back 8 %d %s", r, bits);
    put("%s", line);
    /* From colour bitmaps into it, white, black and the source's
     * background colour. */
    {
        static const int kinds[3] = {1, 3, 0};
        static const char *names[3] = {"screen-format", "24-bit section", "mono"};
        static const COLORREF colours[3] = {0xFFFFFF, 0, 0x0000FF};
        int t, q;
        for (t = 0; t < 3; t++)
            for (q = 0; q < 3; q++) {
                HDC s = gen_dc(kinds[t]);
                HBITMAP sb = gen_bitmap(kinds[t], 16, 1, s);
                SetPixel(s, 1, 0, colours[q]);
                SetBkColor(s, colours[q] == 0x0000FF ? 0x0000FF : 0xFFFFFF);
                SetPixel(c, 0, 0, colours[q] ? 0 : 0xFFFFFF);
                r = BitBlt(c, 0, 0, 1, 1, s, 1, 0, SRCCOPY);
                put("rule2 stock from %s %06lX bk %06lX: %d, get %lX", names[t],
                    (unsigned long)colours[q], (unsigned long)GetBkColor(s), r,
                    (unsigned long)GetPixel(c, 0, 0));
                DeleteDC(s);
                DeleteObject(sb);
            }
    }
    DeleteDC(b);
    DeleteDC(c);
    DeleteDC(w);
    DeleteDC(k);
    DeleteObject(wb);
    DeleteObject(kb);
}

/* The stock bitmap's DCs in turn: which reads and writes work, by the
 * order the DCs were made and used in. */
static void stock_rule3(void)
{
    HDC a, b, c, s, m;
    HBITMAP sb, mb;
    COLORREF g1, g2, g3, g4, r1, r2;
    a = CreateCompatibleDC(0);
    b = CreateCompatibleDC(0);
    g1 = GetPixel(b, 0, 0);
    r1 = SetPixel(a, 0, 0, 0xFFFFFF);
    g2 = GetPixel(b, 0, 0);
    g3 = GetPixel(a, 0, 0);
    put("rule3 stock two DCs, b read first: b %lX, a set %lX, b %lX, a %lX", (unsigned long)g1,
        (unsigned long)r1, (unsigned long)g2, (unsigned long)g3);
    DeleteDC(a);
    DeleteDC(b);
    a = CreateCompatibleDC(0);
    b = CreateCompatibleDC(0);
    r1 = SetPixel(a, 0, 0, 0);
    g1 = GetPixel(b, 0, 0);
    r2 = SetPixel(b, 0, 0, 0xFFFFFF);
    g2 = GetPixel(b, 0, 0);
    g3 = GetPixel(a, 0, 0);
    c = CreateCompatibleDC(0);
    g4 = GetPixel(c, 0, 0);
    put("rule3 stock a set black, then b: a set %lX, b %lX, b set %lX, b %lX, a %lX, new %lX",
        (unsigned long)r1, (unsigned long)g1, (unsigned long)r2, (unsigned long)g2,
        (unsigned long)g3, (unsigned long)g4);
    DeleteDC(a);
    DeleteDC(b);
    DeleteDC(c);
    a = CreateCompatibleDC(0);
    b = CreateCompatibleDC(0);
    r1 = SetPixel(b, 0, 0, 0);
    g1 = GetPixel(b, 0, 0);
    g2 = GetPixel(a, 0, 0);
    r2 = SetPixel(a, 0, 0, 0xFFFFFF);
    g3 = GetPixel(a, 0, 0);
    g4 = GetPixel(b, 0, 0);
    put("rule3 stock b set black first: b set %lX, b %lX, a %lX, a set %lX, a %lX, b %lX",
        (unsigned long)r1, (unsigned long)g1, (unsigned long)g2, (unsigned long)r2,
        (unsigned long)g3, (unsigned long)g4);
    DeleteDC(a);
    DeleteDC(b);
    /* From a bitmap of the screen's format, white, into the stock bitmap,
     * a 1 by 1 monochrome bitmap and a 16 by 1 one. */
    s = gen_dc(1);
    sb = gen_bitmap(1, 16, 1, s);
    PatBlt(s, 0, 0, 16, 1, WHITENESS);
    a = CreateCompatibleDC(0);
    SetPixel(a, 0, 0, 0);
    r1 = BitBlt(a, 0, 0, 1, 1, s, 0, 0, SRCCOPY);
    g1 = GetPixel(a, 0, 0);
    m = CreateCompatibleDC(0);
    mb = CreateBitmap(1, 1, 1, 1, 0);
    SelectObject(m, mb);
    PatBlt(m, 0, 0, 1, 1, BLACKNESS);
    r2 = BitBlt(m, 0, 0, 1, 1, s, 0, 0, SRCCOPY);
    g2 = GetPixel(m, 0, 0);
    put("rule3 stock from white screen-format: stock %lu %lX, 1 by 1 mono %lu %lX",
        (unsigned long)r1, (unsigned long)g1, (unsigned long)r2, (unsigned long)g2);
    DeleteDC(m);
    DeleteObject(mb);
    /* Into the stock bitmap at other sizes and mirrored. */
    SetPixel(a, 0, 0, 0);
    r1 = StretchBlt(a, 0, 0, 1, 1, s, 0, 0, 4, 1, SRCCOPY);
    g1 = GetPixel(a, 0, 0);
    SetPixel(a, 0, 0, 0);
    r2 = StretchBlt(a, 0, 0, 4, 1, s, 0, 0, 1, 1, SRCCOPY);
    g2 = GetPixel(a, 0, 0);
    SetPixel(a, 0, 0, 0);
    g4 = StretchBlt(a, 0, 0, 1, 1, s, 0, 0, 1, 1, SRCCOPY);
    g3 = GetPixel(a, 0, 0);
    put("rule3 stock into it from white screen-format: 4 to 1 %lu %lX, 1 to 4 %lu %lX, 1 to 1 "
        "%lu %lX",
        (unsigned long)r1, (unsigned long)g1, (unsigned long)r2, (unsigned long)g2,
        (unsigned long)g4, (unsigned long)g3);
    DeleteDC(a);
    DeleteDC(s);
    DeleteObject(sb);
}

/* Pixel 0 of the stock bitmap of `dc`, read by copying it into a
 * monochrome bitmap: 0 or 1, "?" where the copy failed. */
static char stock_read(HDC dc)
{
    HDC k = gen_dc(0);
    HBITMAP kb = gen_bitmap(0, 16, 1, k);
    char r = '?';
    if (BitBlt(k, 0, 0, 1, 1, dc, 0, 0, SRCCOPY))
        r = (GetPixel(k, 0, 0) & 0xFFFFFF) ? '1' : '0';
    DeleteDC(k);
    DeleteObject(kb);
    return r;
}

/* Sets pixel 0 of the stock bitmap of `dc` by copying a monochrome
 * pixel into it: the copy's result. */
static int stock_write(HDC dc, int white)
{
    HDC k = gen_dc(0);
    HBITMAP kb = gen_bitmap(0, 16, 1, k);
    int r;
    PatBlt(k, 0, 0, 16, 1, white ? WHITENESS : BLACKNESS);
    r = BitBlt(dc, 0, 0, 1, 1, k, 0, 0, SRCCOPY);
    DeleteDC(k);
    DeleteObject(kb);
    return r;
}

/* The stock bitmap again, read and written only by copies. */
static void stock_rule4(void)
{
    static const int kinds[3] = {1, 3, 0};
    static const char *names[3] = {"screen-format", "24-bit section", "mono"};
    char line[400], bits[16];
    HDC a = CreateCompatibleDC(0), b, k, s;
    HBITMAP kb, sb;
    int n, r, t, white;
    n = wsprintfA(line, "rule4 stock: fresh %c,", stock_read(a));
    r = stock_write(a, 1);
    n += wsprintfA(line + n, " write white %d %c,", r, stock_read(a));
    b = CreateCompatibleDC(0);
    n += wsprintfA(line + n, " another DC %c,", stock_read(b));
    r = stock_write(b, 0);
    n += wsprintfA(line + n, " it writes black %d, first %c", r, stock_read(a));
    put("%s", line);
    DeleteDC(b);
    for (t = 0; t < 3; t++)
        for (white = 0; white < 2; white++) {
            s = gen_dc(kinds[t]);
            sb = gen_bitmap(kinds[t], 16, 1, s);
            PatBlt(s, 0, 0, 16, 1, white ? WHITENESS : BLACKNESS);
            stock_write(a, !white);
            r = BitBlt(a, 0, 0, 1, 1, s, 0, 0, SRCCOPY);
            put("rule4 stock from %s %s: %d %c", names[t], white ? "white" : "black", r,
                stock_read(a));
            stock_write(a, !white);
            r = StretchBlt(a, 0, 0, 1, 1, s, 0, 0, 4, 1, SRCCOPY);
            n = wsprintfA(line, "rule4 stock into it from %s %s: 4 to 1 %d %c,", names[t],
                          white ? "white" : "black", r, stock_read(a));
            stock_write(a, !white);
            r = StretchBlt(a, 0, 0, 4, 1, s, 0, 0, 1, 1, SRCCOPY);
            n += wsprintfA(line + n, " 1 to 4 %d %c,", r, stock_read(a));
            stock_write(a, !white);
            r = StretchBlt(a, 1, 0, -1, 1, s, 0, 0, 1, 1, SRCCOPY);
            n += wsprintfA(line + n, " target back %d %c,", r, stock_read(a));
            stock_write(a, !white);
            r = StretchBlt(a, 1, 0, -1, 1, s, 1, 0, -1, 1, SRCCOPY);
            n += wsprintfA(line + n, " both back %d %c", r, stock_read(a));
            put("%s", line);
            DeleteDC(s);
            DeleteObject(sb);
        }
    /* From it, white, into a black monochrome bitmap 16 by 1. */
    stock_write(a, 1);
    k = gen_dc(0);
    kb = gen_bitmap(0, 16, 1, k);
    {
        static const int args[7][8] = {{0, 0, 4, 1, 0, 0, 1, 1}, {0, 0, 2, 1, 0, 0, 2, 1},
                                       {0, 0, 8, 1, 0, 0, 4, 1}, {1, 0, -1, 1, 0, 0, 1, 1},
                                       {1, 0, -1, 1, 1, 0, -1, 1}, {0, 0, 1, 1, 0, 0, 1, 1},
                                       {2, 0, 1, 1, 0, 0, 1, 1}};
        int i;
        for (i = 0; i < 7; i++) {
            PatBlt(k, 0, 0, 16, 1, BLACKNESS);
            r = StretchBlt(k, args[i][0], args[i][1], args[i][2], args[i][3], a, args[i][4],
                           args[i][5], args[i][6], args[i][7], SRCCOPY);
            row_bits(bits, k);
            put("rule4 stock from it %d,%d,%d,%d from %d,%d,%d,%d: %d %s", args[i][0], args[i][1],
                args[i][2], args[i][3], args[i][4], args[i][5], args[i][6], args[i][7], r, bits);
        }
    }
    DeleteDC(k);
    DeleteObject(kb);
    DeleteDC(a);
}

/* From a white bitmap of `kind`, 4 by 1, with a source rectangle past
 * its pixels, into a black monochrome bitmap 16 by 1: the result and the
 * pixels lit. A stretch from a source starting before the bitmap, 4 to 8
 * from -2, stopped Windows 98 SE's guest, so it isn't here. */
static void past_rule(int kind)
{
    static const char *names[4] = {"mono", "screen-format", "24-bit section", "1-bit section"};
    static const int kinds[4] = {0, 1, 3, 2};
    static const int args[7][8] = {
        {0, 0, 8, 1, 0, 0, 8, 1}, {0, 0, 16, 1, 0, 0, 8, 1}, {0, 0, 4, 1, 0, 0, 8, 1},
        {0, 0, 8, 1, -2, 0, 8, 1}, {7, 0, -8, 1, 0, 0, 8, 1}, {0, 0, 2, 1, 2, 0, 4, 1},
        {0, 0, 8, 2, 0, 0, 4, 2}};
    char line[200];
    int i, x, n, r;
    for (i = 0; i < 7; i++) {
        HDC s = gen_dc(kinds[kind]), k = gen_dc(0);
        HBITMAP sb = gen_bitmap(kinds[kind], 4, 1, s), kb = gen_bitmap(0, 16, 1, k);
        PatBlt(s, 0, 0, 4, 1, WHITENESS);
        r = StretchBlt(k, args[i][0], args[i][1], args[i][2], args[i][3], s, args[i][4],
                       args[i][5], args[i][6], args[i][7], SRCCOPY);
        n = wsprintfA(line, "rule5 past %s %d,%d,%d,%d from %d,%d,%d,%d: %d ", names[kind],
                      args[i][0], args[i][1], args[i][2], args[i][3], args[i][4], args[i][5],
                      args[i][6], args[i][7], r);
        for (x = 0; x < 16; x++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* A DIB section of `bpp` bits, 4 by 2 (bottom-up), its memory filled
 * with `fill` and then its top row's 4 pixels white: stretched from 8 of
 * its pixels across into 16 of a black monochrome bitmap, and from 8 to
 * 4; the result and the pixels lit. */
static void pad_rule(int bpp, int fill)
{
    DWORD info[12];
    unsigned char *bits;
    HDC s = CreateCompatibleDC(0), k = gen_dc(0);
    HBITMAP sb, kb = gen_bitmap(0, 16, 1, k);
    char line[200];
    int x, n, r, stride = ((4 * bpp + 31) / 32) * 4;
    memset(info, 0, sizeof info);
    info[0] = 40;
    info[1] = 4;
    info[2] = 2;
    info[3] = bpp << 16 | 1;
    info[8] = bpp <= 8 ? 2 : 0;
    info[11] = 0xFFFFFF;
    sb = CreateDIBSection(s, (BITMAPINFO *)info, DIB_RGB_COLORS, (void **)&bits, 0, 0);
    SelectObject(s, sb);
    memset(bits, fill, stride * 2);
    GdiFlush();
    for (x = 0; x < 4; x++)
        SetPixel(s, x, 0, 0xFFFFFF);
    r = StretchBlt(k, 0, 0, 16, 1, s, 0, 0, 8, 1, SRCCOPY);
    n = wsprintfA(line, "rule6 past %d-bit section filled %02X: 8 to 16 %d ", bpp, fill, r);
    for (x = 0; x < 16; x++)
        n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
    PatBlt(k, 0, 0, 16, 1, BLACKNESS);
    r = StretchBlt(k, 0, 0, 4, 1, s, 0, 0, 8, 1, SRCCOPY);
    n += wsprintfA(line + n, ", 8 to 4 %d ", r);
    for (x = 0; x < 16; x++)
        n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(s);
    DeleteDC(k);
    DeleteObject(sb);
    DeleteObject(kb);
}

/* Whether `edge_rule` copies onto a white target. */
static int edge_white;

/* A DIB section of `bpp` bits (2 colours, black and white), `w` by 2,
 * bottom-up, its row 0 set to the bits of `pat` from pixel 0 (white where
 * set): StretchBlt from it into a black monochrome bitmap 32 by 1 from
 * source rectangles of 5 to 16 pixels starting at -2, 0 or 2, past its
 * right or left edge where the section is narrower; the result and the
 * pixels lit. */
static void edge_rule(int bpp, int w, int pat)
{
    static const int args[10][4] = {{0, 16, 0, 8}, {7, -8, 0, 8}, {0, 12, 0, 6}, {0, 4, 0, 8},
                                    {0, 24, 0, 8}, {0, 16, 2, 8}, {0, 16, -2, 8}, {15, -16, 0, 8},
                                    {0, 32, 0, 16}, {0, 10, 0, 5}};
    DWORD info[12];
    void *bits;
    char line[200];
    int i, x, n, r;
    memset(info, 0, sizeof info);
    info[0] = 40;
    info[1] = w;
    info[2] = 2;
    info[3] = bpp << 16 | 1;
    info[8] = 2;
    info[11] = 0xFFFFFF;
    for (i = 0; i < 10; i++) {
        HDC s = CreateCompatibleDC(0), k = gen_dc(0);
        HBITMAP sb = CreateDIBSection(s, (BITMAPINFO *)info, DIB_RGB_COLORS, &bits, 0, 0);
        HBITMAP kb = gen_bitmap(0, 32, 1, k);
        SelectObject(s, sb);
        if (edge_white)
            PatBlt(k, 0, 0, 32, 1, WHITENESS);
        PatBlt(s, 0, 0, w, 2, BLACKNESS);
        for (x = 0; x < w; x++)
            if (pat >> x & 1)
                SetPixel(s, x, 0, 0xFFFFFF);
        r = StretchBlt(k, args[i][0], 0, args[i][1], 1, s, args[i][2], 0, args[i][3], 1, SRCCOPY);
        n = wsprintfA(line, "rule7 %d-bit width %d pattern %X%s %d,%d from %d,%d: %d ", bpp, w, pat,
                      edge_white ? " on white" : "",
                      args[i][0], args[i][1], args[i][2], args[i][3], r);
        for (x = 0; x < 32; x++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* As `edge_rule` down a column: a 1-bit section 1 by `h`, its pixels
 * the bits of `pat` from row 0 (the top), into a black monochrome bitmap
 * 1 by 32. */
static void edge_rule_down(int h, int pat)
{
    static const int args[4][4] = {{0, 16, 0, 8}, {7, -8, 0, 8}, {0, 4, 0, 8}, {0, 16, -2, 8}};
    DWORD info[12];
    void *bits;
    char line[200];
    int i, y, n, r;
    memset(info, 0, sizeof info);
    info[0] = 40;
    info[1] = 1;
    info[2] = h;
    info[3] = 1 << 16 | 1;
    info[8] = 2;
    info[11] = 0xFFFFFF;
    for (i = 0; i < 4; i++) {
        HDC s = CreateCompatibleDC(0), k = gen_dc(0);
        HBITMAP sb = CreateDIBSection(s, (BITMAPINFO *)info, DIB_RGB_COLORS, &bits, 0, 0);
        HBITMAP kb = gen_bitmap(0, 1, 32, k);
        SelectObject(s, sb);
        PatBlt(s, 0, 0, 1, h, BLACKNESS);
        for (y = 0; y < h; y++)
            if (pat >> y & 1)
                SetPixel(s, 0, y, 0xFFFFFF);
        r = StretchBlt(k, 0, args[i][0], 1, args[i][1], s, 0, args[i][2], 1, args[i][3], SRCCOPY);
        n = wsprintfA(line, "rule7 down 1-bit height %d pattern %X %d,%d from %d,%d: %d ", h, pat,
                      args[i][0], args[i][1], args[i][2], args[i][3], r);
        for (y = 0; y < 32; y++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, 0, y) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* From a bitmap of `kind` (`gen_bitmap`), 4 by 2, black but its row 0's
 * pixels 0 and 2, into a white monochrome bitmap 32 by 1, copies at
 * their size reaching past the source's edges; the result and the
 * pixels lit. */
static void same_edge(int kind, const char *name)
{
    /* dx, dw, sx, sw, by BitBlt where bitblt */
    static const int args[7][5] = {{0, 8, 0, 8, 1}, {0, 8, -2, 8, 1}, {0, 8, 0, 8, 0},
                                   {0, 8, -2, 8, 0}, {7, -8, 7, -8, 0}, {0, 8, 2, 8, 1},
                                   {7, -8, 5, -8, 0}};
    char line[200];
    int i, x, n, r;
    for (i = 0; i < 7; i++) {
        HDC s = gen_dc(kind), k = gen_dc(0);
        HBITMAP sb = gen_bitmap(kind, 4, 2, s), kb = gen_bitmap(0, 32, 1, k);
        PatBlt(s, 0, 0, 4, 2, BLACKNESS);
        SetPixel(s, 0, 0, 0xFFFFFF);
        SetPixel(s, 2, 0, 0xFFFFFF);
        PatBlt(k, 0, 0, 32, 1, WHITENESS);
        if (args[i][4])
            r = BitBlt(k, args[i][0], 0, args[i][1], 1, s, args[i][2], 0, SRCCOPY);
        else
            r = StretchBlt(k, args[i][0], 0, args[i][1], 1, s, args[i][2], 0, args[i][3], 1,
                           SRCCOPY);
        n = wsprintfA(line, "rule8 %s %s %d,%d from %d,%d: %d ", name,
                      args[i][4] ? "BitBlt" : "StretchBlt", args[i][0], args[i][1], args[i][2],
                      args[i][3], r);
        for (x = 0; x < 32; x++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* An 8-bit section 1 by 4 (2 colours), rows 0 and 2 white, stretched
 * down past its edges into a white monochrome bitmap 1 by 32. */
static void down_edge(void)
{
    static const int args[4][4] = {{0, 16, 0, 8}, {7, -8, 0, 8}, {0, 16, -2, 8}, {0, 4, 0, 8}};
    char line[200];
    int i, y, n, r;
    for (i = 0; i < 4; i++) {
        HDC s = gen_dc(5), k = gen_dc(0);
        HBITMAP sb = gen_bitmap(5, 1, 4, s), kb = gen_bitmap(0, 1, 32, k);
        PatBlt(s, 0, 0, 1, 4, BLACKNESS);
        SetPixel(s, 0, 0, 0xFFFFFF);
        SetPixel(s, 0, 2, 0xFFFFFF);
        PatBlt(k, 0, 0, 1, 32, WHITENESS);
        r = StretchBlt(k, 0, args[i][0], 1, args[i][1], s, 0, args[i][2], 1, args[i][3], SRCCOPY);
        n = wsprintfA(line, "rule8 down 8-bit section %d,%d from %d,%d: %d ", args[i][0],
                      args[i][1], args[i][2], args[i][3], r);
        for (y = 0; y < 32; y++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, 0, y) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* A DIB section of `bpp` bits (black and white in its table), `w` by `h`,
 * top-down where `down`, black, selected into `dc`. Where `around` is 0
 * to 255 its bits are at byte 256 of a file mapping of 4096 bytes whose
 * other bytes are all `around` (*map and *view; *at gets the bits' place
 * in the view, -1 where they aren't in it); else (-1) a plain section. */
static HBITMAP mapped_section(HDC dc, int bpp, int w, int h, int down, int around, HANDLE *map,
                              BYTE **view, int *at)
{
    DWORD info[12];
    void *bits = 0;
    HBITMAP bm;
    *map = 0;
    *view = 0;
    *at = -1;
    if (around >= 0) {
        *map = CreateFileMappingA(INVALID_HANDLE_VALUE, 0, PAGE_READWRITE, 0, 4096, 0);
        if (*map)
            *view = (BYTE *)MapViewOfFile(*map, FILE_MAP_ALL_ACCESS, 0, 0, 0);
        if (*view)
            memset(*view, around, 4096);
    }
    memset(info, 0, sizeof info);
    info[0] = 40;
    info[1] = w;
    info[2] = down ? (DWORD)-h : (DWORD)h;
    info[3] = bpp << 16 | 1;
    info[8] = bpp <= 8 ? 2 : 0;
    info[11] = 0xFFFFFF;
    bm = CreateDIBSection(dc, (BITMAPINFO *)info, DIB_RGB_COLORS, &bits, *map, *map ? 256 : 0);
    if (*view && bits)
        *at = (BYTE *)bits >= *view && (BYTE *)bits < *view + 4096 ? (int)((BYTE *)bits - *view)
                                                                    : -1;
    SelectObject(dc, bm);
    PatBlt(dc, 0, 0, w, h, BLACKNESS);
    GdiFlush();
    return bm;
}

static void mapped_done(HANDLE map, BYTE *view)
{
    if (view)
        UnmapViewOfFile(view);
    if (map)
        CloseHandle(map);
}

/* From a section of `bpp` bits 4 by 4 (`mapped_section`, `around`),
 * its row 0's pixels 0 and 2 white (across) or column 0's rows 0 and 2
 * (down where `col`), stretched from 8 pixels starting at `start` into
 * 16 of a black monochrome bitmap 32 by 1 (1 by 32 down); the result,
 * where the bits were put and the pixels lit. */
static void map_edge(int bpp, int col, int down, int around, int start)
{
    HDC s = CreateCompatibleDC(0), k = gen_dc(0);
    HANDLE map;
    BYTE *view;
    int at, i, n, r;
    HBITMAP sb = mapped_section(s, bpp, 4, 4, down, around, &map, &view, &at);
    HBITMAP kb = gen_bitmap(0, col ? 1 : 32, col ? 32 : 1, k);
    char line[200];
    SetPixel(s, 0, 0, 0xFFFFFF);
    SetPixel(s, col ? 0 : 2, col ? 2 : 0, 0xFFFFFF);
    if (col)
        r = StretchBlt(k, 0, 0, 1, 16, s, 0, start, 1, 8, SRCCOPY);
    else
        r = StretchBlt(k, 0, 0, 16, 1, s, start, 0, 8, 1, SRCCOPY);
    n = wsprintfA(line, "rule10 %d-bit %s %s around %d from %d: %d at %d ", bpp,
                  col ? "down" : "across", down ? "top-down" : "bottom-up", around, start, r, at);
    for (i = 0; i < 16; i++)
        n += wsprintfA(line + n, "%d",
                       (GetPixel(k, col ? 0 : i, col ? i : 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(s);
    DeleteDC(k);
    DeleteObject(sb);
    DeleteObject(kb);
    mapped_done(map, view);
}

/* From a bitmap of `kind` (`gen_bitmap`) 4 by 1, all white, into a
 * monochrome bitmap 32 by 1, white or black: source rectangles of
 * height 0 and wholly outside it. From a monochrome bitmap the one
 * wholly before it is left out: a stretch from before a bitmap of GDI's
 * stopped Windows 98 SE's guest (README, "EMFPRBK.EXE"). */
static void pad_odd(int kind, const char *name)
{
    static const int args[4][6] = {
        {0, 16, 0, 8, 0, 0}, {0, 16, 10, 4, 1, 0}, {0, 16, -8, 4, 1, 0}, {0, 8, 0, 8, 1, 4}};
    char line[200];
    int i, x, n, r, white;
    for (white = 0; white < 2; white++)
        for (i = 0; i < 4; i++) {
            HDC s, k;
            HBITMAP sb, kb;
            if (kind == 0 && args[i][2] < 0)
                continue;
            s = gen_dc(kind);
            k = gen_dc(0);
            sb = gen_bitmap(kind, 4, 1, s);
            kb = gen_bitmap(0, 32, 1, k);
            PatBlt(s, 0, 0, 4, 1, WHITENESS);
            PatBlt(k, 0, 0, 32, 1, white ? WHITENESS : BLACKNESS);
            r = StretchBlt(k, args[i][0], 0, args[i][1], 1, s, args[i][2], args[i][5],
                           args[i][3], args[i][4], SRCCOPY);
            n = wsprintfA(line, "rule11 %s on %s %d,%d from %d,%d,%d,%d: %d ", name,
                          white ? "white" : "black", args[i][0], args[i][1], args[i][2],
                          args[i][5], args[i][3], args[i][4], r);
            for (x = 0; x < 32; x++)
                n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
            put("%s", line);
            DeleteDC(s);
            DeleteDC(k);
            DeleteObject(sb);
            DeleteObject(kb);
        }
}

/* From an 8- and a 24-bit section 4 by 1, pixels 0 and 2 white, past
 * their edges into targets of other kinds, white: the pixels not black. */
static void pad_targets(void)
{
    static const int sources[2] = {5, 3};
    static const char *snames[2] = {"8-bit section", "24-bit section"};
    static const int targets[4] = {1, 3, 2, 5};
    static const char *tnames[4] = {"screen-format", "24-bit section", "1-bit section",
                                    "8-bit section"};
    static const int args[3][5] = {{0, 16, 0, 8, 0}, {0, 16, -2, 8, 0}, {0, 4, 0, 8, 1}};
    char line[200];
    int a, b, i, x, n, r;
    for (a = 0; a < 2; a++)
        for (b = 0; b < 4; b++)
            for (i = 0; i < 3; i++) {
                HDC s = gen_dc(sources[a]), k = gen_dc(targets[b]);
                HBITMAP sb = gen_bitmap(sources[a], 4, 1, s), kb = gen_bitmap(targets[b], 32, 1, k);
                SetPixel(s, 0, 0, 0xFFFFFF);
                SetPixel(s, 2, 0, 0xFFFFFF);
                PatBlt(k, 0, 0, 32, 1, WHITENESS);
                SetStretchBltMode(k, args[i][4] ? BLACKONWHITE : COLORONCOLOR);
                r = StretchBlt(k, args[i][0], 0, args[i][1], 1, s, args[i][2], 0, args[i][3], 1,
                               SRCCOPY);
                n = wsprintfA(line, "rule12 %s to %s%s %d,%d from %d,%d: %d ", snames[a],
                              tnames[b], args[i][4] ? " BLACKONWHITE" : "", args[i][0],
                              args[i][1], args[i][2], args[i][3], r);
                for (x = 0; x < 32; x++)
                    n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
                put("%s", line);
                DeleteDC(s);
                DeleteDC(k);
                DeleteObject(sb);
                DeleteObject(kb);
            }
    {
        /* Into a monochrome bitmap, BLACKONWHITE, 8 to 4 partly past. */
        HDC s = gen_dc(5), k = gen_dc(0);
        HBITMAP sb = gen_bitmap(5, 4, 1, s), kb = gen_bitmap(0, 32, 1, k);
        PatBlt(s, 0, 0, 4, 1, WHITENESS);
        PatBlt(k, 0, 0, 32, 1, WHITENESS);
        SetStretchBltMode(k, WHITEONBLACK);
        r = StretchBlt(k, 0, 0, 4, 1, s, 0, 0, 8, 1, SRCCOPY);
        n = wsprintfA(line, "rule12 white 8-bit section to mono WHITEONBLACK 0,4 from 0,8: %d ",
                      r);
        for (x = 0; x < 32; x++)
            n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
        put("%s", line);
        DeleteDC(s);
        DeleteDC(k);
        DeleteObject(sb);
        DeleteObject(kb);
    }
}

/* From a monochrome bitmap 4 by 4, pixels (0,0) and (2,0) and (0,2)
 * white, copies past its edges into a white target of `tk` 32 by 32
 * through `rop`: across row 0 or down column 0; the result and the
 * pixels of row 0 (or column 0) not black. */
static void own_more(int tk, const char *tname, DWORD rop, const char *rname, int col,
                     int dx, int dw, int sx, int sw)
{
    HDC s = gen_dc(0), k = gen_dc(tk);
    HBITMAP sb = gen_bitmap(0, 4, 4, s), kb = gen_bitmap(tk, 32, 32, k);
    char line[200];
    int i, n, r;
    SetPixel(s, 0, 0, 0xFFFFFF);
    SetPixel(s, 2, 0, 0xFFFFFF);
    SetPixel(s, 0, 2, 0xFFFFFF);
    PatBlt(k, 0, 0, 32, 32, WHITENESS);
    if (col)
        r = StretchBlt(k, 0, dx, 1, dw, s, 0, sx, 1, sw, rop);
    else
        r = StretchBlt(k, dx, 0, dw, 1, s, sx, 0, sw, 1, rop);
    n = wsprintfA(line, "rule13 mono to %s %s %s %d,%d from %d,%d: %d ", tname, rname,
                  col ? "down" : "across", dx, dw, sx, sw, r);
    for (i = 0; i < 32; i++)
        n += wsprintfA(line + n, "%d", (GetPixel(k, col ? 0 : i, col ? i : 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(s);
    DeleteDC(k);
    DeleteObject(sb);
    DeleteObject(kb);
}

/* Whether a failing StretchBlt from past a monochrome bitmap's edge
 * counts as the target DC's first stretch: StretchDIBits after it. */
static void own_first(void)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    int t;
    for (t = 0; t < 4; t++) {
        HDC s = gen_dc(0), to = first_target(t);
        HBITMAP sb = gen_bitmap(0, 4, 1, s);
        int r = StretchBlt(to, 0, 0, 16, 1, s, 0, 0, 8, 1, SRCCOPY);
        DWORD e = first_call(to, 24, 5, 2);
        put("rule13 first: failing StretchBlt into %s: %d, then StretchDIBits err %lu",
            targets[t], r, e);
        first_done(to);
        to = first_target(t);
        r = StretchBlt(to, 0, 0, 8, 1, s, 0, 0, 4, 1, SRCCOPY);
        e = first_call(to, 24, 5, 2);
        put("rule13 first: inside StretchBlt into %s: %d, then StretchDIBits err %lu",
            targets[t], r, e);
        first_done(to);
        DeleteDC(s);
        DeleteObject(sb);
    }
}

/* Within one bitmap of `kind`, 16 by 1, pixels 0 to 4 set to 1 0 1 1 0:
 * StretchBlt (or BitBlt) from 0,5 to 2,5 through `rop`. */
static void within_rop(int kind, DWORD rop, const char *rname, int bitblt)
{
    static const char *names[4] = {"mono", "screen-format", "24-bit section", "1-bit section"};
    static const int kinds[4] = {0, 1, 3, 2};
    char line[300];
    HDC dc = gen_dc(kinds[kind]);
    HBITMAP bm = gen_bitmap(kinds[kind], 16, 1, dc);
    int x, r, n;
    SetPixel(dc, 0, 0, 0xFFFFFF);
    SetPixel(dc, 2, 0, 0xFFFFFF);
    SetPixel(dc, 3, 0, 0xFFFFFF);
    if (bitblt)
        r = BitBlt(dc, 2, 0, 5, 1, dc, 0, 0, rop);
    else
        r = StretchBlt(dc, 2, 0, 5, 1, dc, 0, 0, 5, 1, rop);
    n = wsprintfA(line, "rule14 within %s %s %s 2,5 from 0,5: %d,", names[kind], rname,
                  bitblt ? "BitBlt" : "StretchBlt", r);
    for (x = 0; x < 16; x++)
        n += wsprintfA(line + n, "%d", (GetPixel(dc, x, 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(dc);
    DeleteObject(bm);
}

/* StretchDIBits of a 24-bit DIB 5 by 1, each pixel white alone, into a
 * black bitmap of `tk` 16 by 16 at x 1: the target pixels lit, as
 * `mono_gen2` lists them. */
static void dib_into(int tk, const char *tname, int dw)
{
    char line[600];
    int k, x, y, n = wsprintfA(line, "rule15 StretchDIBits 24-bit to %s 5 to %d at 1:", tname, dw);
    for (k = 0; k < 5; k++) {
        DWORD info[10];
        BYTE pix[16];
        HDC to = gen_dc(tk);
        HBITMAP bm = gen_bitmap(tk, 16, 16, to);
        int lit = 0;
        memset(info, 0, sizeof info);
        info[0] = 40;
        info[1] = 5;
        info[2] = 1;
        info[3] = 24 << 16 | 1;
        memset(pix, 0, sizeof pix);
        pix[k * 3] = pix[k * 3 + 1] = pix[k * 3 + 2] = 0xFF;
        SetStretchBltMode(to, COLORONCOLOR);
        StretchDIBits(to, 1, 0, dw, 1, 0, 0, 5, 1, pix, (BITMAPINFO *)info, DIB_RGB_COLORS,
                      SRCCOPY);
        n += wsprintfA(line + n, " ");
        for (y = 0; y < 16; y++)
            for (x = 0; x < 16; x++)
                if (GetPixel(to, x, y) & 0xFFFFFF) {
                    n += wsprintfA(line + n, "%X%X", x, y);
                    lit = 1;
                }
        if (!lit)
            n += wsprintfA(line + n, "-");
        DeleteDC(to);
        DeleteObject(bm);
    }
    put("%s", line);
}

/* A monochrome bitmap and the probe's window, each way, a shrink by one
 * (5 to 4) in COLORONCOLOR: for each source pixel white alone, the
 * target pixels lit. */
static void ends_window(int into_window)
{
    HWND w = probe_window();
    HDC wdc = GetDC(w);
    char line[300];
    int k, x, n = wsprintfA(line, "rule16 %s 5 to 4:", into_window ? "mono to window"
                                                                    : "window to mono");
    for (k = 0; k < 5; k++) {
        HDC m = gen_dc(0);
        HBITMAP bm = gen_bitmap(0, 16, 1, m);
        int lit = 0;
        PatBlt(wdc, 0, 0, 40, 4, BLACKNESS);
        if (into_window) {
            SetPixel(m, k, 0, 0xFFFFFF);
            SetStretchBltMode(wdc, COLORONCOLOR);
            StretchBlt(wdc, 1, 1, 4, 1, m, 0, 0, 5, 1, SRCCOPY);
        } else {
            SetPixel(wdc, 1 + k, 1, 0xFFFFFF);
            SetStretchBltMode(m, COLORONCOLOR);
            StretchBlt(m, 1, 0, 4, 1, wdc, 1, 1, 5, 1, SRCCOPY);
        }
        n += wsprintfA(line + n, " ");
        for (x = 0; x < 16; x++)
            if (into_window ? (GetPixel(wdc, x, 1) & 0xFFFFFF) : (GetPixel(m, x, 0) & 0xFFFFFF)) {
                n += wsprintfA(line + n, "%X", x);
                lit = 1;
            }
        if (!lit)
            n += wsprintfA(line + n, "-");
        DeleteDC(m);
        DeleteObject(bm);
    }
    ReleaseDC(w, wdc);
    put("%s", line);
}

/* StretchDIBits of a 1-bit DIB (black and white) into a monochrome
 * bitmap, 5 to 4 and 4 by 2 to 3 by 1, each pixel white alone. */
static void dib_into_mono(int w, int h, int dw, int dh)
{
    char line[600];
    int k, x, y, n = wsprintfA(line, "rule16 StretchDIBits 1-bit to mono %dx%d to %dx%d:", w, h,
                               dw, dh);
    for (k = 0; k < w * h; k++) {
        DWORD info[12];
        DWORD rows[4];
        HDC to = gen_dc(0);
        HBITMAP bm = gen_bitmap(0, 16, 16, to);
        int lit = 0;
        memset(info, 0, sizeof info);
        info[0] = 40;
        info[1] = w;
        info[2] = (DWORD)-h;
        info[3] = 1 << 16 | 1;
        info[8] = 2;
        info[11] = 0xFFFFFF;
        memset(rows, 0, sizeof rows);
        ((BYTE *)&rows[k / w])[0] = (BYTE)(0x80 >> (k % w));
        SetStretchBltMode(to, COLORONCOLOR);
        StretchDIBits(to, 1, 0, dw, dh, 0, 0, w, h, rows, (BITMAPINFO *)info, DIB_RGB_COLORS,
                      SRCCOPY);
        n += wsprintfA(line + n, " ");
        for (y = 0; y < 16; y++)
            for (x = 0; x < 16; x++)
                if (GetPixel(to, x, y) & 0xFFFFFF) {
                    n += wsprintfA(line + n, "%X%X", x, y);
                    lit = 1;
                }
        if (!lit)
            n += wsprintfA(line + n, "-");
        DeleteDC(to);
        DeleteObject(bm);
    }
    put("%s", line);
}

/* The cases the 20th evidence pass of #4509 asked for: what lies past a
 * DIB section's edges (in memory the probe sets), source rectangles of
 * no height or outside, targets other than monochrome, the failure past
 * a GDI bitmap through other ROPs and down, copies within 1-bit bitmaps
 * through other ROPs, the 24-bit shift through StretchDIBits, mirrored
 * down and clipped, and shrinks by one between monochrome bitmaps and a
 * window. */
static void kept_rules5(void)
{
    static const int depths[5] = {1, 4, 8, 24, 32};
    static const int arounds[4] = {-1, 0, 0xFF, 1};
    static const int starts[3] = {0, -2, -4};
    int d, c, t, a, s;
    put("rule10 first in the process");
    down_edge();
    edge_white = 1;
    edge_rule(8, 4, 0x5);
    edge_rule(24, 4, 0x5);
    edge_white = 0;
    for (d = 0; d < 5; d++)
        for (c = 0; c < 2; c++)
            for (t = 0; t < 2; t++)
                for (a = 0; a < 4; a++)
                    for (s = 0; s < 3; s++)
                        map_edge(depths[d], c, t, arounds[a], starts[s]);
    pad_odd(5, "8-bit section");
    pad_odd(3, "24-bit section");
    pad_odd(2, "1-bit section");
    pad_odd(0, "mono");
    pad_targets();
    own_more(0, "mono", NOTSRCCOPY, "NOTSRCCOPY", 0, 0, 16, 0, 8);
    own_more(0, "mono", SRCINVERT, "SRCINVERT", 0, 0, 16, 0, 8);
    own_more(0, "mono", SRCAND, "SRCAND", 0, 0, 16, 0, 8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 0, 16, 0, 8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 7, -8, 0, 8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 0, 8, 7, -8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 0, 8, 0, 8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 0, 7, -8, 0, 8);
    own_more(1, "screen-format", SRCCOPY, "SRCCOPY", 0, 0, 16, 0, 8);
    own_more(3, "24-bit section", SRCCOPY, "SRCCOPY", 0, 0, 16, 0, 8);
    own_more(2, "1-bit section", SRCCOPY, "SRCCOPY", 0, 0, 16, 0, 8);
    own_more(3, "24-bit section", SRCCOPY, "SRCCOPY", 0, 7, -8, 0, 8);
    own_first();
    within_rop(0, NOTSRCCOPY, "NOTSRCCOPY", 0);
    within_rop(0, NOTSRCCOPY, "NOTSRCCOPY", 1);
    within_rop(0, SRCINVERT, "SRCINVERT", 1);
    within_rop(0, SRCAND, "SRCAND", 1);
    within_rop(0, SRCPAINT, "SRCPAINT", 1);
    within_rop(3, NOTSRCCOPY, "NOTSRCCOPY", 1);
    within_rop(3, SRCINVERT, "SRCINVERT", 0);
    within_rop(1, NOTSRCCOPY, "NOTSRCCOPY", 1);
    within_rop(2, NOTSRCCOPY, "NOTSRCCOPY", 1);
    dib_into(2, "1-bit section", 5);
    dib_into(2, "1-bit section", 4);
    dib_into(0, "mono", 5);
    dib_into(0, "mono", 4);
    mono_gen2("rule15 24 to 1 5x2 to 5x2 at 1 target down", 0, SRCCOPY, 3, 2, 5, 2, 1, 1, 5, -2,
              0, 0, 5, 2, 0, 0);
    mono_gen2("rule15 24 to 1 5x2 to 5x2 at 1 source down", 0, SRCCOPY, 3, 2, 5, 2, 1, 0, 5, 2,
              0, 1, 5, -2, 0, 0);
    mono_gen2("rule15 24 to 1 5x2 to 5x2 at 1 both down", 0, SRCCOPY, 3, 2, 5, 2, 1, 1, 5, -2, 0,
              1, 5, -2, 0, 0);
    mono_gen2("rule15 24 to mono 5x2 to 5x2 at 1 target down", 0, SRCCOPY, 3, 0, 5, 2, 1, 1, 5,
              -2, 0, 0, 5, 2, 0, 0);
    gen_clip = 1;
    mono_gen2("rule15 24 to 1 5 to 5 at 1 clipped", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule15 24 to mono 5 to 5 at 1 clipped", 0, SRCCOPY, 3, 0, 5, 1, 1, 0, 5, 1, 0, 0,
              5, 1, 0, 0);
    gen_clip = 0;
    ends_window(1);
    ends_window(0);
    dib_into_mono(5, 1, 4, 1);
    dib_into_mono(4, 2, 3, 1);
    dib_into_mono(5, 1, 5, 1);
}

/* The first edge cases again after every other case of the run. */
static void kept_rules5_again(void)
{
    put("rule10 again at the end");
    down_edge();
    edge_white = 1;
    edge_rule(8, 4, 0x5);
    edge_rule(24, 4, 0x5);
    edge_white = 0;
}

/* StretchDIBits of a 24-bit (`bpp` 24) or 1-bit DIB 5 by 1, each pixel
 * white alone, into a black bitmap of `tk` 16 by 16, (dx, dw) from
 * (sx, sw): the target pixels lit, as `mono_gen2` lists them. */
static void dib_mirror(int bpp, int tk, const char *tname, int dx, int dw, int sx, int sw)
{
    char line[600];
    int k, x, y, n = wsprintfA(line, "rule17 StretchDIBits %d-bit to %s %d,%d from %d,%d:", bpp,
                               tname, dx, dw, sx, sw);
    for (k = 0; k < 5; k++) {
        DWORD info[12];
        BYTE pix[16];
        HDC to = gen_dc(tk);
        HBITMAP bm = gen_bitmap(tk, 16, 16, to);
        int lit = 0;
        memset(info, 0, sizeof info);
        info[0] = 40;
        info[1] = 5;
        info[2] = 1;
        info[3] = bpp << 16 | 1;
        info[8] = bpp == 1 ? 2 : 0;
        info[11] = 0xFFFFFF;
        memset(pix, 0, sizeof pix);
        if (bpp == 1)
            pix[0] = (BYTE)(0x80 >> k);
        else
            pix[k * 3] = pix[k * 3 + 1] = pix[k * 3 + 2] = 0xFF;
        SetStretchBltMode(to, COLORONCOLOR);
        StretchDIBits(to, dx, 0, dw, 1, sx, 0, sw, 1, pix, (BITMAPINFO *)info, DIB_RGB_COLORS,
                      SRCCOPY);
        n += wsprintfA(line + n, " ");
        for (y = 0; y < 16; y++)
            for (x = 0; x < 16; x++)
                if (GetPixel(to, x, y) & 0xFFFFFF) {
                    n += wsprintfA(line + n, "%X%X", x, y);
                    lit = 1;
                }
        if (!lit)
            n += wsprintfA(line + n, "-");
        DeleteDC(to);
        DeleteObject(bm);
    }
    put("%s", line);
}

/* Where a shrink between the screen's own surfaces draws: one source
 * pixel at a time set to the odd colour (white in BLACKONWHITE and
 * COLORONCOLOR, black in WHITEONBLACK) among the others, from a
 * `ws` by `hs` block of `sk` into a `wd` by `hd` block of `tk` (0 the
 * probe's window by GetDC, 1 by GetWindowDC, 2 the screen by GetDC(0),
 * 3 a bitmap of the screen's format, 4 the window with another one over
 * the target's right half), through `rop`, the target mirrored across
 * where `mirror`: the target pixels of the odd colour, x and y in hex. */
static void screen_pick(int sk, int tk, int mode, DWORD rop, const char *rname, int ws, int hs,
                        int wd, int hd, int mirror)
{
    static const char *names[5] = {"window", "window DC", "screen", "bitmap", "covered window"};
    static const int modes[3] = {COLORONCOLOR, BLACKONWHITE, WHITEONBLACK};
    static const char *mode_names[3] = {"COLORONCOLOR", "BLACKONWHITE", "WHITEONBLACK"};
    HWND w = probe_window(), cover = 0;
    HDC screen = GetDC(0), wdc = GetDC(w), wwdc = GetWindowDC(w), mdc = CreateCompatibleDC(screen);
    HBITMAP bm = CreateCompatibleBitmap(screen, 64, 64);
    HDC from, to;
    COLORREF odd = mode == 2 ? 0 : 0xFFFFFF, back = mode == 2 ? 0xFFFFFF : 0;
    int sx, sy, tx, ty, k, x, y, n;
    char line[600];
    SelectObject(mdc, bm);
    from = sk == 0 || sk == 4 ? wdc : sk == 1 ? wwdc : sk == 2 ? screen : mdc;
    to = tk == 0 || tk == 4 ? wdc : tk == 1 ? wwdc : tk == 2 ? screen : mdc;
    /* Apart on every surface: the window is a popup at 0,0 without a
     * border, so its client, its window DC and the screen share
     * coordinates. */
    sx = 20;
    sy = 20;
    tx = 40;
    ty = 30;
    if (tk == 4) {
        cover = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, tx + 4, ty - 4,
                                20, 20, 0, 0, GetModuleHandleA(0), 0);
        pump();
    }
    n = wsprintfA(line, "rule18 %s to %s %s %s %dx%d to %dx%d%s:", names[sk], names[tk],
                  mode_names[mode], rname, ws, hs, wd, hd, mirror ? " mirrored" : "");
    for (k = 0; k < ws * hs; k++) {
        int lit = 0;
        for (y = 0; y < 8; y++)
            for (x = 0; x < 8; x++) {
                SetPixel(from, sx + x, sy + y, back);
                SetPixel(to, tx + x, ty + y, back);
            }
        SetPixel(from, sx + k % ws, sy + k / ws, odd);
        SetStretchBltMode(to, modes[mode]);
        if (mirror)
            StretchBlt(to, tx + wd - 1, ty, -wd, hd, from, sx, sy, ws, hs, rop);
        else
            StretchBlt(to, tx, ty, wd, hd, from, sx, sy, ws, hs, rop);
        n += wsprintfA(line + n, " ");
        for (y = 0; y < 8; y++)
            for (x = 0; x < 8; x++) {
                COLORREF c = GetPixel(to, tx + x, ty + y);
                if (c != CLR_INVALID && (c & 0xFFFFFF) == odd && n < (int)sizeof line - 8) {
                    n += wsprintfA(line + n, "%X%X", x, y);
                    lit = 1;
                }
            }
        if (!lit)
            n += wsprintfA(line + n, "-");
    }
    put("%s", line);
    if (cover)
        DestroyWindow(cover);
    DeleteDC(mdc);
    DeleteObject(bm);
    ReleaseDC(w, wdc);
    ReleaseDC(w, wwdc);
    ReleaseDC(0, screen);
}

/* The layouts and pairs of `screen_pick` this desktop runs. */
static void screen_picks(int bits, int rops)
{
    static const int lay[][4] = {{4, 1, 3, 1}, {5, 1, 4, 1}, {3, 1, 2, 1}, {1, 4, 1, 3},
                                 {2, 1, 1, 2}, {4, 1, 2, 2}, {1, 2, 2, 1}, {4, 2, 3, 1}};
    static const int pairs[][2] = {{0, 0}, {1, 0}, {0, 1}, {2, 0}, {0, 4}, {3, 0}, {0, 3}};
    int p, l, m;
    put("rule18 desktop %d bits", bits);
    for (p = 0; p < (int)(sizeof pairs / sizeof pairs[0]); p++)
        for (m = 0; m < 3; m++)
            for (l = 0; l < (int)(sizeof lay / sizeof lay[0]); l++)
                screen_pick(pairs[p][0], pairs[p][1], m, SRCCOPY, "SRCCOPY", lay[l][0], lay[l][1],
                            lay[l][2], lay[l][3], 0);
    if (rops)
        for (p = 0; p < (int)(sizeof pairs / sizeof pairs[0]); p++)
            for (m = 1; m < 3; m++) {
                screen_pick(pairs[p][0], pairs[p][1], m, NOTSRCCOPY, "NOTSRCCOPY", 4, 1, 2, 1, 0);
                screen_pick(pairs[p][0], pairs[p][1], m, SRCINVERT, "SRCINVERT", 4, 1, 2, 1, 0);
                screen_pick(pairs[p][0], pairs[p][1], m, SRCPAINT, "SRCPAINT", 4, 1, 2, 1, 0);
                screen_pick(pairs[p][0], pairs[p][1], m, SRCERASE, "SRCERASE", 4, 1, 2, 1, 0);
                screen_pick(pairs[p][0], pairs[p][1], m, SRCCOPY, "SRCCOPY", 4, 1, 2, 1, 1);
                screen_pick(pairs[p][0], pairs[p][1], m, SRCCOPY, "SRCCOPY", 5, 1, 4, 1, 1);
            }
}

/* A deleted memory DC compatible with the printer, and the printer's
 * information context, as sources of a DC's first stretch. */
static void printer_more_first(void)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    int t, k;
    for (t = 0; t < 4; t++)
        for (k = 0; k < 4; k++) {
            HDC p = CreateDCA(0, printer_name, 0, 0), from, to = first_target(t);
            DWORD a, b;
            BOOL r;
            if (k < 2) {
                from = CreateCompatibleDC(p);
                DeleteDC(from);
            } else
                from = CreateICA(0, printer_name, 0, 0);
            SetLastError(0);
            if (k % 2)
                r = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            a = GetLastError();
            b = first_call(to, 24, 5, 2);
            put("rule19 first %s from %s into %s: %d err %lu, then StretchDIBits 5 by 2 %lu",
                k % 2 ? "StretchBlt at another size" : "BitBlt",
                k < 2 ? "a deleted DC compatible with the printer" : "the printer's IC",
                targets[t], r, a, b);
            if (k >= 2 && from)
                DeleteDC(from);
            if (p)
                DeleteDC(p);
            first_done(to);
        }
}

/* A DIB section of `bpp` bits (black and white), 5 by 5, top-down
 * where `down`, its row 0 (across) or column 0 (down where `col`) set
 * to pixels 0, 1 and 3 white, a pattern that neither repeats nor reads
 * the same mirrored: stretched from 8 pixels starting at `start`, before
 * its left or top edge, into 16 of a black monochrome bitmap; the
 * result and the pixels lit. */
static void edge_shape(int bpp, int col, int down, int start)
{
    HDC s = CreateCompatibleDC(0), k = gen_dc(0);
    HANDLE map;
    BYTE *view;
    int at, i, n, r;
    HBITMAP sb = mapped_section(s, bpp, 5, 5, down, -1, &map, &view, &at);
    HBITMAP kb = gen_bitmap(0, col ? 1 : 32, col ? 32 : 1, k);
    char line[200];
    for (i = 0; i < 5; i++)
        if (i != 2 && i != 4)
            SetPixel(s, col ? 0 : i, col ? i : 0, 0xFFFFFF);
    if (col)
        r = StretchBlt(k, 0, 0, 1, 16, s, 0, start, 1, 8, SRCCOPY);
    else
        r = StretchBlt(k, 0, 0, 16, 1, s, start, 0, 8, 1, SRCCOPY);
    n = wsprintfA(line, "rule20 %d-bit %s %s 11010 from %d: %d ", bpp, col ? "down" : "across",
                  down ? "top-down" : "bottom-up", start, r);
    for (i = 0; i < 16; i++)
        n += wsprintfA(line + n, "%d", (GetPixel(k, col ? 0 : i, col ? i : 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(s);
    DeleteDC(k);
    DeleteObject(sb);
    DeleteObject(kb);
}

/* `edge_shape` at every depth, both ways, from 1, 3, 5 and 7 pixels
 * before the edge, with `label` before them. */
static void edge_shapes(const char *label)
{
    static const int depths[5] = {1, 4, 8, 24, 32};
    static const int starts[4] = {-1, -3, -5, -7};
    int d, c, t, st;
    put("rule20 %s", label);
    for (d = 0; d < 5; d++)
        for (c = 0; c < 2; c++)
            for (t = 0; t < 2; t++)
                for (st = 0; st < 4; st++)
                    edge_shape(depths[d], c, t, starts[st]);
}

/* From a bitmap of `sk` (`gen_bitmap`) ws pixels across (or down), each
 * pixel k white alone, a StretchBlt to wd pixels of a black one of `tk`
 * 32 by 32 in `mode`: the target pixels each lights. */
static void kind_pick(int sk, int tk, int ws, int wd, int down, int mode, const char *mname)
{
    static const char *names[4] = {"mono", "screen-format", "1-bit section", "24-bit section"};
    char line[1500];
    int k, x, n = wsprintfA(line, "rule24 %s to %s %s %d to %d%s:", names[sk], names[tk], mname,
                            ws, wd, down ? " down" : "");
    for (k = 0; k < ws; k++) {
        HDC s = gen_dc(sk), t = gen_dc(tk);
        HBITMAP sb = gen_bitmap(sk, down ? 1 : ws, down ? ws : 1, s),
                tb = gen_bitmap(tk, 32, 32, t);
        SetPixel(s, down ? 0 : k, down ? k : 0, 0xFFFFFF);
        SetStretchBltMode(t, mode);
        if (down)
            StretchBlt(t, 0, 0, 1, wd, s, 0, 0, 1, ws, SRCCOPY);
        else
            StretchBlt(t, 0, 0, wd, 1, s, 0, 0, ws, 1, SRCCOPY);
        n += wsprintfA(line + n, " ");
        for (x = 0; x < wd; x++)
            n += wsprintfA(line + n, "%c",
                           (GetPixel(t, down ? 0 : x, down ? x : 0) & 0xFFFFFF) ? '1' : '0');
        DeleteDC(s);
        DeleteDC(t);
        DeleteObject(sb);
        DeleteObject(tb);
    }
    put("%s", line);
}

static void kind_picks(void)
{
    static const int pairs[6][2] = {{1, 0}, {0, 1}, {3, 0}, {0, 3}, {1, 2}, {2, 1}};
    static const int sizes[8][2] = {{8, 4}, {9, 7}, {5, 4}, {5, 3}, {11, 4}, {2, 5}, {4, 5},
                                    {5, 21}};
    static const int modes[2] = {COLORONCOLOR, BLACKONWHITE};
    static const char *mnames[2] = {"COLORONCOLOR", "BLACKONWHITE"};
    static const int kinds[4] = {0, 1, 2, 3};
    int p, z, d, m;
    for (p = 0; p < 6; p++)
        for (m = 0; m < 2; m++)
            for (z = 0; z < 8; z++)
                for (d = 0; d < 2; d++)
                    kind_pick(kinds[pairs[p][0]], kinds[pairs[p][1]], sizes[z][0], sizes[z][1], d,
                              modes[m], mnames[m]);
}

/* A blit from a memory DC of `sk` (`gen_bitmap`, 4 by 4), then before
 * StretchDIBits at another size into the target: `then` 0 nothing, 1
 * its bitmap deselected, 2 the source DC deleted with the bitmap in it,
 * 3 deselected, the bitmap and the DC deleted, 4 the bitmap deselected
 * and deleted, the DC kept, 5 another bitmap selected into the target. */
static void first_then(int sk, const char *sname, int grow, int then)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const char *thens[6] = {"nothing", "its bitmap deselected",
                                   "the source DC deleted",
                                   "deselected, the bitmap and the DC deleted",
                                   "its bitmap deselected and deleted",
                                   "the target's bitmap swapped out and back"};
    int t;
    for (t = 0; t < 4; t++) {
        HDC to = first_target(t), s = gen_dc(sk);
        HBITMAP sb = gen_bitmap(sk, 4, 4, s), other = CreateBitmap(4, 4, 1, 1, 0);
        HGDIOBJ kept = GetCurrentObject(s, OBJ_BITMAP);
        int r = grow ? StretchBlt(to, 0, 0, 8, 8, s, 0, 0, 4, 4, SRCCOPY)
                     : BitBlt(to, 0, 0, 4, 4, s, 0, 0, SRCCOPY);
        DWORD e;
        (void)kept;
        if (then == 1 || then == 3 || then == 4)
            SelectObject(s, other);
        if (then == 3 || then == 4)
            DeleteObject(sb), sb = 0;
        if (then == 2 || then == 3)
            DeleteDC(s), s = 0;
        if (then == 5) {
            HGDIOBJ mine = SelectObject(to, other);
            SelectObject(to, mine);
        }
        e = first_call(to, 24, 5, 2);
        put("rule26 %s from %s, then %s, into %s: %d, then StretchDIBits err %lu",
            grow ? "StretchBlt 4 to 8" : "BitBlt", sname, thens[then], targets[t], r, e);
        first_done(to);
        if (s)
            DeleteDC(s);
        if (sb)
            DeleteObject(sb);
        DeleteObject(other);
    }
}

/* A bitmap of the screen's format `ws` by 1, all white, stretched to
 * ws + 1 across (or down) into a black monochrome bitmap 32 by 32: the
 * target's pixels. */
static void grow_one(int ws, int down, int bits)
{
    char line[200];
    HDC s = gen_dc(1), t = gen_dc(0);
    HBITMAP sb = gen_bitmap(1, down ? 1 : ws, down ? ws : 1, s), tb = gen_bitmap(0, 32, 32, t);
    int x, n, r;
    PatBlt(s, 0, 0, down ? 1 : ws, down ? ws : 1, WHITENESS);
    SetStretchBltMode(t, COLORONCOLOR);
    r = down ? StretchBlt(t, 0, 0, 1, ws + 1, s, 0, 0, 1, ws, SRCCOPY)
             : StretchBlt(t, 0, 0, ws + 1, 1, s, 0, 0, ws, 1, SRCCOPY);
    n = wsprintfA(line, "rule28 %d bits screen-format to mono %d to %d%s: %d ", bits, ws, ws + 1,
                  down ? " down" : "", r);
    for (x = 0; x < ws + 1; x++)
        n += wsprintfA(line + n, "%c",
                       (GetPixel(t, down ? 0 : x, down ? x : 0) & 0xFFFFFF) ? '1' : '0');
    put("%s", line);
    DeleteDC(s);
    DeleteDC(t);
    DeleteObject(sb);
    DeleteObject(tb);
}

static void grow_ones(int bits)
{
    int w;
    for (w = 1; w <= 24; w++) {
        grow_one(w, 0, bits);
        grow_one(w, 1, bits);
    }
}

/* As `grow_one` across, the target at x `tx`, from source x `sx` of a
 * bitmap ws + sx wide, `rows` rows: the target's last pixel and whether
 * the rest are all lit. */
static void grow_at(int ws, int tx, int sx, int rows, int bits)
{
    HDC s = gen_dc(1), t = gen_dc(0);
    HBITMAP sb = gen_bitmap(1, ws + sx, rows, s), tb = gen_bitmap(0, 40, 4, t);
    int x, y, all = 1, last = 1;
    PatBlt(s, 0, 0, ws + sx, rows, WHITENESS);
    SetStretchBltMode(t, COLORONCOLOR);
    StretchBlt(t, tx, 0, ws + 1, rows, s, sx, 0, ws, rows, SRCCOPY);
    for (y = 0; y < rows; y++) {
        for (x = 0; x < ws; x++)
            all &= (GetPixel(t, tx + x, y) & 0xFFFFFF) != 0;
        last &= (GetPixel(t, tx + ws, y) & 0xFFFFFF) != 0;
    }
    put("rule29 %d bits %d to %d at %d from %d, %d rows: rest %d last %d", bits, ws, ws + 1, tx,
        sx, rows, all, last);
    DeleteDC(s);
    DeleteDC(t);
    DeleteObject(sb);
    DeleteObject(tb);
}

static void grow_ats(int bits)
{
    int w, tx, sx;
    for (w = 1; w <= 17; w++)
        for (tx = 0; tx < 8; tx++)
            for (sx = 0; sx < 4; sx++)
                grow_at(w, tx, sx, sx == 3 ? 3 : 1, bits);
}

/* What blits of no size give back, from a bitmap of `sk` 7 by 9 into one
 * of `tk` 16 by 16 or a window (-1). */
static void rows_none(int sk, const char *sname, int tk, const char *tname, HWND window)
{
    HDC s = gen_dc(sk), t = tk < 0 ? GetDC(window) : gen_dc(tk);
    HBITMAP sb = gen_bitmap(sk, 7, 9, s), tb = tk < 0 ? 0 : gen_bitmap(tk, 16, 16, t);
    put("rule35 %s to %s: BitBlt 0x0 %d, 0x5 %d, 5x0 %d; StretchBlt 4x0 from 4x5 %d, 4x5 from "
        "4x0 %d, 0x5 from 0x5 %d",
        sname, tname, BitBlt(t, 0, 0, 0, 0, s, 0, 0, SRCCOPY), BitBlt(t, 0, 0, 0, 5, s, 0, 0, SRCCOPY),
        BitBlt(t, 0, 0, 5, 0, s, 0, 0, SRCCOPY), StretchBlt(t, 0, 0, 4, 0, s, 1, 1, 4, 5, SRCCOPY),
        StretchBlt(t, 0, 0, 4, 5, s, 1, 1, 4, 0, SRCCOPY),
        StretchBlt(t, 0, 0, 0, 5, s, 1, 1, 0, 5, SRCCOPY));
    if (tk < 0)
        ReleaseDC(window, t);
    else
        DeleteDC(t);
    DeleteDC(s);
    DeleteObject(sb);
    if (tb)
        DeleteObject(tb);
}

static void rows_nones(void)
{
    HWND window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                                  GetModuleHandleA(0), 0);
    rows_none(5, "8-bit section", 1, "screen-format", window);
    rows_none(5, "8-bit section", -1, "a window", window);
    rows_none(5, "8-bit section", 5, "8-bit section", window);
    rows_none(0, "mono", 0, "mono", window);
    rows_none(1, "screen-format", -1, "a window", window);
}

/* StretchBlt's values for stretches within one pixel of the source: from
 * a bitmap of `sk` 12 by 12 into `tk` 16 by 16, fresh DCs each time, for
 * each source size of `from` at (1, 1), each change of `by`; then the
 * same mirrored, and past the source's edge. */
static void rows_one(int sk, int tk, const char *name)
{
    static const int from[][2] = {{4, 5}, {6, 5}, {4, 7}, {3, 3}, {1, 1}, {5, 2}};
    static const int by[][2] = {{0, 1}, {0, -1}, {1, 0}, {-1, 0}, {1, 1}, {-1, -1},
                                {1, -1}, {-1, 1}, {0, 2}, {2, 0}};
    char line[900];
    int f, k, n, pass;
    for (pass = 0; pass < 4; pass++) {
        static const char *passes[4] = {"", " target mirrored across", " source mirrored down",
                                        " past the edge"};
        for (f = 0; f < (int)(sizeof from / sizeof from[0]); f++) {
            int sw = from[f][0], sh = from[f][1];
            n = wsprintfA(line, "rule34 %s from %dx%d%s:", name, sw, sh, passes[pass]);
            for (k = 0; k < (int)(sizeof by / sizeof by[0]); k++) {
                HDC s = gen_dc(sk), t = gen_dc(tk);
                HBITMAP sb = gen_bitmap(sk, 12, 12, s), tb = gen_bitmap(tk, 16, 16, t);
                int w = sw + by[k][0], h = sh + by[k][1], r;
                if (w <= 0 || h <= 0) {
                    r = -1;
                } else if (pass == 1) {
                    r = StretchBlt(t, w, 0, -w, h, s, 1, 1, sw, sh, SRCCOPY);
                } else if (pass == 2) {
                    r = StretchBlt(t, 0, 0, w, h, s, 1, 1 + sh, sw, -sh, SRCCOPY);
                } else if (pass == 3) {
                    r = StretchBlt(t, 0, 0, w, h, s, 10, 10, sw, sh, SRCCOPY);
                } else {
                    r = StretchBlt(t, 0, 0, w, h, s, 1, 1, sw, sh, SRCCOPY);
                }
                n += wsprintfA(line + n, " %dx%d %d", w, h, r);
                DeleteDC(s);
                DeleteDC(t);
                DeleteObject(sb);
                DeleteObject(tb);
            }
            put("%s", line);
        }
    }
}

/* Whether StretchBlt's values between bitmaps of one kind come from the
 * size or from the calls before: each size of `blit_rows` from a bitmap
 * of `sk` 7 by 9 (1, 2, 4, 5) into `tk` 16 by 16, fresh DCs each time,
 * twice; then on one pair of DCs in reverse order; then each size after
 * a BitBlt and after a 4x4 StretchBlt on fresh DCs. */
static void rows_why(int sk, int tk, const char *name)
{
    static const int sizes[][2] = {{4, 3}, {4, 1}, {4, 4}, {3, 3}, {5, 3}, {8, 3}, {4, 6},
                                   {2, 5}, {5, 5}, {3, 5}, {8, 9}, {4, 2}, {4, 5}};
    const int count = (int)(sizeof sizes / sizeof sizes[0]);
    char line[900];
    int pass, k, n;
    for (pass = 0; pass < 4; pass++) {
        static const char *passes[4] = {"fresh", "fresh again", "after a BitBlt",
                                        "after a 4x4 stretch"};
        n = wsprintfA(line, "rule33 %s %s:", name, passes[pass]);
        for (k = 0; k < count; k++) {
            HDC s = gen_dc(sk), t = gen_dc(tk);
            HBITMAP sb = gen_bitmap(sk, 7, 9, s), tb = gen_bitmap(tk, 16, 16, t);
            if (pass == 2)
                BitBlt(t, 0, 0, 4, 5, s, 1, 2, SRCCOPY);
            if (pass == 3)
                StretchBlt(t, 0, 0, 4, 4, s, 1, 2, 4, 5, SRCCOPY);
            n += wsprintfA(line + n, " %dx%d %d", sizes[k][0], sizes[k][1],
                           StretchBlt(t, 0, 0, sizes[k][0], sizes[k][1], s, 1, 2, 4, 5, SRCCOPY));
            DeleteDC(s);
            DeleteDC(t);
            DeleteObject(sb);
            DeleteObject(tb);
        }
        put("%s", line);
    }
    {
        HDC s = gen_dc(sk), t = gen_dc(tk);
        HBITMAP sb = gen_bitmap(sk, 7, 9, s), tb = gen_bitmap(tk, 16, 16, t);
        n = wsprintfA(line, "rule33 %s one pair backwards:", name);
        for (k = count - 1; k >= 0; k--)
            n += wsprintfA(line + n, " %dx%d %d", sizes[k][0], sizes[k][1],
                           StretchBlt(t, 0, 0, sizes[k][0], sizes[k][1], s, 1, 2, 4, 5, SRCCOPY));
        n += wsprintfA(line + n, "; 4x4 three times: %d %d %d",
                       StretchBlt(t, 0, 0, 4, 4, s, 1, 2, 4, 5, SRCCOPY),
                       StretchBlt(t, 0, 0, 4, 4, s, 1, 2, 4, 5, SRCCOPY),
                       StretchBlt(t, 0, 0, 4, 4, s, 1, 2, 4, 5, SRCCOPY));
        n += wsprintfA(line + n, "; from 0,0 7x9 to 7x8 %d, to 6x9 %d, 3x2 to 3x1 %d",
                       StretchBlt(t, 0, 0, 7, 8, s, 0, 0, 7, 9, SRCCOPY),
                       StretchBlt(t, 0, 0, 6, 9, s, 0, 0, 7, 9, SRCCOPY),
                       StretchBlt(t, 0, 0, 3, 1, s, 0, 0, 3, 2, SRCCOPY));
        put("%s", line);
        DeleteDC(s);
        DeleteDC(t);
        DeleteObject(sb);
        DeleteObject(tb);
    }
}

/* Which sizes make StretchBlt give back rows: from a bitmap of `sk` 7
 * by 9 (1, 2, 4, 5) into `tk` 16 by 16 or a window (-1), each target
 * size of `sizes`, then source runs mirrored, then BitBlts into a
 * window. */
static void blit_rows(int sk, const char *sname, int tk, const char *tname, HWND window)
{
    static const int sizes[][2] = {{4, 3}, {4, 1}, {4, 4}, {3, 3}, {5, 3}, {8, 3}, {4, 6},
                                   {2, 5}, {5, 5}, {3, 5}, {4, -3}, {-4, 3}, {8, 9}};
    char line[600];
    HDC s = gen_dc(sk), t = tk < 0 ? GetDC(window) : gen_dc(tk);
    HBITMAP sb = gen_bitmap(sk, 7, 9, s), tb = tk < 0 ? 0 : gen_bitmap(tk, 16, 16, t);
    int k, n = wsprintfA(line, "rule32 %s to %s:", sname, tname);
    for (k = 0; k < (int)(sizeof sizes / sizeof sizes[0]); k++)
        n += wsprintfA(line + n, " %dx%d %d", sizes[k][0], sizes[k][1],
                       StretchBlt(t, sizes[k][0] < 0 ? 4 : 0, sizes[k][1] < 0 ? 3 : 0, sizes[k][0],
                                  sizes[k][1], s, 1, 2, 4, 5, SRCCOPY));
    n += wsprintfA(line + n, "; from back across %d, from back down %d, 4x3 from back down %d",
                   StretchBlt(t, 0, 0, 4, 5, s, 4, 2, -4, 5, SRCCOPY),
                   StretchBlt(t, 0, 0, 4, 5, s, 1, 6, 4, -5, SRCCOPY),
                   StretchBlt(t, 0, 0, 4, 3, s, 1, 6, 4, -5, SRCCOPY));
    n += wsprintfA(line + n, "; BitBlt all %d, at 2,3 %d, from 0,7 2 rows %d, past %d",
                   BitBlt(t, 0, 0, 7, 9, s, 0, 0, SRCCOPY), BitBlt(t, 2, 3, 4, 5, s, 1, 2, SRCCOPY),
                   BitBlt(t, 0, 0, 4, 2, s, 0, 7, SRCCOPY), BitBlt(t, 0, 0, 4, 6, s, 0, 6, SRCCOPY));
    put("%s", line);
    if (tk < 0)
        ReleaseDC(window, t);
    else
        DeleteDC(t);
    DeleteDC(s);
    DeleteObject(sb);
    if (tb)
        DeleteObject(tb);
}

static void blit_rowss(void)
{
    static HWND window;
    window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                             GetModuleHandleA(0), 0);
    blit_rows(0, "mono", 0, "mono", window);
    blit_rows(1, "screen-format", 1, "screen-format", window);
    blit_rows(0, "mono", 1, "screen-format", window);
    blit_rows(5, "8-bit section", 5, "8-bit section", window);
    blit_rows(3, "24-bit section", 2, "1-bit section", window);
    blit_rows(3, "24-bit section", 1, "screen-format", window);
    blit_rows(2, "1-bit section", 0, "mono", window);
    blit_rows(5, "8-bit section", -1, "a window", window);
    blit_rows(1, "screen-format", -1, "a window", window);
}

/* More of what blits give back: from a bitmap of `sk` 7 by 9 into one of
 * `tk` 16 by 16 (or a window, `tk` -1), the source (1, 2, 4, 5), copies
 * of the kinds `blit_answer` doesn't make. */
static void blit_answer2(int sk, const char *sname, int tk, const char *tname, HWND window)
{
    HDC s = gen_dc(sk), t = tk < 0 ? GetDC(window) : gen_dc(tk);
    HBITMAP sb = gen_bitmap(sk, 7, 9, s), tb = tk < 0 ? 0 : gen_bitmap(tk, 16, 16, t);
    put("rule31 %s to %s: shrink across %d, both %d, mirrored down %d, grow mirrored %d, "
        "at its size %d, BitBlt from row 4 %d, 1 row %d",
        sname, tname, StretchBlt(t, 0, 0, 2, 5, s, 1, 2, 4, 5, SRCCOPY),
        StretchBlt(t, 0, 0, 2, 3, s, 1, 2, 4, 5, SRCCOPY),
        StretchBlt(t, 0, 3, 4, -3, s, 1, 2, 4, 5, SRCCOPY),
        StretchBlt(t, 8, 0, -8, 7, s, 1, 2, 4, 5, SRCCOPY),
        StretchBlt(t, 0, 0, 4, 5, s, 1, 2, 4, 5, SRCCOPY), BitBlt(t, 0, 0, 4, 2, s, 1, 4, SRCCOPY),
        BitBlt(t, 0, 0, 4, 1, s, 1, 2, SRCCOPY));
    if (tk < 0)
        ReleaseDC(window, t);
    else
        DeleteDC(t);
    DeleteDC(s);
    DeleteObject(sb);
    if (tb)
        DeleteObject(tb);
}

static void blit_answers2(void)
{
    static HWND window;
    static const int kinds[4] = {0, 1, 5, 3};
    static const char *names[4] = {"mono", "screen-format", "8-bit section", "24-bit section"};
    int a, b;
    window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                             GetModuleHandleA(0), 0);
    for (a = 0; a < 4; a++) {
        for (b = 0; b < 4; b++)
            blit_answer2(kinds[a], names[a], kinds[b], names[b], window);
        blit_answer2(kinds[a], names[a], -1, "a window", window);
    }
}

/* What BitBlt and StretchBlt give back from a bitmap of `sk`
 * (`gen_bitmap`) 6 by 6 into one of `tk` 16 by 16: BitBlt 4 by 3 from
 * row 1, StretchBlt 4 by 3 from row 1 to 8 by 5, and StretchBlt 4 by 3
 * to 4 by 2. */
static void blit_answer(int sk, const char *sname, int tk, const char *tname, int bits)
{
    HDC s = gen_dc(sk), t = gen_dc(tk);
    HBITMAP sb = gen_bitmap(sk, 6, 6, s), tb = gen_bitmap(tk, 16, 16, t);
    int a = BitBlt(t, 0, 0, 4, 3, s, 0, 1, SRCCOPY);
    int b = StretchBlt(t, 0, 0, 8, 5, s, 0, 1, 4, 3, SRCCOPY);
    int c = StretchBlt(t, 0, 0, 4, 2, s, 0, 1, 4, 3, SRCCOPY);
    int d = BitBlt(t, 0, 0, 4, 3, s, 0, 1, NOTSRCCOPY);
    put("rule30 %d bits %s to %s: BitBlt %d, StretchBlt grow %d, shrink %d, NOTSRCCOPY %d",
        bits, sname, tname, a, b, c, d);
    DeleteDC(s);
    DeleteDC(t);
    DeleteObject(sb);
    DeleteObject(tb);
}

static void blit_answers(int bits)
{
    static HWND window;
    static const int kinds[8] = {0, 1, 2, 4, 5, 6, 3, 7};
    static const char *names[8] = {"mono", "screen-format", "1-bit section", "4-bit section",
                                   "8-bit section", "16-bit section", "24-bit section",
                                   "32-bit section"};
    int a, b;
    for (a = 0; a < 8; a++)
        for (b = 0; b < 8; b++)
            blit_answer(kinds[a], names[a], kinds[b], names[b], bits);
    if (!window)
        window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                                 GetModuleHandleA(0), 0);
    {
        /* Into a window and the screen. */
        HDC w = GetDC(window), screen = GetDC(0);
        for (a = 0; a < 8; a++) {
            HDC s = gen_dc(kinds[a]);
            HBITMAP sb = gen_bitmap(kinds[a], 6, 6, s);
            put("rule30 %d bits %s to a window: BitBlt %d, StretchBlt %d; to the screen: BitBlt %d",
                bits, names[a], BitBlt(w, 0, 0, 4, 3, s, 0, 1, SRCCOPY),
                StretchBlt(w, 0, 0, 8, 5, s, 0, 1, 4, 3, SRCCOPY),
                BitBlt(screen, 0, 0, 4, 3, s, 0, 1, SRCCOPY));
            DeleteDC(s);
            DeleteObject(sb);
        }
        ReleaseDC(window, w);
        ReleaseDC(0, screen);
    }
}

/* More of what makes a blit from a memory DC count (`first_then`): the
 * source of `sk`, the blit `how` (0 mirrored at its size, 1 mirrored
 * growing, 2 BitBlt from A then from B, A deleted, 3 the same, B deleted,
 * 4 a StretchBlt past a monochrome bitmap's edge that fails, then the
 * source deleted, 5 BitBlt, PatBlt into the target, then the source
 * deleted, 6 BitBlt, the source deleted, then StretchDIBits at its size
 * before the one at another size); `del` the source DC deleted before
 * StretchDIBits (for 0 and 1). */
static void first_how(int sk, const char *sname, int how, int del)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const char *hows[7] = {"StretchBlt mirrored at its size", "StretchBlt mirrored growing",
                                  "BitBlt from A and from B, A deleted",
                                  "BitBlt from A and from B, B deleted",
                                  "a failing StretchBlt past its edge, the source deleted",
                                  "BitBlt, PatBlt into the target, the source deleted",
                                  "BitBlt, the source deleted, StretchDIBits at its size"};
    int t;
    for (t = 0; t < 4; t++) {
        HDC to = first_target(t), a = gen_dc(sk), b = gen_dc(sk);
        HBITMAP ab = gen_bitmap(sk, 4, 4, a), bb = gen_bitmap(sk, 4, 4, b);
        int r = 0;
        DWORD e;
        if (how == 0)
            r = StretchBlt(to, 4, 0, -4, 4, a, 0, 0, 4, 4, SRCCOPY);
        else if (how == 1)
            r = StretchBlt(to, 8, 0, -8, 8, a, 0, 0, 4, 4, SRCCOPY);
        else if (how == 2 || how == 3) {
            r = BitBlt(to, 0, 0, 4, 4, a, 0, 0, SRCCOPY);
            r += BitBlt(to, 0, 0, 4, 4, b, 0, 0, SRCCOPY);
        } else if (how == 4)
            r = StretchBlt(to, 0, 0, 16, 1, a, 0, 0, 8, 1, SRCCOPY);
        else
            r = BitBlt(to, 0, 0, 4, 4, a, 0, 0, SRCCOPY);
        if (how == 5)
            PatBlt(to, 0, 0, 4, 4, WHITENESS);
        if (del && how < 2 || how == 2 || how >= 4) {
            DeleteDC(a);
            a = 0;
        }
        if (how == 3) {
            DeleteDC(b);
            b = 0;
        }
        if (how == 6) {
            static DWORD hdr[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
            static BYTE px[32];
            StretchDIBits(to, 10, 10, 4, 2, 0, 0, 4, 2, px, (BITMAPINFO *)hdr, DIB_RGB_COLORS,
                          SRCCOPY);
        }
        e = first_call(to, 24, 5, 2);
        put("rule27 %s from %s%s into %s: %d, then StretchDIBits err %lu", hows[how], sname,
            how < 2 ? (del ? ", the source deleted," : ", kept,") : "", targets[t], r, e);
        first_done(to);
        if (a)
            DeleteDC(a);
        if (b)
            DeleteDC(b);
        DeleteObject(ab);
        DeleteObject(bb);
    }
}

/* What decides whether a blit from a memory DC counts: the source mono
 * 4 by 4, made before or after the target (`after`), drawn into or not
 * before (`draw`: 0 not, 1 PatBlt, 2 SetPixel, 3 PatBlt into the
 * target instead); BitBlt at its size or StretchBlt 4 to 8 (`grow`). */
static void first_why(int after, int draw, int grow)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const char *draws[4] = {"not drawn", "PatBlt into it", "SetPixel into it",
                                   "PatBlt into the target"};
    int t;
    for (t = 0; t < 4; t++) {
        HDC s = 0, to;
        HBITMAP sb;
        int r;
        DWORD e;
        if (!after)
            s = CreateCompatibleDC(0);
        to = first_target(t);
        if (after)
            s = CreateCompatibleDC(0);
        sb = CreateBitmap(4, 4, 1, 1, 0);
        SelectObject(s, sb);
        if (draw == 1)
            PatBlt(s, 0, 0, 4, 4, BLACKNESS);
        else if (draw == 2)
            SetPixel(s, 1, 1, 0xFFFFFF);
        else if (draw == 3)
            PatBlt(to, 0, 0, 4, 4, WHITENESS);
        r = grow ? StretchBlt(to, 0, 0, 8, 8, s, 0, 0, 4, 4, SRCCOPY)
                 : BitBlt(to, 0, 0, 4, 4, s, 0, 0, SRCCOPY);
        e = first_call(to, 24, 5, 2);
        put("rule23 %s source made %s the target, %s, into %s: %d, then StretchDIBits err %lu",
            grow ? "StretchBlt 4 to 8" : "BitBlt", after ? "after" : "before", draws[draw],
            targets[t], r, e);
        first_done(to);
        DeleteDC(s);
        DeleteObject(sb);
    }
}

/* Copies at their size mirrored both ways between DIB sections of every
 * two depths, and between a monochrome bitmap and one of the screen's
 * format, on the desktop of `bits` bits. */
static void turn_round_depth(int bits)
{
    static const char *names[6] = {"1", "24", "4", "8", "16", "32"};
    char label[100];
    int a, b;
    for (a = 2; a < 8; a++)
        for (b = 2; b < 8; b++) {
            wsprintfA(label, "rule22 %d bits sections %s to %s bits 5 to 5 both back", bits,
                      names[a - 2], names[b - 2]);
            mono_gen2(label, 0, SRCCOPY, a, b, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        }
    for (a = 0; a < 2; a++)
        for (b = 0; b < 2; b++) {
            wsprintfA(label, "rule22 %d bits %s to %s 5 to 5 both back", bits,
                      a ? "screen-format" : "mono", b ? "screen-format" : "mono");
            mono_gen2(label, 0, SRCCOPY, a, b, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        }
}

/* A section or bitmap of `sk` (`gen_bitmap`) 8 by 1, pixels lit by the
 * low 8 bits of `pattern` (bit 7 pixel 0), shrunk into 4 of a white
 * monochrome bitmap 16 by 1 in stretch mode `mode`. */
static void shrink_mono(int sk, const char *sname, int pattern, int mode, const char *mname)
{
    HDC s = gen_dc(sk), k = gen_dc(0);
    HBITMAP sb = gen_bitmap(sk, 8, 1, s), kb = gen_bitmap(0, 16, 1, k);
    char line[200];
    int x, n, r;
    for (x = 0; x < 8; x++)
        if (pattern >> (7 - x) & 1)
            SetPixel(s, x, 0, 0xFFFFFF);
    PatBlt(k, 0, 0, 16, 1, WHITENESS);
    SetStretchBltMode(k, mode);
    r = StretchBlt(k, 0, 0, 4, 1, s, 0, 0, 8, 1, SRCCOPY);
    n = wsprintfA(line, "rule21 shrink %s %02X to mono 8 to 4 %s: %d ", sname, pattern, mname, r);
    for (x = 0; x < 16; x++)
        n += wsprintfA(line + n, "%d", (GetPixel(k, x, 0) & 0xFFFFFF) != 0);
    put("%s", line);
    DeleteDC(s);
    DeleteDC(k);
    DeleteObject(sb);
    DeleteObject(kb);
}

/* From a memory DC of a bitmap of `sk` (`gen_bitmap`), 4 by 4, a
 * StretchBlt of (sw, sh) into (dw, dh) of a target of `first_target`,
 * then StretchDIBits at another size: whether it counted as the
 * target's first stretch. */
static void first_kind(int sk, const char *sname, int dw, int dh, int sw, int sh,
                       const char *how)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    int t;
    for (t = 0; t < 4; t++) {
        HDC s = gen_dc(sk), to = first_target(t);
        HBITMAP sb = gen_bitmap(sk, 4, 4, s);
        int r = StretchBlt(to, 0, 0, dw, dh, s, 0, 0, sw, sh, SRCCOPY);
        DWORD e = first_call(to, 24, 5, 2);
        put("rule21 first StretchBlt from %s %s into %s: %d, then StretchDIBits err %lu", sname,
            how, targets[t], r, e);
        first_done(to);
        DeleteDC(s);
        DeleteObject(sb);
    }
}

/* The follow-ups of EMFPRBN2 and EMFPRBK20: first stretches from memory
 * DCs by size and direction, copies at their size with the source
 * mirrored past a bitmap of GDI's, and the 24-bit shift clipped. */
static void kept_rules7(void)
{
    static const int sks[3] = {0, 1, 3};
    static const char *snames[3] = {"a monochrome bitmap", "a bitmap of the screen's format",
                                    "a 24-bit section"};
    int k;
    for (k = 0; k < 3; k++) {
        first_kind(sks[k], snames[k], 8, 4, 4, 4, "across only");
        first_kind(sks[k], snames[k], 4, 8, 4, 4, "down only");
        first_kind(sks[k], snames[k], 8, 8, 4, 4, "both ways");
        first_kind(sks[k], snames[k], 2, 2, 4, 4, "shrinking");
        first_kind(sks[k], snames[k], 2, 4, 4, 4, "shrinking across only");
        first_kind(sks[k], snames[k], 4, 4, 4, 4, "at its size");
        first_kind(sks[k], snames[k], 8, 1, 4, 1, "4 by 1 across only");
    }
    {
        static const int sks[4] = {5, 3, 0, 1};
        static const char *sn[4] = {"8-bit section", "24-bit section", "mono",
                                    "screen-format"};
        static const int pats[4] = {0xFF, 0xAA, 0xCC, 0x00};
        static const int modes[3] = {WHITEONBLACK, BLACKONWHITE, COLORONCOLOR};
        static const char *mn[3] = {"WHITEONBLACK", "BLACKONWHITE", "COLORONCOLOR"};
        int a, b, c;
        for (a = 0; a < 4; a++)
            for (b = 0; b < 4; b++)
                for (c = 0; c < 3; c++)
                    shrink_mono(sks[a], sn[a], pats[b], modes[c], mn[c]);
    }
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 0, 0, 8, 7, -8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 0, 0, 16, 7, -8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 0, 16, 7, -8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 0, 7, -8, 7, -8);
    own_more(0, "mono", SRCCOPY, "SRCCOPY", 1, 7, -8, 7, -8);
    own_more(0, "mono", NOTSRCCOPY, "NOTSRCCOPY", 1, 0, 8, 7, -8);
    own_more(1, "screen-format", SRCCOPY, "SRCCOPY", 0, 0, 8, 7, -8);
    own_more(1, "screen-format", SRCCOPY, "SRCCOPY", 1, 0, 8, 7, -8);
    own_more(3, "24-bit section", SRCCOPY, "SRCCOPY", 1, 0, 8, 7, -8);
    {
        /* gen_clip clips the target to x 0 to 2. */
        gen_clip = 1;
        mono_gen2("rule21 24 to 1 5 to 5 at 1 clipped", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0,
                  5, 1, 0, 0);
        mono_gen2("rule21 24 to 1 5 to 5 at 2 clipped", 0, SRCCOPY, 3, 2, 5, 1, 2, 0, 5, 1, 0, 0,
                  5, 1, 0, 0);
        mono_gen2("rule21 24 to 1 3 to 3 at 1 clipped", 0, SRCCOPY, 3, 2, 3, 1, 1, 0, 3, 1, 0, 0,
                  3, 1, 0, 0);
        mono_gen2("rule21 24 to 1 2 to 2 at 1 clipped", 0, SRCCOPY, 3, 2, 2, 1, 1, 0, 2, 1, 0, 0,
                  2, 1, 0, 0);
        mono_gen2("rule21 24 to 1 5 to 4 at 1 clipped", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 4, 1, 0, 0,
                  5, 1, 0, 0);
        mono_gen2("rule21 24 to 1 5 to 5 at 1 clipped both back", 0, SRCCOPY, 3, 2, 5, 1, 5, 0,
                  -5, 1, 4, 0, -5, 1, 0, 0);
        mono_gen2("rule21 24 to mono 3 to 3 at 1 clipped", 0, SRCCOPY, 3, 0, 3, 1, 1, 0, 3, 1, 0,
                  0, 3, 1, 0, 0);
        gen_clip = 0;
        /* Cut by the target's edge: a 1-bit section 16 wide, 5 pixels
         * from x 13, and from x -2. */
        mono_gen2("rule21 24 to 1 5 to 5 at 13", 0, SRCCOPY, 3, 2, 5, 1, 13, 0, 5, 1, 0, 0, 5, 1,
                  0, 0);
        mono_gen2("rule21 24 to 1 5 to 5 at -2", 0, SRCCOPY, 3, 2, 5, 1, -2, 0, 5, 1, 0, 0, 5, 1,
                  0, 0);
        mono_gen2("rule21 24 to 1 5x2 to 5x2 at 1 both back across, down", 0, SRCCOPY, 3, 2, 5, 2,
                  5, 1, -5, -2, 4, 0, -5, 2, 0, 0);
        mono_gen2("rule21 24 to 1 5x2 to 5x2 at 1 both down", 0, SRCCOPY, 3, 2, 5, 2, 1, 1, 5, -2,
                  0, 1, 5, -2, 0, 0);
    }
}

/* The cases of the evidence passes of #4509 that no probe had covered:
 * StretchDIBits mirrored, 1-bit sections stretched down and grown,
 * from 1-bit sections into monochrome bitmaps through ROPs, both DCs
 * mirrored by different means, 4-bit sections shrunk by one, and
 * shrinks between the screen's own surfaces. */
static void kept_rules6(void)
{
    static const int tks[4] = {2, 0, 3, 1};
    static const char *tnames[4] = {"1-bit section", "mono", "24-bit section", "screen-format"};
    static const int kinds[4] = {0, 1, 3, 2};
    static const char *names[4] = {"mono", "screen-format", "24-bit section", "1-bit section"};
    char label[160];
    int t, a;
    for (t = 0; t < 4; t++) {
        dib_mirror(24, tks[t], tnames[t], 5, -5, 0, 5);
        dib_mirror(24, tks[t], tnames[t], 5, -4, 0, 5);
        dib_mirror(24, tks[t], tnames[t], 1, 4, 4, -5);
        dib_mirror(24, tks[t], tnames[t], 5, -5, 4, -5);
        dib_mirror(1, tks[t], tnames[t], 5, -5, 4, -5);
        dib_mirror(1, tks[t], tnames[t], 1, 5, 0, 5);
        dib_mirror(1, tks[t], tnames[t], 1, 4, 0, 5);
    }
    mono_gen2("rule17 1-bit section to 1-bit section 1x5 to 1x4 down", 0, SRCCOPY, 2, 2, 1, 5, 0,
              1, 1, 4, 0, 0, 1, 5, 0, 0);
    mono_gen2("rule17 1-bit section to 1-bit section 1x3 to 1x5 down", 0, SRCCOPY, 2, 2, 1, 3, 0,
              1, 1, 5, 0, 0, 1, 3, 0, 0);
    mono_gen2("rule17 1-bit section to mono 1x5 to 1x4 down", 0, SRCCOPY, 2, 0, 1, 5, 0, 1, 1, 4,
              0, 0, 1, 5, 0, 0);
    mono_gen2("rule17 1-bit section to 1-bit section 2 to 5", 0, SRCCOPY, 2, 2, 2, 1, 1, 0, 5, 1,
              0, 0, 2, 1, 0, 0);
    mono_gen2("rule17 1-bit section to 1-bit section 3 to 7", 0, SRCCOPY, 2, 2, 3, 1, 1, 0, 7, 1,
              0, 0, 3, 1, 0, 0);
    mono_gen2("rule17 1-bit section to 1-bit section 3 to 6", 0, SRCCOPY, 2, 2, 3, 1, 1, 0, 6, 1,
              0, 0, 3, 1, 0, 0);
    mono_gen2("rule17 1-bit section to mono 3 to 7", 0, SRCCOPY, 2, 0, 3, 1, 1, 0, 7, 1, 0, 0, 3,
              1, 0, 0);
    {
        static const DWORD rops[3] = {NOTSRCCOPY, SRCINVERT, SRCAND};
        static const char *rnames[3] = {"NOTSRCCOPY", "SRCINVERT", "SRCAND"};
        int r;
        gen_white = 0;
        for (r = 0; r < 3; r++) {
            wsprintfA(label, "rule17 1-bit section to mono %s 5 to 5 both back", rnames[r]);
            mono_gen2(label, 0, rops[r], 2, 0, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
            wsprintfA(label, "rule17 1-bit section to mono %s 5 to 4 at 1", rnames[r]);
            mono_gen2(label, 0, rops[r], 2, 0, 5, 1, 1, 0, 4, 1, 0, 0, 5, 1, 0, 0);
            wsprintfA(label, "rule17 1-bit section to mono %s 5 to 5 at 1", rnames[r]);
            mono_gen2(label, 0, rops[r], 2, 0, 5, 1, 1, 0, 5, 1, 0, 0, 5, 1, 0, 0);
        }
    }
    for (a = 0; a < 4; a++) {
        /* The target mirrored by its mapping, the source by its width. */
        wsprintfA(label, "rule17 %s to %s 5 to 5 target mapped, source back", names[a], names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 0, 0, 5, 1, 4, 0, -5, 1, 0, -1);
        wsprintfA(label, "rule17 %s to %s 5 to 4 target mapped, source back", names[a], names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 0, 0, 4, 1, 4, 0, -5, 1, 0, -1);
        wsprintfA(label, "rule17 %s to %s 5 to 5 target mapped", names[a], names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[a], 5, 1, 0, 0, 5, 1, 0, 0, 5, 1, 0, -1);
    }
    for (a = 0; a < 4; a++) {
        wsprintfA(label, "rule17 4-bit section to %s 5 to 4 at 1", names[a]);
        mono_gen2(label, 0, SRCCOPY, 4, kinds[a], 5, 1, 1, 0, 4, 1, 0, 0, 5, 1, 0, 0);
        wsprintfA(label, "rule17 %s to 4-bit section 5 to 4 at 1", names[a]);
        mono_gen2(label, 0, SRCCOPY, kinds[a], 4, 5, 1, 1, 0, 4, 1, 0, 0, 5, 1, 0, 0);
        wsprintfA(label, "rule17 4-bit section to %s 5 to 4 both back at 5", names[a]);
        mono_gen2(label, 0, SRCCOPY, 4, kinds[a], 5, 1, 5, 0, -4, 1, 4, 0, -5, 1, 0, 0);
    }
    screen_picks(16, 1);
}

/* `kept_rules6`'s cases at the desktop's other depths: the screen's
 * picks, and ROPs between monochrome bitmaps. */
static void kept_rules6_depth(int bits)
{
    static const DWORD rops[3] = {NOTSRCCOPY, SRCINVERT, SRCAND};
    static const char *rnames[3] = {"NOTSRCCOPY", "SRCINVERT", "SRCAND"};
    char label[160];
    int r;
    screen_picks(bits, 1);
    for (r = 0; r < 3; r++) {
        wsprintfA(label, "rule17 %d bits mono to mono %s 5 to 5 both back", bits, rnames[r]);
        mono_gen2(label, 0, rops[r], 0, 0, 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
        wsprintfA(label, "rule17 %d bits mono to mono %s 5 to 4 at 1", bits, rnames[r]);
        mono_gen2(label, 0, rops[r], 0, 0, 5, 1, 1, 0, 4, 1, 0, 0, 5, 1, 0, 0);
        wsprintfA(label, "rule17 %d bits screen-format to screen-format %s 4 to 2 at 1", bits,
                  rnames[r]);
        mono_gen2(label, 1, rops[r], 1, 1, 4, 1, 1, 0, 2, 1, 0, 0, 4, 1, 0, 0);
        wsprintfA(label, "rule17 %d bits screen-format to screen-format %s 4 to 2 mirrored", bits,
                  rnames[r]);
        mono_gen2(label, 1, rops[r], 1, 1, 4, 1, 2, 0, -2, 1, 0, 0, 4, 1, 0, 0);
    }
}

/* The 24-bit shift into a 1-bit section in other modes, through other
 * ROPs, stretched down, mirrored both ways at another size, by BitBlt;
 * and copies within 1-bit sections. */
static void kept_rules4(void)
{
    mono_gen2("rule4 24 to 1 5 to 5 at 1 BLACKONWHITE", 1, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0,
              5, 1, 0, 0);
    mono_gen2("rule4 24 to 1 5 to 5 at 1 WHITEONBLACK", 2, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0,
              5, 1, 0, 0);
    mono_gen2("rule4 24 to 1 5 to 5 at 1 HALFTONE", 3, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule4 24 to 1 5 to 4 at 1 BLACKONWHITE", 1, SRCCOPY, 3, 2, 5, 1, 1, 0, 4, 1, 0, 0,
              5, 1, 0, 0);
    mono_gen2("rule4 24 to 1 5 to 5 at 1 SRCINVERT", 0, SRCINVERT, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule4 24 to 1 5 to 5 at 1 SRCAND", 0, SRCAND, 3, 2, 5, 1, 1, 0, 5, 1, 0, 0, 5, 1,
              0, 0);
    mono_gen2("rule4 24 to 1 5x2 to 5x4 at 1", 0, SRCCOPY, 3, 2, 5, 2, 1, 0, 5, 4, 0, 0, 5, 2, 0,
              0);
    mono_gen2("rule4 24 to 1 5x4 to 5x2 at 1", 0, SRCCOPY, 3, 2, 5, 4, 1, 0, 5, 2, 0, 0, 5, 4, 0,
              0);
    mono_gen2("rule4 24 to 1 5 to 4 both back at 5", 0, SRCCOPY, 3, 2, 5, 1, 5, 0, -4, 1, 4, 0, -5,
              1, 0, 0);
    mono_gen2("rule4 24 to 1 4 to 4 at 3 BitBlt", 0, SRCCOPY, 3, 2, 4, 1, 3, 0, 4, 1, 0, 0, 0, 0,
              1, 0);
    mono_gen2("rule4 24 to 1 3 to 3 at 1 from 1", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 3, 1, 1, 0, 3, 1,
              0, 0);
    within_rule(3, 2, 5, 0, 5, 0);
    within_rule(3, 2, 5, 0, 5, 1);
    within_rule(3, 0, 5, 2, 5, 0);
    within_rule(0, 2, 5, 0, 5, 1);
    stock_rule4();
    past_rule(0);
    past_rule(1);
    past_rule(2);
    past_rule(3);
    within_rule(0, 8, -5, 4, -5, 0);
    within_rule(3, 8, -5, 4, -5, 0);
    edge_rule(1, 4, 0x5);
    edge_rule(1, 4, 0x9);
    edge_rule(1, 5, 0xB);
    edge_rule(1, 7, 0x2D);
    edge_rule(1, 8, 0xA5);
    edge_rule(1, 9, 0x135);
    edge_rule(1, 12, 0x9A5);
    edge_rule(4, 4, 0x5);
    edge_rule(4, 5, 0xB);
    edge_rule(8, 4, 0x5);
    edge_rule_down(4, 0x5);
    edge_rule_down(5, 0xB);
    edge_white = 1;
    edge_rule(1, 4, 0x5);
    edge_rule(4, 4, 0x5);
    edge_rule(8, 4, 0x5);
    edge_rule(24, 4, 0x5);
    edge_rule(32, 4, 0x5);
    edge_white = 0;
    same_edge(0, "mono");
    same_edge(1, "screen-format");
    same_edge(5, "8-bit section");
    same_edge(3, "24-bit section");
    same_edge(2, "1-bit section");
    down_edge();
    {
        static const int kinds[6] = {0, 1, 3, 2, 5, 7};
        static const char *names[6] = {"mono", "screen-format", "24-bit section",
                                       "1-bit section", "8-bit section", "32-bit section"};
        char label[120];
        int a, b;
        for (a = 0; a < 6; a++)
            for (b = 0; b < 4; b++) {
                wsprintfA(label, "rule9 %s to %s 5 to 4 both back at 5", names[a], names[b]);
                mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[b], 5, 1, 5, 0, -4, 1, 4, 0, -5, 1,
                          0, 0);
                wsprintfA(label, "rule9 %s to %s 5 to 4 at 1", names[a], names[b]);
                mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[b], 5, 1, 1, 0, 4, 1, 0, 0, 5, 1, 0,
                          0);
            }
    }
    pad_rule(1, 0);
    pad_rule(1, 0xFF);
    pad_rule(1, 0x0F);
    pad_rule(8, 0);
    pad_rule(8, 1);
    pad_rule(24, 0);
    pad_rule(24, 0xFF);
    pad_rule(32, 0);
    pad_rule(32, 0xFF);
    mono_gen2("rule6 24-bit section to mono 5 to 4 both back at 5", 0, SRCCOPY, 3, 0, 5, 1, 5, 0,
              -4, 1, 4, 0, -5, 1, 0, 0);
    mono_gen2("rule6 24-bit section to 1-bit section 4 to 4 both back at 5", 0, SRCCOPY, 3, 2, 5,
              1, 5, 0, -4, 1, 4, 0, -4, 1, 0, 0);
}

/* 24-bit pixels into a 1-bit section within one byte, at offsets 1 to 3,
 * from every source width up to 7 to every target width there, and the
 * diagonal copies within a monochrome bitmap. */
static void kept_rules3(void)
{
    char label[160];
    int o, sw, tw;
    stock_rule3();
    for (o = 1; o <= 3; o++)
        for (sw = 1; sw <= 7; sw++)
            for (tw = 1; o + tw <= 8; tw++) {
                wsprintfA(label, "rule3 24 to 1 %d to %d at %d", sw, tw, o);
                mono_gen2(label, 0, SRCCOPY, 3, 2, sw, 1, o, 0, tw, 1, 0, 0, sw, 1, 0, 0);
            }
    within_rows(0, 1, 5, 2, 1, 0, 5, 2);
    within_rows(1, 0, 5, 2, 0, 1, 5, 2);
    within_rows(0, 0, 5, 1, 2, 0, 5, 1);
    within_rows(0, 1, 5, 1, 0, 0, 5, 1);
}

/* The rules again, pinned down: 24-bit pixels into a 1-bit section at
 * every place in its first two bytes and at widths 1 to 9, stretched
 * there; copies within one monochrome bitmap stretched and down; and
 * the stock bitmap. */
static void kept_rules2(void)
{
    static const int ws[8] = {1, 2, 3, 4, 5, 7, 8, 9};
    char label[160];
    int dx, i;
    for (dx = 0; dx < 16; dx++)
        for (i = 0; i < 8; i++) {
            int w = ws[i];
            if (dx + w > 16)
                continue;
            wsprintfA(label, "rule2 24 to 1 width %d at %d", w, dx);
            mono_gen2(label, 0, SRCCOPY, 3, 2, w, 1, dx, 0, w, 1, 0, 0, w, 1, 0, 0);
        }
    mono_gen2("rule2 24 to 1 5 to 6 at 1", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 6, 1, 0, 0, 5, 1, 0, 0);
    mono_gen2("rule2 24 to 1 3 to 5 at 2", 0, SRCCOPY, 3, 2, 3, 1, 2, 0, 5, 1, 0, 0, 3, 1, 0, 0);
    mono_gen2("rule2 24 to 1 5 to 3 at 9", 0, SRCCOPY, 3, 2, 5, 1, 9, 0, 3, 1, 0, 0, 5, 1, 0, 0);
    mono_gen2("rule2 24 to 1 5 to 5 at 1 target back", 0, SRCCOPY, 3, 2, 5, 1, 5, 0, -5, 1, 0, 0,
              5, 1, 0, 0);
    mono_gen2("rule2 24 to 1 5x2 to 5x2 at 1,1", 0, SRCCOPY, 3, 2, 5, 2, 1, 1, 5, 2, 0, 0, 5, 2,
              0, 0);
    within_rows(1, 0, 3, 1, 0, 0, 5, 1);
    within_rows(0, 0, 5, 1, 1, 0, 3, 1);
    within_rows(2, 0, 5, 1, 0, 0, 5, 1);
    within_rows(0, 1, 5, 2, 0, 0, 5, 2);
    within_rows(0, 0, 5, 2, 0, 1, 5, 2);
    within_rows(1, 1, 5, 2, 0, 0, 5, 2);
    within_rows(5, 1, 5, 1, 0, 0, 5, 1);
    within_rows(6, 0, 5, 1, 0, 0, 5, 1);
    within_rows(0, 2, 5, 2, 0, 0, 5, 2);
    within_rows(4, 0, 5, 1, 0, 0, 5, 1);
    within_rows(5, 0, 5, 1, 0, 0, 5, 1);
    stock_rule2();
}

/* The rules of what `kept_gaps` showed: 24-bit pixels from narrow
 * sources into a 1-bit target, copies within one bitmap on top of
 * themselves, and a DC's stock bitmap. */
static void kept_rules(void)
{
    static const int widths[22] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
                                   24, 31, 32, 33, 40};
    static const int srcs[6] = {3, 12, 7, 6, 5, 4};
    static const char *src_names[6] = {"24-bit", "24-bit top-down", "32-bit", "16-bit",
                                       "8-bit", "4-bit"};
    static const int dsts[5] = {2, 0, 4, 5, 3};
    static const char *dst_names[5] = {"1-bit section", "mono", "4-bit section",
                                       "8-bit section", "24-bit section"};
    char label[160];
    int i, a, b, k;
    for (i = 0; i < 22; i++) {
        int w = widths[i];
        wsprintfA(label, "rule 24 to 1 source %d copy %d at 1", w, w < 12 ? w : 12);
        mono_gen2(label, 0, SRCCOPY, 3, 2, w, 1, 1, 0, w < 12 ? w : 12, 1, 0, 0, w < 12 ? w : 12,
                  1, 0, 0);
    }
    for (a = 0; a < 6; a++)
        for (b = 0; b < 5; b++) {
            wsprintfA(label, "rule %s to %s source 5 copy 5 at 1", src_names[a], dst_names[b]);
            mono_gen2(label, 0, SRCCOPY, srcs[a], dsts[b], 5, 1, 1, 0, 5, 1, 0, 0, 5, 1, 0, 0);
        }
    mono_gen2("rule 24 to 1 source 12 copy 5 from 0 at 1", 0, SRCCOPY, 3, 2, 12, 1, 1, 0, 5, 1, 0,
              0, 5, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 12 copy 5 from 6 at 1", 0, SRCCOPY, 3, 2, 12, 1, 1, 0, 5, 1, 6,
              0, 5, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 3 from 1 at 1", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 3, 1, 1,
              0, 3, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 3 from 1 at 0", 0, SRCCOPY, 3, 2, 5, 1, 0, 0, 3, 1, 1,
              0, 3, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 at 0", 0, SRCCOPY, 3, 2, 5, 1, 0, 0, 5, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 at 1 BitBlt", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 5, 1, 0,
              0, 0, 0, 1, 0);
    mono_gen2("rule 24 to 1 source 5x3 copy 5x3 at 1,1", 0, SRCCOPY, 3, 2, 5, 3, 1, 1, 5, 3, 0, 0,
              5, 3, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 to 10", 0, SRCCOPY, 3, 2, 5, 1, 0, 0, 10, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 to 4", 0, SRCCOPY, 3, 2, 5, 1, 1, 0, 4, 1, 0, 0, 5,
              1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 at 1 NOTSRCCOPY", 0, NOTSRCCOPY, 3, 2, 5, 1, 1, 0, 5,
              1, 0, 0, 5, 1, 0, 0);
    gen_white = 1;
    mono_gen2("rule 24 to 1 source 5 copy 5 at 1 on white, not white", 0, SRCCOPY, 3, 2, 5, 1, 1,
              0, 5, 1, 0, 0, 5, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 5 copy 5 both back on white, not white", 0, SRCCOPY, 3, 2, 5, 1,
              5, 0, -5, 1, 4, 0, -5, 1, 0, 0);
    mono_gen2("rule 24 to 1 source 3 copy 3 at 1 on white, not white", 0, SRCCOPY, 3, 2, 3, 1, 1,
              0, 3, 1, 0, 0, 3, 1, 0, 0);
    gen_white = 0;
    for (k = 0; k < 3; k++) {
        int at;
        for (at = 0; at <= 12; at++) {
            within_rule(k, at, -5, 4, -5, 0);
            within_rule(k, at, 5, 0, 5, 0);
        }
        within_rule(k, 6, -5, 4, -5, 1);
        within_rule(k, 2, -5, 4, -5, 1);
        within_rule(k, 2, 5, 0, 5, 1);
        within_rule(k, 6, -5, 0, 5, 0);
        within_rule(k, 2, -5, 0, 5, 0);
        within_rule(k, 2, 5, 4, -5, 0);
        within_rule(k, 4, -5, 4, -5, 0);
        stock_rule(k);
    }
}

/* `kept_wide` between bitmaps compatible with the probe's printer and
 * sections in DCs compatible with it, and from and to the others. */
static void kept_printer(void)
{
    static const int kinds[4] = {8, 9, 0, 3};
    static const char *names[4] = {"printer-format", "printer-dc section", "mono",
                                   "24-bit section"};
    char label[120];
    int a, b;
    gen_printer = CreateDCA(0, printer_name, 0, 0);
    put("printer DC for kept: %d, %d bits", gen_printer != 0,
        gen_printer ? GetDeviceCaps(gen_printer, BITSPIXEL) : 0);
    if (!gen_printer)
        return;
    for (a = 0; a < 4; a++)
        for (b = 0; b < 4; b++) {
            if (a >= 2 && b >= 2)
                continue;
            wsprintfA(label, "printer %s to %s 5 to 5 both back", names[a], names[b]);
            mono_gen2(label, 0, SRCCOPY, kinds[a], kinds[b], 5, 1, 5, 0, -5, 1, 4, 0, -5, 1, 0,
                      0);
        }
    DeleteDC(gen_printer);
    gen_printer = 0;
}

/* Stretches between a bitmap of the screen's format and a window, one
 * way and the other, mirrored one way and through more raster
 * operations (`mirror_one`). */
static void cross_more(int bits)
{
    static const DWORD rops[4] = {NOTSRCCOPY, SRCINVERT, SRCAND, MERGECOPY};
    static const char *rop_names[4] = {"NOTSRCCOPY", "SRCINVERT", "SRCAND", "MERGECOPY"};
    HWND window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300,
                                  300, 0, 0, GetModuleHandleA(0), 0);
    HDC wdc = GetDC(window);
    int kind, m, i;
    for (kind = 3; kind < 5; kind++)
        for (m = 0; m < 2; m++) {
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 2, 2, 1, 1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 1, 2, 1, -1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 1, 2, 1, 1, 1, -1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 1, 4, 1, 2, 1, -1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 1, 2, 1, -1, 1, -1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 5, 1, 4, 1, -1, 1, 1, 1, wdc);
            for (i = 0; i < 4; i++)
                mirror_one(bits, kind, m, rops[i], rop_names[i], 4, 2, 2, 1, 1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCAND, "SRCAND", 4, 1, 2, 1, -1, 1, 1, 1, wdc);
        }
    ReleaseDC(window, wdc);
    DestroyWindow(window);
}

/* Shrinks through more raster operations between bitmaps and within a
 * window, mirrored and not, a shrink #4681 names (5 to 2), and
 * one axis mirrored one way beside a size within one pixel on the
 * other (`mirror_one`). */
static void rop_more(int bits)
{
    static const DWORD rops[4] = {NOTSRCCOPY, SRCINVERT, SRCAND, MERGECOPY};
    static const char *rop_names[4] = {"NOTSRCCOPY", "SRCINVERT", "SRCAND", "MERGECOPY"};
    HWND window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300,
                                  300, 0, 0, GetModuleHandleA(0), 0);
    HDC wdc = GetDC(window);
    int kind, m, i;
    for (kind = 0; kind < 3; kind++)
        for (m = 0; m < 2; m++) {
            if (kind > 0)
                for (i = 0; i < 4; i++) {
                    mirror_one(bits, kind, m, rops[i], rop_names[i], 4, 2, 2, 1, 1, 1, 1, 1, wdc);
                    mirror_one(bits, kind, m, rops[i], rop_names[i], 4, 1, 2, 1, -1, 1, 1, 1,
                               wdc);
                    mirror_one(bits, kind, m, rops[i], rop_names[i], 1, 4, 1, 2, 1, 1, 1, -1,
                               wdc);
                }
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 5, 1, 2, 1, 1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 5, 1, 2, 1, -1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 5, 2, 4, -1, 1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 5, 4, 4, 2, 1, -1, 1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 4, 5, 2, 4, 1, 1, -1, 1, wdc);
            mirror_one(bits, kind, m, SRCCOPY, "SRCCOPY", 5, 4, 4, 2, 1, 1, 1, -1, wdc);
        }
    ReleaseDC(window, wdc);
    DestroyWindow(window);
}

/* A printer's StretchBlt at another size into a bitmap of the screen's
 * format, in each raster operation of source and destination, the
 * target filled black, white, red and grey 808080 first, with three
 * text and background colours: pixels 1,1 and 6,6, twice over. */
static void printer_rops(const char *name)
{
    static const DWORD rops[11] = {BLACKNESS, NOTSRCERASE, NOTSRCCOPY, SRCERASE, DSTINVERT,
                                   SRCINVERT, SRCAND, MERGEPAINT, SRCCOPY, SRCPAINT, WHITENESS};
    static const COLORREF fills[4] = {0x000000, 0xFFFFFF, 0x0000FF, 0x808080};
    static const COLORREF colours[3][2] = {{0x000000, 0xFFFFFF}, {0x0000FF, 0x00FF00},
                                           {0xFFFFFF, 0x000000}};
    int rep, r, c, f;
    for (rep = 0; rep < 2; rep++)
        for (c = 0; c < 3; c++)
            for (r = 0; r < 11; r++) {
                char line[300];
                int n = wsprintfA(line, "printer rops %d: %08lX text %06lX bk %06lX:", rep,
                                  rops[r], colours[c][0], colours[c][1]);
                for (f = 0; f < 4; f++) {
                    HDC from = CreateDCA(0, name, 0, 0), to = first_target(2);
                    HBRUSH b = CreateSolidBrush(fills[f]);
                    RECT all = {0, 0, 8, 8};
                    BOOL ok;
                    FillRect(to, &all, b);
                    DeleteObject(b);
                    SetTextColor(to, colours[c][0]);
                    SetBkColor(to, colours[c][1]);
                    ok = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, rops[r]);
                    n += wsprintfA(line + n, " on %06lX %d %06lX %06lX (%06lX)", fills[f], ok,
                                   (unsigned long)GetPixel(to, 1, 1),
                                   (unsigned long)GetPixel(to, 6, 6),
                                   (unsigned long)GetNearestColor(to, fills[f]));
                    if (from)
                        DeleteDC(from);
                    first_done(to);
                }
                put("%s", line);
            }
}

static HDC section_dc(int bpp, HBITMAP *made)
{
    static DWORD info[10 + 256] = {40, 100, 100, 0, 0, 0, 0, 0, 0, 0};
    HDC to = CreateCompatibleDC(0);
    void *b;
    int i;
    info[3] = (DWORD)bpp << 16 | 1;
    info[8] = bpp <= 8 ? 1 << bpp : 0;
    for (i = 0; i < 256; i++)
        info[10 + i] = i * 0x010101;
    *made = CreateDIBSection(to, (BITMAPINFO *)info, DIB_RGB_COLORS, &b, 0, 0);
    SelectObject(to, *made);
    return to;
}

/* A Cinepak frame of 32 by 32, ffmpeg's test picture. */
static const BYTE cvid32[1114] = {
        0x00, 0x00, 0x04, 0x5A, 0x00, 0x20, 0x00, 0x20, 0x00, 0x02, 0x10, 0x00,
        0x02, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x20, 0x20, 0x00,
        0x01, 0x3C, 0x48, 0x48, 0x48, 0x48, 0xDB, 0x5B, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0x00, 0xB6, 0xB6, 0xB6, 0xB6,
        0x24, 0xA4, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x91, 0x91, 0x91, 0x91,
        0xB7, 0xB7, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x6D, 0x6D, 0x6D, 0x6D,
        0x48, 0x48, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0xDA, 0xDA, 0xDA, 0xDA,
        0x92, 0x12, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x24, 0x24, 0xDA, 0xDA,
        0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x24, 0x24, 0x24, 0x24,
        0x6D, 0xED, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0xDA, 0xDA, 0x24, 0x24,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x91, 0x91, 0x91, 0x6D,
        0xDB, 0xDB, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x48, 0x48, 0x48, 0xB6,
        0xED, 0x2D, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0xB6, 0xB6, 0x48, 0x48, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0xFF, 0xFF, 0x00, 0xFF,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x6D, 0x6D, 0x91, 0x91, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x48, 0xB6, 0x48, 0x48,
        0xED, 0x2D, 0x91, 0x6D, 0x6D, 0x6D, 0x24, 0x24, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x80, 0x80, 0x22, 0x00, 0x00, 0x76, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x6D, 0x6D, 0x6D, 0x6D, 0x48, 0x48, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x24, 0x24, 0x24, 0x24, 0x6D, 0xED,
        0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0xDA, 0xDA, 0xDA, 0xDA, 0x92, 0x12, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x91, 0x91, 0x91, 0x91, 0xB7, 0xB7,
        0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0x48, 0x48, 0x48, 0x48, 0xDB, 0x5B, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0xB6, 0xB6, 0xB6, 0xB6, 0x24, 0xA4, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80,
        0x30, 0x00, 0x00, 0x4F, 0x7E, 0xC3, 0x81, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x17, 0x07, 0x15, 0x2E, 0x09, 0x11, 0x11, 0x0F, 0x0F, 0x0D, 0x0D, 0x0B,
        0x0B, 0x24, 0x09, 0x07, 0x07, 0x03, 0x03, 0x1E, 0x03, 0x03, 0x01, 0x01,
        0x01, 0x0A, 0x17, 0x03, 0x03, 0x03, 0x01, 0x04, 0x07, 0x0A, 0x00, 0x2D,
        0x00, 0x00, 0x10, 0x10, 0x0E, 0x10, 0x01, 0x25, 0x0A, 0x10, 0x11, 0x01,
        0x04, 0x07, 0x0A, 0x0D, 0x01, 0x21, 0x01, 0x0E, 0x02, 0x10, 0x02, 0x10,
        0x11, 0x01, 0x04, 0x07, 0x0A, 0x0D, 0x00, 0x10, 0x00, 0x02, 0x43, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x20, 0x20, 0x00, 0x01, 0x84, 0xB6,
        0xD1, 0x48, 0x48, 0xBC, 0x3C, 0x7F, 0x63, 0xDA, 0xDA, 0xEC, 0xEC, 0x9A,
        0xA1, 0x9A, 0xA1, 0xDC, 0xB0, 0x64, 0x6B, 0x64, 0x6B, 0x47, 0x43, 0x56,
        0x4F, 0xFF, 0xFF, 0xFC, 0x2A, 0x9A, 0x93, 0x6D, 0x6D, 0x00, 0x02, 0x00,
        0xFF, 0x00, 0xFF, 0x00, 0x00, 0x7F, 0x9B, 0x7F, 0x9B, 0xB9, 0x38, 0x2D,
        0x3B, 0x91, 0x91, 0x0E, 0xDC, 0x56, 0x4F, 0x56, 0x4F, 0xF9, 0x55, 0x91,
        0x6D, 0x91, 0x91, 0xDB, 0xDB, 0x91, 0x91, 0x6D, 0x6D, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0xD1, 0xC3, 0xD1, 0xC3, 0x9A, 0xFE, 0xB6,
        0x9A, 0xB6, 0x9A, 0x2B, 0xAB, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x9A,
        0xA1, 0x24, 0x24, 0x25, 0xCF, 0x64, 0x6B, 0xB6, 0xB6, 0x36, 0xF4, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x48,
        0x2D, 0x48, 0x2D, 0x62, 0xE2, 0x7F, 0x9B, 0x00, 0x00, 0xDC, 0x1C, 0x24,
        0x24, 0x24, 0x24, 0x6D, 0xED, 0xB6, 0xB6, 0xB6, 0xB6, 0x24, 0xA4, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x9A, 0x93, 0x9A, 0x93, 0xB8, 0xBC, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0xB6,
        0x9A, 0xDA, 0xDA, 0xDF, 0xDF, 0x64, 0x5D, 0xFF, 0xFF, 0x11, 0x27, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x49,
        0x56, 0x49, 0x56, 0x57, 0x24, 0xD1, 0xC3, 0x48, 0xB6, 0xCD, 0xFF, 0xDA,
        0xDA, 0xDA, 0xDA, 0x92, 0x12, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x48,
        0x64, 0x48, 0x64, 0xD4, 0x54, 0xA8, 0xAF, 0xA8, 0xAF, 0x06, 0xAA, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x48, 0x48, 0x48, 0x48, 0xDB, 0x5B, 0x48,
        0x2D, 0x91, 0x91, 0x0C, 0xCC, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x64,
        0x5D, 0x64, 0x5D, 0x23, 0x4F, 0xB5, 0xA8, 0x6D, 0x6D, 0xF8, 0x12, 0x91,
        0x91, 0x91, 0x91, 0xB7, 0xB7, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0xB6,
        0xD1, 0xB6, 0xD1, 0x9D, 0x1D, 0x7F, 0x63, 0x7F, 0x63, 0x46, 0xC7, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x6D, 0x6D, 0x91, 0x6D, 0x24, 0x24, 0x49,
        0x56, 0x48, 0x48, 0x19, 0x3F, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x48,
        0x64, 0x00, 0x00, 0xEA, 0x2A, 0xA8, 0xAF, 0x24, 0x24, 0x39, 0xCB, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0xB5,
        0xA8, 0xB5, 0xA8, 0xA8, 0xDB, 0x2D, 0x3B, 0x2D, 0x3B, 0x65, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x22,
        0x00, 0x00, 0x52, 0xB6, 0xB6, 0xB6, 0xB6, 0x24, 0xA4, 0x48, 0x48, 0x48,
        0x48, 0xDB, 0x5B, 0x91, 0x91, 0x91, 0x91, 0xB7, 0xB7, 0xDA, 0xDA, 0xDA,
        0xDA, 0x92, 0x12, 0x24, 0x24, 0x24, 0x24, 0x6D, 0xED, 0x6D, 0x6D, 0x6D,
        0x6D, 0x48, 0x48, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00,
        0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x00, 0x00, 0x00,
        0x00, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x30, 0x00, 0x00,
        0x61, 0x80, 0x81, 0xFF, 0xFF, 0x06, 0x23, 0x06, 0x23, 0x00, 0x05, 0x04,
        0x03, 0x02, 0x01, 0x07, 0x06, 0x23, 0x12, 0x23, 0x00, 0x05, 0x04, 0x03,
        0x02, 0x01, 0x12, 0x12, 0x12, 0x06, 0x24, 0x07, 0x24, 0x07, 0x30, 0x0D,
        0x30, 0x0D, 0x3C, 0x19, 0x3C, 0x19, 0x02, 0x25, 0x02, 0x25, 0x0E, 0x31,
        0x0E, 0x31, 0x14, 0x3D, 0x14, 0x3D, 0x20, 0x03, 0x20, 0x03, 0x2C, 0x09,
        0x2C, 0x09, 0x38, 0x15, 0x12, 0x12, 0x00, 0x21, 0x27, 0x27, 0x2D, 0x05,
        0x0A, 0x33, 0x10, 0x39, 0x16, 0x16, 0x1C, 0x01, 0x22, 0x22, 0x28, 0x08,
        0x2E, 0x0B, 0x34, 0x11, 0x17, 0x17, 0x1D, 0x04, 0x23, 0x23,
};

/* More first calls into new DCs, the cases the evidence pass of #4509
 * asked for after the first ones. */
static void first_more(void)
{
    static const char *targets[4] = {"a bottom-up section", "a top-down section", "a bitmap",
                                     "a monochrome bitmap"};
    static const char *kinds[5] = {"STRETCHDIBITS", "", "BITBLT", "STRETCHBLT",
                                   "SETDIBITSTODEVICE"};
    static const DWORD rows[8] = {0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF,
                                  0xFF00FF, 0xFFFF00, 0x000080, 0x008000};
    static const DWORD eight[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD four[10 + 256] = {40, 2, 2, 0, 0, 0, 0, 0, 0, 0};
    static DWORD pixels4[4];
    static const int kinds3[3] = {0, 2, 3};
    RECT one = {0, 0, 100, 100}, two = {0, 0, 200, 200};
    HENHMETAFILE h;
    HBITMAP made;
    HWND window;
    HDC to, screen;
    DWORD a, b, c;
    int t, k, d, w;
    /* Rows above the band to a height of 0. */
    for (t = 0; t < 4; t++) {
        to = first_target(t);
        SetLastError(0);
        SetDIBitsToDevice(to, 10, 20, 1, 4, 0, 4, 0, 4, rows, (BITMAPINFO *)eight,
                          DIB_RGB_COLORS);
        a = GetLastError();
        b = first_call(to, 24, 5, 2);
        put("first SetDIBitsToDevice ys 4 cy 4 start 0 lines 4 into %s: err %lu, then "
            "StretchDIBits 5 by 2 %lu", targets[t], a, b);
        first_done(to);
    }
    /* DIBs of 16 and 32 bits, then one of 24. */
    for (d = 16; d <= 32; d += 16) {
        to = first_target(2);
        a = first_call(to, d, 5, 2);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into a bitmap of %d bits: err %lu, then 24 bits %lu", d, a, b);
        first_done(to);
    }
    /* BitBlt from the DC itself. */
    for (t = 0; t < 4; t++) {
        to = first_target(t);
        SetLastError(0);
        BitBlt(to, 0, 0, 4, 4, to, 20, 20, SRCCOPY);
        a = GetLastError();
        b = first_call(to, 24, 5, 2);
        put("first BitBlt from itself into %s: err %lu, then StretchDIBits 5 by 2 %lu",
            targets[t], a, b);
        first_done(to);
    }
    /* A SETDIBITSTODEVICE record at twice its size, and at its size. */
    for (k = 0; k < 2; k++)
        for (t = 0; t < 4; t++) {
            h = depth_record(4, 24);
            to = first_target(t);
            SetLastError(0);
            PlayEnhMetaFile(to, h, k ? &one : &two);
            a = GetLastError();
            SetLastError(0);
            PlayEnhMetaFile(to, h, k ? &one : &two);
            b = GetLastError();
            c = first_call(to, 24, 5, 2);
            put("first SETDIBITSTODEVICE record %s into %s: err %lu, again %lu, then the call "
                "%lu", k ? "at its size" : "at twice its size", targets[t], a, b, c);
            first_done(to);
            DeleteEnhMetaFile(h);
        }
    /* Sections of 8 and 16 bits, and a DC with its own 1 by 1 bitmap. */
    for (d = 8; d <= 16; d += 8) {
        to = section_dc(d, &made);
        a = first_call(to, 24, 5, 2);
        b = first_call(to, 24, 5, 2);
        put("first StretchDIBits into a bottom-up section of %d bits: err %lu, again %lu", d,
            a, b);
        DeleteDC(to);
        DeleteObject(made);
    }
    to = CreateCompatibleDC(0);
    a = first_call(to, 24, 5, 2);
    b = first_call(to, 24, 5, 2);
    put("first StretchDIBits into a DC of its own 1 by 1 bitmap: err %lu, again %lu", a, b);
    DeleteDC(to);
    /* Records of 8 and 16 bits into a bitmap, the screen and a window. */
    for (k = 0; k < 3; k++)
        for (d = 8; d <= 16; d += 8)
            for (w = 0; w < 3; w++) {
                static const char *where[3] = {"a bitmap", "the screen", "a window"};
                h = depth_record(kinds3[k], d);
                window = 0;
                screen = 0;
                if (w == 0)
                    to = first_target(2);
                else if (w == 1)
                    to = screen = GetDC(0);
                else {
                    window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300,
                                             300, 0, 0, GetModuleHandleA(0), 0);
                    to = GetDC(window);
                }
                SetLastError(0);
                PlayEnhMetaFile(to, h, &one);
                a = GetLastError();
                SetLastError(0);
                PlayEnhMetaFile(to, h, &one);
                b = GetLastError();
                put("%s record of %d bits into %s: err %lu, again %lu", kinds[kinds3[k]], d,
                    where[w], a, b);
                if (w == 0)
                    first_done(to);
                else if (w == 1)
                    ReleaseDC(0, screen);
                else {
                    ReleaseDC(window, to);
                    DestroyWindow(window);
                }
                DeleteEnhMetaFile(h);
            }
    /* DrawDibDraw at its size of DIBs of 16 and 32 bits into a section of
     * 24, and of 24 into sections of 8 and 16. */
    if (draw_dib_draw)
        for (k = 0; k < 4; k++) {
            static const int dib[4] = {16, 32, 24, 24}, into[4] = {24, 24, 8, 16};
            HANDLE dd = draw_dib_open();
            int i;
            four[3] = (DWORD)dib[k] << 16 | 1;
            for (i = 0; i < 256; i++)
                four[10 + i] = i * 0x010101;
            to = section_dc(into[k], &made);
            draw_dib_draw(dd, to, 0, 0, 2, 2, (BITMAPINFOHEADER *)four, pixels4, 0, 0, 2, 2, 0);
            draw_dib_close(dd);
            a = first_call(to, 24, 5, 2);
            put("first DrawDibDraw of %d bits at its size into a bottom-up section of %d bits: "
                "then StretchDIBits 5 by 2 %lu", dib[k], into[k], a);
            DeleteDC(to);
            DeleteObject(made);
        }
    /* More records into a bitmap, the screen and a window: BITBLT and
     * STRETCHBLT of 32 bits, SETDIBITSTODEVICE of 8, 16 and 32 bits at
     * twice its size. */
    for (k = 0; k < 5; k++) {
        static const int kind[5] = {2, 3, 4, 4, 4}, depth[5] = {32, 32, 8, 16, 32};
        for (w = 0; w < 3; w++) {
            static const char *where[3] = {"a bitmap", "the screen", "a window"};
            RECT *r = kind[k] == 4 ? &two : &one;
            h = depth_record(kind[k], depth[k]);
            window = 0;
            screen = 0;
            if (w == 0)
                to = first_target(2);
            else if (w == 1)
                to = screen = GetDC(0);
            else {
                window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0,
                                         0, GetModuleHandleA(0), 0);
                to = GetDC(window);
            }
            SetLastError(0);
            PlayEnhMetaFile(to, h, r);
            a = GetLastError();
            SetLastError(0);
            PlayEnhMetaFile(to, h, r);
            b = GetLastError();
            put("%s record of %d bits%s into %s: err %lu, again %lu", kinds[kind[k]], depth[k],
                kind[k] == 4 ? " at twice its size" : "", where[w], a, b);
            if (w == 0)
                first_done(to);
            else if (w == 1)
                ReleaseDC(0, screen);
            else {
                ReleaseDC(window, to);
                DestroyWindow(window);
            }
            DeleteEnhMetaFile(h);
        }
    }
    /* StretchBlt from the DC itself at another size, and BitBlt from the
     * screen and from a window. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 3; k++) {
            to = first_target(t);
            SetLastError(0);
            if (k == 0)
                StretchBlt(to, 0, 0, 8, 8, to, 20, 20, 4, 4, SRCCOPY);
            else if (k == 1) {
                screen = GetDC(0);
                BitBlt(to, 0, 0, 4, 4, screen, 0, 0, SRCCOPY);
                ReleaseDC(0, screen);
            } else {
                HDC from;
                window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, 0,
                                         0, GetModuleHandleA(0), 0);
                from = GetDC(window);
                SetLastError(0);
                BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
                ReleaseDC(window, from);
                DestroyWindow(window);
            }
            a = GetLastError();
            b = first_call(to, 24, 5, 2);
            put("first %s into %s: err %lu, then StretchDIBits 5 by 2 %lu",
                k == 2   ? "BitBlt from a window"
                : k == 1 ? "BitBlt from the screen"
                         : "StretchBlt from itself at another size",
                targets[t], a, b);
            first_done(to);
        }
    /* DrawDibDraw at its size of 16 and 32 bits into a bitmap, and of 16,
     * 24 and 32 into a bottom-up section of 32 bits. */
    if (draw_dib_draw)
        for (k = 0; k < 5; k++) {
            static const int dib[5] = {16, 32, 16, 24, 32};
            HANDLE dd = draw_dib_open();
            four[3] = (DWORD)dib[k] << 16 | 1;
            to = k < 2 ? first_target(2) : section_dc(32, &made);
            draw_dib_draw(dd, to, 0, 0, 2, 2, (BITMAPINFOHEADER *)four, pixels4, 0, 0, 2, 2, 0);
            draw_dib_close(dd);
            a = first_call(to, 24, 5, 2);
            put("first DrawDibDraw of %d bits at its size into %s: then StretchDIBits 5 by 2 %lu",
                dib[k], k < 2 ? "a bitmap" : "a bottom-up section of 32 bits", a);
            if (k < 2)
                first_done(to);
            else {
                DeleteDC(to);
                DeleteObject(made);
            }
        }
    /* A DC of its own 1 by 1 bitmap, drawn at 0,0. */
    {
        static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
        static BYTE px[64];
        to = CreateCompatibleDC(0);
        SetLastError(0);
        StretchDIBits(to, 0, 0, 5, 2, 0, 0, 4, 2, px, (BITMAPINFO *)header, DIB_RGB_COLORS,
                      SRCCOPY);
        a = GetLastError();
        SetLastError(0);
        StretchDIBits(to, 0, 0, 5, 2, 0, 0, 4, 2, px, (BITMAPINFO *)header, DIB_RGB_COLORS,
                      SRCCOPY);
        b = GetLastError();
        put("first StretchDIBits at 0,0 into a DC of its own 1 by 1 bitmap: err %lu, again %lu",
            a, b);
        DeleteDC(to);
    }
    /* Other drawing at 0,0 into a DC of its own 1 by 1 bitmap, then
     * StretchDIBits there: records played so that they draw at 0,0, a
     * mirrored StretchDIBits and SetDIBitsToDevice of rows above its
     * band. */
    for (k = 0; k < 5; k++) {
        static const char *what[5] = {"a STRETCHDIBITS record", "a BITBLT record",
                                      "a STRETCHBLT record", "a mirrored StretchDIBits",
                                      "SetDIBitsToDevice above the band"};
        static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
        static BYTE px[64];
        RECT at0 = {-10, -10, 90, 90};
        to = CreateCompatibleDC(0);
        SetLastError(0);
        if (k < 3) {
            h = depth_record(kinds3[k], 24);
            PlayEnhMetaFile(to, h, &at0);
            DeleteEnhMetaFile(h);
        } else if (k == 3)
            StretchDIBits(to, 5, 0, -5, 2, 0, 0, 4, 2, px, (BITMAPINFO *)header, DIB_RGB_COLORS,
                          SRCCOPY);
        else
            SetDIBitsToDevice(to, 0, 0, 1, 2, 0, 6, 0, 4, rows, (BITMAPINFO *)eight,
                              DIB_RGB_COLORS);
        a = GetLastError();
        SetLastError(0);
        StretchDIBits(to, 0, 0, 5, 2, 0, 0, 4, 2, px, (BITMAPINFO *)header, DIB_RGB_COLORS,
                      SRCCOPY);
        b = GetLastError();
        put("first %s at 0,0 into a DC of its own 1 by 1 bitmap: err %lu, then StretchDIBits "
            "%lu",
            what[k], a, b);
        DeleteDC(to);
    }
    /* StretchBlt from the screen and from a window at another size, BitBlt
     * from a memory DC of a bitmap of the screen's format and of a DIB
     * section, and StretchBlt from the DC itself shrinking and mirrored. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 8; k++) {
            static const char *what[8] = {"StretchBlt from the screen at another size",
                                          "StretchBlt from a window at another size",
                                          "BitBlt from a bitmap of the screen's format",
                                          "BitBlt from a section",
                                          "StretchBlt from itself shrinking",
                                          "StretchBlt from itself mirrored",
                                          "StretchBlt from the screen mirrored",
                                          "StretchBlt from a window mirrored"};
            HDC from = 0;
            HBITMAP fb = 0;
            to = first_target(t);
            window = 0;
            if (k == 0 || k == 6)
                from = GetDC(0);
            else if (k == 1 || k == 7) {
                window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, 0,
                                         0, GetModuleHandleA(0), 0);
                from = GetDC(window);
            } else if (k == 2) {
                HDC screen = GetDC(0);
                from = CreateCompatibleDC(screen);
                fb = CreateCompatibleBitmap(screen, 4, 4);
                ReleaseDC(0, screen);
                SelectObject(from, fb);
            } else if (k == 3)
                from = section_dc(24, &fb);
            SetLastError(0);
            if (k < 2)
                StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else if (k < 4)
                BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            else if (k == 4)
                StretchBlt(to, 0, 0, 4, 4, to, 20, 20, 8, 8, SRCCOPY);
            else if (k == 5)
                StretchBlt(to, 4, 0, -4, 4, to, 20, 20, 4, 4, SRCCOPY);
            else
                StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            a = GetLastError();
            if (k == 0 || k == 6)
                ReleaseDC(0, from);
            else if (k == 1 || k == 7) {
                ReleaseDC(window, from);
                DestroyWindow(window);
            } else if (k < 4) {
                DeleteDC(from);
                DeleteObject(fb);
            }
            b = first_call(to, 24, 5, 2);
            put("first %s into %s: err %lu, then StretchDIBits 5 by 2 %lu", what[k], targets[t], a,
                b);
            first_done(to);
        }
    /* DrawDibDraw of a Cinepak frame of 32 by 32 (made by ffmpeg's
     * encoder from its test picture), at its size and at 64 by 64, with
     * the compression named "cvid" and "CVID". */
    if (draw_dib_draw)
        for (t = 0; t < 4; t++)
            for (k = 0; k < 4; k++) {
                static DWORD header[10] = {40, 32, 32, 24 << 16 | 1, 0, 1114, 0, 0, 0, 0};
                HANDLE dd = draw_dib_open();
                int n = k & 1 ? 64 : 32;
                DWORD e;
                header[4] = k & 2 ? 0x44495643 : 0x64697663;
                to = first_target(t);
                SetLastError(0);
                b = draw_dib_draw(dd, to, 0, 0, n, n, (BITMAPINFOHEADER *)header, (void *)cvid32, 0,
                                  0, 32, 32, 0);
                e = GetLastError();
                draw_dib_close(dd);
                a = first_call(to, 24, 5, 2);
                put("first DrawDibDraw of a Cinepak frame (%s) %s into %s: %lu err %lu, then "
                    "StretchDIBits 5 by 2 %lu",
                    k & 2 ? "CVID" : "cvid", k & 1 ? "at another size" : "at its size", targets[t],
                    b, e, a);
                first_done(to);
            }
    /* StretchBlt from the screen and from a window at another size into
     * sections of 1, 8, 16 and 32 bits and into bitmaps CreateBitmap
     * makes of 24 and 32 bits. */
    for (t = 0; t < 6; t++)
        for (k = 0; k < 2; k++) {
            static const int bpp[6] = {1, 8, 16, 32, 24, 32};
            HDC from;
            HBITMAP made = 0;
            int selected = 1;
            if (t < 4)
                to = section_dc(bpp[t], &made);
            else {
                to = CreateCompatibleDC(0);
                made = CreateBitmap(100, 100, 1, bpp[t], 0);
                selected = SelectObject(to, made) != 0;
            }
            window = 0;
            if (k == 0)
                from = GetDC(0);
            else {
                window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, 0,
                                         0, GetModuleHandleA(0), 0);
                from = GetDC(window);
            }
            SetLastError(0);
            StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            a = GetLastError();
            if (k == 0)
                ReleaseDC(0, from);
            else {
                ReleaseDC(window, from);
                DestroyWindow(window);
            }
            b = first_call(to, 24, 5, 2);
            put("first StretchBlt from %s at another size into %s of %d bits (selected %d): err %lu, "
                "then StretchDIBits 5 by 2 %lu",
                k ? "a window" : "the screen", t < 4 ? "a section" : "a bitmap", bpp[t], selected,
                a, b);
            DeleteDC(to);
            DeleteObject(made);
        }
    /* Blits from handles that aren't a DC: a window's, a bitmap's, a
     * made-up value, a window DC released with its window destroyed, a
     * DC deleted, stretched and mirrored, and a deleted information
     * context, at its size too. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 16; k++) {
            static const char *src[16] = {"a window handle", "a bitmap handle", "the value 1234",
                                          "a released window DC", "a deleted DC at another size",
                                          "a deleted DC mirrored", "a deleted DC at its size",
                                          "a deleted display DC at another size",
                                          "a destroyed window's own DC at another size",
                                          "a deleted display DC mirrored",
                                          "a deleted display DC at its size",
                                          "a destroyed window's own DC mirrored",
                                          "a destroyed window's own DC at its size",
                                          "a deleted information context at another size",
                                          "a deleted information context mirrored",
                                          "a deleted information context at its size"};
            HDC from;
            HWND w = 0;
            HBITMAP bm = 0;
            BOOL r;
            to = first_target(t);
            if (k == 0) {
                w = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 10, 10, 0, 0,
                                    GetModuleHandleA(0), 0);
                from = (HDC)w;
            } else if (k == 1) {
                bm = CreateBitmap(8, 8, 1, 1, 0);
                from = (HDC)bm;
            } else if (k == 2)
                from = (HDC)0x1234;
            else if (k == 3) {
                w = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 10, 10, 0, 0,
                                    GetModuleHandleA(0), 0);
                from = GetDC(w);
                ReleaseDC(w, from);
                DestroyWindow(w);
                w = 0;
            } else if (k == 7 || k == 9 || k == 10) {
                from = CreateDCA("DISPLAY", 0, 0, 0);
                DeleteDC(from);
            } else if (k == 13 || k == 14 || k == 15) {
                from = CreateICA("DISPLAY", 0, 0, 0);
                DeleteDC(from);
            } else if (k == 8 || k == 11 || k == 12) {
                static ATOM own;
                if (!own) {
                    WNDCLASSA wc;
                    memset(&wc, 0, sizeof wc);
                    wc.style = CS_OWNDC;
                    wc.lpfnWndProc = DefWindowProcA;
                    wc.hInstance = GetModuleHandleA(0);
                    wc.lpszClassName = "EMFPRBOWN";
                    own = RegisterClassA(&wc);
                }
                w = CreateWindowExA(0, "EMFPRBOWN", "", WS_POPUP, 0, 0, 10, 10, 0, 0,
                                    GetModuleHandleA(0), 0);
                from = GetDC(w);
                DestroyWindow(w);
                w = 0;
            } else {
                from = CreateCompatibleDC(0);
                DeleteDC(from);
            }
            SetLastError(0);
            if (k == 4 || k == 7 || k == 8 || k == 13)
                r = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else if (k == 5 || k == 9 || k == 11 || k == 14)
                r = StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else if (k == 6 || k == 10 || k == 12 || k == 15)
                r = StretchBlt(to, 0, 0, 4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            a = GetLastError();
            if (w)
                DestroyWindow(w);
            if (bm)
                DeleteObject(bm);
            b = first_call(to, 24, 5, 2);
            put("first blit from %s into %s: %d err %lu, then StretchDIBits 5 by 2 %lu", src[k],
                targets[t], r, a, b);
            first_done(to);
        }
    /* BitBlt and StretchBlt from a display DC that CreateDC makes,
     * into each target. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 2; k++) {
            HDC from = CreateDCA("DISPLAY", 0, 0, 0);
            BOOL r;
            to = first_target(t);
            SetLastError(0);
            if (k == 0)
                r = BitBlt(to, 0, 0, 4, 4, from, 20, 20, SRCCOPY);
            else
                r = StretchBlt(to, 0, 0, 8, 8, from, 20, 20, 4, 4, SRCCOPY);
            a = GetLastError();
            DeleteDC(from);
            b = first_call(to, 24, 5, 2);
            put("first %s from a display DC into %s: %d err %lu, then StretchDIBits 5 by 2 %lu",
                k ? "StretchBlt at another size" : "BitBlt", targets[t], r, a, b);
            first_done(to);
        }
    /* StretchBlt from the screen, a window and the DC itself at its
     * size, shrinking and stretched across only, and a BitBlt that fails
     * (from a DC already deleted), into each target. */
    for (t = 0; t < 4; t++)
        for (k = 0; k < 10; k++) {
            static const char *src[3] = {"the screen", "a window", "itself"};
            static const char *how[3] = {"at its size", "shrinking", "across only"};
            HDC from = 0;
            BOOL r;
            int w = k % 3;
            to = first_target(t);
            window = 0;
            if (k < 3)
                from = GetDC(0);
            else if (k < 6) {
                window = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, 0,
                                         0, GetModuleHandleA(0), 0);
                from = GetDC(window);
            } else if (k < 9)
                from = to;
            else {
                from = CreateCompatibleDC(0);
                DeleteDC(from);
            }
            SetLastError(0);
            if (k == 9)
                r = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            else if (w == 0)
                r = StretchBlt(to, 0, 0, 4, 4, from, 20, 20, 4, 4, SRCCOPY);
            else if (w == 1)
                r = StretchBlt(to, 0, 0, 2, 2, from, 20, 20, 4, 4, SRCCOPY);
            else
                r = StretchBlt(to, 0, 0, 8, 4, from, 20, 20, 4, 4, SRCCOPY);
            a = GetLastError();
            if (k < 3)
                ReleaseDC(0, from);
            else if (k < 6) {
                ReleaseDC(window, from);
                DestroyWindow(window);
            }
            b = first_call(to, 24, 5, 2);
            if (k == 9)
                put("first BitBlt from a deleted DC into %s: %d err %lu, then StretchDIBits 5 by 2 %lu",
                    targets[t], r, a, b);
            else
                put("first StretchBlt from %s %s into %s: %d err %lu, then StretchDIBits 5 by 2 %lu",
                    src[k / 3], how[w], targets[t], r, a, b);
            first_done(to);
        }
    /* StretchBlt from the DC itself at another size into a section of
     * 1 bit. */
    {
        HBITMAP made;
        to = section_dc(1, &made);
        SetLastError(0);
        StretchBlt(to, 0, 0, 8, 8, to, 20, 20, 4, 4, SRCCOPY);
        a = GetLastError();
        b = first_call(to, 24, 5, 2);
        put("first StretchBlt from itself at another size into a section of 1 bit: err %lu, "
            "then StretchDIBits 5 by 2 %lu",
            a, b);
        DeleteDC(to);
        DeleteObject(made);
    }
}

/* A DC made as the probe's own: SetDIBitsToDevice of rows above its
 * band into it, then StretchDIBits at another size. */
static void early_dc(const char *what, int touch)
{
    static const DWORD rows[8] = {0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF,
                                  0xFF00FF, 0xFFFF00, 0x000080, 0x008000};
    static const DWORD eight[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    BITMAPINFO bi;
    HDC to = CreateCompatibleDC(0);
    HBITMAP made;
    void *b;
    DWORD a, c;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = SIDE;
    bi.bmiHeader.biHeight = -SIDE;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    made = CreateDIBSection(to, &bi, DIB_RGB_COLORS, &b, 0, 0);
    SelectObject(to, made);
    if (touch & 1)
        GdiFlush();
    if (touch & 2)
        memset(b, 0xFF, SIDE * SIDE * 3);
    SetLastError(0);
    SetDIBitsToDevice(to, 10, 20, 1, 2, 0, 6, 0, 4, rows, (BITMAPINFO *)eight, DIB_RGB_COLORS);
    a = GetLastError();
    c = first_call(to, 24, 5, 2);
    put("first SetDIBitsToDevice ys 6 cy 2 start 0 lines 4 into %s%s%s: err %lu, "
        "then StretchDIBits 5 by 2 %lu", what, touch & 1 ? ", after GdiFlush" : "",
        touch & 2 ? ", its bits written" : "", a, c);
    DeleteDC(to);
    DeleteObject(made);
}

/* Play into `to` a metafile of `repeats` with its first RECTANGLE
 * record of `size`. */
static void play_sized(HDC to, DWORD size)
{
    HENHMETAFILE h;
    RECT r = {0, 0, 100, 100};
    begin(0, 0, 100, 100);
    NULLPEN;
    BLACKBRUSH;
    rec(43, 4, 10, 10, 51, 51);
    emf[at - 5] = size;
    BRUSH(1, RED);
    SELECT(1);
    RECTANGLE(60, 60, 91, 91);
    h = made();
    PlayEnhMetaFile(to, h, &r);
    DeleteEnhMetaFile(h);
}

/* A DC made as the probe's own, `dc`: CreateCompatibleDC(0) and a
 * top-down section of 256 by 256 made with it. */
static void own_dc_first(void)
{
    BITMAPINFO bi;
    HDC to = CreateCompatibleDC(0);
    HBITMAP made;
    void *b;
    DWORD a, c;
    static const DWORD rows[8] = {0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF,
                                  0xFF00FF, 0xFFFF00, 0x000080, 0x008000};
    static const DWORD eight[10] = {40, 1, 8, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = SIDE;
    bi.bmiHeader.biHeight = -SIDE;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    static const char *names[7] = {"nothing", "sizes 4, 10, 4096 and 0",
                                   "five times sizes 4, 10, 4096 and 0", "sizes 4096 and 0",
                                   "sizes 4 and 10", "size 4096 twice", "size 0 twice"};
    static const DWORD plays[7][20] = {{0}, {4, 10, 0x1000, 0}, {0}, {0x1000, 0}, {4, 10},
                                       {0x1000, 0x1000}, {0, 0}};
    static const int counts[7] = {0, 4, 20, 2, 2, 2, 2};
    int v, i;
    for (v = 0; v < 7; v++) {
        to = CreateCompatibleDC(0);
        made = CreateDIBSection(to, &bi, DIB_RGB_COLORS, &b, 0, 0);
        SelectObject(to, made);
        for (i = 0; i < counts[v]; i++)
            play_sized(to, v == 2 ? plays[1][i % 4] : plays[v][i]);
        SetLastError(0);
        SetDIBitsToDevice(to, 10, 20, 1, 2, 0, 6, 0, 4, rows, (BITMAPINFO *)eight,
                          DIB_RGB_COLORS);
        a = GetLastError();
        c = first_call(to, 24, 5, 2);
        put("first SetDIBitsToDevice ys 6 cy 2 start 0 lines 4 into a DC made as the probe's "
            "after %s played: err %lu, then StretchDIBits 5 by 2 %lu", names[v], a, c);
        DeleteDC(to);
        DeleteObject(made);
    }
}

static void stretch_more(void)
{
    static const char *targets[5] = {"a top-down section", "a bottom-up section", "a bitmap",
                                     "a monochrome bitmap", "the screen"};
    static DWORD header[10 + 256] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static const int sizes[][2] = {{4, 2}, {8, 4}, {2, 1}, {4, -2}, {-4, 2}, {5, 2}};
    static const int ones[][2] = {{12, 6}, {8, 2}, {4, 4}, {16, 8}, {9, 4}, {8, 5}, {3, 1},
                                  {8, -4}, {-8, 4}};
    static BYTE pixels[64];
    BITMAPINFO bi;
    HDC target, other, screen;
    HBITMAP made = 0;
    HGDIOBJ old = 0;
    void *b;
    char what[120];
    int t, i, d, k;
    DWORD err;
    for (i = 0; i < 64; i++)
        pixels[i] = (BYTE)(i * 37);
    for (i = 0; i < 256; i++)
        header[10 + i] = i * 0x010101;
    for (t = 0; t < 5; t++) {
        target = dc;
        other = 0;
        screen = GetDC(0);
        if (t == 1) {
            memset(&bi, 0, sizeof bi);
            bi.bmiHeader.biSize = sizeof bi.bmiHeader;
            bi.bmiHeader.biWidth = 100;
            bi.bmiHeader.biHeight = 100;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 24;
            other = target = CreateCompatibleDC(0);
            made = CreateDIBSection(other, &bi, DIB_RGB_COLORS, &b, 0, 0);
        } else if (t == 2 || t == 3) {
            other = target = CreateCompatibleDC(screen);
            made = t == 2 ? CreateCompatibleBitmap(screen, 100, 100)
                          : CreateBitmap(100, 100, 1, 1, 0);
        } else if (t == 4)
            target = screen;
        if (other)
            old = SelectObject(other, made);
        if (t == 3)
            for (d = 0; d < 6; d++) {
                static const int depths[6] = {1, 4, 8, 16, 24, 32};
                header[3] = depths[d] << 16 | 1;
                header[8] = depths[d] <= 8 ? 1 << depths[d] : 0;
                for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
                    SetLastError(0);
                    k = StretchDIBits(target, 10, 10, sizes[i][0], sizes[i][1], 0, 0, 4, 2,
                                      pixels, (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
                    err = GetLastError();
                    put("API StretchDIBits into %s, %d bits, 4 by 2 to %d by %d: %d err %lu",
                        targets[t], depths[d], sizes[i][0], sizes[i][1], k, err);
                }
            }
        /* The deeper DIBs at three and four times their size too. */
        for (d = 1; d < 6; d++) {
            static const int depths[6] = {1, 4, 8, 16, 24, 32};
            header[3] = depths[d] << 16 | 1;
            header[8] = depths[d] <= 8 ? 1 << depths[d] : 0;
            for (i = 0; i < 4; i += 3) {
                SetLastError(0);
                k = StretchDIBits(target, 10, 10, ones[i][0], ones[i][1], 0, 0, 4, 2, pixels,
                                  (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
                err = GetLastError();
                put("API StretchDIBits into %s, %d bits, 4 by 2 to %d by %d: %d err %lu",
                    targets[t], depths[d], ones[i][0], ones[i][1], k, err);
            }
        }
        header[3] = 1 << 16 | 1;
        header[8] = 2;
        for (i = 0; i < (int)(sizeof ones / sizeof *ones); i++) {
            SetLastError(0);
            k = StretchDIBits(target, 10, 10, ones[i][0], ones[i][1], 0, 0, 4, 2, pixels,
                              (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
            err = GetLastError();
            wsprintfA(what, "API StretchDIBits into %s, 1 bit, 4 by 2 to %d by %d", targets[t],
                      ones[i][0], ones[i][1]);
            put("%s: %d err %lu", what, k, err);
        }
        if (other) {
            SelectObject(other, old);
            DeleteObject(made);
            DeleteDC(other);
        }
        ReleaseDC(0, screen);
    }
    header[3] = 24 << 16 | 1;
    header[8] = 0;
}

/* DrawDibDraw of a top-down DIB, into a bottom-up section and a bitmap
 * of the screen's format, in COLORONCOLOR. */
static void draw_dib_top_down(void)
{
    static const int sources[2] = {5, 13};
    DWORD header[10] = {40, 100, 100, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    void *ubits;
    HDC to = CreateCompatibleDC(dc);
    HBITMAP up = CreateDIBSection(dc, (BITMAPINFO *)header, DIB_RGB_COLORS, &ubits, 0, 0);
    HBITMAP ddb = screen_bitmap(100, 100);
    HGDIOBJ was;
    char what[80];
    int t, i, d;
    if (!draw_dib_draw)
        return;
    SetStretchBltMode(to, COLORONCOLOR);
    for (t = 0; t < 2; t++) {
        was = SelectObject(to, t ? ddb : up);
        for (i = 0; i < 2; i++)
            for (d = 1; d <= 2 * sources[i]; d++) {
                wsprintfA(what, "sweep %s DrawDibDraw COLORONCOLOR down top-down",
                          t ? "bitmap" : "bottom-up");
                sweep_into(to, 2, what, sources[i], d, 1, 1);
            }
        SelectObject(to, was);
    }
    DeleteObject(up);
    DeleteObject(ddb);
    DeleteDC(to);
}

/* DrawDibDraw of a top-down DIB of 5 pixels, each pixel's colour in
 * full, and the pixels just past the destination. */
static void draw_dib_top_down_colours(void)
{
    static DWORD pixels[8];
    DWORD header[10] = {40, 1, -5, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    void *ubits;
    DWORD sh[10] = {40, 100, 100, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    HDC to = CreateCompatibleDC(dc);
    HBITMAP up = CreateDIBSection(dc, (BITMAPINFO *)sh, DIB_RGB_COLORS, &ubits, 0, 0);
    HGDIOBJ was = SelectObject(to, up);
    HANDLE hdd;
    char line[300];
    int i, d, dir, k;
    static const int ds[4] = {3, 5, 7, 10};
    if (!draw_dib_draw)
        return;
    for (i = 0; i < 5; i++)
        pixels[i] = 0x102030 * (i + 1);
    for (dir = 0; dir < 2; dir++)
        for (d = 0; d < 4; d++) {
            header[1] = dir ? 1 : 5;
            header[2] = dir ? -5 : -1;
            PatBlt(to, 0, 0, 100, 100, WHITENESS);
            hdd = draw_dib_open();
            k = dir ? draw_dib_draw(hdd, to, 40, 10, 1, ds[d], (BITMAPINFOHEADER *)header, pixels,
                                    0, 0, 1, 5, 0)
                    : draw_dib_draw(hdd, to, 10, 40, ds[d], 1, (BITMAPINFOHEADER *)header, pixels,
                                    0, 0, 5, 1, 0);
            draw_dib_close(hdd);
            GdiFlush();
            wsprintfA(line, "DrawDibDraw of a top-down DIB %s 5 to %d: %d,", dir ? "down" : "across",
                      ds[d], k);
            for (i = -1; i <= ds[d]; i++)
                wsprintfA(line + lstrlenA(line), " %06lX",
                          GetPixel(to, dir ? 40 : 10 + i, dir ? 10 + i : 40));
            put("%s", line);
        }
    /* A bottom-up DIB drawn mirrored: a destination or a source of a
     * negative width or height. */
    header[1] = 5;
    header[2] = 1;
    for (d = 0; d < 10; d++) {
        static const int cases[10][4] = {{7, 1, 5, 1},   {-7, 1, 5, 1}, {7, 1, -5, 1},
                                         {-7, 1, -5, 1}, {3, 1, 5, 1},  {-3, 1, 5, 1},
                                         {5, -1, 5, 1},  {5, 1, 5, -1}, {5, -3, 5, 1},
                                         {5, 3, 5, -3}};
        PatBlt(to, 0, 0, 100, 100, WHITENESS);
        hdd = draw_dib_open();
        k = draw_dib_draw(hdd, to, 20, 40, cases[d][0], cases[d][1], (BITMAPINFOHEADER *)header,
                          pixels, 0, 0, cases[d][2], cases[d][3], 0);
        draw_dib_close(hdd);
        GdiFlush();
        wsprintfA(line, "DrawDibDraw of 5 by 1 at 20,40, %d by %d from %d by %d: %d, row 40", cases[d][0],
                  cases[d][1], cases[d][2], cases[d][3], k);
        for (i = 10; i <= 30; i++)
            wsprintfA(line + lstrlenA(line), " %06lX", GetPixel(to, i, 40));
        wsprintfA(line + lstrlenA(line), ", at 20 rows 38-42");
        for (i = 38; i <= 42; i++)
            wsprintfA(line + lstrlenA(line), " %06lX", GetPixel(to, 20, i));
        put("%s", line);
    }
    SelectObject(to, was);
    DeleteObject(up);
    DeleteDC(to);
}

/* On the 8-bit desktop: what DrawDibDraw of a 24-bit DIB does to the
 * system palette, the DC's palette and the windows' WM_PALETTECHANGED,
 * drawn into a bitmap of the screen's format and into a window. */
static void draw_dib_palette(void)
{
    static DWORD pixels[16 * 16];
    DWORD header[10] = {40, 16, 16, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    PALETTEENTRY before[256], after[256];
    HWND w = probe_window();
    HDC screen = GetDC(0), to, wdc = GetDC(w);
    HBITMAP ddb = CreateCompatibleBitmap(screen, 100, 100);
    HGDIOBJ was;
    HANDLE hdd;
    int t, i, changed, k;
    for (i = 0; i < 256; i++)
        pixels[i] = (DWORD)i * 0x00030507 & 0xFFFFFF;
    to = CreateCompatibleDC(screen);
    was = SelectObject(to, ddb);
    for (t = 0; t < 2; t++) {
        HDC on = t ? wdc : to;
        pump();
        palette_changed = 0;
        GetSystemPaletteEntries(screen, 0, 256, before);
        hdd = draw_dib_open();
        k = draw_dib_draw(hdd, on, 0, 0, 64, 64, (BITMAPINFOHEADER *)header, pixels, 0, 0, 16, 16,
                          0);
        draw_dib_close(hdd);
        pump();
        GetSystemPaletteEntries(screen, 0, 256, after);
        for (i = 0, changed = 0; i < 256; i++)
            changed += before[i].peRed != after[i].peRed || before[i].peGreen != after[i].peGreen ||
                       before[i].peBlue != after[i].peBlue;
        put("DrawDibDraw of a 24-bit DIB into %s on 8 bits: %d, system entries changed %d, "
            "messages %d, the DC's palette the default %d",
            t ? "a window" : "a bitmap", k, changed, palette_changed,
            GetCurrentObject(on, OBJ_PAL) == GetStockObject(DEFAULT_PALETTE));
    }
    SelectObject(to, was);
    DeleteObject(ddb);
    DeleteDC(to);
    ReleaseDC(w, wdc);
    ReleaseDC(0, screen);
}

/* SetDIBitsToDevice of bands whose rows all lie off the destination,
 * and DeleteMetaFile of other stock objects. */
static void band_more(void)
{
    static const DWORD cases[][4] = {{6, 2, 0, 4}, {4, 4, 0, 4}, {7, 1, 0, 2}, {0, 2, 4, 4},
                                     {0, 1, 2, 6}, {5, 3, 0, 5}, {5, 2, 0, 4}, {6, 1, 0, 4},
                                     {4, 2, 0, 2}, {7, 1, 0, 6}, {5, 1, 0, 3}, {0, 1, 4, 4},
                                     {1, 1, 4, 4}, {0, 3, 5, 3}, {2, 1, 5, 2}, {0, 2, 6, 2},
                                     {1, 2, 5, 3}, {0, 1, 7, 1}};
    char what[120];
    HRGN r;
    int i, t, k;
    for (t = 0; t < 2; t++)
        for (i = 0; i < (int)(sizeof cases / sizeof *cases); i++) {
            wsprintfA(what, "API SetDIBitsToDevice %s, ys %lu cy %lu start %lu lines %lu",
                      t ? "top-down" : "bottom-up", cases[i][0], cases[i][1], cases[i][2],
                      cases[i][3]);
            set_band(what, t, cases[i][0], cases[i][1], cases[i][2], cases[i][3]);
        }
    for (i = 0; i <= 19; i++) {
        HGDIOBJ o = GetStockObject(i);
        if (!o)
            continue;
        SetLastError(0);
        k = DeleteMetaFile((HMETAFILE)o);
        put("DeleteMetaFile of stock object %d: %d err %lu, type %lu", i, k, GetLastError(),
            GetObjectType(o));
    }
    r = CreateRectRgn(0, 0, 10, 10);
    SetLastError(0);
    k = DeleteMetaFile((HMETAFILE)r);
    put("DeleteMetaFile of a region: %d err %lu", k, GetLastError());
    DeleteObject(r);
}

static void depth_tests(void)
{
    static const int depths[3] = {8, 24, 32};
    int i;
    if (draw_dib_draw) {
        target_from = 2;
        target_ways = 3;
        sweep_targets();
        target_from = 0;
    }
    for (i = 0; i < 3; i++) {
        if (!set_depth(depths[i]))
            continue;
        /* The palettes at 8 bits run with the printer's cases
         * (-DPRINTER_ONLY): here, after the sweeps, Windows 98 SE's guest
         * stopped answering in them. */
        if (depths[i] == 8)
            draw_dib_palette();
        if (depths[i] != 8)
            icon_tests();
        bitmap_values();
        stretch_first();
        first_more();
        merge_deep();
        {
            HDC screen = GetDC(0);
            int bits = GetDeviceCaps(screen, BITSPIXEL);
            ReleaseDC(0, screen);
            /* Bitmaps of the screen's format keep the probe's codes only
             * at 24 and 32 bits a pixel. */
            pick_more(bits >= 24 ? 2 : 1);
            merge_more(bits);
            mirror_sweep(bits);
            rop_more(bits);
            cross_more(bits);
            if (bits == 24 || bits == 32) {
                mono_mirror_sweep();
                mono_more();
                kept_more();
            }
        }
        stretch_calls();
        stretch_more();
        draw_dib_top_down();
        sweep_targets();
    }
    target_ways = 2;
    if (set_depth(16)) {
        merge_more(16);
        mirror_sweep(16);
        rop_more(16);
        cross_more(16);
    }
}

static void third_tests(void)
{
    repeats();
    widen_tests();
    icon_tests();
    stretch_calls();
    sixteen_bit_tests();
    band_tests();
    draw_dib_tests();
    /* Not the printer: after the other cases Windows 98 SE ended in a
     * fatal exception 0E while adding it, so it runs alone (built with
     * -DPRINTER_ONLY, results-printer-win98se-86box.txt). */
}

void start(void)
{
    BITMAPINFO bi;
    file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX", GetVersion());
#ifdef DEPTH_ONLY
    /* Two DCs made as the probe's own before it, the process's first and
     * second: whether the first is drawn into as if it had stretched. */
    early_dc("the process's first DC", 0);
    early_dc("the process's second DC", 0);
    early_dc("a DC made as the probe's", 1);
    early_dc("a DC made as the probe's", 2);
    early_dc("a DC made as the probe's", 3);
#endif
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = SIDE;
    bi.bmiHeader.biHeight = -SIDE;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    dc = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&bits, 0, 0);
    SelectObject(dc, bitmap);
#ifdef PRINTER_ONLY
    printer_tests();
    printer_first(printer_name);
    printer_self_pages(printer_name);
    colour_printer();
    printer_first("Colour probe printer");
    printer_self_pages("Colour probe printer");
    printer_cross(printer_name, "Colour probe printer");
    printer_cross("Colour probe printer", printer_name);
    printer_rops(printer_name);
    pick_matrix();
    pick_more(1);
    if (set_depth(8)) {
        palette_tests();
        printer_first(printer_name);
        printer_rops(printer_name);
        pick_matrix();
    }
    if (set_depth(24)) {
        printer_first(printer_name);
        printer_rops(printer_name);
        pick_matrix();
        pick_more(2);
    }
    set_depth(32);
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef DEPTH_ONLY
    /* First of all, as `band_more` is the first to draw into `dc`. */
    own_dc_first();
    load_draw_dib();
    repeats();
    band_more();
    stretch_first();
    first_more();
    own_dc_first();
    stretch_more();
    draw_dib_top_down();
    draw_dib_top_down_colours();
    bitmap_values();
    depth_tests();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_ONLY
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    kept_rules5();
    kept_rules4();
    kept_rules3();
    kept_rules2();
    kept_more();
    kept_rules();
    kept_gaps();
    kept_wide();
    if (set_depth(8))
        kept_wide();
    if (set_depth(24))
        kept_wide();
    if (set_depth(32))
        kept_wide();
    set_depth(16);
    kept_rules5_again();
    printer_tests();
    kept_printer();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW15
    rows_nones();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW14
    rows_one(0, 0, "mono to mono");
    rows_one(1, 1, "screen-format to screen-format");
    rows_one(0, 1, "mono to screen-format");
    rows_one(5, 5, "8-bit section to 8-bit section");
    rows_one(5, 0, "8-bit section to mono");
    rows_one(1, 5, "screen-format to 8-bit section");
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW13
    rows_why(0, 0, "mono to mono");
    rows_why(1, 1, "screen-format to screen-format");
    rows_why(5, 5, "8-bit section to 8-bit section");
    rows_why(3, 2, "24-bit section to 1-bit section");
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW12
    blit_rowss();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW11
    blit_answers2();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW10
    blit_answers(16);
    if (set_depth(8))
        blit_answers(8);
    if (set_depth(24))
        blit_answers(24);
    if (set_depth(32))
        blit_answers(32);
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW9
    grow_ats(16);
    if (set_depth(8))
        grow_ats(8);
    if (set_depth(24))
        grow_ats(24);
    if (set_depth(32))
        grow_ats(32);
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW8
    grow_ones(16);
    if (set_depth(8))
        grow_ones(8);
    if (set_depth(24))
        grow_ones(24);
    if (set_depth(32))
        grow_ones(32);
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW7
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    {
        static const int sks[3] = {0, 1, 3};
        static const char *sn[3] = {"a monochrome bitmap", "a bitmap of the screen's format",
                                    "a 24-bit section"};
        int k, h, d;
        for (k = 0; k < 3; k++) {
            for (h = 0; h < 2; h++)
                for (d = 0; d < 2; d++)
                    first_how(sks[k], sn[k], h, d);
            for (h = 2; h < 7; h++)
                if (h != 4 || k == 0)
                    first_how(sks[k], sn[k], h, 1);
        }
    }
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW6
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    {
        static const int sks[3] = {0, 1, 3};
        static const char *sn[3] = {"a monochrome bitmap", "a bitmap of the screen's format",
                                    "a 24-bit section"};
        int k, g, th;
        for (k = 0; k < 3; k++)
            for (g = 0; g < 2; g++)
                for (th = 0; th < 6; th++)
                    first_then(sks[k], sn[k], g, th);
    }
    {
        static const int sizes[6][2] = {{4, 5}, {5, 6}, {7, 8}, {2, 3}, {3, 4}, {8, 9}};
        static const int pairs[4][2] = {{0, 0}, {1, 0}, {0, 1}, {1, 1}};
        int p, z, d;
        for (p = 0; p < 4; p++)
            for (z = 0; z < 6; z++)
                for (d = 0; d < 2; d++)
                    kind_pick(pairs[p][0], pairs[p][1], sizes[z][0], sizes[z][1], d,
                              COLORONCOLOR, "COLORONCOLOR");
    }
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW5
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    put("rule25 at the start");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    own_dc_first();
    put("rule25 after own_dc_first");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    load_draw_dib();
    put("rule25 after loading MSVFW32");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    repeats();
    put("rule25 after repeats");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    band_more();
    put("rule25 after band_more");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    stretch_first();
    put("rule25 after stretch_first");
    first_why(0, 0, 0);
    first_why(0, 0, 1);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW3
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    {
        int after, draw, grow;
        for (after = 0; after < 2; after++)
            for (draw = 0; draw < 4; draw++)
                for (grow = 0; grow < 2; grow++)
                    first_why(after, draw, grow);
    }
    kind_picks();
    kept_rules7();
    edge_shapes("after kept_rules7");
    turn_round_depth(16);
    if (set_depth(8))
        turn_round_depth(8);
    if (set_depth(24))
        turn_round_depth(24);
    if (set_depth(32))
        turn_round_depth(32);
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef KEPT_NEW
    {
        HDC screen = GetDC(0);
        put("desktop %d bits", GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    edge_shapes("first in the process");
    kept_rules6();
    edge_shapes("after kept_rules6");
    if (set_depth(8))
        kept_rules6_depth(8);
    if (set_depth(24))
        kept_rules6_depth(24);
    if (set_depth(32))
        kept_rules6_depth(32);
    set_depth(16);
    printer_tests();
    printer_more_first();
    if (set_depth(8)) {
        put("kept_printer at 8 bits");
        kept_printer();
    }
    set_depth(16);
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
#ifdef THIRD_ONLY
    third_tests();
    depth_tests();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
#endif
    header_tests();
    set_tests();
    file_tests();
    mapping_tests();
    state_tests();
    path_tests();
    shape_tests();
    bitmap_tests();
    text_tests();
    odd_tests();
    game_tests();
    path_and_dx_tests();
    review_tests();
    stretch_tests();
    evidence_tests();
    third_tests();
    /* Recorded metafiles only with /recorded: rust-dos doesn't record
     * them yet (#4197), and after the other cases Windows 98 SE's guest
     * hung in them twice, after "recorded geometric pen" whatever came
     * next. */
    if (has(GetCommandLineA(), "/recorded"))
        recorded_tests();
    /* Last: after the sweeps Windows 98 SE stopped in the recorded
     * metafiles' cases, twice at the same one. */
    sweep_tests();
    /* The desktop's other depths run alone (built with -DDEPTH_ONLY,
     * results-depth-win98se-86box.txt): after the other cases Windows
     * 98 SE's guest stopped answering in them. */
    put("done");
    CloseHandle(file);
    ExitProcess(0);
}
