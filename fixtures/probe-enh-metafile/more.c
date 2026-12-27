/* After evidence pass 26 on #4509: BitBlt's and StretchBlt's answers
   and errors into the HP LaserJet with no document, before StartPage,
   after Escape(STARTDOC), between EndPage and the next StartPage and
   after EndDoc, on a page in a y-up mapping, and into its information
   context; blits under mappings that flip or scale; the same-way
   negative sizes from the screen, between 24-bit sections, through
   NOTSRCCOPY and with the pixels they draw; PatBlt past 16 bits. Built
   with Open Watcom's wcl386 (MORE.EXE). Writes C:\EMFPRB\MORE.TXT. */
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

/* C:\EMFPRB\MOREP.TXT names each case before it runs, flushed, so a
   run that stops shows where. */
static HANDLE progress;

static void put(void)
{
    DWORD done;
    WriteFile(file, text, lstrlenA(text), &done, NULL);
    FlushFileBuffers(file);
}

static void step(const char *what, int a, int b, int c)
{
    char line[100];
    DWORD done;
    wsprintfA(line, "%s %d %d %d\r\n", what, a, b, c);
    WriteFile(progress, line, lstrlenA(line), &done, NULL);
    FlushFileBuffers(progress);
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




static const char *names[7] = {"mono", "screen-format", "8-bit section", "a window",
                               "the screen", "a display DC", "the printer"};

/* A 24-bit section 12 by 12 in a new memory DC. */
static HDC section24(HBITMAP *bm)
{
    static BITMAPINFOHEADER h;
    void *bits;
    HDC dc = CreateCompatibleDC(NULL);
    memset(&h, 0, sizeof h);
    h.biSize = sizeof h;
    h.biWidth = 12;
    h.biHeight = 12;
    h.biPlanes = 1;
    h.biBitCount = 24;
    *bm = CreateDIBSection(dc, (BITMAPINFO *)&h, DIB_RGB_COLORS, &bits, NULL, 0);
    SelectObject(dc, *bm);
    return dc;
}

/* The printer's cases: StretchBlt 4x6, 4x4, 5x5, 5x6, 3x6, 4x5, 8x9,
   -4x6 and 4x-6 from 4x5, -4x6 from -4x5, 4x6 from 0x5 and 0x6 from 4x5,
   BitBlt 4x5 and 7x9, and PatBlt, from a source of `sk`, each in a new
   printer DC in `state`: 0 no document, 1 after StartDoc, 2 after
   EndPage, 3 after EndDoc, 4 on a page in MM_LOENGLISH (y up), 5 its
   information context, 6 after Escape(STARTDOC), Windows 3.0's way of
   starting a document, with no StartPage. */
static const char *states[7] = {"no document", "before StartPage", "after EndPage",
                                "after EndDoc", "y-up page", "the IC", "Escape STARTDOC"};
static const int by[][4] = {{4, 6, 4, 5},  {4, 4, 4, 5},   {5, 5, 4, 5}, {5, 6, 4, 5},
                            {3, 6, 4, 5},  {4, 5, 4, 5},   {8, 9, 4, 5}, {-4, 6, 4, 5},
                            {4, -6, 4, 5}, {-4, 6, -4, 5}, {4, 6, 0, 5}, {0, 6, 4, 5}};

/* Case `k` in a new printer DC in `state`: its answer and error. */
static void one_case(int state, int sk, int k, char *out)
{
    HBITMAP none, sb;
    HDC p, s;
    DOCINFOA doc = {sizeof doc, "more", "C:\\EMFPRB\\P.PRN"};
    int r;
    DWORD err;
    step("printer", state, sk, k);
    p = state == 5 ? CreateICA(NULL, printer, NULL, NULL) : made(6, 0, &none, 0);
    s = made(sk, 12, &sb, 0);
    if (!p) {
        lstrcpyA(out, " no DC");
        gone(sk, s, sb, 0);
        return;
    }
    if (state >= 1 && state <= 4)
        StartDocA(p, &doc);
    if (state == 2 || state == 4)
        StartPage(p);
    if (state == 2)
        EndPage(p);
    if (state == 3)
        EndDoc(p);
    if (state == 4)
        SetMapMode(p, MM_LOENGLISH);
    if (state == 6)
        Escape(p, STARTDOC, 4, "more", NULL);
    step("blit", state, sk, k);
    SetLastError(0);
    if (k < 12)
        r = StretchBlt(p, 100, state == 4 ? -100 : 100, by[k][0], by[k][1], s, 5, 1, by[k][2],
                       by[k][3], SRCCOPY);
    else if (k == 12)
        r = BitBlt(p, 100, 100, 4, 5, s, 1, 1, SRCCOPY);
    else if (k == 13)
        r = BitBlt(p, 100, 100, 7, 9, s, 0, 0, SRCCOPY);
    else
        r = PatBlt(p, 100, 100, 4, 5, BLACKNESS);
    err = GetLastError();
    step("after", state, sk, k);
    wsprintfA(out, " %d/%lu", r, err);
    if (state == 1 || state == 2 || state == 4 || state == 6)
        AbortDoc(p);
    gone(sk, s, sb, 0);
    DeleteDC(p);
}

/* Case `k` run by a copy of this program ("MORE.EXE c STATE SOURCE
   CASE", which writes its answer to C:\EMFPRB\CASE.TXT). The LaserJet's
   driver faults in some blits between pages and after EndDoc: a copy
   that hasn't ended in 15 seconds is stopped, and the case is logged
   as "fault". */
static void in_child(int state, int sk, int k, char *out)
{
    char line[100];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HANDLE f;
    DWORD got = 0;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    DeleteFileA("C:\\EMFPRB\\CASE.TXT");
    wsprintfA(line, "C:\\EMFPRB\\MORE.EXE c %d %d %d", state, sk, k);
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
    f = CreateFileA("C:\\EMFPRB\\CASE.TXT", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                    0, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, out, 40, &got, NULL);
        CloseHandle(f);
    }
    out[got] = 0;
    if (!got)
        lstrcpyA(out, " fault");
}

