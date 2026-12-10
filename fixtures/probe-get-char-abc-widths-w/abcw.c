/* What GetCharABCWidthsW gives on Windows 98 next to GetCharABCWidthsA:
   for a TrueType font and a raster font, for characters that code page
   1252 has and hasn't, and for ranges past FFh and backwards. The log
   is C:\ABC\ABC.TXT; its last line is "done". */
#include <windows.h>

static HANDLE out;
static HDC dc;

/* Each line opens the log, appends and closes it, so a call that ends
   the program leaves the lines before it on the disk. */
static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\ABC\\ABC.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

static ABC abc[0x400];

/* Marks the buffer, so a call that writes nothing shows. */
static void fill(void)
{
    UINT i;
    for (i = 0; i < 0x400; i++) {
        abc[i].abcA = 0x55555555;
        abc[i].abcB = 0x55555555;
        abc[i].abcC = 0x55555555;
    }
}

/* Each triple of the call's first and last characters, and a sum of
   all of them, so a long range fits on one line. */
static void show(const char *what, UINT first, UINT last, BOOL ok)
{
    char line[300];
    DWORD err = GetLastError();
    int sum = 0;
    UINT i, n = last >= first ? last - first + 1 : 0;
    if (ok && n <= 0x400) {
        for (i = 0; i < n; i++)
            sum += abc[i].abcA * 7 + (int)abc[i].abcB * 3 + abc[i].abcC;
        wsprintfA(line, "%s(%X, %X) = %d, error %lu: first %d %u %d, last %d %u %d, sum %d\r\n",
                  what, first, last, ok, err, abc[0].abcA, abc[0].abcB,
                  abc[0].abcC, abc[n - 1].abcA, abc[n - 1].abcB,
                  abc[n - 1].abcC, sum);
    } else {
        wsprintfA(line, "%s(%X, %X) = %d, error %lu\r\n", what, first, last,
                  ok, err);
    }
    put(line);
}

static void a(UINT first, UINT last)
{
    BOOL ok;
    fill();
    SetLastError(0);
    ok = GetCharABCWidthsA(dc, first, last, abc);
    show("A", first, last, ok);
}

static void w(UINT first, UINT last)
{
    BOOL ok;
    fill();
    SetLastError(0);
    ok = GetCharABCWidthsW(dc, first, last, abc);
    show("W", first, last, ok);
}

typedef BOOL (WINAPI *abc_fn)(HDC, UINT, UINT, LPABC);

/* The call with no buffer; GetLastError is read after it. Windows 98
   SE ends the program in GetCharABCWidthsA with no buffer, so only the
   W function is tried. */
static void null_buffer(const char *what, abc_fn fn)
{
    char line[80];
    BOOL ok;
    DWORD err;
    SetLastError(0);
    ok = fn(dc, 0x41, 0x41, NULL);
    err = GetLastError();
    wsprintfA(line, "%s(41, 41, NULL) = %d, error %lu\r\n", what, ok, err);
    put(line);
}

static void font(const char *face, int height)
{
    char line[120];
    HFONT f = CreateFontA(height, 0, 0, 0, FW_NORMAL, 0, 0, 0, ANSI_CHARSET,
                          0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    wsprintfA(line, "font %s %d\r\n", face, height);
    put(line);
    a(0x41, 0x43);
    w(0x41, 0x43);
    a(0x80, 0x80);
    w(0x20AC, 0x20AC);
    a(0xE9, 0xE9);
    w(0xE9, 0xE9);
    w(0x410, 0x410);
    w(0x100, 0x102);
    a(0x20, 0xFF);
    w(0x20, 0xFF);
    w(0x20, 0x17F);
    a(0x20, 0x17F);
    a(0x43, 0x41);
    w(0x43, 0x41);
    a(0x7F, 0x7F);
    a(0x17F, 0x17F);
    a(0x141, 0x141);
    a(0x241, 0x241);
    a(0x10041, 0x10041);
    a(0xFF, 0x101);
    null_buffer("W", GetCharABCWidthsW);
    SelectObject(dc, old);
    DeleteObject(f);
}

void start(void)
{
    CreateDirectoryA("C:\\ABC", NULL);
    DeleteFileA("C:\\ABC\\ABC.TXT");
    dc = GetDC(NULL);
    font("Arial", -20);
    font("Times New Roman", -33);
    font("MS Sans Serif", -11);
    ReleaseDC(NULL, dc);
    put("done\r\n");
    ExitProcess(0);
}
