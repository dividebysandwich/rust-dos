/* How Windows treats an RLE DIB whose biSizeImage is 0. Deus Ex's
   splash is an RLE8 bitmap resource with biSizeImage 0 whose codes
   end, with the end-of-bitmap code, at the end of its image: the bytes
   its plain rows would take run past the image.

   The DIB is 16x4. Its RLE8 codes are a run of 16 pixels and the end
   of the line for each row, the last row ending with the end-of-bitmap
   code: 16 bytes, where the plain rows take 64. The RLE4 codes are the
   same with two pixels a byte.

   Each case puts the codes somewhere, then:
   - CreateDIBitmap(CBM_INIT), read back with GetDIBits;
   - SetDIBits onto an 8-bit 16x4 DIB section filled with index 7,
     and its first index of each row;
   - SetDIBitsToDevice and StretchDIBits onto a 24-bit DIB section
     filled with 11h before each, and its first pixel of each row;
   - CreateDIBPatternBrushPt of the packed DIB.
   The places: at the end of a committed page whose next page is only
   reserved (IsBadReadPtr on the next byte is logged), with biSizeImage
   16 and 0; and in the middle of a committed page, after which come 64
   bytes of FFh: RLE8 with biSizeImage 0, RLE4 with 16 and 0.

   Then it loads the same RLE8 bitmap as its bitmap resource 101
   (rlesz.rc, rle.bmp from mkbmp.py, also with biSizeImage 0) through
   LoadBitmapA, LoadImageA, LoadImageA with LR_CREATEDIBSECTION, a
   dialog with a static SS_BITMAP control (STM_GETIMAGE), and
   CreateMappedBitmap; and resource 102, the same bitmap with
   biSizeImage 16, through CreateMappedBitmap and LoadBitmapA, for
   comparison. It writes the resource out as C:\RLESZ\RLE.BMP
   and loads that with LoadImageA and LR_LOADFROMFILE, with and without
   LR_CREATEDIBSECTION, and with OleLoadPicture from a stream on its
   bytes. For each it logs whether there is a bitmap, its size, and its
   rows through GetDIBits.

   The log is saved before each call, so a call that faults leaves the
   last line it began. Writes C:\RLESZ\RLESZ.TXT, then shuts Windows
   down. */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <commctrl.h>
#include <ole2.h>
#include <olectl.h>

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static void fill(void *out, unsigned count, BYTE value)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = value;
}

static void copy(void *to, const void *from, unsigned count)
{
    volatile unsigned char *p = to;
    const unsigned char *q = from;
    while (count--)
        *p++ = *q++;
}

static char text[16384];
static char *out;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\RLESZ", NULL);
    file = CreateFileA("C:\\RLESZ\\RLESZ.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
}

static const BYTE rle8[16] = {16, 1, 0, 0, 16, 2, 0, 0,
                              16, 3, 0, 0, 16, 4, 0, 1};
static const BYTE rle4[16] = {16, 0x11, 0, 0, 16, 0x22, 0, 0,
                              16, 0x33, 0, 0, 16, 0x44, 0, 1};

struct dib {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
};

/* A packed DIB: the header, the colour table and the codes. */
struct packed {
    struct dib d;
    BYTE codes[16 + 64];
};

/* The first pixel of each row of the 24-bit section, bottom row first
   as the DIB has them. */
static void section_rows(const BYTE *bits)
{
    int y;
    for (y = 0; y < 4; y++) {
        const BYTE *p = bits + y * 48;
        out += wsprintfA(out, " %02x%02x%02x", p[2], p[1], p[0]);
    }
    out += wsprintfA(out, "\r\n");
}

/* GetDIBits' 8-bit index of the first pixel of each row of `bm`. */
static void dib_rows(HBITMAP bm)
{
    struct dib back;
    BYTE got[64];
    HDC mem = CreateCompatibleDC(NULL);
    int i, n;
    zero(&back, sizeof back);
    back.h.biSize = sizeof back.h;
    back.h.biWidth = 16;
    back.h.biHeight = 4;
    back.h.biPlanes = 1;
    back.h.biBitCount = 8;
    back.h.biCompression = BI_RGB;
    fill(got, sizeof got, 0xEE);
    n = GetDIBits(mem, bm, 0, 4, got, (BITMAPINFO *)&back, DIB_RGB_COLORS);
    DeleteDC(mem);
    out += wsprintfA(out, "GetDIBits %d rows:", n);
    for (i = 0; i < 4; i++)
        out += wsprintfA(out, " %02x", got[i * 16]);
    out += wsprintfA(out, "\r\n");
}

