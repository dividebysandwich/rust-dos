/* Win16 GDI: the pens of tests/conformance16/wine/gdi/pen.c's
   test_logpen, made by CreatePen and CreatePenIndirect, and what
   GetObject gives for them: its return value and the LOGPEN's bytes it
   wrote into a buffer filled with B0, for buffers of 2, 10 (a LOGPEN)
   and 40 bytes, and whether a PS_NULL pen is the stock NULL_PEN. Win32's
   are extpen.c's. Writes C:\EXTPEN\PEN16.TXT. */
#include <windows.h>
#include <string.h>

static HFILE file;
static char text[256];

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

static void report(const char *how, int style, int width, HPEN pen)
{
    static const int sizes[3] = {2, 10, 40};
    unsigned char buf[40];
    int s, i, n, r;
    n = wsprintf(text, "%s style %d width %d: %s stock-null %d;", (LPSTR)how, style, width,
                 (LPSTR)(pen ? "pen" : "no pen"), pen == GetStockObject(NULL_PEN));
    for (s = 0; pen && s < 3; s++) {
        memset(buf, 0xB0, sizeof buf);
        r = GetObject(pen, sizes[s], buf);
        n += wsprintf(text + n, " %d: %d", sizes[s], r);
        for (i = 0; i < 12; i++)
            n += wsprintf(text + n, " %02X", buf[i]);
        n += wsprintf(text + n, ";");
    }
    lstrcpy(text + n, "\r\n");
    put();
    if (pen)
        DeleteObject(pen);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int pens[10][2] = {{PS_SOLID, -123}, {PS_SOLID, 0}, {PS_SOLID, 123},
                                    {PS_DASH, 123},   {PS_DOT, 123}, {PS_DASHDOT, 123},
                                    {PS_DASHDOTDOT, 123}, {PS_NULL, -123}, {PS_NULL, 123},
                                    {PS_INSIDEFRAME, 123}};
    OFSTRUCT of;
    LOGPEN lp;
    int i;
    file = OpenFile("C:\\EXTPEN\\PEN16.TXT", &of, OF_CREATE | OF_WRITE);
    wsprintf(text, "GetVersion %08lX\r\n", GetVersion());
    put();
    for (i = 0; i < 10; i++) {
        lp.lopnStyle = pens[i][0];
        lp.lopnWidth.x = pens[i][1];
        lp.lopnWidth.y = 11;
        lp.lopnColor = RGB(0x12, 0x34, 0x56);
        report("CreatePenIndirect", pens[i][0], pens[i][1], CreatePenIndirect(&lp));
        report("CreatePen", pens[i][0], pens[i][1],
               CreatePen(pens[i][0], pens[i][1], RGB(0x12, 0x34, 0x56)));
    }
    lstrcpy(text, "done\r\n");
    put();
    _lclose(file);
    return 0;
}
