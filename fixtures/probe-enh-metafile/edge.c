/* The cases evidence pass 25 left of #4509's blit answers. (A) BitBlt
   and StretchBlt at coordinates past 16 bits; (B) copies whose source
   starts inside a bitmap and runs back past its left or top edge; (C)
   the HP LaserJet's answers before StartPage, from windows, the screen
   and display DCs, from sections of other depths, through other ROPs,
   with the source mirrored, the last error after them, into its
   information context, and from Win16 (PRN16.EXE, run from here); (D)
   srcrows.c's answers on the 8-, 24- and 32-bit desktops. Built with
   Open Watcom's wcl386 (EDGE.EXE). Writes C:\EMFPRB\EDGE.TXT. */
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


/* Row 0 of a monochrome target's first 16 pixels, 1 where white. */
static void bits16(HDC dc, char *out)
{
    int x;
    for (x = 0; x < 16; x++)
        out[x] = (GetPixel(dc, x, 0) & 0xFFFFFF) ? '1' : '0';
    out[16] = 0;
}

static void wraps(void)
{
    static const LONG xs[] = {40000, 65534, 65538, -65534, 0x7FFFFFFE, (LONG)0x80000001UL,
                              (LONG)0x80000002UL};
    HBITMAP sb, tb;
    HDC s = made(0, 4, &sb, 0), t = made(0, 16, &tb, 0);
    char row[17];
    int k, how, r;
    PatBlt(s, 0, 0, 4, 4, BLACKNESS);
    for (k = 0; k < (int)(sizeof xs / sizeof xs[0]); k++)
        for (how = 0; how < 4; how++) {
            PatBlt(t, 0, 0, 16, 16, WHITENESS);
            SetLastError(0);
            if (how == 0)
                r = BitBlt(t, xs[k], 0, 4, 1, s, 0, 0, SRCCOPY);
            else if (how == 1)
                r = StretchBlt(t, xs[k], 0, 4, 1, s, 0, 0, 4, 1, SRCCOPY);
            else if (how == 2)
                r = BitBlt(t, 2, 0, 4, 1, s, xs[k], 0, SRCCOPY);
            else
                r = StretchBlt(t, xs[k], 0, 8, 1, s, 0, 0, 4, 1, SRCCOPY);
            bits16(t, row);
            wsprintfA(text, "edge wrap %s at %ld: %d err %lu row %s\r\n",
                      how == 0 ? "BitBlt" : how == 1 ? "StretchBlt 4 to 4"
                              : how == 2 ? "BitBlt from source x" : "StretchBlt 4 to 8",
                      xs[k], r, GetLastError(), row);
            put();
        }
    gone(0, s, sb, 0);
    gone(0, t, tb, 0);
}

/* A source 4 by 4, pixels (0,0) and (2,0) and (0,2) white, the rest
   black, of kind `sk`; copied into a white monochrome 16 by 16 bitmap. */
static void back(int sk, const char *name)
{
    static const int cases[][4] = {{2, 0, -8, 1}, {3, 0, -8, 1}, {0, 2, 1, -8}, {0, 3, 1, -8},
                                   {1, 0, -4, 1}, {2, 0, -3, 1}};
    HBITMAP sb, tb;
    HDC s = made(sk, 4, &sb, 0), t = made(0, 16, &tb, 0);
    char row[17];
    int k, r, i;
    for (k = 0; k < 6; k++) {
        const int *c = cases[k];
        int down = c[2] == 1;
        PatBlt(s, 0, 0, 4, 4, BLACKNESS);
        SetPixel(s, 0, 0, RGB(255, 255, 255));
        SetPixel(s, 2, 0, RGB(255, 255, 255));
        SetPixel(s, 0, 2, RGB(255, 255, 255));
        PatBlt(t, 0, 0, 16, 16, WHITENESS);
        SetLastError(0);
        if (down)
            r = StretchBlt(t, 0, 0, 1, 8, s, c[0], c[1], 1, c[3], SRCCOPY);
        else
            r = StretchBlt(t, 0, 0, -c[2], 1, s, c[0], c[1], c[2], 1, SRCCOPY);
        for (i = 0; i < 16; i++)
            row[i] = (GetPixel(t, down ? 0 : i, down ? i : 0) & 0xFFFFFF) ? '1' : '0';
        row[16] = 0;
        wsprintfA(text, "edge back %s from %d,%d by %d,%d: %d err %lu %s %s\r\n", name, c[0],
                  c[1], c[2], c[3], r, GetLastError(), down ? "column" : "row", row);
        put();
    }
    gone(sk, s, sb, 0);
    gone(0, t, tb, 0);
}

