/* What GetKerningPairsA gives on Windows 98 SE: for TrueType fonts at
   several sizes, for a font made wider than its own width, on a DC that
   maps logical units to two pixels, and for a raster font. For each it
   logs the count with no buffer, what a buffer of that size gets, what a
   buffer too small for the pairs gets, whether the pairs come sorted by
   their first then second character, the sum of all amounts, and some
   pairs by name, and what GetFontLanguageInfo gives. A file
   C:\KERN\ORDER2 picks a shorter set that makes no call with a buffer
   too small or a count with no buffer, C:\KERN\ORDER3 one of the edge
   cases on faces not asked before, and C:\KERN\WIDTHS the widths of
   Arial's characters instead (README.md). It also logs whether GDI32
   exports GetKerningPairsW. The log is C:\KERN\KERN.TXT; its last line
   is "done". */
#include <windows.h>

static HANDLE out;
static HDC dc;

/* Each line opens the log, appends and closes it, so a call that ends
   the program leaves the lines before it on the disk. */
static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\KERN\\KERN.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

#define MOST 4096
static KERNINGPAIR pairs[MOST];

/* Marks the buffer, so a call that writes nothing shows. */
static void fill(void)
{
    UINT i;
    DWORD *p = (DWORD *)pairs;
    for (i = 0; i < sizeof pairs / 4; i++)
        p[i] = 0x55555555;
}

static const char *named[] = {"AV", "AT", "Te", "To", "Ty", "LT", "P.",
                              "y.", "7.", "Av", "ra", "Fe", NULL};

/* The amount of the pair "ab" among the n pairs, or "none". */
static void find(char *line, UINT n, const char *ab)
{
    UINT i;
    for (i = 0; i < n; i++) {
        if (pairs[i].wFirst == (BYTE)ab[0] && pairs[i].wSecond == (BYTE)ab[1]) {
            wsprintfA(line + lstrlenA(line), " %s=%d", ab, pairs[i].iKernAmount);
            return;
        }
    }
    wsprintfA(line + lstrlenA(line), " %s=none", ab);
}

static void kern(const char *what)
{
    char line[600];
    DWORD n, got, few, err, err2;
    UINT i, sorted = 1, high = 0;
    LONG sum = 0;
    SetLastError(0);
    n = GetKerningPairsA(dc, 0, NULL);
    err = GetLastError();
    wsprintfA(line, "%s: count %lu, error %lu, language info %08lX\r\n",
              what, n, err, GetFontLanguageInfo(dc));
    put(line);
    if (n > MOST)
        n = MOST;
    fill();
    SetLastError(0);
    got = GetKerningPairsA(dc, n, pairs);
    err2 = GetLastError();
    for (i = 0; i < got && i < MOST; i++) {
        sum += pairs[i].iKernAmount;
        if (pairs[i].wFirst > 0xFF || pairs[i].wSecond > 0xFF)
            high++;
        if (i > 0 && (pairs[i].wFirst < pairs[i - 1].wFirst ||
                      (pairs[i].wFirst == pairs[i - 1].wFirst &&
                       pairs[i].wSecond <= pairs[i - 1].wSecond)))
            sorted = 0;
    }
    wsprintfA(line, "  buffer of %lu: %lu, error %lu, sorted %u, sum %ld, "
              "codes past FFh %u\r\n", n, got, err2, sorted, sum, high);
    put(line);
    if (got > 0 && got <= MOST) {
        wsprintfA(line, "  first %X %X %d, second %X %X %d, last %X %X %d\r\n",
                  pairs[0].wFirst, pairs[0].wSecond, pairs[0].iKernAmount,
                  pairs[1].wFirst, pairs[1].wSecond, pairs[1].iKernAmount,
                  pairs[got - 1].wFirst, pairs[got - 1].wSecond,
                  pairs[got - 1].iKernAmount);
        put(line);
        lstrcpyA(line, " ");
        for (i = 0; named[i]; i++)
            find(line, got, named[i]);
        lstrcatA(line, "\r\n");
        put(line);
    }
    fill();
    SetLastError(0);
    few = GetKerningPairsA(dc, 3, pairs);
    err2 = GetLastError();
    wsprintfA(line, "  buffer of 3: %lu, error %lu, [3] %08lX, "
              "first %X %X %d\r\n", few, err2, *(DWORD *)&pairs[3],
              pairs[0].wFirst, pairs[0].wSecond, pairs[0].iKernAmount);
    put(line);
    SetLastError(0);
    few = GetKerningPairsA(dc, 5, NULL);
    err2 = GetLastError();
    wsprintfA(line, "  5 with no buffer: %lu, error %lu\r\n", few, err2);
    put(line);
}

