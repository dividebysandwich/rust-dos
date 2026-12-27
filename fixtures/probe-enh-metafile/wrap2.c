/* After EDGE.EXE: which of BitBlt's and StretchBlt's other arguments
   Windows 98 keeps 16 bits of (y, the sizes, the source's corner and
   size), and whether the printer draws the blits from a window, the
   screen and a display DC it fails (0, error 87): each on a page of its
   own, whose file is compared with a blank page's and a monochrome
   bitmap's. Built with Open Watcom's wcl386 (WRAP2.EXE). Writes
   C:\EMFPRB\WRAP2.TXT. */
#include <string.h>
#include <windows.h>

static HANDLE file;
static char text[900];
static HWND windows[2];
/* The printer: the default one, else the HP LaserJet Series II as
   emfprb.c installs it (README, "Other desktops and the printer"). */
static char printer[200];

typedef BOOL(WINAPI *ADD_DRIVER)(LPSTR, DWORD, LPBYTE);
typedef HANDLE(WINAPI *ADD_PRINTER)(LPSTR, DWORD, LPBYTE);

static void find_printer(void)
{
    char *c;
    GetProfileStringA("windows", "device", "", printer, sizeof printer);
    for (c = printer; *c && *c != ','; c++)
        ;
    *c = 0;
    if (!printer[0]) {
        HMODULE w = LoadLibraryA("WINSPOOL.DRV");
        ADD_DRIVER add_driver = w ? (ADD_DRIVER)GetProcAddress(w, "AddPrinterDriverA") : NULL;
        ADD_PRINTER add_printer = w ? (ADD_PRINTER)GetProcAddress(w, "AddPrinterA") : NULL;
        DRIVER_INFO_3A info;
        PRINTER_INFO_2A pi;
        HANDLE added;
        if (!add_driver || !add_printer)
            return;
        memset(&info, 0, sizeof info);
        info.cVersion = 0;
        info.pName = "HP LaserJet Series II";
        info.pDriverPath = "HPPCL.DRV";
        info.pDataFile = "HPPCL.DRV";
        info.pConfigFile = "HPPCL.DRV";
        info.pHelpFile = "UNIDRV.HLP";
        info.pDependentFiles = "UNIDRV.DLL\0ICONLIB.DLL\0FINSTALL.DLL\0FINSTALL.HLP\0";
        info.pDefaultDataType = "RAW";
        add_driver(NULL, 3, (LPBYTE)&info);
        memset(&pi, 0, sizeof pi);
        pi.pPrinterName = "Probe printer";
        pi.pPortName = "FILE:";
        pi.pDriverName = "HP LaserJet Series II";
        pi.pPrintProcessor = "WINPRINT";
        pi.pDatatype = "RAW";
        added = add_printer(NULL, 2, (LPBYTE)&pi);
        if (added) {
            lstrcpyA(printer, "Probe printer");
            ClosePrinter(added);
        }
    }
}

static void put(void)
{
    DWORD done;
    WriteFile(file, text, lstrlenA(text), &done, NULL);
}

/* A DC of `kind`: 0 a monochrome bitmap, 1 one of the screen's format,
   2 an 8-bit section, 3 a window, 4 the screen, 5 a display DC, 6 the
   default printer. `which` picks the window. */
static HDC made(int kind, int size, HBITMAP *bm, int which)
{
    HDC screen = GetDC(NULL), dc = NULL;
    *bm = NULL;
    if (kind <= 2) {
        dc = CreateCompatibleDC(screen);
        if (kind == 0) {
            *bm = CreateBitmap(size, size, 1, 1, NULL);
        } else if (kind == 1) {
            *bm = CreateCompatibleBitmap(screen, size, size);
        } else {
            static struct {
                BITMAPINFOHEADER h;
                RGBQUAD c[256];
            } info;
            void *bits;
            int i;
            info.h.biSize = sizeof info.h;
            info.h.biWidth = size;
            info.h.biHeight = size;
            info.h.biPlanes = 1;
            info.h.biBitCount = 8;
            for (i = 0; i < 256; i++)
                info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)i;
            *bm = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &bits, NULL, 0);
        }
        SelectObject(dc, *bm);
    } else if (kind == 3) {
        dc = GetDC(windows[which]);
    } else if (kind == 4) {
        dc = GetDC(NULL);
    } else if (kind == 5) {
        dc = CreateDCA("DISPLAY", NULL, NULL, NULL);
    } else if (printer[0]) {
        dc = CreateDCA(NULL, printer, NULL, NULL);
    }
    ReleaseDC(NULL, screen);
    return dc;
}

static void gone(int kind, HDC dc, HBITMAP bm, int which)
{
    if (kind == 3)
        ReleaseDC(windows[which], dc);
    else if (kind == 4)
        ReleaseDC(NULL, dc);
    else if (dc)
        DeleteDC(dc);
    if (bm)
        DeleteObject(bm);
}



static void cells(HDC dc, int column, char *out)
{
    int i;
    for (i = 0; i < 16; i++)
        out[i] = (GetPixel(dc, column ? 0 : i, column ? i : 0) & 0xFFFFFF) ? '1' : '0';
    out[16] = 0;
}

