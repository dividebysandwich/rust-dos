/* How wide Windows 98 draws a large TrueType glyph: Arial and Times
   New Roman at 192 and 100 pixels to the em, letters W, M, A and %,
   then bold, italic and bold italic letters, Courier New and Arial at
   300, drawn with TextOutA into a 512x400 monochrome bitmap. For each
   it logs the columns and rows that have ink, the count of inked
   pixels in each 64-column band from the pen's x, GetCharABCWidthsA's
   widths and GetGlyphOutlineA's GGO_METRICS of the same letter.
   Earthworm Jim 3D draws its text so, at 192. The log is
   C:\PRB\GLYPHS.TXT; its last line is "done". */
#include <windows.h>

static HANDLE out;

/* ZeroMemory without the C runtime's memset. */
static void zero(void *p, int n)
{
    volatile char *b = p;
    while (n--)
        *b++ = 0;
}

static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\PRB\\GLYPHS.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

#define W 512
#define H 400

static void glyph(HDC dc, const char *face, int height, int weight, int italic, char c)
{
    char line[400];
    static const MAT2 one = { { 0, 1 }, { 0, 0 }, { 0, 0 }, { 0, 1 } };
    GLYPHMETRICS gm;
    DWORD got;
    int band[8];
    LOGFONTA lf;
    HFONT font, old;
    ABC abc;
    BOOL ok;
    int x, y, left = W, right = -1, top = H, bottom = -1;
    zero(band, sizeof band);
    zero(&lf, sizeof lf);
    lf.lfHeight = -height;
    lf.lfWeight = weight;
    lf.lfItalic = (BYTE)italic;
    lf.lfCharSet = ANSI_CHARSET;
    lf.lfOutPrecision = OUT_TT_PRECIS;
    lstrcpyA(lf.lfFaceName, face);
    font = CreateFontIndirectA(&lf);
    old = SelectObject(dc, font);
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    SetTextColor(dc, RGB(0, 0, 0));
    SetBkMode(dc, TRANSPARENT);
    TextOutA(dc, 100, 0, &c, 1);
    for (y = 0; y < H; y++) {
        for (x = 0; x < W; x++) {
            if (GetPixel(dc, x, y) == 0) {
                if (x >= 36)
                    band[(x - 36) / 64]++;
                if (x < left)
                    left = x;
                if (x > right)
                    right = x;
                if (y < top)
                    top = y;
                if (y > bottom)
                    bottom = y;
            }
        }
    }
    zero(&abc, sizeof abc);
    ok = GetCharABCWidthsA(dc, (BYTE)c, (BYTE)c, &abc);
    zero(&gm, sizeof gm);
    got = GetGlyphOutlineA(dc, (BYTE)c, GGO_METRICS, &gm, 0, NULL, &one);
    wsprintfA(line, "%s %d%s%s '%c': ink x %d to %d (%d wide), y %d to %d; "
              "ABC %d: %d %u %d; bands from -64 %d %d %d %d %d %d %d %d; "
              "GGO_METRICS %ld: box %u x %u, origin %ld %ld, advance %d\r\n",
              face, height, weight > FW_NORMAL ? " bold" : "",
              italic ? " italic" : "", c, left - 100, right - 100,
              right - left + 1, top, bottom, ok, abc.abcA, abc.abcB,
              abc.abcC, band[0], band[1], band[2], band[3], band[4],
              band[5], band[6], band[7], (long)got, gm.gmBlackBoxX, gm.gmBlackBoxY,
              gm.gmptGlyphOrigin.x, gm.gmptGlyphOrigin.y, gm.gmCellIncX);
    put(line);
    SelectObject(dc, old);
    DeleteObject(font);
}

void start(void)
{
    static const char *faces[] = { "Arial", "Times New Roman" };
    static const int heights[] = { 192, 100 };
    static const char letters[] = "WMA%";
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bm = CreateBitmap(W, H, 1, 1, NULL);
    int f, h, i;
    SelectObject(dc, bm);
    for (f = 0; f < 2; f++)
        for (h = 0; h < 2; h++)
            for (i = 0; letters[i]; i++)
                glyph(dc, faces[f], heights[h], FW_NORMAL, 0, letters[i]);
    glyph(dc, "Arial", 192, FW_BOLD, 0, 'W');
    glyph(dc, "Arial", 192, FW_NORMAL, 1, 'W');
    glyph(dc, "Times New Roman", 192, FW_BOLD, 1, 'W');
    glyph(dc, "Times New Roman", 192, FW_NORMAL, 1, 'f');
    glyph(dc, "Courier New", 192, FW_NORMAL, 0, 'W');
    glyph(dc, "Courier New", 192, FW_NORMAL, 0, 'M');
    glyph(dc, "Arial", 300, FW_NORMAL, 0, 'W');
    put("done\r\n");
    ExitProcess(0);
}
