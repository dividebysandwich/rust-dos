/* GetRasterizerCaps, GetFontData and what goes with them. The same source builds as a Windows
   3.x and as a Win32 program. README.md says how. */
#include <windows.h>
#include <stdarg.h>
#include <string.h>
#ifndef __WATCOMC__
#define __huge
#endif
#ifdef __WATCOMC__
#define BITS "16"
#else
#define BITS "32"
#endif
#define LOG "C:\\PRB\\RAS.TXT"
#ifndef GDI_ERROR
#define GDI_ERROR 0xFFFFFFFFL
#endif

static HFILE out;
static char line[600];
static unsigned char __huge *buf;

static void say(const char *f, ...)
{
    va_list a;
    va_start(a, f);
    wvsprintf(line, f, (LPVOID)a);
    va_end(a);
    lstrcat(line, "\r\n");
    /* Each line is on the disk before the next call, which may fault. */
    out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lclose(out);
}

/* TRY(call): the call, or a line for the one that faults (Win32 only). */
#ifdef __WATCOMC__
#define TRY(call) call
#else
static void *back[5];
static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    say("    exception %08lX", e->ExceptionRecord->ExceptionCode);
    __builtin_longjmp(back, 1);
}
#define TRY(call) if (!__builtin_setjmp(back)) { call; }
#endif

static void hex(char *t, unsigned char *b, int n)
{
    int i;
    for (i = 0; i < n; i++)
        wsprintf(t + 3 * i, "%02X ", b[i]);
}

#ifdef __WATCOMC__
#define CLEAR
#define ERR 0L
#else
#define CLEAR SetLastError(4242)
#define ERR (long)GetLastError()
#endif

static void caps(UINT size)
{
    unsigned char b[24];
    char t[80];
    BOOL r;
    long e;
    memset(b, 0xCC, sizeof b);
    CLEAR;
    r = GetRasterizerCaps((RASTERIZER_STATUS FAR *)b, size);
    e = ERR;
    hex(t, b, 12);
    say("  size %u: %d error %ld bytes %s", size, r, e, (LPSTR)t);
}

static DWORD tag(const char *s)
{
    return (DWORD)(BYTE)s[0] | (DWORD)(BYTE)s[1] << 8 | (DWORD)(BYTE)s[2] << 16
        | (DWORD)(BYTE)s[3] << 24;
}

static void data(HDC dc, const char *what, DWORD t, DWORD off, int b, DWORD n)
{
    unsigned char s[16];
    char h[60];
    DWORD r;
    long e;
    int i;
    for (i = 0; i < 16; i++) buf[i] = 0xCC;
    CLEAR;
    r = GetFontData(dc, t, off, b ? (void FAR *)buf : NULL, n);
    e = ERR;
    for (i = 0; i < 16; i++) s[i] = buf[i];
    hex(h, s, 8);
    say("    %s offset %lu %s size %ld: %ld error %ld bytes %s", (LPSTR)what, off,
        (LPSTR)(b ? "buffer" : "null"), n, r, e, (LPSTR)h);
}

/* GetOutlineTextMetrics: the size, and each byte of the structure. */
static void outline(HDC dc)
{
    static unsigned char o[1024];
    char h[60];
    UINT need, n, i;
    CLEAR;
    need = GetOutlineTextMetrics(dc, 0, NULL);
    say("    outline metrics: null buffer %u error %ld", need, ERR);
    memset(o, 0xCC, sizeof o);
    CLEAR;
    n = GetOutlineTextMetrics(dc, sizeof o, (void FAR *)o);
    say("    all: %u error %ld", n, ERR);
    if (!n)
        return;
    for (i = 0; i < need && i < sizeof o; i += 16) {
        hex(h, o + i, 16);
        say("      %03X %s", i, (LPSTR)h);
    }
    memset(o, 0xCC, sizeof o);
    CLEAR;
    n = GetOutlineTextMetrics(dc, need - 1, (void FAR *)o);
    hex(h, o, 8);
    say("    a byte short: %u error %ld bytes %s", n, ERR, (LPSTR)h);
    memset(o, 0xCC, sizeof o);
    CLEAR;
    n = GetOutlineTextMetrics(dc, 20, (void FAR *)o);
    hex(h, o + 14, 8);
    say("    20 bytes: %u error %ld bytes from 14 %s", n, ERR, (LPSTR)h);
}

