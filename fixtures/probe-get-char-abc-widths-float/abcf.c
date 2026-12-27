/* What GetCharABCWidthsFloatA and GetCharABCWidthsFloatW give on
   Windows 98, next to GetCharABCWidthsA and GetCharWidthA: for two
   TrueType fonts and a raster font, for characters that code page 1252
   has and hasn't, and for ranges past FFh and backwards. The floats are
   logged as their bits in hex (3F800000 is 1.0). The log is
   C:\ABCF\ABCF.TXT; its last line is "done". */
#include <windows.h>

/* No C library: the compiler wants this symbol once floats are used. */
int _fltused = 0;

static HANDLE out;
static HDC dc;

/* Each line opens the log, appends and closes it, so a call that ends
   the program leaves the lines before it on the disk. */
static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\ABCF\\ABCF.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

static ABCFLOAT abcf[0x200];
static ABC abc[0x200];
static INT widths[0x200];

/* Marks the buffers, so a call that writes nothing shows. */
static void fill(void)
{
    UINT i;
    DWORD *p = (DWORD *)abcf;
    for (i = 0; i < sizeof abcf / 4; i++)
        p[i] = 0x55555555;
    p = (DWORD *)abc;
    for (i = 0; i < sizeof abc / 4; i++)
        p[i] = 0x55555555;
    for (i = 0; i < 0x200; i++)
        widths[i] = 0x55555555;
}

static DWORD bits(FLOAT f)
{
    return *(DWORD *)&f;
}

/* The float call's first and last triples, and the integer calls' for
   the same range, on two lines. */
static void show(const char *what, UINT first, UINT last, BOOL ok,
                 DWORD err)
{
    char line[300];
    UINT n = last >= first ? last - first + 1 : 1;
    if (n > 0x200)
        n = 0x200;
    wsprintfA(line, "%s(%X, %X) = %d, error %lu: first %08lX %08lX %08lX, "
              "last %08lX %08lX %08lX\r\n",
              what, first, last, ok, err, bits(abcf[0].abcfA),
              bits(abcf[0].abcfB), bits(abcf[0].abcfC),
              bits(abcf[n - 1].abcfA), bits(abcf[n - 1].abcfB),
              bits(abcf[n - 1].abcfC));
    put(line);
}

static void fa(UINT first, UINT last)
{
    char line[200];
    BOOL ok, ok2, ok3;
    DWORD err;
    UINT n = last >= first ? last - first + 1 : 1;
    fill();
    SetLastError(0);
    ok = GetCharABCWidthsFloatA(dc, first, last, abcf);
    err = GetLastError();
    show("FloatA", first, last, ok, err);
    ok2 = GetCharABCWidthsA(dc, first, last, abc);
    ok3 = GetCharWidthA(dc, first, last, widths);
    if (n > 0x200)
        n = 0x200;
    wsprintfA(line, "  A = %d: first %d %u %d, last %d %u %d; "
              "Width = %d: first %d, last %d\r\n",
              ok2, abc[0].abcA, abc[0].abcB, abc[0].abcC, abc[n - 1].abcA,
              abc[n - 1].abcB, abc[n - 1].abcC, ok3, widths[0],
              widths[n - 1]);
    put(line);
}

static void fw(UINT first, UINT last)
{
    BOOL ok;
    DWORD err;
    fill();
    SetLastError(0);
    ok = GetCharABCWidthsFloatW(dc, first, last, abcf);
    err = GetLastError();
    show("FloatW", first, last, ok, err);
}

static void font(const char *face, int height)
{
    char line[120];
    HFONT f = CreateFontA(height, 0, 0, 0, FW_NORMAL, 0, 0, 0, ANSI_CHARSET,
                          0, 0, 0, 0, face);
    HGDIOBJ old = SelectObject(dc, f);
    wsprintfA(line, "font %s %d\r\n", face, height);
    put(line);
    fa(0x41, 0x43);
    fw(0x41, 0x43);
    fa(0x20, 0xFF);
    fw(0x20, 0xFF);
    fa(0x80, 0x80);
    fw(0x20AC, 0x20AC);
    fa(0xE9, 0xE9);
    fw(0x410, 0x410);
    fa(0x43, 0x41);
    fw(0x43, 0x41);
    fa(0x17F, 0x17F);
    fa(0x10041, 0x10041);
    fa(0xFF, 0x101);
    SelectObject(dc, old);
    DeleteObject(f);
}

void start(void)
{
    CreateDirectoryA("C:\\ABCF", NULL);
    DeleteFileA("C:\\ABCF\\ABCF.TXT");
    dc = GetDC(NULL);
    font("Arial", -20);
    font("Times New Roman", -33);
    font("MS Sans Serif", -11);
    ReleaseDC(NULL, dc);
    put("done\r\n");
    ExitProcess(0);
}
