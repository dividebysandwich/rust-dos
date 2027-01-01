/* Glyph indices in GDI32: what GetCharacterPlacementA gives for a text,
   what GetGlyphOutlineA makes of such an index (GGO_GLYPH_INDEX), and what
   ExtTextOutA draws for them (ETO_GLYPH_INDEX). Writes C:\PRB\GLYPHS.TXT. */
#include <stdarg.h>
#include <stdio.h>
#include <windows.h>

#ifndef GGO_GLYPH_INDEX
#define GGO_GLYPH_INDEX 0x80
#endif

static HANDLE out;
static HDC dc;
static DWORD *pixels;
#define W 400
#define H 60

static void say(const char *f, ...) {
    char b[2048];
    DWORD n;
    va_list a;
    va_start(a, f);
    n = vsprintf(b, f, a);
    va_end(a);
    b[n++] = '\r';
    b[n++] = '\n';
    WriteFile(out, b, n, &n, NULL);
    FlushFileBuffers(out);
}

static DWORD hash(const BYTE *p, int n) {
    DWORD h = 2166136261u;
    while (n-- > 0) h = (h ^ *p++) * 16777619u;
    return h;
}

static void placement(const char *title, const char *text, int count, int max, DWORD flags) {
    GCP_RESULTSA r;
    UINT order[16];
    int dx[16], caret[16], i, n;
    char classes[16], shown[16], line[400];
    WORD glyphs[16];
    DWORD got;
    memset(&r, 0, sizeof r);
    memset(order, 0xEE, sizeof order);
    memset(dx, 0xEE, sizeof dx);
    memset(caret, 0xEE, sizeof caret);
    memset(classes, 0, sizeof classes);
    memset(shown, 0, sizeof shown);
    memset(glyphs, 0, sizeof glyphs);
    r.lStructSize = sizeof r;
    r.lpOutString = shown;
    r.lpOrder = order;
    r.lpDx = dx;
    r.lpCaretPos = caret;
    r.lpClass = classes;
    r.lpGlyphs = (void *)glyphs;
    r.nGlyphs = 16;
    SetLastError(0xBEEF);
    got = GetCharacterPlacementA(dc, text, count, max, &r, flags);
    say("  placement %s, max %d, flags %lX = %lX error %lu, glyphs %u fit %d", title, max, flags, got, GetLastError(),
        r.nGlyphs, r.nMaxFit);
    if (!got) return;
#define ROW(name, f, v)                                            \
    for (n = 0, i = 0; i < count; i++) n += sprintf(line + n, f, v); \
    say("    " name "%s", line)
    ROW("glyph", " %04X", glyphs[i]);
    ROW("dx   ", " %d", dx[i]);
    ROW("caret", " %d", caret[i]);
    ROW("order", " %d", order[i]);
    ROW("class", " %d", classes[i]);
    ROW("text ", " %02X", (BYTE)shown[i]);
}

static void outline(UINT ch, UINT format) {
    /* Windows 98 refuses one in read-only memory (error 87). */
    static MAT2 one = {{0, 1}, {0, 0}, {0, 0}, {0, 1}};
    static BYTE b[8192];
    GLYPHMETRICS m;
    DWORD need, got = 0;
    memset(&m, 0xEE, sizeof m);
    SetLastError(0xBEEF);
    need = GetGlyphOutlineA(dc, ch, format, &m, 0, NULL, &one);
    if (need == GDI_ERROR) {
        say("  outline %04X format %02X = error %lu", ch, format, GetLastError());
        return;
    }
    if (need && need <= sizeof b) got = GetGlyphOutlineA(dc, ch, format, &m, need, b, &one);
    say("  outline %04X format %02X = %lu, box %ux%u at %ld,%ld, cell %d,%d, bits %08lX", ch, format, need, m.gmBlackBoxX,
        m.gmBlackBoxY, m.gmptGlyphOrigin.x, m.gmptGlyphOrigin.y, m.gmCellIncX, m.gmCellIncY,
        got && got != GDI_ERROR ? hash(b, got) : 0);
}