/* A DC of `kind` for the printer cases: 0 mono, 1 screen-format, 2 an
   8-bit section, 3 a window, 4 the screen, 5 a display DC, 7 a 1-bit,
   8 a 24-bit, 9 a 32-bit section. */
static HDC source(int kind, HBITMAP *bm)
{
    if (kind < 7)
        return made(kind, 12, bm, 0);
    {
        static struct {
            BITMAPINFOHEADER h;
            RGBQUAD c[2];
        } info;
        void *bits;
        HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
        memset(&info, 0, sizeof info);
        info.h.biSize = sizeof info.h;
        info.h.biWidth = 12;
        info.h.biHeight = 12;
        info.h.biPlanes = 1;
        info.h.biBitCount = kind == 7 ? 1 : kind == 8 ? 24 : 32;
        info.c[1].rgbRed = info.c[1].rgbGreen = info.c[1].rgbBlue = 255;
        *bm = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &bits, NULL, 0);
        SelectObject(dc, *bm);
        ReleaseDC(NULL, screen);
        return dc;
    }
}

static void into_printer(HDC p, int sk, const char *name, DWORD rop, int mirrored)
{
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 6}, {4, 7}, {4, 5}, {8, 9}};
    HBITMAP sb;
    HDC s = source(sk, &sb);
    int k, n = wsprintfA(text, "edge printer from %s rop %06lX%s:", name, rop,
                         mirrored ? " source mirrored" : "");
    for (k = 0; k < 6; k++) {
        int r;
        SetLastError(0);
        if (mirrored)
            r = StretchBlt(p, 100, 100, by[k][0], by[k][1], s, 5, 1, -4, 5, rop);
        else
            r = StretchBlt(p, 100, 100, by[k][0], by[k][1], s, 1, 1, 4, 5, rop);
        n += wsprintfA(text + n, " %dx%d %d/%lu", by[k][0], by[k][1], r, GetLastError());
    }
    SetLastError(0);
    n += wsprintfA(text + n, "; BitBlt 4x5 %d", BitBlt(p, 100, 100, 4, 5, s, 1, 1, rop));
    n += wsprintfA(text + n, "/%lu\r\n", GetLastError());
    put();
    gone(sk, s, sb, 0);
}

