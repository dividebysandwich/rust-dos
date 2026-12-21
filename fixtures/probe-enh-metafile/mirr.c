/* After PRNWIN.EXE: what BitBlt and StretchBlt give back when the
   target's and the source's sizes are both negative the same way, so
   the copy isn't mirrored, between the kinds of rows16.c and srcrows.c,
   and the error they leave, each in new DCs. Built with Open Watcom's
   wcl386 (MIRR.EXE). Writes C:\EMFPRB\MIRR.TXT. */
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




static void pair(int sk, int tk)
{
    static const char *names[7] = {"mono", "screen-format", "8-bit section", "a window",
                                   "the screen", "a display DC", "the printer"};
    static const int by[][4] = {{-4, 6, -4, 5},  {4, -6, 4, -5}, {-4, -6, -4, -5},
                                {-4, 5, -4, 5},  {-4, 4, -4, 5}, {-5, 5, -4, 5},
                                {-5, 6, -4, 5},  {-8, 9, -4, 5}, {4, 6, 4, 5},
                                {-4, 6, 4, -5}};
    int k, n = wsprintfA(text, "mirr %s to %s:", names[sk], names[tk]);
    for (k = 0; k < 12; k++) {
        HBITMAP sb, tb;
        HDC s = made(sk, 12, &sb, 0), t = made(tk, 16, &tb, 1);
        DOCINFOA doc = {sizeof doc, "mirr", "C:\\EMFPRB\\P.PRN"};
        int r;
        DWORD err;
        if (tk == 6) {
            StartDocA(t, &doc);
            StartPage(t);
        }
        SetLastError(0);
        if (k < 10) {
            int x = by[k][0] < 0 ? 8 : 0, y = by[k][1] < 0 ? 8 : 0;
            int xs = by[k][2] < 0 ? 5 : 1, ys = by[k][3] < 0 ? 6 : 1;
            r = StretchBlt(t, x, y, by[k][0], by[k][1], s, xs, ys, by[k][2], by[k][3], SRCCOPY);
        } else if (k == 10) {
            r = BitBlt(t, 8, 0, -4, 5, s, 1, 1, SRCCOPY);
        } else {
            r = BitBlt(t, 8, 8, -4, -5, s, 1, 1, SRCCOPY);
        }
        err = GetLastError();
        if (k < 10)
            n += wsprintfA(text + n, " %dx%d from %dx%d %d/%lu", by[k][0], by[k][1], by[k][2],
                           by[k][3], r, err);
        else
            n += wsprintfA(text + n, "; BitBlt %s %d/%lu", k == 10 ? "-4x5" : "-4x-5", r, err);
        if (tk == 6)
            AbortDoc(t);
        gone(sk, s, sb, 0);
        gone(tk, t, tb, 1);
    }
    lstrcpyA(text + n, "\r\n");
    put();
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int pairs[][2] = {{0, 0}, {1, 1}, {2, 2}, {2, 1}, {2, 3}, {2, 0},
                                   {0, 2}, {3, 0}, {3, 3}, {1, 6}, {0, 6}, {2, 6}};
    int i;
    file = CreateFileA("C:\\EMFPRB\\MIRR.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, printer \"%s\"\r\n", GetVersion(), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    for (i = 0; i < (int)(sizeof pairs / sizeof pairs[0]); i++)
        pair(pairs[i][0], pairs[i][1]);
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
