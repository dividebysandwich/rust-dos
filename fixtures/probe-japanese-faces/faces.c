/* Which font a LOGFONT gets where it names no face Windows has, and the
   metrics and widths of the Japanese Windows' TrueType faces. See
   README.md. Writes C:\PRB\FACES.TXT, whose last line is "done". The names
   in the log are the program's own bytes, code page 932 on a Japanese
   Windows. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

#define GOTHIC "\x82\x6C\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4E"
#define PGOTHIC "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E"
#define MINCHO "\x82\x6C\x82\x72 \x96\xBE\x92\xA9"
#define PMINCHO "\x82\x6C\x82\x72 \x82\x6F\x96\xBE\x92\xA9"
#define COUNT(a) ((int)(sizeof(a) / sizeof *(a)))

static const char *faces[] = {GOTHIC, PGOTHIC, "MS UI Gothic", MINCHO, PMINCHO};
static HANDLE out;
static HDC dc;

/* A line of the log, or a part of one. */
static void part(const char *fmt, ...)
{
    char b[1200];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    n = vsprintf(b, fmt, a);
    va_end(a);
    WriteFile(out, b, n, &n, NULL);
}

static HFONT make(const char *face, int h, int w, int weight, int italic, int charset, int precision,
    int pitch)
{
    return CreateFontA(h, w, 0, 0, weight, italic, 0, 0, charset, precision, 0, 0, pitch, face);
}

/* The face, height, ascent, internal leading, average width and character
   set of the font these ask for. */
static void got(const char *face, int h, int w, int weight, int charset, int precision, int pitch)
{
    HFONT f = make(face, h, w, weight, 0, charset, precision, pitch);
    HGDIOBJ old = SelectObject(dc, f);
    TEXTMETRICA t;
    char name[40] = "";
    GetTextMetricsA(dc, &t);
    GetTextFaceA(dc, sizeof name, name);
    part(" %s %ld/%ld/%ld/%ld/%d;", name, t.tmHeight, t.tmAscent, t.tmInternalLeading, t.tmAveCharWidth,
        t.tmCharSet);
    SelectObject(dc, old);
    DeleteObject(f);
}

static void stock(const char *what, int i)
{
    LOGFONTA l;
    HGDIOBJ f = GetStockObject(i), old;
    TEXTMETRICA t;
    char name[40] = "";
    GetObjectA(f, sizeof l, &l);
    old = SelectObject(dc, f);
    GetTextMetricsA(dc, &t);
    GetTextFaceA(dc, sizeof name, name);
    part("  %s: \"%s\" %ld %ld weight %ld charset %d pitch %02X, gives %s %ld/%ld/%ld/%ld/%d\r\n", what,
        l.lfFaceName, l.lfHeight, l.lfWidth, l.lfWeight, l.lfCharSet, l.lfPitchAndFamily, name,
        t.tmHeight, t.tmAscent, t.tmInternalLeading, t.tmAveCharWidth, t.tmCharSet);
    SelectObject(dc, old);
}