static void draw(const char *title, UINT options, const void *text, int count) {
    BOOL ok;
    int i, lit = 0;
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    ok = ExtTextOutA(dc, 4, 4, options, NULL, text, count, NULL);
    GdiFlush();
    for (i = 0; i < W * H; i++) lit += (pixels[i] & 0xFFFFFF) == 0;
    say("  ExtTextOutA %s, options %X = %d, %d pixels, %08lX", title, options, ok, lit, hash((BYTE *)pixels, W * H * 4));
}

static void font(const char *name, int height, int weight, int italic, int charset) {
    static const char text[] = "Bob AVA To \xE9\x80\x81";
    static const UINT formats[] = {GGO_METRICS, GGO_BITMAP, GGO_GRAY2_BITMAP, GGO_GRAY4_BITMAP, GGO_GRAY8_BITMAP};
    static const UINT odd[] = {0, 1, 2, 3, 4, 100, 200, 400, 600, 5000, 0xFFFF, 0x10024};
    static int edges;
    GCP_RESULTSA r;
    WORD glyphs[16];
    char face[64];
    UINT i;
    DWORD got;
    HFONT f = CreateFontA(height, 0, 0, 0, weight, italic, 0, 0, charset, OUT_TT_PRECIS, 0, 0, 0, name), old;
    old = SelectObject(dc, f);
    GetTextFaceA(dc, sizeof face, face);
    say("%s %d, weight %d, italic %d, charset %d: %s, language info %lX", name, height, weight, italic, charset, face,
        GetFontLanguageInfo(dc));
    placement("text", text, 14, 0, 0);
    placement("text", text, 14, 0, GCP_USEKERNING);
    placement("text", text, 14, 40, GCP_MAXEXTENT);
    placement("nothing", text, 0, 0, 0);
    memset(&r, 0, sizeof r);
    memset(glyphs, 0, sizeof glyphs);
    r.lStructSize = sizeof r;
    r.lpGlyphs = (void *)glyphs;
    r.nGlyphs = 5;
    got = GetCharacterPlacementA(dc, text, 14, 0, &r, 0);
    say("  placement, room for 5 = %lX, glyphs %u fit %d: %04X %04X %04X", got, r.nGlyphs, r.nMaxFit, glyphs[3], glyphs[4], glyphs[5]);
    if (!edges) {
        /* For one font only: Windows 98 can stop a program that leaves out
           arrays. */
        edges = 1;
        for (i = 0; i < 3; i++) {
            /* 23 is the width of the first three in Arial 16. */
            r.nGlyphs = 16;
            got = GetCharacterPlacementA(dc, text, 14, 22 + i, &r, GCP_MAXEXTENT);
            say("  placement, max %d = %lX, glyphs %u fit %d", 22 + i, got, r.nGlyphs, r.nMaxFit);
        }
        memset(&r, 0, sizeof r);
        r.lStructSize = sizeof r;
        got = GetCharacterPlacementA(dc, text, 14, 0, &r, 0);
        say("  placement, no arrays, room for 0 = %lX, glyphs %u fit %d", got, r.nGlyphs, r.nMaxFit);
        r.nGlyphs = 5;
        got = GetCharacterPlacementA(dc, text, 14, 0, &r, 0);
        say("  placement, no arrays, room for 5 = %lX, glyphs %u fit %d", got, r.nGlyphs, r.nMaxFit);
    }
    memset(&r, 0, sizeof r);
    r.lStructSize = sizeof r;
    r.lpGlyphs = (void *)glyphs;
    memset(glyphs, 0, sizeof glyphs);
    r.nGlyphs = 16;
    GetCharacterPlacementA(dc, text, 14, 0, &r, 0);
    for (i = 0; i < 5; i++) {
        outline('B', formats[i]);
        outline(glyphs[0], formats[i] | GGO_GLYPH_INDEX);
    }
    outline(glyphs[3], GGO_GRAY8_BITMAP | GGO_GLYPH_INDEX);
    outline(0xE9, GGO_GRAY8_BITMAP);
    outline(glyphs[11], GGO_GRAY8_BITMAP | GGO_GLYPH_INDEX);
    outline('B', GGO_NATIVE);
    outline(glyphs[0], GGO_NATIVE | GGO_GLYPH_INDEX);
    for (i = 0; i < sizeof odd / sizeof *odd; i++) outline(odd[i], GGO_BITMAP | GGO_GLYPH_INDEX);
    draw("the text", 0, text, 14);
    draw("its glyphs", ETO_GLYPH_INDEX, glyphs, 14);
    draw("the first as a character", 0, "B", 1);
    draw("the first as a glyph", ETO_GLYPH_INDEX, glyphs, 1);
    for (i = 0; i < sizeof odd / sizeof *odd - 1; i++) {
        WORD g = odd[i];
        sprintf(face, "glyph %04X", g);
        draw(face, ETO_GLYPH_INDEX, &g, 1);
    }
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    got = ExtTextOutW(dc, 4, 4, ETO_GLYPH_INDEX, NULL, glyphs, 14, NULL);
    GdiFlush();
    say("  ExtTextOutW its glyphs = %lu, %08lX", got, hash((BYTE *)pixels, W * H * 4));
    SelectObject(dc, old);
    DeleteObject(f);
}

