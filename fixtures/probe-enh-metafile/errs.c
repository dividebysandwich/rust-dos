/* What GetLastError gives after BitBlt and StretchBlt, from #4509's
   EDGE.EXE, which found 87 after some: sequences of calls on fresh DCs
   of each pair of kinds, each started by another kind of call, and on
   the HP LaserJet's pages. Built with Open Watcom's wcl386 (ERRS.EXE).
   Writes C:\EMFPRB\ERRS.TXT. */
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



/* One call of kind `c` from `s` into `t`: 0 StretchBlt growing, 1 at its
   size, 2 shrinking, 3 target mirrored, 4 source mirrored, 5 both, 6
   BitBlt, 7 StretchBlt growing by a pixel. Its answer and error. */
static void one(HDC t, HDC s, int c, char *out)
{
    int r;
    SetLastError(0);
    switch (c) {
    case 0: r = StretchBlt(t, 0, 0, 8, 10, s, 1, 1, 4, 5, SRCCOPY); break;
    case 1: r = StretchBlt(t, 0, 0, 4, 5, s, 1, 1, 4, 5, SRCCOPY); break;
    case 2: r = StretchBlt(t, 0, 0, 2, 2, s, 1, 1, 4, 5, SRCCOPY); break;
    case 3: r = StretchBlt(t, 8, 0, -8, 10, s, 1, 1, 4, 5, SRCCOPY); break;
    case 4: r = StretchBlt(t, 0, 0, 8, 10, s, 5, 1, -4, 5, SRCCOPY); break;
    case 5: r = StretchBlt(t, 8, 0, -8, 10, s, 5, 1, -4, 5, SRCCOPY); break;
    case 6: r = BitBlt(t, 0, 0, 4, 5, s, 1, 1, SRCCOPY); break;
    default: r = StretchBlt(t, 0, 0, 5, 6, s, 1, 1, 4, 5, SRCCOPY); break;
    }
    wsprintfA(out + lstrlenA(out), " %c%d/%lu", "GSHTUBXP"[c], r, GetLastError());
}

static void sequences(void)
{
    static const char *names[4] = {"mono", "screen-format", "8-bit section", "a window"};
    int sk, tk, first, c;
    for (sk = 0; sk < 4; sk++)
        for (tk = 0; tk < 4; tk++)
            for (first = 0; first < 8; first++) {
                HBITMAP sb, tb;
                HDC s = made(sk, 12, &sb, 0), t = made(tk, 16, &tb, 1);
                wsprintfA(text, "errs %s to %s first %c:", names[sk], names[tk],
                          "GSHTUBXP"[first]);
                one(t, s, first, text);
                for (c = 0; c < 8; c++)
                    one(t, s, c, text);
                lstrcatA(text, "\r\n");
                put();
                gone(sk, s, sb, 0);
                gone(tk, t, tb, 1);
            }
}

static void pages(void)
{
    static const char *names[3] = {"mono", "screen-format", "8-bit section"};
    HBITMAP none;
    HDC p = made(6, 0, &none, 0);
    DOCINFOA doc = {sizeof doc, "errs", "C:\\EMFPRB\\P.PRN"};
    int sk, c, page;
    if (!p)
        return;
    StartDocA(p, &doc);
    for (page = 0; page < 2; page++) {
        StartPage(p);
        for (sk = 0; sk < 3; sk++) {
            HBITMAP sb;
            HDC s = made(sk, 12, &sb, 0);
            wsprintfA(text, "errs page %d from %s:", page, names[sk]);
            for (c = 0; c < 8; c++)
                one(p, s, c, text);
            lstrcatA(text, "\r\n");
            put();
            gone(sk, s, sb, 0);
        }
        EndPage(p);
    }
    EndDoc(p);
    DeleteDC(p);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    file = CreateFileA("C:\\EMFPRB\\ERRS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, printer \"%s\"\r\n", GetVersion(), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    sequences();
    pages();
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