static void mapping(void)
{
    static const char *names[] = {"No Such Font", "", "MS Gothic", GOTHIC, "Helv", "Helvetica", "Tms Rmn",
        "Times", "MS Shell Dlg", "MS Shell Dlg 2", "Tahoma", "Verdana", "Arial Black", "Comic Sans MS",
        "Impact", "Lucida Console", "Modern", "Roman", "Script", "Symbol", "Wingdings", "Webdings",
        "Marlett", "Fixedsys", "Terminal", "Courier", "Small Fonts", "MS Sans Serif", "MS Serif",
        "System", "Arial", "Times New Roman", "Courier New", "Arial Cyr", "Arial Bold",
        "@" GOTHIC, "\x95\x57\x8F\x80\x83\x53\x83\x56\x83\x62\x83\x4E"};
    static const int sets[] = {0, 1, 128, 2, 77, 129, 134, 136, 161, 162, 177, 178, 186, 204, 222, 238, 255};
    static const int pitches[] = {0, 1, 0x10, 0x20};
    static const int more[] = {0x02, 0x11, 0x12, 0x21, 0x22, 0x30, 0x31, 0x32, 0x40, 0x41, 0x42, 0x50, 0x51, 0x52};
    static const int some[] = {-16, -11, -13, 14, 0};
    static const int widths[] = {4, 5, 6, 7, 8, 9, 10, 14};
    int i, j, k;
    part("stock fonts\r\n");
    stock("SYSTEM_FONT", SYSTEM_FONT);
    stock("DEFAULT_GUI_FONT", DEFAULT_GUI_FONT);
    stock("ANSI_VAR_FONT", ANSI_VAR_FONT);
    stock("ANSI_FIXED_FONT", ANSI_FIXED_FONT);
    stock("OEM_FIXED_FONT", OEM_FIXED_FONT);
    stock("SYSTEM_FIXED_FONT", SYSTEM_FIXED_FONT);
    stock("DEVICE_DEFAULT_FONT", DEVICE_DEFAULT_FONT);
    part("names, by character set, at heights -16, -11, -13, 14 and 0\r\n");
    for (i = 0; i < COUNT(names); i++)
        for (j = 0; j < 3; j++) {
            part("  \"%s\" %d:", names[i], sets[j]);
            for (k = 0; k < COUNT(some); k++)
                got(names[i], some[k], 0, 400, sets[j], 0, 0);
            part("\r\n");
        }
    part("no such font, by output precision and character set, at -16 for pitch and family 00, 01, 10 and 20\r\n");
    for (k = 0; k < 2; k++)
        for (i = 0; i < 9; i++)
            for (j = 0; j < (i == 0 || i == 4 ? COUNT(sets) : 3); j++) {
                int p;
                part("  \"%s\" %d %d:", names[k], i, sets[j]);
                for (p = 0; p < 4; p++)
                    got(names[k], -16, 0, 400, sets[j], i, pitches[p]);
                part("\r\n");
            }
    part("no such font, by pitch and family, at -16 for precision 0 and character sets 0 and 1, then precision 4\r\n");
    for (i = 0; i < COUNT(more); i++) {
        part("  %02X:", more[i]);
        for (j = 0; j < 4; j++)
            got("No Such Font", -16, 0, 400, j & 1, j & 2 ? 4 : 0, more[i]);
        part("\r\n");
    }
    part("no such font in character set 1, by pitch and family and height\r\n");
    for (i = 0; i < 4; i++)
        for (j = -48; j <= 48; j++) {
            if ((j + 48) % 12 == 0)
                part("%s  %02X %d:", j == -48 ? "" : "\r\n", pitches[i], j);
            got("No Such Font", j, 0, 400, 1, 0, pitches[i]);
            if (j == 48)
                part("\r\n");
        }
    part("no such font in character set 1, by pitch and family, bold at -11, -13 and -16, then by width at -16\r\n");
    for (i = 0; i < 4; i++) {
        part("  %02X bold:", pitches[i]);
        got("No Such Font", -11, 0, 700, 1, 0, pitches[i]);
        got("No Such Font", -13, 0, 700, 1, 0, pitches[i]);
        got("No Such Font", -16, 0, 700, 1, 0, pitches[i]);
        part("\r\n  %02X widths 4, 5, 6, 7, 8, 9, 10 and 14:", pitches[i]);
        for (j = 0; j < COUNT(widths); j++)
            got("No Such Font", -16, widths[j], 400, 1, 0, pitches[i]);
        part("\r\n");
    }
}

static int width(const char *s, int n)
{
    SIZE z = {0, 0};
    GetTextExtentPoint32A(dc, s, n, &z);
    return z.cx;
}

/* The heights a face has, and its widths at 256 pixels to the em: those of
   other sizes are listed where they aren't these scaled and rounded. */
