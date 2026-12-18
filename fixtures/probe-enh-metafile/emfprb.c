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
enum { TOP_DOWN, BOTTOM_UP, DDB, SCREEN };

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
static LONG wide_mm = 320;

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
    h->szlDevice.cx = 640;
    h->szlDevice.cy = 400;
    h->szlMillimeters.cx = wide_mm;
    h->szlMillimeters.cy = 200;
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
    put("DeleteMetaFile(enhanced): %lu err %lu type %lu", r, GetLastError(), GetObjectType(h));
    h = made();
    SetLastError(0);
    r = DeleteObject(h);
    put("DeleteObject(enhanced): %lu err %lu type %lu", r, GetLastError(), GetObjectType(h));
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
    put("DeleteEnhMetaFile(brush): %lu err %lu type %lu", r, GetLastError(), GetObjectType(h2));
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
        HPEN p = ExtCreatePen(PS_GEOMETRIC | PS_ENDCAP_FLAT, 5, &lb, 0, 0), old;
        clear();
        old = SelectObject(dc, p);
        MoveToEx(dc, 20, 40, 0);
        SetLastError(0);
        drawn("extended pen 5 of the API", LineTo(dc, 70, 40), GetLastError());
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
        clear();
        SetLastError(0);
        drawn("StretchDIBits of the API, height -60",
              StretchDIBits(dc, 10, 80, 40, -60, 0, 0, 4, 2, dib_bits,
                            (const BITMAPINFO *)head, 0, SRCCOPY),
              GetLastError());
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
    HBITMAP made_bitmap = 0, old = 0;
    BITMAPINFO bi;
    void *b;
    RECT rc;
    int ret;
    DWORD err;
    begin(0, 0, 100, 100);
    if (mapping) {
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
    }
    SetRect(&rc, 0, 0, side, side);
    clear();
    SetLastError(0);
    ret = PlayEnhMetaFile(target, h, &rc);
    err = GetLastError();
    put("%s: %d err %lu", what, ret, err);
    if (other) {
        SelectObject(other, old);
        DeleteObject(made_bitmap);
        DeleteDC(other);
    } else if (where == SCREEN) {
        ReleaseDC(0, target);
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

void start(void)
{
    BITMAPINFO bi;
    file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX", GetVersion());
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = SIDE;
    bi.bmiHeader.biHeight = -SIDE;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    dc = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&bits, 0, 0);
    SelectObject(dc, bitmap);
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
    /* rust-dos doesn't record enhanced metafiles yet (#4197). */
    if (GetProcAddress(GetModuleHandleA("GDI32.DLL"), "CreateEnhMetaFileA"))
        recorded_tests();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
}