/* GetCharABCWidths, GetGlyphOutline and GetKerningPairs. */
static void glyphs(HDC dc)
{
    static ABC abc[8];
    static KERNINGPAIR k[4];
    static unsigned char bits[256];
    static const struct {
        const char *what;
        UINT format, ch;
        int size;
    } gets[] = {{"metrics", GGO_METRICS, 'A', 0}, {"bitmap", GGO_BITMAP, 'A', 0},
                {"bitmap", GGO_BITMAP, 'A', 256}, {"bitmap", GGO_BITMAP, 'A', 8},
                {"bitmap", GGO_BITMAP, ' ', 0}, {"native", GGO_NATIVE, 'A', 0}};
    char h[60];
    GLYPHMETRICS g;
    MAT2 one;
    BOOL ok;
    DWORD n;
    long e;
    int i, c;
    memset(abc, 0xCC, sizeof abc);
    CLEAR;
    ok = GetCharABCWidths(dc, 'A', 'C', abc);
    say("    ABC widths of A to C: %d error %ld", ok, ERR);
    for (i = 0; ok && i < 3; i++)
        say("      %d %d %d", abc[i].abcA, abc[i].abcB, abc[i].abcC);
    ok = GetCharABCWidths(dc, 'C', 'A', abc);
    say("    of C to A: %d", ok);
    memset(&one, 0, sizeof one);
    one.eM11.value = one.eM22.value = 1;
    for (i = 0; i < 6; i++) {
        memset(&g, 0xCC, sizeof g);
        memset(bits, 0xCC, sizeof bits);
        CLEAR;
        n = GetGlyphOutline(dc, gets[i].ch, gets[i].format, &g, gets[i].size,
                            gets[i].size ? (void FAR *)bits : NULL, &one);
        e = ERR;
        hex(h, bits, 12);
        say("    glyph %s of %02X size %d: %ld error %ld", (LPSTR)gets[i].what, gets[i].ch,
            gets[i].size, n, e);
        say("      box %u %u origin %d %d cell %d %d bytes %s", (UINT)g.gmBlackBoxX,
            (UINT)g.gmBlackBoxY, (int)g.gmptGlyphOrigin.x, (int)g.gmptGlyphOrigin.y, g.gmCellIncX,
            g.gmCellIncY, (LPSTR)h);
    }
    CLEAR;
    c = (int)GetKerningPairs(dc, 0, NULL);
    say("    kerning pairs: %d error %ld", c, ERR);
    memset(k, 0xCC, sizeof k);
    CLEAR;
    c = (int)GetKerningPairs(dc, 3, k);
    say("    3 of them: %d error %ld", c, ERR);
    for (i = 0; i < 4; i++)
        say("      %02X %02X %d", k[i].wFirst, k[i].wSecond, k[i].iKernAmount);
}

#ifdef __WATCOMC__
#define MORE (LPSTR)1
#else
#define MORE 1
#endif
static int calls;