static void sizes(const char *face)
{
    static const BYTE leads[] = {0x81, 0x82, 0x83, 0x84, 0x88, 0x98};
    static const int others[] = {9, 11, 12, 13, 14, 15, 16, 20, 24};
    static short all[7][256];
    int h, i, j, c, n = 0;
    HFONT f;
    HGDIOBJ old;
    TEXTMETRICA t;
    part("  %s, by height: height/ascent/average/widest\r\n   ", face);
    for (h = -48; h <= 48; h++) {
        f = make(face, h, 0, 400, 0, 128, 0, 0);
        old = SelectObject(dc, f);
        GetTextMetricsA(dc, &t);
        part(" %d:%ld/%ld/%ld/%ld", h, t.tmHeight, t.tmAscent, t.tmAveCharWidth, t.tmMaxCharWidth);
        SelectObject(dc, old);
        DeleteObject(f);
    }
    part("\r\n  %s, at -16 by width: average/widest/half-width A/U+3042\r\n   ", face);
    for (i = 1; i <= 24; i++) {
        f = make(face, -16, i, 400, 0, 128, 0, 0);
        old = SelectObject(dc, f);
        GetTextMetricsA(dc, &t);
        part(" %d:%ld/%ld/%d/%d", i, t.tmAveCharWidth, t.tmMaxCharWidth, width("A", 1), width("\x82\xA0", 2));
        SelectObject(dc, old);
        DeleteObject(f);
    }
    part("\r\n  %s, widths at -256 from 20h, then of the second bytes from 40h by first byte\r\n", face);
    for (i = -1; i < COUNT(others); i++) {
        int size = i < 0 ? 256 : others[i];
        f = make(face, -size, 0, 400, 0, 128, 0, 0);
        old = SelectObject(dc, f);
        for (j = 0; j < 7; j++) {
            if (i < 0)
                part("    %02X:", j ? leads[j - 1] : 0);
            for (c = j ? 0x40 : 0x20; c < (j == 6 ? 0x73 : j ? 0xFD : 0x100); c++) {
                char s[2];
                int w;
                if (j && c == 0x7F)
                    continue;
                s[0] = (char)(j ? leads[j - 1] : c);
                s[1] = (char)c;
                w = width(s, j ? 2 : 1);
                if (i < 0) {
                    all[j][c] = (short)w;
                    part(" %d", w);
                } else if (w != (all[j][c] * size + 128) / 256)
                    part("%s %d:%02X%02X=%d", n++ % 12 ? "" : "\r\n   ", size, j ? leads[j - 1] : 0, c, w);
            }
            if (i < 0)
                part("\r\n");
        }
        if (i < 0)
            part("  %s, other widths than those scaled and rounded, by size", face);
        SelectObject(dc, old);
        DeleteObject(f);
    }
    part("\r\n");
}

static void outline(const char *face, int h, int weight, int italic)
{
    static union { OUTLINETEXTMETRICA o; BYTE b[1024]; int w[256]; } u;
    HFONT f = make(face, h, 0, weight, italic, 128, 0, 0);
    HGDIOBJ old = SelectObject(dc, f);
    UINT n = GetOutlineTextMetricsA(dc, sizeof u, &u.o);
    int i;
    part("  %s %d %d %d: %u, overhang %ld, panose", face, h, weight, italic, n, u.o.otmTextMetrics.tmOverhang);
    for (i = 61; i < 71; i++)
        part(" %02X", u.b[i]);
    part("\r\n   ");
    for (i = 18; i < 49; i++)
        part(" %d", u.w[i]);
    part("\r\n    %s | %s | %s | %s\r\n", u.b + u.w[49], u.b + u.w[50], u.b + u.w[51], u.b + u.w[52]);
    SelectObject(dc, old);
    DeleteObject(f);
}

/* The ABC widths of characters of one and two bytes. */
static void abc(const char *face, int h)
{
    static const UINT codes[] = {0x48, 0x20, 0xB1, 0x82A0, 0x8D91, 0x8141, 0x8140, 0x81, 0x8100, 0xA082, 0x80};
    HFONT f = make(face, h, 0, 400, 0, 128, 0, 0);
    HGDIOBJ old = SelectObject(dc, f);
    int i;
    part("  %s %d:", face, h);
    for (i = 0; i < COUNT(codes); i++) {
        ABC w = {-99, 0, -99};
        BOOL r = GetCharABCWidthsA(dc, codes[i], codes[i], &w);
        part(" %X=%d %d/%u/%d;", codes[i], r, w.abcA, w.abcB, w.abcC);
    }
    part("\r\n");
    SelectObject(dc, old);
    DeleteObject(f);
}

static void bold(const char *face, int h, int charset)
{
    HFONT f = make(face, h, 0, 700, 0, charset, 0, 0);
    HGDIOBJ old = SelectObject(dc, f);
    TEXTMETRICA t;
    RECT r = {0, 0, 0, 0};
    int i, dx[4];
    SIZE z;
    GetTextMetricsA(dc, &t);
    GetTextExtentExPointA(dc, "HHHH", 4, 0, NULL, dx, &z);
    DrawTextA(dc, "HHHH", 4, &r, DT_CALCRECT | DT_SINGLELINE);
    part("  %s %d: overhang %ld average %ld widest %ld, H", face, h, t.tmOverhang, t.tmAveCharWidth,
        t.tmMaxCharWidth);
    for (i = 1; i <= 4; i++)
        part(" %d", width("HHHH", i));
    part(", GetTextExtentExPoint %d %d %d %d, DrawText %ld, 8D91 82A0: %d, B1 B2 B3: %d\r\n", dx[0], dx[1], dx[2],
        dx[3], r.right, width("\x8D\x91\x82\xA0", 4), width("\xB1\xB2\xB3", 3));
    SelectObject(dc, old);
    DeleteObject(f);
}

