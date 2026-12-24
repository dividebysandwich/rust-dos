/* RCHARS.EXE: the metrics and advance widths of the raster fonts of this
   Windows, for each character set: every size of each raster face, as
   EnumFontFamiliesEx gives them. Logs C:\RCHARS.LOG. */
#include <windows.h>
#include <stdio.h>

static const char *faces[] = {"System", "Fixedsys", "MS Sans Serif", "MS Serif",
                              "Courier", "Small Fonts"};
static const int sets[] = {ANSI_CHARSET, EASTEUROPE_CHARSET, RUSSIAN_CHARSET,
                           GREEK_CHARSET, TURKISH_CHARSET, BALTIC_CHARSET};

static FILE *out;
static LOGFONTA sizes[32];
static int count;

static int CALLBACK each(const LOGFONTA *l, const TEXTMETRICA *t, DWORD type, LPARAM set)
{
    int i;
    if (l->lfCharSet != set || !(type & RASTER_FONTTYPE) || count == 32)
        return 1;
    for (i = 0; i < count; i++)
        if (sizes[i].lfHeight == l->lfHeight)
            return 1;
    sizes[count++] = *l;
    return 1;
}

int main(void)
{
    int s, f, n, i, w[256];
    char name[64];
    HDC dc = CreateCompatibleDC(0);
    out = fopen("C:\\RCHARS.LOG", "w");
    fprintf(out, "ACP %u, version %lX\n", GetACP(), GetVersion());
    for (s = 0; s < 6; s++)
        for (f = 0; f < 6; f++) {
            LOGFONTA l;
            memset(&l, 0, sizeof l);
            strcpy(l.lfFaceName, faces[f]);
            l.lfCharSet = sets[s];
            count = 0;
            EnumFontFamiliesExA(dc, &l, (FONTENUMPROCA)each, sets[s], 0);
            fprintf(out, "\n%s, set %d: %d sizes\n", faces[f], sets[s], count);
            for (n = 0; n < count; n++) {
                HFONT font = CreateFontIndirectA(&sizes[n]), old = SelectObject(dc, font);
                TEXTMETRICA t;
                GetTextMetricsA(dc, &t);
                GetTextFaceA(dc, sizeof name, name);
                memset(w, 0, sizeof w);
                GetCharWidthA(dc, 0, 255, w);
                fprintf(out, "%s set %d height %ld ascent %ld internal %ld external %ld "
                        "average %ld max %ld weight %ld overhang %ld first %d last %d "
                        "default %d break %d family %d\n",
                        name, GetTextCharset(dc), t.tmHeight, t.tmAscent, t.tmInternalLeading,
                        t.tmExternalLeading, t.tmAveCharWidth, t.tmMaxCharWidth, t.tmWeight,
                        t.tmOverhang, t.tmFirstChar, t.tmLastChar, t.tmDefaultChar,
                        t.tmBreakChar, t.tmPitchAndFamily);
                for (i = 0; i < 256; i++)
                    fprintf(out, "%d%c", w[i], i % 32 == 31 ? '\n' : ' ');
                SelectObject(dc, old);
                DeleteObject(font);
            }
        }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