/* ExtTextOut's other arguments with indices, in Arial 16. */
static void more_text(void) {
    static const char text[] = "Bob AVA To";
    static const int wide[10] = {20, 5, 30, 12, 12, 12, 12, 12, 12, 12};
    RECT r = {2, 2, 30, 30};
    GCP_RESULTSA g;
    WORD glyphs[16];
    BOOL ok;
    memset(&g, 0, sizeof g);
    memset(glyphs, 0, sizeof glyphs);
    g.lStructSize = sizeof g;
    g.lpGlyphs = (void *)glyphs;
    g.nGlyphs = 16;
    GetCharacterPlacementA(dc, text, 10, 0, &g, 0);
#define SHOW(title, call)                \
    PatBlt(dc, 0, 0, W, H, WHITENESS);   \
    SetLastError(0xBEEF);                \
    ok = call;                           \
    GdiFlush();                          \
    say("  %s = %d, %08lX", title, ok, hash((BYTE *)pixels, W * H * 4))
    SHOW("the text with widths", ExtTextOutA(dc, 4, 4, 0, NULL, text, 10, wide));
    SHOW("its glyphs with widths", ExtTextOutA(dc, 4, 4, ETO_GLYPH_INDEX, NULL, (void *)glyphs, 10, wide));
    SetBkColor(dc, RGB(200, 100, 50));
    SHOW("the text, clipped and opaque", ExtTextOutA(dc, 4, 4, ETO_CLIPPED | ETO_OPAQUE, &r, text, 10, NULL));
    SHOW("its glyphs, clipped and opaque",
         ExtTextOutA(dc, 4, 4, ETO_GLYPH_INDEX | ETO_CLIPPED | ETO_OPAQUE, &r, (void *)glyphs, 10, NULL));
    glyphs[3] = 5000;
    SHOW("a glyph past the last among them, opaque",
         ExtTextOutA(dc, 4, 4, ETO_GLYPH_INDEX | ETO_OPAQUE, &r, (void *)glyphs, 10, NULL));
    SetBkColor(dc, RGB(255, 255, 255));
    SHOW("a glyph past the last among them", ExtTextOutA(dc, 4, 4, ETO_GLYPH_INDEX, NULL, (void *)glyphs, 10, NULL));
    SHOW("the same with ExtTextOutW", ExtTextOutW(dc, 4, 4, ETO_GLYPH_INDEX, NULL, glyphs, 10, NULL));
}

