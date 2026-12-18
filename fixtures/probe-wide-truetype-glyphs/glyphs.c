/* How wide Windows 98 draws a large TrueType glyph: Arial and Times
   New Roman at 192 and 100 pixels to the em, letters W, M, A and %
   drawn with TextOutA into a 512x256 monochrome bitmap, the columns
   and rows that have ink, and GetCharABCWidthsA's widths of the same
   letter. Earthworm Jim 3D draws its text so, at 192. The log is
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
#define H 256

static void glyph(HDC dc, const char *face, int height, char c)
{
    char line[300];
    LOGFONTA lf;
    HFONT font, old;
    ABC abc;
    BOOL ok;
    int x, y, left = W, right = -1, top = H, bottom = -1;
    zero(&lf, sizeof lf);
    lf.lfHeight = -height;
    lf.lfWeight = FW_NORMAL;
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
    wsprintfA(line, "%s %d '%c': ink x %d to %d (%d wide), y %d to %d; "
              "ABC %d: %d %u %d\r\n", face, height, c, left - 100,
              right - 100, right - left + 1, top, bottom, ok, abc.abcA,
              abc.abcB, abc.abcC);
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
                glyph(dc, faces[f], heights[h], letters[i]);
    put("done\r\n");
    ExitProcess(0);
}
