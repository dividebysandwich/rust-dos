/* What GetObject gives back in a DIB section's dshSection on Windows 9x,
 * and what closing that handle does (issue #2986). Writes DSPRB.TXT in
 * the current folder, or in C:\ if that fails, and shows the same text
 * in a message box. Built without the C library (build.sh). */
#include <stdarg.h>
#include <windows.h>

/* The compiler may call memset for the zeroing below. */
void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static char out[4096];
static int len;

static void put(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    len += wvsprintfA(out + len, fmt, ap);
    va_end(ap);
    out[len++] = '\r';
    out[len++] = '\n';
    out[len] = 0;
}

/* A 16x16 24-bit DIB section of `section` at `offset`. */
static HBITMAP dib(HANDLE section, DWORD offset)
{
    BITMAPINFO bi;
    void *bits = 0;
    HDC dc = GetDC(0);
    HBITMAP b;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = 16;
    bi.bmiHeader.biHeight = 16;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    bi.bmiHeader.biCompression = BI_RGB;
    b = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, section, offset);
    ReleaseDC(0, dc);
    put("CreateDIBSection(section %lX, offset %lu) = %lX, bits %lX, error %lu",
        (DWORD)section, offset, (DWORD)b, (DWORD)bits, GetLastError());
    return b;
}

static void show(const char *what, HBITMAP b)
{
    DIBSECTION ds;
    int n;
    memset(&ds, 0xCC, sizeof ds);
    n = GetObjectA(b, sizeof ds, &ds);
    put("%s: GetObject = %d, dshSection %lX, dsOffset %lX, bmBits %lX", what, n,
        (DWORD)ds.dshSection, ds.dsOffset, (DWORD)ds.dsBm.bmBits);
}

static HANDLE mapping(void)
{
    HANDLE m = CreateFileMappingA(INVALID_HANDLE_VALUE, 0, PAGE_READWRITE, 0, 0x10000, 0);
    put("CreateFileMappingA = %lX", (DWORD)m);
    return m;
}

void start(void)
{
    char self[MAX_PATH];
    HANDLE m, f, h;
    HBITMAP b;
    DWORD got, ver = GetVersion();
    BOOL ok;
    char buf[4];

    put("GetVersion %08lX", ver);
    GetModuleFileNameA(0, self, sizeof self);

    /* 1. No section. */
    b = dib(0, 0);
    show("no section", b);
    DeleteObject(b);

    /* 2. A section, kept open. */
    m = mapping();
    b = dib(m, 0x100);
    show("section open", b);
    DeleteObject(b);
    ok = CloseHandle(m);
    put("CloseHandle(mapping %lX) after DeleteObject = %d", (DWORD)m, ok);

    /* 3. The game's order: close the mapping after CreateDIBSection, open a
     * file, which may take the mapping's handle, then close dshSection. */
    m = mapping();
    b = dib(m, 0);
    ok = CloseHandle(m);
    put("CloseHandle(mapping %lX) = %d", (DWORD)m, ok);
    show("mapping closed", b);
    f = CreateFileA(self, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    put("CreateFileA(own exe) = %lX", (DWORD)f);
    {
        DIBSECTION ds;
        memset(&ds, 0, sizeof ds);
        GetObjectA(b, sizeof ds, &ds);
        h = ds.dshSection;
    }
    ok = DeleteObject(b);
    put("DeleteObject = %d", ok);
    if (h) {
        SetLastError(0);
        ok = CloseHandle(h);
        put("CloseHandle(dshSection %lX) = %d, error %lu", (DWORD)h, ok, GetLastError());
    }
    SetLastError(0);
    got = SetFilePointer(f, 2, 0, FILE_BEGIN);
    put("SetFilePointer(file %lX, 2) = %lX, error %lu", (DWORD)f, got, GetLastError());
    got = 0;
    ok = ReadFile(f, buf, 2, &got, 0);
    put("ReadFile = %d, %lu bytes", ok, got);
    CloseHandle(f);

    f = CreateFileA("DSPRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (f == INVALID_HANDLE_VALUE)
        f = CreateFileA("C:\\DSPRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        WriteFile(f, out, len, &got, 0);
        CloseHandle(f);
    }
    MessageBoxA(0, out, "dsprb", MB_OK);
    ExitProcess(0);
}