/* The client area of a dialog of 400 by 400 units in this font. */
static void units(const char *face, int points)
{
    static WORD t[64];
    WCHAR *s;
    HWND w;
    RECT r;
    memset(t, 0, sizeof t);
    *(DWORD *)t = WS_POPUP | DS_SETFONT;
    t[7] = t[8] = 400;
    /* After the menu, the class and the title, all none. */
    t[12] = (WORD)points;
    s = (WCHAR *)&t[13];
    MultiByteToWideChar(CP_ACP, 0, face, -1, s, 32);
    w = CreateDialogIndirectParamA(GetModuleHandle(NULL), (DLGTEMPLATE *)t, NULL, NULL, 0);
    if (!w) {
        part("  %s %d: none\r\n", face, points);
        return;
    }
    GetClientRect(w, &r);
    part("  %s %d: %ld by %ld\r\n", face, points, r.right, r.bottom);
    DestroyWindow(w);
}

/* Which font a name gets in SHIFTJIS_CHARSET, and a bold one. */
static void more_mapping(void)
{
    static const char *names[] = {"No Such Font", "MS Sans Serif", "Arial", "MS Gothic", "Tms Rmn"};
    static const int pitches[] = {0, 1, 2, 0x10, 0x11, 0x12, 0x20, 0x21, 0x22, 0x30, 0x31, 0x32, 0x40, 0x41, 0x50};
    static const int heights[] = {-8, -9, -11, -12, -13, -15, -16, -18, -20, -24, -32, -48, 0, 12, 16, 24};
    int i, j;
    part("names in character set 128 at -16, by pitch and family\r\n");
    for (i = 0; i < COUNT(names); i++) {
        part("  \"%s\":", names[i]);
        for (j = 0; j < COUNT(pitches); j++) {
            part(" [%02X]", pitches[j]);
            got(names[i], -16, 0, 400, 128, 0, pitches[j]);
        }
        part("\r\n");
    }
    part("no such font in character set 128, pitch and family 20 then 22, by height, then bold\r\n");
    for (i = 0; i < 4; i++) {
        part("  %02X %d:", i & 1 ? 0x22 : 0x20, i & 2 ? 700 : 400);
        for (j = 0; j < COUNT(heights); j++) {
            part(" [%d]", heights[j]);
            got("No Such Font", heights[j], 0, i & 2 ? 700 : 400, 128, 0, i & 1 ? 0x22 : 0x20);
        }
        part("\r\n");
    }
    part("no such font, bold at -16, by pitch and family: character set 1 with precision 4, then 128 with 0\r\n");
    for (j = 0; j < COUNT(pitches); j++) {
        part("  %02X:", pitches[j]);
        got("No Such Font", -16, 0, 700, 1, 4, pitches[j]);
        got("No Such Font", -16, 0, 700, 128, 0, pitches[j]);
        part("\r\n");
    }
}

/* What the calls that take a character's code give for one of two bytes. */
static void codes(const char *face, int h)
{
    static const UINT list[] = {0x48, 0xB1, 0x81, 0x82A0, 0x8141, 0x8100, 0xA082, 0x10048};
    HFONT f = make(face, h, 0, 400, 0, 128, 0, 0);
    HGDIOBJ old = SelectObject(dc, f);
    int i;
    part("  %s %d:", face, h);
    for (i = 0; i < COUNT(list); i++) {
        MAT2 m = {{0, 1}, {0, 0}, {0, 0}, {0, 1}};
        GLYPHMETRICS g;
        ABC w = {-99, 0, -99};
        int a = -99, b = -99, c, d, e;
        c = GetCharWidthA(dc, list[i], list[i], &a);
        d = GetCharWidth32A(dc, list[i], list[i], &b);
        GetCharABCWidthsA(dc, list[i], list[i], &w);
        memset(&g, 0, sizeof g);
        e = (int)GetGlyphOutlineA(dc, list[i], GGO_METRICS, &g, 0, NULL, &m);
        part(" %X=%d %d, %d %d, abc %d, outline %d %d;", list[i], c, a, d, b, w.abcA + (int)w.abcB + w.abcC, e, g.gmCellIncX);
    }
    part("\r\n");
    SelectObject(dc, old);
    DeleteObject(f);
}