/* Every enumeration's callback: the LOGFONT, the metrics and the type. */
#ifdef __WATCOMC__
int CALLBACK __export each(const LOGFONT FAR *l, const TEXTMETRIC FAR *m, int type, LPARAM p)
#else
int CALLBACK each(const LOGFONT *l, const TEXTMETRIC *m, DWORD type, LPARAM p)
#endif
{
    char h[60];
    const NEWTEXTMETRIC FAR *n = (const NEWTEXTMETRIC FAR *)m;
    calls++;
    hex(h, (unsigned char *)&l->lfItalic, 8);
    say("    type %d %s h %d w %d weight %d italic.. %s", (int)type, (LPSTR)l->lfFaceName,
        l->lfHeight, l->lfWidth, l->lfWeight, (LPSTR)h);
    if (p) {
        say("      full \"%s\" style \"%s\"", (LPSTR)l + sizeof(LOGFONT),
            (LPSTR)l + sizeof(LOGFONT) + 64);
        say("      tm h %d asc %d desc %d int %d ext %d ave %d max %d weight %d over %d",
            m->tmHeight, m->tmAscent, m->tmDescent, m->tmInternalLeading, m->tmExternalLeading,
            m->tmAveCharWidth, m->tmMaxCharWidth, m->tmWeight, m->tmOverhang);
        say("      aspect %d %d chars %02X %02X %02X %02X family %02X charset %d flags %08lX em %u cell %u ave %u",
            m->tmDigitizedAspectX, m->tmDigitizedAspectY, (BYTE)m->tmFirstChar,
            (BYTE)m->tmLastChar, (BYTE)m->tmDefaultChar, (BYTE)m->tmBreakChar,
            m->tmPitchAndFamily, m->tmCharSet, (long)n->ntmFlags, n->ntmSizeEM, n->ntmCellHeight,
            n->ntmAvgWidth);
    }
    return 1;
}

static void lists(void)
{
    HDC dc = GetDC(NULL);
    static const char *names[] = {"Arial", "Times New Roman", "Courier New", "Symbol", "System"};
    int i, r;
    say("EnumFonts, no name");
    r = EnumFonts(dc, NULL, (FONTENUMPROC)each, 0);
    say("  %d", r);
    say("EnumFontFamilies, no name");
    r = EnumFontFamilies(dc, NULL, (FONTENUMPROC)each, 0);
    say("  %d", r);
    for (i = 0; i < 5; i++) {
        say("EnumFonts %s", (LPSTR)names[i]);
        r = EnumFonts(dc, names[i], (FONTENUMPROC)each, 0);
        say("  %d", r);
        say("EnumFontFamilies %s", (LPSTR)names[i]);
        r = EnumFontFamilies(dc, names[i], (FONTENUMPROC)each, MORE);
        say("  %d", r);
    }
#ifndef __WATCOMC__
    for (i = 0; i < 2; i++) {
        LOGFONT l;
        memset(&l, 0, sizeof l);
        l.lfCharSet = i ? DEFAULT_CHARSET : ANSI_CHARSET;
        lstrcpy(l.lfFaceName, "Arial");
        say("EnumFontFamiliesEx Arial charset %d", l.lfCharSet);
        r = EnumFontFamiliesEx(dc, &l, (FONTENUMPROC)each, 0, 0);
        say("  %d", r);
        l.lfFaceName[0] = 0;
        say("EnumFontFamiliesEx no name charset %d", l.lfCharSet);
        r = EnumFontFamiliesEx(dc, &l, (FONTENUMPROC)each, 0, 0);
        say("  %d", r);
    }
#endif
    ReleaseDC(NULL, dc);
}

