/* How far Windows reads an RLE8 DIB's codes when its biSizeImage is 0.
   Deus Ex's splash is an RLE8 bitmap resource with biSizeImage 0 whose
   codes end, with the end-of-bitmap code, at the end of its image: the
   bytes its plain rows would take run past the image.

   It puts the codes of a 16x4 RLE8 DIB (a run of 16 pixels and the end
   of the line for each row, the last row ending with the end-of-bitmap
   code: 16 bytes, where the plain rows take 64) at the end of a
   committed page whose next page is only reserved, so that a read past
   the end-of-bitmap code faults. With biSizeImage 0 and with 16, it
   calls CreateDIBitmap(CBM_INIT) and reads the bitmap back with
   GetDIBits, then draws the DIB with SetDIBitsToDevice and
   StretchDIBits onto a 24-bit DIB section and reads its pixels. The
   log is saved before each call, so a call that faults leaves the last
   line it began.

   Then it loads the same bitmap as its bitmap resource 101 (rlesz.rc,
   rle.bmp from mkbmp.py, also with biSizeImage 0) through LoadBitmapA,
   LoadImageA and LoadImageA with LR_CREATEDIBSECTION, and through
   dialog 119, whose one item is a static SS_BITMAP control with the
   ordinal 101 as its text, as Deus Ex's splash is: STM_GETIMAGE gives
   the control's bitmap. For each it logs whether there is a bitmap, its
   size, and its rows through GetDIBits. Writes C:\RLESZ\RLESZ.TXT,
   then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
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

static const BYTE codes[16] = {16, 1, 0, 0, 16, 2, 0, 0,
                               16, 3, 0, 0, 16, 4, 0, 1};

struct dib {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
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

static void run(const BYTE *at, DWORD size_image)
{
    struct dib d, back;
    BITMAPINFO plain;
    BYTE got[64], *bits = NULL;
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen);
    HBITMAP bm, section;
    int i, n;
    zero(&d, sizeof d);
    d.h.biSize = sizeof d.h;
    d.h.biWidth = 16;
    d.h.biHeight = 4;
    d.h.biPlanes = 1;
    d.h.biBitCount = 8;
    d.h.biCompression = BI_RLE8;
    d.h.biSizeImage = size_image;
    for (i = 0; i < 256; i++) {
        d.colors[i].rgbRed = d.colors[i].rgbGreen = d.colors[i].rgbBlue =
            (BYTE)(i * 0x30);
    }
    out += wsprintfA(out, "== biSizeImage %lu, codes end at the page end\r\n",
                     size_image);
    out += wsprintfA(out, "CreateDIBitmap: ");
    save();
    bm = CreateDIBitmap(screen, &d.h, CBM_INIT, at, (BITMAPINFO *)&d,
                        DIB_RGB_COLORS);
    out += wsprintfA(out, "%s\r\n", bm ? "made" : "failed");
    save();
    if (bm) {
        back = d;
        back.h.biCompression = BI_RGB;
        back.h.biSizeImage = 0;
        zero(got, sizeof got);
        n = GetDIBits(mem, bm, 0, 4, got, (BITMAPINFO *)&back,
                      DIB_RGB_COLORS);
        out += wsprintfA(out, "GetDIBits %d rows:", n);
        for (i = 0; i < 4; i++)
            out += wsprintfA(out, " %02x", got[i * 16]);
        out += wsprintfA(out, "\r\n");
        DeleteObject(bm);
        save();
    }
    zero(&plain, sizeof plain);
    plain.bmiHeader.biSize = sizeof plain.bmiHeader;
    plain.bmiHeader.biWidth = 16;
    plain.bmiHeader.biHeight = 4;
    plain.bmiHeader.biPlanes = 1;
    plain.bmiHeader.biBitCount = 24;
    plain.bmiHeader.biCompression = BI_RGB;
    section = CreateDIBSection(mem, &plain, DIB_RGB_COLORS, (void **)&bits,
                               NULL, 0);
    if (!section)
        return;
    SelectObject(mem, section);
    out += wsprintfA(out, "SetDIBitsToDevice: ");
    save();
    n = SetDIBitsToDevice(mem, 0, 0, 16, 4, 0, 0, 0, 4, at,
                          (BITMAPINFO *)&d, DIB_RGB_COLORS);
    GdiFlush();
    out += wsprintfA(out, "%d, rows", n);
    section_rows(bits);
    save();
    for (i = 0; i < 16 * 4 * 3; i++)
        bits[i] = 0x11;
    out += wsprintfA(out, "StretchDIBits: ");
    save();
    n = StretchDIBits(mem, 0, 0, 16, 4, 0, 0, 16, 4, at, (BITMAPINFO *)&d,
                      DIB_RGB_COLORS, SRCCOPY);
    GdiFlush();
    out += wsprintfA(out, "%d, rows", n);
    section_rows(bits);
    save();
    DeleteDC(mem);
    DeleteObject(section);
    ReleaseDC(NULL, screen);
}

/* GetObject's size and GetDIBits' first pixel of each row of `bm`. */
static void show(const char *what, HBITMAP bm)
{
    struct dib back;
    BITMAP info;
    BYTE got[64];
    HDC mem;
    int i, n;
    out += wsprintfA(out, "%s: ", what);
    if (!bm) {
        out += wsprintfA(out, "no bitmap, error %lu\r\n", GetLastError());
        save();
        return;
    }
    zero(&info, sizeof info);
    GetObjectA(bm, sizeof info, &info);
    out += wsprintfA(out, "%ldx%ld %d bits", info.bmWidth, info.bmHeight,
                     info.bmBitsPixel);
    zero(&back, sizeof back);
    back.h.biSize = sizeof back.h;
    back.h.biWidth = 16;
    back.h.biHeight = 4;
    back.h.biPlanes = 1;
    back.h.biBitCount = 8;
    back.h.biCompression = BI_RGB;
    zero(got, sizeof got);
    mem = CreateCompatibleDC(NULL);
    n = GetDIBits(mem, bm, 0, 4, got, (BITMAPINFO *)&back, DIB_RGB_COLORS);
    DeleteDC(mem);
    out += wsprintfA(out, ", GetDIBits %d rows:", n);
    for (i = 0; i < 4; i++)
        out += wsprintfA(out, " %02x", got[i * 16]);
    out += wsprintfA(out, "\r\n");
    save();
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
        for (i = 0; i < 16; i++)
            page[0x1000 - 16 + i] = codes[i];
        run(page + 0x1000 - 16, 16);
        run(page + 0x1000 - 16, 0);
    }
    resources();
    out += wsprintfA(out, "done\r\n");
    save();
    if (!(v & 0x80000000))
        ExitProcess(0);
    ExitWindowsEx(EWX_SHUTDOWN, 0);
    ExitProcess(0);
}