static void header(struct dib *d, WORD bits, DWORD compression,
                   DWORD size_image)
{
    int i;
    zero(d, sizeof *d);
    d->h.biSize = sizeof d->h;
    d->h.biWidth = 16;
    d->h.biHeight = 4;
    d->h.biPlanes = 1;
    d->h.biBitCount = bits;
    d->h.biCompression = compression;
    d->h.biSizeImage = size_image;
    for (i = 0; i < 256; i++) {
        d->colors[i].rgbRed = d->colors[i].rgbGreen = d->colors[i].rgbBlue =
            (BYTE)(i * 0x30);
    }
}

static void run(const char *what, const BYTE *at, WORD bits,
                DWORD compression, DWORD size_image)
{
    struct dib d;
    static struct packed packed;
    BITMAPINFO plain;
    BYTE *section_bits = NULL;
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen);
    HBITMAP bm, section;
    HBRUSH brush;
    int n;
    header(&d, bits, compression, size_image);
    out += wsprintfA(out, "== %s, biSizeImage %lu\r\n", what, size_image);
    out += wsprintfA(out, "CreateDIBitmap: ");
    save();
    bm = CreateDIBitmap(screen, &d.h, CBM_INIT, at, (BITMAPINFO *)&d,
                        DIB_RGB_COLORS);
    out += wsprintfA(out, "%s", bm ? "made, " : "failed\r\n");
    if (bm) {
        dib_rows(bm);
        DeleteObject(bm);
    }
    save();

    out += wsprintfA(out, "SetDIBits: ");
    save();
    {
        struct dib eight;
        BYTE *eight_bits = NULL;
        HBITMAP target;
        header(&eight, 8, BI_RGB, 0);
        target = CreateDIBSection(mem, (BITMAPINFO *)&eight, DIB_RGB_COLORS,
                                  (void **)&eight_bits, NULL, 0);
        if (target) {
            fill(eight_bits, 64, 7);
            GdiFlush();
            n = SetDIBits(mem, target, 0, 4, at, (BITMAPINFO *)&d,
                          DIB_RGB_COLORS);
            GdiFlush();
            out += wsprintfA(out, "%d, rows %02x %02x %02x %02x\r\n", n,
                             eight_bits[0], eight_bits[16], eight_bits[32],
                             eight_bits[48]);
            DeleteObject(target);
        } else {
            out += wsprintfA(out, "no section\r\n");
        }
    }
    save();

    zero(&plain, sizeof plain);
    plain.bmiHeader.biSize = sizeof plain.bmiHeader;
    plain.bmiHeader.biWidth = 16;
    plain.bmiHeader.biHeight = 4;
    plain.bmiHeader.biPlanes = 1;
    plain.bmiHeader.biBitCount = 24;
    plain.bmiHeader.biCompression = BI_RGB;
    section = CreateDIBSection(mem, &plain, DIB_RGB_COLORS,
                               (void **)&section_bits, NULL, 0);
    if (section) {
        SelectObject(mem, section);
        fill(section_bits, 16 * 4 * 3, 0x11);
        GdiFlush();
        out += wsprintfA(out, "SetDIBitsToDevice: ");
        save();
        n = SetDIBitsToDevice(mem, 0, 0, 16, 4, 0, 0, 0, 4, at,
                              (BITMAPINFO *)&d, DIB_RGB_COLORS);
        GdiFlush();
        out += wsprintfA(out, "%d, rows", n);
        section_rows(section_bits);
        save();
        fill(section_bits, 16 * 4 * 3, 0x11);
        GdiFlush();
        out += wsprintfA(out, "StretchDIBits: ");
        save();
        n = StretchDIBits(mem, 0, 0, 16, 4, 0, 0, 16, 4, at,
                          (BITMAPINFO *)&d, DIB_RGB_COLORS, SRCCOPY);
        GdiFlush();
        out += wsprintfA(out, "%d, rows", n);
        section_rows(section_bits);
        save();
    }

    copy(&packed.d, &d, sizeof d);
    copy(packed.codes, at, 16);
    fill(packed.codes + 16, 64, 0xFF);
    out += wsprintfA(out, "CreateDIBPatternBrushPt: ");
    save();
    brush = CreateDIBPatternBrushPt(&packed, DIB_RGB_COLORS);
    out += wsprintfA(out, "%s\r\n", brush ? "made" : "failed");
    if (brush)
        DeleteObject(brush);
    save();

    DeleteDC(mem);
    if (section)
        DeleteObject(section);
    ReleaseDC(NULL, screen);
}

