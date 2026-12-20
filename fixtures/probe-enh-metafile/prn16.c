/* Win16's BitBlt and StretchBlt into the default printer (on Windows
   98, the HP LaserJet Series II named "Probe printer"): the sizes of srcrows.c, from a
   monochrome bitmap and one of the screen's format. Built with Open
   Watcom's wcl -bt=windows (PRN16.EXE); EDGE.EXE runs it and copies its
   log, C:\EMFPRB\PRN16.TXT, into its own. */
#include <windows.h>

static HFILE file;
static char text[600];

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 5}, {5, 6}, {4, 7}, {4, 5}, {8, 9}};
    OFSTRUCT of;
    HDC p, screen;
    int k, s, n;
    char device[200], *driver, *port;
    file = OpenFile("C:\\EMFPRB\\PRN16.TXT", &of, OF_CREATE | OF_WRITE);
    /* WIN.INI's "device=name,driver,port". */
    GetProfileString("windows", "device", "", device, sizeof device);
    for (driver = device; *driver && *driver != ','; driver++)
        ;
    if (*driver)
        *driver++ = 0;
    for (port = driver; *port && *port != ','; port++)
        ;
    if (*port)
        *port++ = 0;
    p = CreateDC(driver, device, port, NULL);
    wsprintf(text, "prn16 CreateDC %d\r\n", p != 0);
    put();
    if (p) {
        DOCINFO doc;
        doc.cbSize = sizeof doc;
        doc.lpszDocName = "prn16";
        doc.lpszOutput = "C:\\EMFPRB\\P16.PRN";
        /* Two statements, so that StartDoc runs before StartPage. */
        k = StartDoc(p, &doc);
        s = StartPage(p);
        wsprintf(text, "prn16 StartDoc %d StartPage %d\r\n", k, s);
        put();
        screen = GetDC(NULL);
        for (s = 0; s < 2; s++) {
            HDC from = CreateCompatibleDC(screen);
            HBITMAP bm = s ? CreateCompatibleBitmap(screen, 12, 12)
                           : CreateBitmap(12, 12, 1, 1, NULL);
            HBITMAP old = SelectObject(from, bm);
            n = wsprintf(text, "prn16 %s to the printer:", (LPSTR)(s ? "screen-format" : "mono"));
            for (k = 0; k < 7; k++)
                n += wsprintf(text + n, " %dx%d %d", by[k][0], by[k][1],
                              StretchBlt(p, 100, 100, by[k][0], by[k][1], from, 1, 1, 4, 5,
                                         SRCCOPY));
            wsprintf(text + n, "; BitBlt 4x5 %d\r\n", BitBlt(p, 100, 100, 4, 5, from, 1, 1, SRCCOPY));
            put();
            SelectObject(from, old);
            DeleteObject(bm);
            DeleteDC(from);
        }
        ReleaseDC(NULL, screen);
        EndPage(p);
        AbortDoc(p);
        DeleteDC(p);
    }
    lstrcpy(text, "end\r\n");
    put();
    _lclose(file);
    return 0;
}