static void font(const char *face, int height, int width, int weight)
{
    char what[100];
    HFONT f = CreateFontA(height, width, 0, 0, weight, 0, 0, 0,
                          ANSI_CHARSET, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    wsprintfA(what, "%s %d width %d weight %d", face, height, width, weight);
    kern(what);
    SelectObject(dc, old);
    DeleteObject(f);
}

static const int sizes[] = {8, 12, 20, 24, 28, 32, 36, 40, 44, 48, 56,
                           64, 80, 96, 112, 127, 0};

/* The count alone, and the amount of "AV", for one font. */
static void brief(const char *face, int height, int width)
{
    char line[200];
    DWORD n, err, got;
    HFONT f = CreateFontA(height, width, 0, 0, FW_NORMAL, 0, 0, 0,
                          ANSI_CHARSET, 0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    SetLastError(0);
    n = GetKerningPairsA(dc, 0, NULL);
    err = GetLastError();
    got = n <= MOST ? GetKerningPairsA(dc, n, pairs) : 0;
    wsprintfA(line, "%s %d width %d: count %lu, error %lu, language info "
              "%08lX,", face, height, width, n, err, GetFontLanguageInfo(dc));
    find(line, got, "AV");
    lstrcatA(line, "\r\n");
    put(line);
    SelectObject(dc, old);
    DeleteObject(f);
}

/* For a face not asked before: a count of 5 with no buffer first, then
   a count of 0 with a buffer, a buffer larger than the pairs, and the
   count with no buffer again. */
static void edges(const char *face, int height, int weight)
{
    char line[200];
    DWORD n, err;
    HFONT f = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, ANSI_CHARSET, 0,
                          0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    wsprintfA(line, "edges %s %d weight %d\r\n", face, height, weight);
    put(line);
    SetLastError(0);
    n = GetKerningPairsA(dc, 5, NULL);
    err = GetLastError();
    wsprintfA(line, "  5 with no buffer first: %lu, error %lu\r\n", n, err);
    put(line);
    fill();
    SetLastError(0);
    n = GetKerningPairsA(dc, 0, pairs);
    err = GetLastError();
    wsprintfA(line, "  0 with a buffer: %lu, error %lu, [0] %08lX\r\n", n, err,
              *(DWORD *)&pairs[0]);
    put(line);
    fill();
    SetLastError(0);
    n = GetKerningPairsA(dc, MOST, pairs);
    err = GetLastError();
    wsprintfA(line, "  buffer of %u: %lu, error %lu, first %X %X %d\r\n", MOST,
              n, err, pairs[0].wFirst, pairs[0].wSecond,
              pairs[0].iKernAmount);
    put(line);
    SetLastError(0);
    n = GetKerningPairsA(dc, 0, NULL);
    err = GetLastError();
    wsprintfA(line, "  count again: %lu, error %lu\r\n", n, err);
    put(line);
    SelectObject(dc, old);
    DeleteObject(f);
}

/* The widths GetTextExtentPoint32A gives for each byte from 20h to FFh
   alone, 16 to a line. */
static void widths(const char *face, int height)
{
    char line[200], c;
    UINT i, j;
    SIZE size;
    HFONT f = CreateFontA(height, 0, 0, 0, FW_NORMAL, 0, 0, 0, ANSI_CHARSET,
                          0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    wsprintfA(line, "widths %s %d\r\n", face, height);
    put(line);
    for (i = 0x20; i < 0x100; i += 16) {
        wsprintfA(line, "%02X:", i);
        for (j = 0; j < 16; j++) {
            c = (char)(i + j);
            GetTextExtentPoint32A(dc, &c, 1, &size);
            wsprintfA(line + lstrlenA(line), " %d", size.cx);
        }
        lstrcatA(line, "\r\n");
        put(line);
    }
    SelectObject(dc, old);
    DeleteObject(f);
}

void start(void)
{
    char line[100];
    UINT i;
    HFONT f;
    HGDIOBJ old;
    FARPROC w;
    CreateDirectoryA("C:\\KERN", NULL);
    DeleteFileA("C:\\KERN\\KERN.TXT");
    dc = CreateCompatibleDC(NULL);
    if (GetFileAttributesA("C:\\KERN\\ORDER3") != INVALID_FILE_ATTRIBUTES) {
        brief("Arial", -16, 14);
        brief("Arial", -32, 7);
        brief("Arial", 16, 0);
        edges("Arial", -16, FW_NORMAL);
        edges("Times New Roman", -20, FW_BOLD);
    } else if (GetFileAttributesA("C:\\KERN\\WIDTHS") != INVALID_FILE_ATTRIBUTES) {
        widths("Arial", -256);
        widths("Arial", -16);
    } else if (GetFileAttributesA("C:\\KERN\\ORDER2") != INVALID_FILE_ATTRIBUTES) {
        brief("Arial", -256, 0);
        brief("Arial", -20, 0);
        brief("Arial", -16, 0);
        brief("Arial", -256, 0);
        brief("Times New Roman", -256, 0);
        brief("Times New Roman", -40, 0);
        brief("Times New Roman", -20, 0);
        brief("Times New Roman", -40, 0);
    } else {
        font("Arial", -16, 0, FW_NORMAL);
        font("Arial", -128, 0, FW_NORMAL);
        font("Arial", -256, 0, FW_NORMAL);
        for (i = 0; sizes[i]; i++)
            brief("Arial", -sizes[i], 0);
        brief("Arial", 16, 0);
        brief("Arial", 40, 0);
        brief("Arial", -16, 7);
        brief("Arial", -16, 6);
        brief("Arial", -16, 8);
        brief("Arial", -32, 14);
        font("Arial", -16, 0, FW_BOLD);
        font("Arial", -16, 14, FW_NORMAL);
        font("Times New Roman", -20, 0, FW_NORMAL);
        font("Courier New", -20, 0, FW_NORMAL);
        font("MS Sans Serif", -11, 0, FW_NORMAL);
    }
    /* Logical units of two pixels: a font 64 units high is 128 pixels. */
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 1, 1, NULL);
    SetViewportExtEx(dc, 2, 2, NULL);
    f = CreateFontA(-64, 0, 0, 0, FW_NORMAL, 0, 0, 0, ANSI_CHARSET, 0, 0,
                    0, 0, "Arial");
    old = SelectObject(dc, f);
    kern("Arial -64 at 2 pixels a unit");
    SelectObject(dc, old);
    DeleteObject(f);
    DeleteDC(dc);
    w = GetProcAddress(GetModuleHandleA("GDI32.DLL"), "GetKerningPairsW");
    wsprintfA(line, "GetKerningPairsW exported: %d\r\n", w != NULL);
    put(line);
    put("done\r\n");
    ExitProcess(0);
}