static void printer_state(int state, int sk)
{
    int k, n = wsprintfA(text, "more printer %s from %s:", states[state], names[sk]);
    for (k = 0; k < 15; k++) {
        if (k < 12)
            n += wsprintfA(text + n, " %dx%d from %dx%d", by[k][0], by[k][1], by[k][2], by[k][3]);
        else if (k < 14)
            n += wsprintfA(text + n, "; BitBlt %s", k == 12 ? "4x5" : "7x9");
        else
            n += wsprintfA(text + n, "; PatBlt");
        if (state == 2 || state == 3 || state == 6)
            in_child(state, sk, k, text + n);
        else
            one_case(state, sk, k, text + n);
        n += lstrlenA(text + n);
    }
    lstrcpyA(text + n, "\r\n");
    put();
}

/* The copy's side of `in_child`. */
static int child(const char *cmd)
{
    int v[3], i = 0;
    char out[40];
    HANDLE f;
    DWORD done;
    for (cmd += 2; i < 3; i++) {
        v[i] = 0;
        while (*cmd == ' ')
            cmd++;
        while (*cmd >= '0' && *cmd <= '9')
            v[i] = v[i] * 10 + *cmd++ - '0';
    }
    one_case(v[0], v[1], v[2], out);
    f = CreateFileA("C:\\EMFPRB\\CASE.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, out, lstrlenA(out), &done, NULL);
    CloseHandle(f);
    return 0;
}

/* Sizes negative the same way: answers, and whether the pixels are the
   unmirrored copy's, from a source with one white pixel at 1,1. */
static void negatives(void)
{
    static const int pairs[][2] = {{4, 0}, {4, 1}, {0, 0}, {7, 7}, {7, 0}, {0, 7}};
    static const int by[][4] = {{4, 6, 4, 5}, {-4, 6, -4, 5}, {4, -6, 4, -5},
                                {-4, -6, -4, -5}, {5, 5, 4, 5}, {-5, -5, -4, -5}};
    int p, k;
    for (p = 0; p < 6; p++) {
        int sk = pairs[p][0], tk = pairs[p][1];
        int n = wsprintfA(text, "more negative %s to %s:", sk == 7 ? "24-bit section" : names[sk],
                          tk == 7 ? "24-bit section" : names[tk]);
        for (k = 0; k < 6; k++) {
            HBITMAP sb, tb;
            HDC s = sk == 7 ? section24(&sb) : made(sk, 12, &sb, 0);
            HDC t = tk == 7 ? section24(&tb) : made(tk, 16, &tb, 1);
            DWORD sum = 0;
            int r, r2, x, y;
            if (sk != 4) {
                PatBlt(s, 0, 0, 12, 12, BLACKNESS);
                SetPixel(s, 1, 1, RGB(255, 255, 255));
            }
            step("negative", p, k, 0);
            PatBlt(t, 0, 0, 16, 16, BLACKNESS);
            r = StretchBlt(t, by[k][0] < 0 ? 8 : 0, by[k][1] < 0 ? 8 : 0, by[k][0], by[k][1], s,
                           by[k][2] < 0 ? 5 : 1, by[k][3] < 0 ? 6 : 1, by[k][2], by[k][3],
                           SRCCOPY);
            for (y = 0; y < 10; y++)
                for (x = 0; x < 10; x++)
                    sum = sum * 3 + ((GetPixel(t, x, y) & 0xFFFFFF) != 0);
            PatBlt(t, 0, 0, 16, 16, BLACKNESS);
            r2 = StretchBlt(t, by[k][0] < 0 ? 8 : 0, by[k][1] < 0 ? 8 : 0, by[k][0], by[k][1], s,
                            by[k][2] < 0 ? 5 : 1, by[k][3] < 0 ? 6 : 1, by[k][2], by[k][3],
                            NOTSRCCOPY);
            n += wsprintfA(text + n, " %dx%d from %dx%d %d %08lX not %d", by[k][0], by[k][1],
                           by[k][2], by[k][3], r, sum, r2);
            gone(sk, s, sb, 0);
            gone(tk, t, tb, 1);
        }
        lstrcpyA(text + n, "\r\n");
        put();
    }
}

/* Blits with a mapping mode that flips or scales, MM_ANISOTROPIC: the
   target's y flipped, its x flipped, scaled twice, or the source's y
   flipped. Whether the answers go by logical or device sizes. */
static void mapped(void)
{
    static const int pairs[][2] = {{0, 0}, {2, 1}, {0, 6}, {2, 6}};
    static const char *how[4] = {"target y flipped", "target x flipped", "target scaled 2",
                                 "source y flipped"};
    static const int by[][4] = {{4, 6, 4, 5}, {4, 4, 4, 5}, {4, 5, 4, 5}, {-4, 6, -4, 5}};
    int p, m, k;
    for (p = 0; p < 4; p++)
        for (m = 0; m < 4; m++) {
            int sk = pairs[p][0], tk = pairs[p][1];
            int n = wsprintfA(text, "more mapped %s to %s %s:", names[sk], names[tk], how[m]);
            for (k = 0; k < 5; k++) {
                HBITMAP sb, tb;
                HDC s = made(sk, 12, &sb, 0), t = made(tk, 16, &tb, 0), mapped = m == 3 ? s : t;
                DOCINFOA doc = {sizeof doc, "more", "C:\\EMFPRB\\P.PRN"};
                int r;
                DWORD err;
                step("mapped", p, m, k);
                if (!t) {
                    n += wsprintfA(text + n, " no DC");
                    gone(sk, s, sb, 0);
                    continue;
                }
                if (tk == 6) {
                    StartDocA(t, &doc);
                    StartPage(t);
                }
                SetMapMode(mapped, MM_ANISOTROPIC);
                SetWindowExtEx(mapped, 1, 1, NULL);
                SetViewportExtEx(mapped, m == 1 ? -1 : m == 2 ? 2 : 1,
                                 m == 0 || m == 3 ? -1 : m == 2 ? 2 : 1, NULL);
                SetViewportOrgEx(mapped, m == 1 ? 15 : 0, m == 0 ? 15 : m == 3 ? 11 : 0, NULL);
                SetLastError(0);
                if (k < 4)
                    r = StretchBlt(t, 0, 0, by[k][0], by[k][1], s, by[k][2] < 0 ? 5 : 1, 1, by[k][2],
                                   by[k][3], SRCCOPY);
                else
                    r = BitBlt(t, 0, 0, 4, 5, s, 1, 1, SRCCOPY);
                err = GetLastError();
                if (k < 4)
                    n += wsprintfA(text + n, " %dx%d from %dx%d %d/%lu", by[k][0], by[k][1],
                                   by[k][2], by[k][3], r, err);
                else
                    n += wsprintfA(text + n, "; BitBlt 4x5 %d/%lu", r, err);
                if (tk == 6)
                    AbortDoc(t);
                gone(sk, s, sb, 0);
                gone(tk, t, tb, 0);
            }
            lstrcpyA(text + n, "\r\n");
            put();
        }
}

static void patblts(void)
{
    static const LONG xs[] = {65534, 65538, (LONG)0x80000001UL};
    HBITMAP tb;
    HDC t = made(0, 16, &tb, 0);
    int k, x;
    for (k = 0; k < 3; k++) {
        char row[17];
        int r;
        step("PatBlt", k, 0, 0);
        PatBlt(t, 0, 0, 16, 16, WHITENESS);
        r = PatBlt(t, xs[k], 0, 4, 1, BLACKNESS);
        for (x = 0; x < 16; x++)
            row[x] = (GetPixel(t, x, 0) & 0xFFFFFF) ? '1' : '0';
        row[16] = 0;
        wsprintfA(text, "more PatBlt at %ld: %d row %s\r\n", xs[k], r, row);
        put();
    }
    PatBlt(t, 0, 0, 16, 16, WHITENESS);
    k = PatBlt(t, 0, 0, 65539, 1, BLACKNESS);
    {
        char row[17];
        for (x = 0; x < 16; x++)
            row[x] = (GetPixel(t, x, 0) & 0xFFFFFF) ? '1' : '0';
        row[16] = 0;
        wsprintfA(text, "more PatBlt width 65539: %d row %s\r\n", k, row);
        put();
    }
    gone(0, t, tb, 0);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int sources[] = {0, 2, 3, 5}, order[] = {0, 1, 4, 5, 6, 2, 3};
    int i, st;
    if (cmd[0] == 'c' && cmd[1] == ' ') {
        progress = CreateFileA("C:\\EMFPRB\\MOREC.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                               CREATE_ALWAYS, 0, NULL);
        find_printer();
        windows[0] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200, NULL,
                                   NULL, instance, NULL);
        return child(cmd);
    }
    file = CreateFileA("C:\\EMFPRB\\MORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    progress = CreateFileA("C:\\EMFPRB\\MOREP.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                           CREATE_ALWAYS, 0, NULL);
    find_printer();
    wsprintfA(text, "GetVersion %08lX, printer \"%s\"\r\n", GetVersion(), printer);
    put();
    for (i = 0; i < 2; i++)
        windows[i] = CreateWindowA("STATIC", "", WS_POPUP | WS_VISIBLE, 300 * i, 0, 200, 200,
                                   NULL, NULL, instance, NULL);
    negatives();
    patblts();
    mapped();
    /* Escape(STARTDOC), between pages and after EndDoc last, each case
       in a copy of this program (`in_child`). */
    for (st = 0; st < 7; st++)
        for (i = 0; i < 4; i++)
            printer_state(order[st], sources[i]);
    for (i = 0; i < 2; i++)
        DestroyWindow(windows[i]);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    CloseHandle(progress);
    return 0;
}
