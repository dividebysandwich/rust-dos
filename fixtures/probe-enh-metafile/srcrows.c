/* What BitBlt and StretchBlt give back from a window, the screen and a
   display DC into a monochrome bitmap, one of the screen's format, an
   8-bit section, a window and the screen, and from the first three into
   the default printer: the sizes of rows16.c. Built with Open Watcom's
   wcl386 for Win32 (SRCROWS.EXE). Writes C:\EMFPRB\SRCROWS.TXT. */
#include <windows.h>

static HANDLE file;
static char text[600];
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

static void sizes(int sk, int tk)
{
    static const char *names[7] = {"mono",   "screen-format", "8-bit section", "a window",
                                   "the screen", "a display DC", "the printer"};
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 5}, {3, 5}, {5, 6}, {3, 4},
                                {5, 4}, {3, 6}, {4, 7}, {6, 5}, {4, 5}, {8, 9}};
    HBITMAP sb, tb;
    HDC s = made(sk, 12, &sb, 0), t = made(tk, 16, &tb, 1);
    int k, n;
    if (!s || !t) {
        wsprintfA(text, "srcrows %s to %s: no DC\r\n", names[sk], names[tk]);
        put();
    } else {
        if (tk == 6)
            StartPage(t);
        n = wsprintfA(text, "srcrows %s to %s:", names[sk], names[tk]);
        for (k = 0; k < 12; k++)
            n += wsprintfA(text + n, " %dx%d %d", by[k][0], by[k][1],
                           StretchBlt(t, 0, 0, by[k][0], by[k][1], s, 1, 1, 4, 5, SRCCOPY));
        n += wsprintfA(text + n, "; mirrored 4x6 %d; BitBlt 4x5 %d, 7x9 %d\r\n",
                       StretchBlt(t, 4, 0, -4, 6, s, 1, 1, 4, 5, SRCCOPY),
                       BitBlt(t, 0, 0, 4, 5, s, 1, 1, SRCCOPY), BitBlt(t, 0, 0, 7, 9, s, 0, 0, SRCCOPY));
        put();
        if (tk == 6)
            EndPage(t);
    }
    gone(sk, s, sb, 0);
    gone(tk, t, tb, 1);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    int s, t, i;
    file = CreateFileA("C:\\EMFPRB\\SRCROWS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, bits %d, printer \"%s\"\r\n", GetVersion(),
              GetDeviceCaps(GetDC(NULL), BITSPIXEL), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    for (s = 3; s <= 5; s++)
        for (t = 0; t <= 4; t++)
            sizes(s, t);
    for (s = 0; s <= 2; s++)
        sizes(s, 6);
    {
        /* A printer job's DC as the target needs StartDoc first. */
        HBITMAP none;
        HDC p = made(6, 0, &none, 0);
        if (p) {
            DOCINFOA doc = {sizeof doc, "srcrows", "C:\\EMFPRB\\P.PRN"};
            int r = StartDocA(p, &doc);
            wsprintfA(text, "srcrows StartDoc %d\r\n", r);
            put();
            if (r > 0) {
                for (s = 0; s <= 2; s++) {
                    HBITMAP sb;
                    HDC src = made(s, 12, &sb, 0);
                    int n = wsprintfA(text, "srcrows %d to the printer in a job:", s);
                    StartPage(p);
                    n += wsprintfA(text + n, " 4x6 %d 5x5 %d 8x9 %d; BitBlt 4x5 %d\r\n",
                                   StretchBlt(p, 0, 0, 4, 6, src, 1, 1, 4, 5, SRCCOPY),
                                   StretchBlt(p, 0, 0, 5, 5, src, 1, 1, 4, 5, SRCCOPY),
                                   StretchBlt(p, 0, 0, 8, 9, src, 1, 1, 4, 5, SRCCOPY),
                                   BitBlt(p, 0, 0, 4, 5, src, 1, 1, SRCCOPY));
                    put();
                    EndPage(p);
                    gone(s, src, sb, 0);
                }
                AbortDoc(p);
            }
            DeleteDC(p);
        }
    }
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
