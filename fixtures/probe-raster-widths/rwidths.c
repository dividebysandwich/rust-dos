/* RWIDTHS.EXE: metrics and advance widths of the raster faces MS Serif,
   Small Fonts, Courier and Fixedsys, for each height from -50 to 50 that
   gives another font; then the metrics alone for heights up to 200, with a
   width asked for, and what bold adds. Logs C:\RWIDTHS.LOG. */
#include <windows.h>
#include <stdio.h>

typedef struct {
    TEXTMETRIC tm;
    int widths[256];
    int one, ten; /* The extents of 1 and 10 letters. */
    char name[64];
} FONTDATA;

static FILE *out;
static HDC dc;
static const char *faces[] = {"MS Serif", "Small Fonts", "Courier", "Fixedsys"};

static int CALLBACK each(const LOGFONT *l, const TEXTMETRIC *t, DWORD type, LPARAM p)
{
    fprintf(out, "enum set %d height %ld internal %ld type %lu\n", l->lfCharSet, t->tmHeight,
            t->tmInternalLeading, type);
    return 1;
}

static void get(FONTDATA *f, const char *face, int height, int width, int weight)
{
    HFONT font = CreateFont(height, width, 0, 0, weight, 0, 0, 0, ANSI_CHARSET, 0, 0, 0, 0, face);
    HFONT old = SelectObject(dc, font);
    SIZE size;
    memset(f, 0, sizeof *f);
    GetTextFace(dc, sizeof f->name, f->name);
    GetTextMetrics(dc, &f->tm);
    GetCharWidth(dc, 0, 255, f->widths);
    GetTextExtentPoint32(dc, "n", 1, &size);
    f->one = size.cx;
    GetTextExtentPoint32(dc, "nnnnnnnnnn", 10, &size);
    f->ten = size.cx;
    SelectObject(dc, old);
    DeleteObject(font);
}

static void metrics(const char *what, int n, const FONTDATA *f)
{
    const TEXTMETRIC *t = &f->tm;
    fprintf(out, "%s %d set 0 weight %ld: %s height %ld ascent %ld internal %ld external %ld "
            "average %ld max %ld weight %ld overhang %ld first %d last %d default %d break %d "
            "family %d set %d\n", what, n, t->tmWeight, f->name, t->tmHeight, t->tmAscent,
            t->tmInternalLeading, t->tmExternalLeading, t->tmAveCharWidth, t->tmMaxCharWidth,
            t->tmWeight, t->tmOverhang, t->tmFirstChar, t->tmLastChar, t->tmDefaultChar,
            t->tmBreakChar, t->tmPitchAndFamily, t->tmCharSet);
}

int main(void)
{
    static const int heights[] = {-8, -13, 10, 20, 0};
    static FONTDATA now, was, bold;
    int f, h, w, i;
    dc = CreateCompatibleDC(0);
    out = fopen("C:\\RWIDTHS.LOG", "w");
    for (f = 0; f < 4; ++f) {
        LOGFONT l;
        int first = 1, others = 0;
        fprintf(out, "face %s\n", faces[f]);
        memset(&l, 0, sizeof l);
        lstrcpy(l.lfFaceName, faces[f]);
        l.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesEx(dc, &l, (FONTENUMPROC)each, 0, 0);
        for (h = -50; h <= 50; ++h) {
            get(&now, faces[f], h, 0, 400);
            if (first || memcmp(&now, &was, sizeof now)) {
                metrics("ask", h, &now);
                for (i = 0; i < 256; ++i)
                    fprintf(out, "%d%s", now.widths[i], i % 32 == 31 ? "\n" : " ");
            }
            first = 0;
            was = now;
            get(&bold, faces[f], h, 0, 700);
            if (bold.tm.tmHeight != now.tm.tmHeight) {
                fprintf(out, "bold %d: height %ld\n", h, bold.tm.tmHeight);
                continue;
            }
            for (i = 0; i < 256; ++i)
                others += bold.widths[i] != now.widths[i] + 2;
            others += bold.tm.tmAveCharWidth != now.tm.tmAveCharWidth + 1;
            others += bold.tm.tmMaxCharWidth != now.tm.tmMaxCharWidth + 1;
            others += bold.tm.tmOverhang != 1 || bold.tm.tmAscent != now.tm.tmAscent;
            others += bold.one != now.one + 2 || bold.ten != now.ten + 11;
        }
        fprintf(out, "bold: %d values other than widths 2 wider, average and largest 1, "
                     "overhang 1, 1 letter 2 and 10 letters 11\n", others);
        for (h = -200; h <= 200; ++h) {
            if (h == -50)
                h = 51;
            get(&now, faces[f], h, 0, 400);
            if (h == -200 || h == 51 || memcmp(&now, &was, sizeof now))
                metrics("tall", h, &now);
            was = now;
        }
        for (i = 0; heights[i]; ++i) {
            fprintf(out, "with a width, height %d\n", heights[i]);
            for (w = 1; w <= 60; ++w) {
                get(&now, faces[f], heights[i], w, 400);
                if (w == 1 || memcmp(&now, &was, sizeof now))
                    metrics("width", w, &now);
                was = now;
            }
        }
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
