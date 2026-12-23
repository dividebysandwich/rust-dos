/* What BitBlt and StretchBlt give back into a colour printer, the Canon
 * Bubble-Jet BJC-4000 of Windows 98 SE's own cabinets, installed as
 * emfprb.c's colour_printer does (README, "PRNCOL.EXE"): the cases of
 * MORE.EXE's printer states and PRNROWS.EXE's sizes, from a monochrome
 * bitmap, a bitmap of the screen's format, an 8-bit section, a window,
 * the screen and a display DC, each blit in a new printer DC. On a page
 * each blit is a print job of its own to a file, whose size and a sum of
 * its bytes it logs, against a job of a blank page. Where there is no
 * AddPrinterDriverA (the emulator) it uses the default printer. Built
 * with MinGW-w64 (build.sh). Writes C:\PRNCOL\PRNCOL.TXT, then "done". */
#include <windows.h>

static HANDLE file;
static char text[1400];
static HWND window;
static char printer[200];

typedef BOOL(WINAPI *ADD_DRIVER)(LPSTR, DWORD, LPBYTE);
typedef HANDLE(WINAPI *ADD_PRINTER)(LPSTR, DWORD, LPBYTE);

static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static void put(void)
{
    DWORD done;
    WriteFile(file, text, lstrlenA(text), &done, NULL);
    FlushFileBuffers(file);
}

/* The Canon, added as emfprb.c adds it, else the default printer. */
static void find_printer(int add)
{
    HMODULE w = LoadLibraryA("WINSPOOL.DRV");
    ADD_DRIVER add_driver = w ? (ADD_DRIVER)GetProcAddress(w, "AddPrinterDriverA") : NULL;
    ADD_PRINTER add_printer = w ? (ADD_PRINTER)GetProcAddress(w, "AddPrinterA") : NULL;
    DRIVER_INFO_3A info;
    PRINTER_INFO_2A pi;
    HANDLE added;
    char *c;
    if (!add_driver || !add_printer) {
        GetProfileStringA("windows", "device", "", printer, sizeof printer);
        for (c = printer; *c && *c != ','; c++)
            ;
        *c = 0;
        return;
    }
    lstrcpyA(printer, "Colour probe printer");
    if (!add)
        return;
    zero(&info, sizeof info);
    info.pName = "Canon Bubble-Jet BJC-4000";
    info.pDriverPath = "CANON800.DRV";
    info.pDataFile = "CANON800.DRV";
    info.pConfigFile = "CANON800.DRV";
    info.pHelpFile = "UNIDRV.HLP";
    info.pDependentFiles = "UNIDRV.DLL\0DMCOLOR.DLL\0ICONLIB.DLL\0";
    info.pDefaultDataType = "RAW";
    SetLastError(0);
    wsprintfA(text, "colour printer AddPrinterDriver: %d err %lu\r\n",
              add_driver(NULL, 3, (LPBYTE)&info), GetLastError());
    put();
    zero(&pi, sizeof pi);
    pi.pPrinterName = printer;
    pi.pPortName = "FILE:";
    pi.pDriverName = "Canon Bubble-Jet BJC-4000";
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    SetLastError(0);
    added = add_printer(NULL, 2, (LPBYTE)&pi);
    wsprintfA(text, "colour printer AddPrinter: %d err %lu\r\n", added != 0, GetLastError());
    put();
    if (added)
        ClosePrinter(added);
}

/* A DC of `kind`: 0 a monochrome bitmap, 1 one of the screen's format,
 * 2 an 8-bit section, 3 the window, 4 the screen, 5 a display DC, 6 the
 * printer. The bitmaps are 12 by 12 and black. */
