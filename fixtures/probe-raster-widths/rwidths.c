/* Metrics and advance widths of the raster faces MS Serif, Small Fonts,
   Courier and Fixedsys, for each height asked for that gives another font,
   in each character set the face has. Writes C:\RWIDTHS.LOG. */
#include <windows.h>
#include <stdio.h>
static FILE *out;
static const char *faces[] = {"MS Serif", "Small Fonts", "Courier", "Fixedsys"};
static const BYTE sets[] = {0, 238, 204, 161, 162, 186, 255};
static BYTE has[256];
static int CALLBACK each(const LOGFONT *l, const TEXTMETRIC *t, DWORD type, LPARAM p)
{
    has[l->lfCharSet] = 1;
    fprintf(out, "enum set %d height %ld internal %ld type %lu\n", l->lfCharSet, t->tmHeight, t->tmInternalLeading, type);
    return 1;
}
int main(void)
{
    HDC dc = CreateCompatibleDC(0);
    int f, s, h, bold, i;
    out = fopen("C:\\RWIDTHS.LOG", "w");
    for (f = 0; f < 4; ++f) {
        LOGFONT l;
        fprintf(out, "face %s\n", faces[f]);
        memset(&l, 0, sizeof l); memset(has, 0, sizeof has);
        lstrcpy(l.lfFaceName, faces[f]); l.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesEx(dc, &l, (FONTENUMPROC)each, 0, 0);
        for (s = 0; s < 7; ++s) for (bold = 0; bold < 2; ++bold) {
            int widths[256], before[256], first = 1; TEXTMETRIC was, tm;
            if (!has[sets[s]]) continue;
            memset(before, 0, sizeof before); memset(&was, 0, sizeof was);
            for (h = -50; h <= 50; ++h) {
                HFONT font = CreateFont(h, 0, 0, 0, bold ? 700 : 400, 0, 0, 0, sets[s], 0, 0, 0, 0, faces[f]), old = SelectObject(dc, font);
                char name[64];
                memset(&tm, 0, sizeof tm); memset(widths, 0, sizeof widths);
                GetTextFace(dc, sizeof name, name); GetTextMetrics(dc, &tm);
                GetCharWidth(dc, 0, 255, widths);
                if (first || memcmp(&tm, &was, sizeof tm) || memcmp(widths, before, sizeof widths)) {
                    fprintf(out, "ask %d set %d weight %d: %s height %ld ascent %ld internal %ld external %ld average %ld max %ld weight %ld overhang %ld first %d last %d default %d break %d family %d set %d\n",
                            h, sets[s], bold ? 700 : 400, name, tm.tmHeight, tm.tmAscent, tm.tmInternalLeading, tm.tmExternalLeading, tm.tmAveCharWidth, tm.tmMaxCharWidth, tm.tmWeight, tm.tmOverhang,
                            tm.tmFirstChar, tm.tmLastChar, tm.tmDefaultChar, tm.tmBreakChar, tm.tmPitchAndFamily, tm.tmCharSet);
                    for (i = 0; i < 256; ++i) fprintf(out, "%d%s", widths[i], i % 32 == 31 ? "\n" : " ");
                }
                first = 0; was = tm; memcpy(before, widths, sizeof widths);
                SelectObject(dc, old); DeleteObject(font);
            }
        }
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