static void printer_cases(HINSTANCE instance)
{
    static const char *names[10] = {"mono", "screen-format", "8-bit section", "a window",
                                    "the screen", "a display DC", "", "1-bit section",
                                    "24-bit section", "32-bit section"};
    HBITMAP none;
    HDC p = made(6, 0, &none, 0), ic;
    DOCINFOA doc = {sizeof doc, "edge", "C:\\EMFPRB\\P.PRN"};
    int k;
    if (!p) {
        lstrcpyA(text, "edge printer: no DC\r\n");
        put();
        return;
    }
    wsprintfA(text, "edge printer StartDoc %d\r\n", StartDocA(p, &doc));
    put();
    /* Between StartDoc and StartPage. */
    into_printer(p, 0, "mono before StartPage", SRCCOPY, 0);
    into_printer(p, 2, "8-bit section before StartPage", SRCCOPY, 0);
    StartPage(p);
    for (k = 0; k <= 9; k++)
        if (k != 6)
            into_printer(p, k, names[k], SRCCOPY, 0);
    into_printer(p, 0, "mono", NOTSRCCOPY, 0);
    into_printer(p, 0, "mono", SRCAND, 0);
    into_printer(p, 0, "mono", SRCPAINT, 0);
    into_printer(p, 2, "8-bit section", NOTSRCCOPY, 0);
    into_printer(p, 0, "mono", SRCCOPY, 1);
    into_printer(p, 2, "8-bit section", SRCCOPY, 1);
    EndPage(p);
    EndDoc(p);
    DeleteDC(p);
    ic = CreateICA(NULL, printer, NULL, NULL);
    wsprintfA(text, "edge printer IC %d\r\n", ic != NULL);
    put();
    if (ic) {
        into_printer(ic, 0, "mono into the IC", SRCCOPY, 0);
        into_printer(ic, 2, "8-bit section into the IC", SRCCOPY, 0);
        DeleteDC(ic);
    }
    {
        /* PRN16.EXE: the same from Win16, waited for by its log. */
        UINT r = WinExec("C:\\EMFPRB\\PRN16.EXE", SW_SHOW);
        HANDLE f = INVALID_HANDLE_VALUE;
        char buf[2048];
        DWORD got = 0;
        int i;
        wsprintfA(text, "edge WinExec PRN16 %u\r\n", r);
        put();
        for (i = 0; i < 600 && r > 31; i++) {
            Sleep(100);
            f = CreateFileA("C:\\EMFPRB\\PRN16.TXT", GENERIC_READ, FILE_SHARE_READ, NULL,
                            OPEN_EXISTING, 0, NULL);
            if (f != INVALID_HANDLE_VALUE) {
                ReadFile(f, buf, sizeof buf - 1, &got, NULL);
                CloseHandle(f);
                buf[got] = 0;
                if (strstr(buf, "end\r\n"))
                    break;
            }
        }
        buf[got] = 0;
        lstrcpynA(text, got ? buf : "edge PRN16: no log\r\n", sizeof text);
        put();
    }
    (void)instance;
}

static void rows_at_depth(void)
{
    static const int depths[3] = {8, 24, 32};
    static const int pairs[][2] = {{0, 0}, {1, 1}, {2, 1}, {2, 3}, {3, 0}, {2, 2}};
    static const char *names[4] = {"mono", "screen-format", "8-bit section", "a window"};
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 5}, {3, 5}, {5, 6}, {3, 4},
                                {5, 4}, {3, 6}, {4, 7}, {6, 5}, {4, 5}, {8, 9}};
    int d, p, k, n;
    for (d = 0; d < 3; d++) {
        DEVMODEA mode;
        LONG r;
        HDC screen;
        memset(&mode, 0, sizeof mode);
        mode.dmSize = sizeof mode;
        mode.dmBitsPerPel = depths[d];
        mode.dmFields = DM_BITSPERPEL;
        r = ChangeDisplaySettingsA(&mode, 0);
        screen = GetDC(NULL);
        wsprintfA(text, "edge depth %d: %ld, now %d\r\n", depths[d], r,
                  GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(NULL, screen);
        put();
        if (r != DISP_CHANGE_SUCCESSFUL)
            continue;
        for (p = 0; p < 6; p++) {
            HBITMAP sb, tb;
            int sk = pairs[p][0], tk = pairs[p][1];
            HDC s = made(sk, 12, &sb, 0), t = made(tk, 16, &tb, 1);
            n = wsprintfA(text, "edge depth %d %s to %s:", depths[d], names[sk], names[tk]);
            for (k = 0; k < 12; k++)
                n += wsprintfA(text + n, " %dx%d %d", by[k][0], by[k][1],
                               StretchBlt(t, 0, 0, by[k][0], by[k][1], s, 1, 1, 4, 5, SRCCOPY));
            n += wsprintfA(text + n, "; mirrored 4x6 %d; BitBlt 4x5 %d, 7x9 %d\r\n",
                           StretchBlt(t, 4, 0, -4, 6, s, 1, 1, 4, 5, SRCCOPY),
                           BitBlt(t, 0, 0, 4, 5, s, 1, 1, SRCCOPY),
                           BitBlt(t, 0, 0, 7, 9, s, 0, 0, SRCCOPY));
            put();
            gone(sk, s, sb, 0);
            gone(tk, t, tb, 1);
        }
    }
    ChangeDisplaySettingsA(NULL, 0);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    file = CreateFileA("C:\\EMFPRB\\EDGE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, printer \"%s\"\r\n", GetVersion(), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    wraps();
    back(0, "mono");
    back(1, "screen-format");
    printer_cases(instance);
    rows_at_depth();
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