static HDC made(int kind, HBITMAP *bm)
{
    HDC screen = GetDC(NULL), dc = NULL;
    *bm = NULL;
    if (kind <= 2) {
        dc = CreateCompatibleDC(screen);
        if (kind == 0) {
            *bm = CreateBitmap(12, 12, 1, 1, NULL);
        } else if (kind == 1) {
            *bm = CreateCompatibleBitmap(screen, 12, 12);
        } else {
            static struct {
                BITMAPINFOHEADER h;
                RGBQUAD c[256];
            } info;
            void *bits;
            int i;
            info.h.biSize = sizeof info.h;
            info.h.biWidth = 12;
            info.h.biHeight = 12;
            info.h.biPlanes = 1;
            info.h.biBitCount = 8;
            for (i = 0; i < 256; i++)
                info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)i;
            *bm = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &bits, NULL, 0);
        }
        SelectObject(dc, *bm);
        PatBlt(dc, 0, 0, 12, 12, BLACKNESS);
    } else if (kind == 3) {
        dc = GetDC(window);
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

static void gone(int kind, HDC dc, HBITMAP bm)
{
    if (kind == 3)
        ReleaseDC(window, dc);
    else if (kind == 4)
        ReleaseDC(NULL, dc);
    else if (dc)
        DeleteDC(dc);
    if (bm)
        DeleteObject(bm);
}

/* The bytes of `path`: their count and a sum. */
static void measure(const char *path, DWORD *size, DWORD *sum)
{
    HANDLE f = CreateFileA(path, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    static BYTE buf[4096];
    DWORD n, i;
    *size = *sum = 0;
    if (f == INVALID_HANDLE_VALUE)
        return;
    while (ReadFile(f, buf, sizeof buf, &n, NULL) && n) {
        for (i = 0; i < n; i++)
            *sum = *sum * 31 + buf[i];
        *size += n;
    }
    CloseHandle(f);
}

static const char *names[6] = {"mono",     "screen-format", "8-bit section",
                               "a window", "the screen",    "a display DC"};
/* The states: 0 no document, 1 after StartDoc, 2 on a page (each blit a
 * job of its own, printed to a file), 3 after EndPage, 4 after EndDoc,
 * 5 after Escape(STARTDOC), 6 on a page in MM_LOENGLISH (y up, printed
 * as 2 is), 7 the printer's information context. */
#define STATES 8
static const char *states[STATES] = {
    "no document",  "before StartPage", "on a page",       "after EndPage",
    "after EndDoc", "Escape STARTDOC",  "on a y-up page", "the IC"};
/* StretchBlt's target and source sizes; then BitBlt 4x5 and 7x9. */
#define STRETCHES 17
static const int by[STRETCHES][4] = {
    {4, 6, 4, 5},  {4, 4, 4, 5},  {5, 5, 4, 5},   {3, 5, 4, 5},  {5, 6, 4, 5}, {3, 4, 4, 5},
    {5, 4, 4, 5},  {3, 6, 4, 5},  {4, 7, 4, 5},   {6, 5, 4, 5},  {4, 5, 4, 5}, {8, 9, 4, 5},
    {-4, 6, 4, 5}, {4, -6, 4, 5}, {-4, 6, -4, 5}, {4, 6, 0, 5},  {0, 6, 4, 5}};
#define CASES (STRETCHES + 2)

static const char *path = "C:\\PRNCOL\\P.PRN";

/* Case `k` (-1 nothing) from a source of `sk` into a new printer DC in
 * `state`: its answer and error, and on a page the file's size and sum. */
static void one_case(int state, int sk, int k, char *out)
{
    HBITMAP none, sb;
    HDC p, s;
    DOCINFOA doc;
    DWORD err, size, sum;
    int r = -1;
    zero(&doc, sizeof doc);
    doc.cbSize = sizeof doc;
    doc.lpszDocName = "prncol";
    doc.lpszOutput = path;
    p = state == 7 ? CreateICA(NULL, printer, NULL, NULL) : made(6, &none);
    s = made(sk, &sb);
    if (!p || !s) {
        lstrcpyA(out, " no DC");
        gone(sk, s, sb);
        if (p)
            DeleteDC(p);
        return;
    }
    DeleteFileA(path);
    if ((state >= 1 && state <= 4) || state == 6)
        StartDocA(p, &doc);
    if ((state >= 2 && state <= 4) || state == 6)
        StartPage(p);
    if (state == 6)
        SetMapMode(p, MM_LOENGLISH);
    if (state == 3 || state == 4)
        EndPage(p);
    if (state == 4)
        EndDoc(p);
    if (state == 5)
        Escape(p, STARTDOC, 6, "prncol", NULL);
    SetLastError(0);
    if (k >= 0 && k < STRETCHES)
        r = StretchBlt(p, 100, state == 6 ? -100 : 100, by[k][0], by[k][1], s, 5, 1, by[k][2],
                       by[k][3], SRCCOPY);
    else if (k == STRETCHES)
        r = BitBlt(p, 100, state == 6 ? -100 : 100, 4, 5, s, 1, 1, SRCCOPY);
    else if (k == STRETCHES + 1)
        r = BitBlt(p, 100, state == 6 ? -100 : 100, 7, 9, s, 0, 0, SRCCOPY);
    err = GetLastError();
    if (state == 2 || state == 6) {
        EndPage(p);
        EndDoc(p);
        DeleteDC(p);
        p = NULL;
        measure(path, &size, &sum);
        if (k < 0)
            wsprintfA(out, " %lu bytes sum %08lX", size, sum);
        else
            wsprintfA(out, " %d/%lu %lu %08lX", r, err, size, sum);
    } else {
        wsprintfA(out, " %d/%lu", r, err);
        if (state == 1 || state == 3 || state == 5)
            AbortDoc(p);
    }
    gone(sk, s, sb);
    if (p)
        DeleteDC(p);
}

/* Case `k` run by a copy of this program ("PRNCOL.EXE c STATE SOURCE
 * CASE", which writes its answer to C:\PRNCOL\CASE.TXT), for the states
 * a LaserJet's driver faults in (MORE.EXE): a copy that hasn't ended in
 * 15 seconds is stopped, and the case is logged as "fault". */
static void in_child(int state, int sk, int k, char *out)
{
    char line[100], self[MAX_PATH];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HANDLE f;
    DWORD got = 0;
    zero(&si, sizeof si);
    si.cb = sizeof si;
    DeleteFileA("C:\\PRNCOL\\CASE.TXT");
    GetModuleFileNameA(NULL, self, sizeof self);
    wsprintfA(line, "%s c %d %d %d", self, state, sk, k);
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        lstrcpyA(out, " no copy");
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 15000) != WAIT_OBJECT_0) {
        TerminateProcess(pi.hProcess, 1);
        WaitForSingleObject(pi.hProcess, 5000);
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    f = CreateFileA("C:\\PRNCOL\\CASE.TXT", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                    0, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, out, 60, &got, NULL);
        CloseHandle(f);
    }
    out[got] = 0;
    if (!got)
        lstrcpyA(out, " fault");
}