/* The characters of two bytes that aren't an em wide, in every row. */
static void rows(const char *face)
{
    HFONT f = make(face, -256, 0, 400, 0, 128, 0, 0);
    HGDIOBJ old = SelectObject(dc, f);
    int a, b, n = 0;
    part("  %s:", face);
    for (a = 0x81; a < 0xFD; a++) {
        if (a >= 0xA0 && a < 0xE0)
            continue;
        if (a >= 0x81 && a <= 0x84)
            continue;
        for (b = 0x40; b < 0xFD; b++) {
            char s[2];
            int w;
            if (b == 0x7F)
                continue;
            s[0] = (char)a;
            s[1] = (char)b;
            w = width(s, 2);
            if (w != 256)
                part("%s %02X%02X=%d", n++ % 12 ? "" : "\r\n   ", a, b, w);
        }
    }
    part(" %d characters\r\n", n);
    SelectObject(dc, old);
    DeleteObject(f);
}

static int CALLBACK font(const LOGFONTA *l, const TEXTMETRICA *t, DWORD type, LPARAM p)
{
    const ENUMLOGFONTEXA *e = (const ENUMLOGFONTEXA *)l;
    part("    %s | %s | %s | %s: charset %d weight %ld italic %d height %ld type %lu\r\n", l->lfFaceName, e->elfFullName,
        type & 4 ? (const char *)e->elfStyle : "-", type & 4 ? (const char *)e->elfScript : "-", l->lfCharSet, l->lfWeight,
        l->lfItalic, t->tmHeight, type);
    return 1;
}

static void list(const char *face, int charset)
{
    LOGFONTA l;
    memset(&l, 0, sizeof l);
    lstrcpyA(l.lfFaceName, face);
    l.lfCharSet = (BYTE)charset;
    part("  \"%s\" %d\r\n", face, charset);
    EnumFontFamiliesExA(dc, &l, (FONTENUMPROCA)font, 0, 0);
}

static void log_font(const char *what, HFONT f)
{
    LOGFONTA l;
    memset(&l, 0, sizeof l);
    GetObjectA(f, sizeof l, &l);
    part("  %s: \"%s\" %ld weight %ld charset %d pitch %02X, gives", what, l.lfFaceName, l.lfHeight, l.lfWeight,
        l.lfCharSet, l.lfPitchAndFamily);
    got(l.lfFaceName, l.lfHeight, l.lfWidth, l.lfWeight, l.lfCharSet, l.lfOutPrecision, l.lfPitchAndFamily);
    part("\r\n");
}

static void metrics(void)
{
    NONCLIENTMETRICSA m;
    LOGFONTA l;
    HFONT f;
    memset(&m, 0, sizeof m);
    m.cbSize = sizeof m;
    SystemParametersInfoA(SPI_GETNONCLIENTMETRICS, sizeof m, &m, 0);
#define FONT(name, field) f = CreateFontIndirectA(&m.field); log_font(name, f); DeleteObject(f)
    FONT("caption", lfCaptionFont);
    FONT("small caption", lfSmCaptionFont);
    FONT("menu", lfMenuFont);
    FONT("status", lfStatusFont);
    FONT("message", lfMessageFont);
    SystemParametersInfoA(SPI_GETICONTITLELOGFONT, sizeof l, &l, 0);
    f = CreateFontIndirectA(&l);
    log_font("icon title", f);
    DeleteObject(f);
}

/* A dialog of the extended kind, with a character set of its font. */
static void extended(const char *face, int points, int charset)
{
    static WORD t[80];
    HWND w;
    RECT r;
    memset(t, 0, sizeof t);
    t[0] = 1;
    t[1] = 0xFFFF;
    *(DWORD *)&t[6] = WS_POPUP | DS_SETFONT;
    t[11] = t[12] = 400;
    t[16] = (WORD)points;
    t[17] = 400;
    ((BYTE *)&t[18])[1] = (BYTE)charset;
    MultiByteToWideChar(CP_ACP, 0, face, -1, (WCHAR *)&t[19], 32);
    w = CreateDialogIndirectParamA(GetModuleHandle(NULL), (DLGTEMPLATE *)t, NULL, NULL, 0);
    if (!w) {
        part("  %s %d %d: none\r\n", face, points, charset);
        return;
    }
    GetClientRect(w, &r);
    part("  %s %d %d: %ld by %ld\r\n  ", face, points, charset, r.right, r.bottom);
    log_font("its font", (HFONT)SendMessageA(w, WM_GETFONT, 0, 0));
    DestroyWindow(w);
}