/* `bm`'s size and rows through GetDIBits, after `what`. */
static void show(const char *what, HBITMAP bm)
{
    BITMAP info;
    out += wsprintfA(out, "%s: ", what);
    if (!bm) {
        out += wsprintfA(out, "no bitmap, error %lu\r\n", GetLastError());
        save();
        return;
    }
    zero(&info, sizeof info);
    GetObjectA(bm, sizeof info, &info);
    out += wsprintfA(out, "%ldx%ld %d bits, ", info.bmWidth, info.bmHeight,
                     info.bmBitsPixel);
    dib_rows(bm);
    save();
}

/* IPicture's IID, {7BF80980-BF32-101A-8BBB-00AA00300CAB}. */
static const GUID picture_iid = {0x7BF80980, 0xBF32, 0x101A,
                                 {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30,
                                  0x0C, 0xAB}};

/* The resource's bytes with a BITMAPFILEHEADER before them, in a
   moveable block: rle.bmp as mkbmp.py wrote it. */
static HGLOBAL bmp_file(HINSTANCE self, HRSRC found, DWORD *size)
{
    DWORD length = SizeofResource(self, found);
    const BYTE *bytes = LockResource(LoadResource(self, found));
    HGLOBAL block;
    BYTE *p;
    BITMAPFILEHEADER file;
    if (!bytes)
        return NULL;
    block = GlobalAlloc(GMEM_MOVEABLE, sizeof file + length);
    if (!block)
        return NULL;
    p = GlobalLock(block);
    zero(&file, sizeof file);
    file.bfType = 0x4D42;
    file.bfSize = sizeof file + length;
    file.bfOffBits = sizeof file + 40 + 256 * 4;
    copy(p, &file, sizeof file);
    copy(p + sizeof file, bytes, length);
    GlobalUnlock(block);
    *size = sizeof file + length;
    return block;
}

static void from_file(HINSTANCE self, HRSRC found)
{
    DWORD size = 0, written;
    HGLOBAL block = bmp_file(self, found, &size);
    HANDLE file;
    IStream *stream = NULL;
    IPicture *picture = NULL;
    OLE_HANDLE handle = 0;
    HRESULT hr;
    out += wsprintfA(out, "== C:\\RLESZ\\RLE.BMP, %lu bytes\r\n", size);
    save();
    if (!block)
        return;
    file = CreateFileA("C:\\RLESZ\\RLE.BMP", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, GlobalLock(block), size, &written, NULL);
        GlobalUnlock(block);
        CloseHandle(file);
    }
    show("LoadImageA LR_LOADFROMFILE",
         LoadImageA(NULL, "C:\\RLESZ\\RLE.BMP", IMAGE_BITMAP, 0, 0,
                    LR_LOADFROMFILE));
    show("LoadImageA LR_LOADFROMFILE LR_CREATEDIBSECTION",
         LoadImageA(NULL, "C:\\RLESZ\\RLE.BMP", IMAGE_BITMAP, 0, 0,
                    LR_LOADFROMFILE | LR_CREATEDIBSECTION));
    out += wsprintfA(out, "OleLoadPicture: ");
    save();
    CoInitialize(NULL);
    hr = CreateStreamOnHGlobal(block, TRUE, &stream);
    if (FAILED(hr)) {
        out += wsprintfA(out, "no stream, %08lx\r\n", hr);
        save();
        return;
    }
    hr = OleLoadPicture(stream, (LONG)size, FALSE, &picture_iid,
                        (void **)&picture);
    out += wsprintfA(out, "%08lx\r\n", hr);
    save();
    if (SUCCEEDED(hr) && picture) {
        IPicture_get_Handle(picture, &handle);
        show("IPicture::get_Handle", (HBITMAP)(UINT_PTR)handle);
        IPicture_Release(picture);
    }
    IStream_Release(stream);
}