static void wraps(void)
{
    HBITMAP sb, tb;
    HDC s = made(0, 4, &sb, 0), t = made(0, 16, &tb, 0);
    char row[17];
    int k, r, column;
    for (k = 0; k < 12; k++) {
        const char *what;
        PatBlt(s, 0, 0, 4, 4, BLACKNESS);
        PatBlt(t, 0, 0, 16, 16, WHITENESS);
        SetLastError(0);
        column = 0;
        switch (k) {
        case 0: what = "BitBlt y 65538"; column = 1;
            r = BitBlt(t, 0, 65538, 1, 4, s, 0, 0, SRCCOPY); break;
        case 1: what = "BitBlt y 0x7FFFFFFE"; column = 1;
            r = BitBlt(t, 0, 0x7FFFFFFE, 1, 4, s, 0, 0, SRCCOPY); break;
        case 2: what = "BitBlt source y 65534"; column = 1;
            r = BitBlt(t, 0, 2, 1, 4, s, 0, 65534, SRCCOPY); break;
        case 3: what = "BitBlt width 65539";
            r = BitBlt(t, 0, 0, 65539, 1, s, 0, 0, SRCCOPY); break;
        case 4: what = "BitBlt height 65539"; column = 1;
            r = BitBlt(t, 0, 0, 1, 65539, s, 0, 0, SRCCOPY); break;
        case 5: what = "StretchBlt y 65538"; column = 1;
            r = StretchBlt(t, 0, 65538, 1, 8, s, 0, 0, 1, 4, SRCCOPY); break;
        case 6: what = "StretchBlt width 65544";
            r = StretchBlt(t, 0, 0, 65544, 1, s, 0, 0, 4, 1, SRCCOPY); break;
        case 7: what = "StretchBlt height 65544"; column = 1;
            r = StretchBlt(t, 0, 0, 1, 65544, s, 0, 0, 1, 4, SRCCOPY); break;
        case 8: what = "StretchBlt source x 65536";
            r = StretchBlt(t, 2, 0, 8, 1, s, 65536, 0, 4, 1, SRCCOPY); break;
        case 9: what = "StretchBlt source y 65536"; column = 1;
            r = StretchBlt(t, 0, 2, 1, 8, s, 0, 65536, 1, 4, SRCCOPY); break;
        case 10: what = "StretchBlt source width 65538";
            r = StretchBlt(t, 0, 0, 8, 1, s, 0, 0, 65538, 1, SRCCOPY); break;
        default: what = "StretchBlt source height 65538"; column = 1;
            r = StretchBlt(t, 0, 0, 1, 8, s, 0, 0, 1, 65538, SRCCOPY); break;
        }
        cells(t, column, row);
        wsprintfA(text, "wrap2 %s: %d err %lu %s %s\r\n", what, r, GetLastError(),
                  column ? "column" : "row", row);
        put();
    }
    gone(0, s, sb, 0);
    gone(0, t, tb, 0);
}

static DWORD size_of(const char *name)
{
    HANDLE f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD n;
    if (f == INVALID_HANDLE_VALUE)
        return 0xFFFFFFFF;
    n = GetFileSize(f, NULL);
    CloseHandle(f);
    return n;
}

static DWORD sum_of(const char *name)
{
    static unsigned char buf[4096];
    HANDLE f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD got, sum = 0, i;
    if (f == INVALID_HANDLE_VALUE)
        return 0;
    while (ReadFile(f, buf, sizeof buf, &got, NULL) && got)
        for (i = 0; i < got; i++)
            sum = sum * 31 + buf[i];
    CloseHandle(f);
    return sum;
}

/* One page with nothing (kind -1) or one blit from a source of `kind`
   (as srcrows.c's made() takes them) 600 by 600 from its 200 by 200. */
static void page(int kind, const char *name, const char *file_name)
{
    HBITMAP none, sb = 0;
    HDC p = made(6, 0, &none, 0), s = 0;
    DOCINFOA doc;
    int r = -1;
    DWORD err = 0;
    doc.cbSize = sizeof doc;
    doc.lpszDocName = "wrap2";
    doc.lpszOutput = file_name;
    doc.lpszDatatype = NULL;
    doc.fwType = 0;
    if (!p)
        return;
    StartDocA(p, &doc);
    StartPage(p);
    if (kind >= 0) {
        s = made(kind, 200, &sb, 0);
        if (kind == 0)
            PatBlt(s, 0, 0, 200, 200, BLACKNESS);
        SetLastError(0);
        r = StretchBlt(p, 100, 100, 600, 600, s, 0, 0, 200, 200, SRCCOPY);
        err = GetLastError();
    }
    EndPage(p);
    EndDoc(p);
    if (s)
        gone(kind, s, sb, 0);
    DeleteDC(p);
    wsprintfA(text, "wrap2 page from %s: %d err %lu, file %lu bytes sum %08lX\r\n", name, r,
              err, size_of(file_name), sum_of(file_name));
    put();
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    file = CreateFileA("C:\\EMFPRB\\WRAP2.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, printer \"%s\"\r\n", GetVersion(), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    wraps();
    page(-1, "nothing", "C:\\EMFPRB\\P0.PRN");
    page(0, "a black monochrome bitmap", "C:\\EMFPRB\\P1.PRN");
    page(3, "a window", "C:\\EMFPRB\\P2.PRN");
    page(4, "the screen", "C:\\EMFPRB\\P3.PRN");
    page(5, "a display DC", "C:\\EMFPRB\\P4.PRN");
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
