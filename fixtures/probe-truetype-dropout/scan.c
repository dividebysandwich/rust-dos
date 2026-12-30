/* SCAN.EXE: which pixels GDI lights for the characters of TrueType fonts
   at small sizes. It adds the fonts that LIST.TXT names (a file and its
   face, weight and slant a line), draws each character of each with
   TextOutA into a monochrome bitmap at each size, and logs a hash of
   the lit pixels. The log C:\PRB\SCAN.TXT has a line for each font and
   size, with a second one of a hash for each character where the list
   asks for it, and ends with "done". C:\PRB\SCAN.RAW gets the pixels
   themselves, to look at; it isn't kept.
   Built without the C runtime (build.sh). */
#include <windows.h>

#define W 192
#define H 128
#define LEFT 48
#define TOP 24

static HANDLE log_file, raw_file;
static BYTE bits[W / 8 * H];
static char list[8192], line[1024];


static void put(const char *fmt, ...)
{
    char s[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(s, fmt, ap);
    va_end(ap);
    WriteFile(log_file, s, n, &n, 0);
}

static void raw(const void *p, DWORD n)
{
    WriteFile(raw_file, p, n, &n, 0);
}

static DWORD hash(DWORD h, const BYTE *p, int n)
{
    while (n--)
        h = (h ^ *p++) * 16777619u;
    return h;
}

/* One font at one size: every character by itself. The raw file gets
   16 bytes for the font (face number, height, width, 0) and for each
   character its number, its advance and the box of its pixels, then the
   box's rows, a byte for 8 columns, the box's left column first. */
static void size(int number, const char *name, const char *face, int weight,
                 int italic, int height, int width, BOOL each)
{
    HDC dc = CreateCompatibleDC(0);
    HBITMAP bm = CreateBitmap(W, H, 1, 1, 0);
    LOGFONTA lf;
    HFONT font;
    TEXTMETRICA tm;
    DWORD all = 2166136261u, advances = all;
    int head[4], c, i, lit = 0;
    char got[64], *to = line;
    volatile BYTE *z = (volatile BYTE *)&lf;
    for (i = 0; i < (int)sizeof lf; i++)
        z[i] = 0;
    lf.lfHeight = height;
    lf.lfWidth = width;
    lf.lfWeight = weight;
    lf.lfItalic = (BYTE)italic;
    lf.lfCharSet = DEFAULT_CHARSET;
    lf.lfOutPrecision = OUT_TT_ONLY_PRECIS;
    lstrcpyA(lf.lfFaceName, face);
    font = CreateFontIndirectA(&lf);
    SelectObject(dc, bm);
    SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    GetTextFaceA(dc, sizeof got, got);
    GetTextMetricsA(dc, &tm);
    head[0] = number;
    head[1] = height;
    head[2] = width;
    head[3] = tm.tmAscent;
    raw(head, sizeof head);
    for (c = 0x21; c < 0x100; c++) {
        int x0 = W, x1 = -1, y0 = H, y1 = -1, x, y, adv = 0;
        short box[6];
        DWORD one = 2166136261u;
        char ch = (char)c;
        if (c > 0x7E && c < 0xA1)
            continue;
        PatBlt(dc, 0, 0, W, H, WHITENESS);
        TextOutA(dc, LEFT, TOP, &ch, 1);
        GetCharWidthA(dc, c, c, &adv);
        GetBitmapBits(bm, sizeof bits, bits);
        for (y = 0; y < H; y++)
            for (x = 0; x < W; x++)
                if (!(bits[y * (W / 8) + x / 8] & 0x80 >> x % 8)) {
                    lit++;
                    if (x < x0) x0 = x;
                    if (x > x1) x1 = x;
                    if (y < y0) y0 = y;
                    if (y > y1) y1 = y;
                }
        if (x1 < 0)
            x0 = x1 = LEFT, y0 = y1 = TOP;
        box[0] = (short)c;
        box[1] = (short)adv;
        box[2] = (short)(x0 - LEFT);
        box[3] = (short)(y0 - TOP - tm.tmAscent);
        box[4] = (short)(x1 - x0 + 1);
        box[5] = (short)(y1 - y0 + 1);
        raw(box, sizeof box);
        all = hash(all, (BYTE *)box, sizeof box);
        advances = hash(advances, (BYTE *)(box + 1), sizeof(short));
        one = hash(one, (BYTE *)(box + 2), 4 * sizeof(short));
        for (y = y0; y <= y1; y++) {
            BYTE row[W / 8 + 1];
            int n = (x1 - x0 + 8) / 8;
            for (i = 0; i < n; i++)
                row[i] = 0;
            for (x = x0; x <= x1; x++)
                if (!(bits[y * (W / 8) + x / 8] & 0x80 >> x % 8))
                    row[(x - x0) / 8] |= 0x80 >> (x - x0) % 8;
            raw(row, n);
            all = hash(all, row, n);
            one = hash(one, row, n);
        }
        if (each && c < 0x7F)
            to += wsprintfA(to, " %04X", (one >> 16 ^ one) & 0xFFFF);
    }
    put("%s %d x %d: %s, height %ld ascent %ld average %ld, %d lit, %08lX, "
        "advances %08lX\r\n",
        name, height, width, got, tm.tmHeight, tm.tmAscent, tm.tmAveCharWidth,
        lit, all, advances);
    if (each) {
        lstrcpyA(to, "\r\n");
        WriteFile(log_file, line, lstrlenA(line), &all, 0);
    }
    DeleteDC(dc);
    DeleteObject(font);
    DeleteObject(bm);
}

/* The next word of the list, up to the `|` or the line's end. */
static char *word(char **p)
{
    char *w = *p;
    while (**p && **p != '|' && **p != '\r' && **p != '\n')
        ++*p;
    while (**p == '|' || **p == '\r' || **p == '\n')
        *(*p)++ = 0;
    return w;
}

static int number(const char *s)
{
    int n = 0, minus = *s == '-';
    for (s += minus; *s >= '0' && *s <= '9'; s++)
        n = n * 10 + *s - '0';
    return minus ? -n : n;
}

/* LIST.TXT: FILE|FACE|WEIGHT|ITALIC|SIZES, where FILE is a file in
   C:\PRB or "-" for a face that Windows has, and SIZES is heights,
   each with "x" and a width if it has one and "*" for a second line
   with a hash of each character from "!" to "~", with a comma between. */
void start(void)
{
    char *p = list;
    DWORD n;
    int i = 0;
    HANDLE f = CreateFileA("C:\\PRB\\LIST.TXT", GENERIC_READ, 0, 0,
                           OPEN_EXISTING, 0, 0);
    ReadFile(f, list, sizeof list - 1, &n, 0);
    CloseHandle(f);
    log_file = CreateFileA("C:\\PRB\\SCAN.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           0, CREATE_ALWAYS, 0, 0);
    raw_file = CreateFileA("C:\\PRB\\SCAN.RAW", GENERIC_WRITE, 0, 0,
                           CREATE_ALWAYS, 0, 0);
    while (*p) {
        char *file = word(&p), *face = word(&p);
        int weight = number(word(&p)), italic = number(word(&p));
        char *sizes = word(&p), path[MAX_PATH];
        if (*file != '-') {
            wsprintfA(path, "C:\\PRB\\%s", file);
            if (!AddFontResourceA(path))
                put("%s: not added\r\n", file);
        }
        while (*sizes) {
            int h = number(sizes), w = 0;
            BOOL each = FALSE;
            while (*sizes && *sizes != 'x' && *sizes != ',')
                each |= *sizes++ == '*';
            if (*sizes == 'x') {
                w = number(++sizes);
                while (*sizes && *sizes != ',')
                    each |= *sizes++ == '*';
            }
            while (*sizes == ',')
                sizes++;
            size(i, *file == '-' ? face : file, face, weight, italic, h, w,
                 each);
        }
        if (*file != '-')
            RemoveFontResourceA(path);
        i++;
    }
    CloseHandle(raw_file);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