static void resources(void)
{
    HINSTANCE self = GetModuleHandleA(NULL);
    HRSRC found = FindResourceA(self, MAKEINTRESOURCEA(101), RT_BITMAP);
    HWND dialog;
    out += wsprintfA(out, "== resource 101, %lu bytes\r\n",
                     found ? SizeofResource(self, found) : 0);
    save();
    out += wsprintfA(out, "LoadBitmapA ...\r\n");
    save();
    show("LoadBitmapA", LoadBitmapA(self, MAKEINTRESOURCEA(101)));
    show("LoadImageA",
         LoadImageA(self, MAKEINTRESOURCEA(101), IMAGE_BITMAP, 0, 0, 0));
    show("LoadImageA LR_CREATEDIBSECTION",
         LoadImageA(self, MAKEINTRESOURCEA(101), IMAGE_BITMAP, 0, 0,
                    LR_CREATEDIBSECTION));
    out += wsprintfA(out, "CreateDialogParamA ...\r\n");
    save();
    dialog = CreateDialogParamA(self, MAKEINTRESOURCEA(119), NULL, NULL, 0);
    out += wsprintfA(out, "dialog %s\r\n", dialog ? "made" : "failed");
    if (dialog) {
        show("STM_GETIMAGE",
             (HBITMAP)SendDlgItemMessageA(dialog, 1000, STM_GETIMAGE,
                                          IMAGE_BITMAP, 0));
        DestroyWindow(dialog);
    }
    save();
    out += wsprintfA(out, "CreateMappedBitmap ...\r\n");
    save();
    show("CreateMappedBitmap", CreateMappedBitmap(self, 101, 0, NULL, 0));
    show("CreateMappedBitmap 102",
         CreateMappedBitmap(self, 102, 0, NULL, 0));
    show("LoadBitmapA 102", LoadBitmapA(self, MAKEINTRESOURCEA(102)));
    if (found)
        from_file(self, found);
}

void entry(void)
{
    DWORD v = GetVersion();
    BYTE *page;
    int i;
    out = text;
    out += wsprintfA(out, "GetVersion %08lx\r\n", v);
    page = VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    if (page)
        page = VirtualAlloc(page, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    out += wsprintfA(out, "page %s\r\n", page ? "committed" : "missing");
    if (page) {
        out += wsprintfA(out, "IsBadReadPtr after the page: %d\r\n",
                         IsBadReadPtr(page + 0x1000, 1));
        for (i = 0; i < 16; i++)
            page[0x1000 - 16 + i] = rle8[i];
        run("RLE8 at the page end", page + 0x1000 - 16, 8, BI_RLE8, 16);
        run("RLE8 at the page end", page + 0x1000 - 16, 8, BI_RLE8, 0);
        for (i = 0; i < 16; i++)
            page[0x800 + i] = rle8[i];
        fill(page + 0x810, 64, 0xFF);
        run("RLE8 mid-page", page + 0x800, 8, BI_RLE8, 0);
        for (i = 0; i < 16; i++)
            page[0x400 + i] = rle4[i];
        fill(page + 0x410, 64, 0xFF);
        run("RLE4 mid-page", page + 0x400, 4, BI_RLE4, 16);
        run("RLE4 mid-page", page + 0x400, 4, BI_RLE4, 0);
    }
    resources();
    out += wsprintfA(out, "done\r\n");
    save();
    if (!(v & 0x80000000))
        ExitProcess(0);
    ExitWindowsEx(EWX_SHUTDOWN, 0);
    ExitProcess(0);
}