/* Where an edit control puts its characters. */
static void edit(const char *face, int weight, int charset)
{
    static const char text[] = "\x82\xA0\x82\xA2H\x8D\x91\x82\x4Fii";
    HFONT f = make(face, -16, 0, weight, 0, charset, 0, 0);
    HWND w = CreateWindowExA(0, "EDIT", text, WS_POPUP | ES_AUTOHSCROLL, 0, 0, 400, 40, NULL, NULL, NULL, NULL);
    int i;
    SendMessageA(w, WM_SETFONT, (WPARAM)f, 0);
    part("  %s %d %d:", face, weight, charset);
    for (i = 0; i < (int)sizeof text; i++)
        part(" %d", (int)(short)LOWORD(SendMessageA(w, EM_POSFROMCHAR, i, 0)));
    part("\r\n");
    DestroyWindow(w);
    DeleteObject(f);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    static const struct { const char *face; int points; } dialogs[] = {{PGOTHIC, 9}, {GOTHIC, 9},
        {"MS UI Gothic", 9}, {"MS Sans Serif", 8}, {"MS Sans Serif", 10}, {"System", 10}, {"MS Shell Dlg", 8},
        {"Helv", 8}};
    int i;
    out = CreateFileA("C:\\PRB\\FACES.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    dc = CreateCompatibleDC(NULL);
    part("code page %u, %d dots an inch\r\n", GetACP(), GetDeviceCaps(dc, LOGPIXELSY));
    part("a font is given as its face height/ascent/internal leading/average width/character set\r\n");
    mapping();
    if (GetACP() == 932) {
        part("sizes\r\n");
        for (i = 0; i < 5; i++)
            sizes(faces[i]);
        part("outline metrics from otmfsSelection to otmptUnderscorePosition, and the names\r\n");
        for (i = 0; i < 5; i++) {
            outline(faces[i], -256, 400, 0);
            outline(faces[i], -24, 700, 1);
        }
        part("ABC widths\r\n");
        for (i = 0; i < 5; i++) {
            abc(faces[i], -16);
            abc(faces[i], -48);
        }
    }
    part("bold\r\n");
    for (i = 0; i < 5 && GetACP() == 932; i++)
        bold(faces[i], -12, 128);
    bold("MS Sans Serif", -11, 1);
    bold("System", 0, 1);
    bold("Courier", 13, 1);
    bold("Arial", -16, 0);
    bold("Courier New", -16, 0);
    part("dialogs of 400 by 400 units\r\n");
    for (i = 0; i < COUNT(dialogs); i++)
        units(dialogs[i].face, dialogs[i].points);
    more_mapping();
    part("fonts of windows\r\n");
    metrics();
    part("extended dialogs of 400 by 400 units\r\n");
    for (i = 0; i < COUNT(dialogs); i++) {
        extended(dialogs[i].face, dialogs[i].points, 0);
        extended(dialogs[i].face, dialogs[i].points, 1);
        extended(dialogs[i].face, dialogs[i].points, 128);
    }
    part("fonts listed by name and character set: name, full name, style, script\r\n");
    for (i = 0; i < 5; i++) {
        list(faces[i], 1);
        list(faces[i], 128);
    }
    list("", 128);
    list("System", 1);
    list("Small Fonts", 1);
    part("where an edit control's characters are, text 82A0 82A2 H 8D91 824F i i\r\n");
    for (i = 0; i < 3; i++) {
        edit(faces[i], 400, 128);
        edit(faces[i], 700, 128);
    }
    edit("Arial", 400, 0);
    edit("Arial", 700, 0);
    if (GetACP() == 932) {
        part("characters of one and two bytes by GetCharWidth, GetCharWidth32, GetCharABCWidths and GetGlyphOutline\r\n");
        codes(faces[0], -16);
        codes(faces[1], -16);
        codes("Arial", -16);
        codes("System", 0);
        part("characters of two bytes that aren't 256 wide at -256, but for the rows 81h to 84h\r\n");
        rows(faces[0]);
        rows(faces[1]);
        rows(faces[2]);
        rows(faces[4]);
    }
    part("done\r\n");
    CloseHandle(out);
    return 0;
}