static void printer_state(int state, int sk)
{
    int k, n = wsprintfA(text, "prncol %s from %s:", states[state], names[sk]);
    if (state == 2 || state == 6) {
        n += wsprintfA(text + n, " blank");
        one_case(state, sk, -1, text + n);
        n += lstrlenA(text + n);
        n += wsprintfA(text + n, ";");
    }
    for (k = 0; k < CASES; k++) {
        if (k < STRETCHES)
            n += wsprintfA(text + n, " %dx%d from %dx%d", by[k][0], by[k][1], by[k][2], by[k][3]);
        else
            n += wsprintfA(text + n, "; BitBlt %s", k == STRETCHES ? "4x5" : "7x9");
        if (state >= 3 && state <= 5)
            in_child(state, sk, k, text + n);
        else
            one_case(state, sk, k, text + n);
        n += lstrlenA(text + n);
    }
    lstrcpyA(text + n, "\r\n");
    put();
}

static void make_window(void)
{
    MSG msg;
    window = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200, NULL, NULL,
                           GetModuleHandleA(NULL), NULL);
    UpdateWindow(window);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
}

/* The copy's side of `in_child`: the numbers after " c ". */
static void child(const char *cmd)
{
    int v[3], i;
    char out[80];
    HANDLE f;
    DWORD done;
    for (i = 0; i < 3; i++) {
        v[i] = 0;
        while (*cmd == ' ')
            cmd++;
        while (*cmd >= '0' && *cmd <= '9')
            v[i] = v[i] * 10 + *cmd++ - '0';
    }
    /* A fault in the driver ends the copy without Windows 98's
     * system-modal "An error has occurred in your program" box, which
     * stops every program until someone clicks it. */
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    find_printer(0);
    make_window();
    one_case(v[0], v[1], v[2], out);
    f = CreateFileA("C:\\PRNCOL\\CASE.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, out, lstrlenA(out), &done, NULL);
    CloseHandle(f);
}

void start(void)
{
    const char *cmd = GetCommandLineA(), *c;
    int s, state;
    HBITMAP none;
    HDC p;
    for (c = cmd; *c; c++)
        if (c[0] == ' ' && c[1] == 'c' && c[2] == ' ') {
            child(c + 3);
            ExitProcess(0);
        }
    CreateDirectoryA("C:\\PRNCOL", NULL);
    file = CreateFileA("C:\\PRNCOL\\PRNCOL.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(text, "GetVersion %08lX\r\n", GetVersion());
    put();
    find_printer(1);
    make_window();
    p = made(6, &none);
    wsprintfA(text, "printer \"%s\" DC %d caps: technology %d bits %d planes %d raster %X\r\n",
              printer, p != NULL, p ? GetDeviceCaps(p, TECHNOLOGY) : 0,
              p ? GetDeviceCaps(p, BITSPIXEL) : 0, p ? GetDeviceCaps(p, PLANES) : 0,
              p ? GetDeviceCaps(p, RASTERCAPS) : 0);
    put();
    if (p)
        DeleteDC(p);
    for (state = 0; state < STATES; state++)
        for (s = 0; s < 6; s++)
            printer_state(state, s);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    ExitProcess(0);
}