/* GetCharacterPlacementA's other arguments, in Arial 16. */
static void more_placement(void) {
    static const char text[] = "AVAVAVAV";
    GCP_RESULTSA r;
    int dx[16], n, i;
    char classes[16], shown[16];
    WORD glyphs[16];
    DWORD got;
    for (n = 0; n < 9; n++) {
        static const int maxima[9] = {0, 1, 10, 11, 20, 21, 30, 31, 32};
        memset(&r, 0, sizeof r);
        memset(dx, 0, sizeof dx);
        r.lStructSize = sizeof r;
        r.lpDx = dx;
        r.lpGlyphs = (void *)glyphs;
        r.nGlyphs = 8;
        got = GetCharacterPlacementA(dc, text, 8, maxima[n], &r, GCP_MAXEXTENT | GCP_USEKERNING);
        say("  kerned, max %d = %lX, glyphs %u fit %d: %d %d %d %d", maxima[n], got, r.nGlyphs, r.nMaxFit, dx[0], dx[1],
            dx[2], dx[3]);
    }
    memset(&r, 0, sizeof r);
    memset(dx, 0, sizeof dx);
    r.lStructSize = sizeof r;
    r.lpDx = dx;
    r.lpGlyphs = (void *)glyphs;
    r.nGlyphs = 3;
    got = GetCharacterPlacementA(dc, text, 8, 0, &r, GCP_USEKERNING);
    say("  kerned, room for 3 = %lX, glyphs %u fit %d: %d %d %d", got, r.nGlyphs, r.nMaxFit, dx[0], dx[1], dx[2]);
    for (n = 0; n < 2; n++) {
        memset(&r, 0, sizeof r);
        memset(glyphs, 0xEE, sizeof glyphs);
        memset(classes, 0x77, sizeof classes);
        memset(shown, 0x77, sizeof shown);
        r.lStructSize = sizeof r;
        r.lpDx = dx;
        r.lpOutString = shown;
        r.lpClass = classes;
        r.lpGlyphs = (void *)glyphs;
        r.nGlyphs = 16;
        got = GetCharacterPlacementA(dc, text, 2, 0, &r, n ? GCP_CLASSIN : 0);
        say("  two characters over filled arrays, flags %X = %lX:", n ? GCP_CLASSIN : 0, got);
        for (i = 0; i < 4; i++) say("    glyph %04X class %02X text %02X", glyphs[i], (BYTE)classes[i], (BYTE)shown[i]);
    }
    /* Last: the next such call ended the program on Windows 98. */
    say("  without results = %lX", GetCharacterPlacementA(dc, text, 8, 0, NULL, 0));
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR c, int s) {
    BITMAPINFO b = {{sizeof(BITMAPINFOHEADER), W, -H, 1, 32, BI_RGB}};
    HBITMAP bm;
    out = CreateFileA("C:\\PRB\\GLYPHS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    dc = CreateCompatibleDC(NULL);
    bm = CreateDIBSection(dc, &b, DIB_RGB_COLORS, (void **)&pixels, NULL, 0);
    SelectObject(dc, bm);
    say("system: %lX", GetVersion());
    font("Arial", 16, 400, 0, DEFAULT_CHARSET);
    font("Arial", 24, 700, 0, DEFAULT_CHARSET);
    font("Arial", 16, 400, 1, DEFAULT_CHARSET);
    font("Arial", 16, 400, 0, RUSSIAN_CHARSET);
    font("Times New Roman", 24, 400, 0, DEFAULT_CHARSET);
    font("Courier New", 16, 400, 0, DEFAULT_CHARSET);
    font("Symbol", 16, 400, 0, SYMBOL_CHARSET);
    font("MS Sans Serif", 13, 400, 0, DEFAULT_CHARSET);
    font("System", 16, 700, 0, DEFAULT_CHARSET);
    {
        /* The matrix in read-only memory. */
        static const MAT2 fixed = {{0, 1}, {0, 0}, {0, 0}, {0, 1}};
        GLYPHMETRICS m;
        HFONT f = CreateFontA(16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, 0, 0, 0, "Arial");
        SelectObject(dc, f);
        SetLastError(0xBEEF);
        say("a read-only matrix: %lX", GetGlyphOutlineA(dc, 'B', GGO_BITMAP, &m, 0, NULL, &fixed));
        say("  error %lu", GetLastError());
        say("more in Arial 16");
        more_text();
        more_placement();
    }
    say("done");
    return 0;
}
