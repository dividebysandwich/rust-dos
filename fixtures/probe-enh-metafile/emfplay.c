/* Plays every *.EMF in <base>\IN onto a white 24-bit DIB at 100 dpi of
 * its frame and writes <base>\OUT\<name>.BMP; base is the first argument
 * or C:\EMFPLAY. Writes <base>\EMFPLAY.TXT with each PlayEnhMetaFile
 * result. A check for #4241, run natively and on rust-dos. */
#include <windows.h>

void *memset(void *d, int c, unsigned int n)
{ unsigned char *p = d; while (n--) *p++ = (unsigned char)c; return d; }

static char base[MAX_PATH];
static HANDLE logf;

static void put(const char *s)
{ DWORD got; WriteFile(logf, s, lstrlenA(s), &got, 0); WriteFile(logf, "\r\n", 2, &got, 0); }

typedef BOOL(WINAPI *Enum)(HDC, HENHMETAFILE, ENHMFENUMPROC, LPVOID, const RECT *);
static Enum enum_;
static int index_;
static char failed[400];

static int CALLBACK each(HDC dc, HANDLETABLE *t, const ENHMETARECORD *r, int n, LPARAM l)
{
    SetLastError(0);
    if (!PlayEnhMetaFileRecord(dc, t, r, n) && lstrlenA(failed) < 340)
        wsprintfA(failed + lstrlenA(failed), " %d:%d/%d", index_, (int)r->iType,
                  GetLastError());
    index_++;
    return 1;
}

static void one(const char *name)
{
    char path[MAX_PATH * 2], line[512];
    ENHMETAHEADER h;
    BITMAPINFO bi;
    BITMAPFILEHEADER fh;
    void *bits;
    HENHMETAFILE m;
    HDC dc;
    HBITMAP bmp, old;
    RECT r;
    int w, ht, ok, stride;
    DWORD got;
    HANDLE f;
    wsprintfA(path, "%s\\IN\\%s", base, name);
    m = GetEnhMetaFileA(path);
    if (!m) { wsprintfA(line, "%s open failed %d", name, GetLastError()); put(line); return; }
    GetEnhMetaFileHeader(m, sizeof h, &h);
    w = (h.rclFrame.right - h.rclFrame.left) * 100 / 2540;
    ht = (h.rclFrame.bottom - h.rclFrame.top) * 100 / 2540;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = ht;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    dc = CreateCompatibleDC(0);
    bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, 0, 0);
    stride = (w * 3 + 3) & ~3;
    memset(bits, 255, stride * ht);
    old = SelectObject(dc, bmp);
    SetRect(&r, 0, 0, w, ht);
    SetLastError(0);
    ok = PlayEnhMetaFile(dc, m, &r);
    wsprintfA(line, "%s %dx%d records %d play %d err %d", name, w, ht, h.nRecords, ok,
              GetLastError());
    put(line);
    GdiFlush();
    if (enum_) {
        HDC d2 = CreateCompatibleDC(0);
        HBITMAP b2 = CreateCompatibleBitmap(dc, w, ht), o2 = SelectObject(d2, b2);
        index_ = 0;
        failed[0] = 0;
        enum_(d2, m, each, 0, &r);
        wsprintfA(line, "  failing records%s", failed);
        put(line);
        SelectObject(d2, o2);
        DeleteObject(b2);
        DeleteDC(d2);
    }
    wsprintfA(path, "%s\\OUT\\%s.BMP", base, name);
    f = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    memset(&fh, 0, sizeof fh);
    fh.bfType = 0x4D42;
    fh.bfOffBits = sizeof fh + sizeof bi.bmiHeader;
    fh.bfSize = fh.bfOffBits + stride * ht;
    WriteFile(f, &fh, sizeof fh, &got, 0);
    WriteFile(f, &bi.bmiHeader, sizeof bi.bmiHeader, &got, 0);
    WriteFile(f, bits, stride * ht, &got, 0);
    CloseHandle(f);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    DeleteEnhMetaFile(m);
}

void start(void)
{
    char *c = GetCommandLineA(), pat[MAX_PATH * 2];
    WIN32_FIND_DATAA fd;
    HANDLE fi;
    if (*c == '"') { c++; while (*c && *c != '"') c++; if (*c) c++; }
    else while (*c && *c != ' ') c++;
    while (*c == ' ') c++;
    enum_ = (Enum)GetProcAddress(GetModuleHandleA("GDI32.DLL"), "EnumEnhMetaFile");
    lstrcpyA(base, *c ? c : "C:\\EMFPLAY");
    wsprintfA(pat, "%s\\OUT", base);
    CreateDirectoryA(pat, 0);
    wsprintfA(pat, "%s\\EMFPLAY.TXT", base);
    logf = CreateFileA(pat, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    wsprintfA(pat, "%s\\IN\\*.EMF", base);
    fi = FindFirstFileA(pat, &fd);
    if (fi != INVALID_HANDLE_VALUE) {
        do one(fd.cFileName); while (FindNextFileA(fi, &fd));
        FindClose(fi);
    }
    put("done");
    CloseHandle(logf);
    ExitProcess(0);
}