static void font(const char *face, int charset, int weight, int italic)
{
    HDC dc = CreateCompatibleDC(NULL);
    HFONT f = CreateFont(-24, 0, 0, 0, weight, (BYTE)italic, 0, 0, (BYTE)charset, 0, 0, 0, 0,
        face);
    HGDIOBJ old = SelectObject(dc, f);
    TEXTMETRIC tm;
    char got[40];
    volatile DWORD whole;
    GetTextMetrics(dc, &tm);
    GetTextFace(dc, 40, got);
    say("  %s charset %d weight %d italic %d: face %s family %02X charset %d", (LPSTR)face,
        charset, weight, italic, (LPSTR)got, tm.tmPitchAndFamily, tm.tmCharSet);
    whole = GDI_ERROR;
    TRY(whole = GetFontData(dc, 0, 0, NULL, 0));
    say("    whole file: %ld", whole);
    TRY(data(dc, "file", 0, 0, 1, 12));
    TRY(data(dc, "file", 0, 0, 1, 0));
    TRY(data(dc, "file", 0, 0, 0, 12));
    TRY(data(dc, "file", 0, 0, 0, 0xFFFFFFFFUL));
    TRY(data(dc, "file", 0, 4, 0, 0));
    TRY(data(dc, "file", 0, 4, 1, 8));
    if (whole != GDI_ERROR && whole > 4) {
        TRY(data(dc, "file", 0, whole - 4, 1, 4));
        TRY(data(dc, "file", 0, whole - 4, 1, 8));
        TRY(data(dc, "file", 0, whole, 1, 4));
        TRY(data(dc, "file", 0, whole, 0, 0));
        TRY(data(dc, "file", 0, whole + 4, 1, 4));
        TRY(data(dc, "file", 0, whole + 4, 0, 0));
    }
    TRY(data(dc, "head", tag("head"), 0, 0, 0));
    TRY(data(dc, "head", tag("head"), 0, 1, 54));
    TRY(data(dc, "head", tag("head"), 12, 1, 4));
    TRY(data(dc, "head", tag("head"), 12, 0, 0));
    TRY(data(dc, "head", tag("head"), 50, 1, 16));
    TRY(data(dc, "head", tag("head"), 60, 1, 4));
    TRY(data(dc, "OS/2", tag("OS/2"), 0, 0, 0));
    TRY(data(dc, "name", tag("name"), 0, 0, 0));
    TRY(data(dc, "kern", tag("kern"), 0, 0, 0));
    TRY(data(dc, "none", tag("zzzz"), 0, 0, 0));
    TRY(data(dc, "none", tag("zzzz"), 0, 1, 4));
    TRY(data(dc, "ttcf", tag("ttcf"), 0, 0, 0));
    TRY(data(dc, "ttcf", tag("ttcf"), 0, 1, 12));
    TRY(outline(dc));
    TRY(glyphs(dc));
    SelectObject(dc, old);
    DeleteObject(f);
    DeleteDC(dc);
}

int PASCAL WinMain(HINSTANCE me, HINSTANCE prev, LPSTR cmd, int show)
{
#ifdef __WATCOMC__
#else
    _lclose(_lcreat(LOG, 0));
    SetUnhandledExceptionFilter(fault);
#endif
    buf = (unsigned char __huge *)GlobalLock(GlobalAlloc(GMEM_MOVEABLE, 4096));
    say(BITS "-bit, GetVersion %08lX, code page %u", GetVersion(), GetKBCodePage());
#ifndef __WATCOMC__
    say("ANSI code page %u, system language %04X, user language %04X", GetACP(),
        GetSystemDefaultLangID(), GetUserDefaultLangID());
#endif
    say("GetRasterizerCaps");
    TRY(caps(0));
    TRY(caps(1));
    TRY(caps(2));
    TRY(caps(4));
    TRY(caps(5));
    TRY(caps(6));
    TRY(caps(8));
    TRY(caps(24));
    TRY(lists());
    CLEAR;
    say("GetFontData");
    TRY(font("Arial", 0, 400, 0));
    TRY(font("Arial", 0, 700, 1));
    TRY(font("Courier New", 0, 400, 0));
    TRY(font("Times New Roman", 0, 400, 0));
    TRY(font("Times New Roman", 0, 400, 1));
    TRY(font("Symbol", 2, 400, 0));
    TRY(font("MS Sans Serif", 0, 400, 0));
    TRY(font("System", 0, 400, 0));
    TRY(font("MS Gothic", 128, 400, 0));
    TRY(font("MS UI Gothic", 128, 400, 0));
    TRY(font("\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e", 128, 400, 0));
#ifndef __WATCOMC__
    {
        HDC dc = GetDC(NULL);
        TRY(data((HDC)0x1234, "no DC", 0, 0, 0, 0));
        TRY(data(dc, "stock font", 0, 0, 0, 0));
        ReleaseDC(NULL, dc);
    }
#endif
#ifdef __WATCOMC__
    say("done");
#else
    /* The 16-bit program writes the rest of the log. */
    WinExec("C:\\PRB\\RAS16.EXE", SW_SHOW);
#endif
    return 0;
}
