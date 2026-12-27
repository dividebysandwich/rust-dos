/* Win16 GDI: what BitBlt and StretchBlt give back, as emfprb.c's
   "rule32" and "rule34" lines record for Win32: between monochrome
   bitmaps and bitmaps of the screen's format, stretches within one
   pixel of the source and others, and from a DIB section (16-bit GDI's
   CREATEDIBSECTION, looked up by name) into a bitmap of the screen's
   format and a window. #4509 sends Win16's calls to Win32's code.
   Writes C:\EMFPRB\ROWS16.TXT. */
#include <windows.h>

typedef HBITMAP(FAR PASCAL *SECTION)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *, DWORD,
                                     DWORD);

static HFILE file;
static char text[400];

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

/* A memory DC holding a bitmap of `kind`, `w` by `h`: 0 monochrome, 1
   of the screen's format, 2 an 8-bit DIB section. */
static HDC made(int kind, int w, int h, HBITMAP *bm, SECTION section)
{
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    if (kind == 0) {
        *bm = CreateBitmap(w, h, 1, 1, NULL);
    } else if (kind == 1) {
        *bm = CreateCompatibleBitmap(screen, w, h);
    } else {
        static struct {
            BITMAPINFOHEADER h;
            RGBQUAD c[256];
        } info;
        void FAR *bits;
        int i;
        info.h.biSize = sizeof info.h;
        info.h.biWidth = w;
        info.h.biHeight = h;
        info.h.biPlanes = 1;
        info.h.biBitCount = 8;
        for (i = 0; i < 256; i++)
            info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)i;
        *bm = section ? section(screen, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS, &bits, 0, 0)
                      : NULL;
    }
    ReleaseDC(NULL, screen);
    if (*bm)
        SelectObject(dc, *bm);
    return dc;
}

static void sizes(int sk, const char *sname, int tk, const char *tname, HWND window,
                  SECTION section)
{
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 5}, {3, 5}, {5, 6}, {3, 4},
                                {5, 4}, {3, 6}, {4, 7}, {6, 5}, {4, 5}, {8, 9}};
    int k, n;
    HBITMAP sb, tb = NULL;
    HDC s = made(sk, 12, 12, &sb, section);
    HDC t = tk < 0 ? GetDC(window) : made(tk, 16, 16, &tb, section);
    if (!sb || (tk >= 0 && !tb)) {
        wsprintf(text, "rows16 %s to %s: no bitmap\r\n", (LPSTR)sname, (LPSTR)tname);
        put();
    } else {
        n = wsprintf(text, "rows16 %s to %s:", (LPSTR)sname, (LPSTR)tname);
        for (k = 0; k < 12; k++)
            n += wsprintf(text + n, " %dx%d %d", by[k][0], by[k][1],
                          StretchBlt(t, 0, 0, by[k][0], by[k][1], s, 1, 1, 4, 5, SRCCOPY));
        n += wsprintf(text + n, "; mirrored 4x6 %d; BitBlt 4x5 %d, 7x9 %d\r\n",
                      StretchBlt(t, 4, 0, -4, 6, s, 1, 1, 4, 5, SRCCOPY),
                      BitBlt(t, 0, 0, 4, 5, s, 1, 1, SRCCOPY),
                      BitBlt(t, 0, 0, 7, 9, s, 0, 0, SRCCOPY));
        put();
    }
    if (tk < 0)
        ReleaseDC(window, t);
    else
        DeleteDC(t);
    DeleteDC(s);
    if (sb)
        DeleteObject(sb);
    if (tb)
        DeleteObject(tb);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HWND window;
    SECTION section = (SECTION)GetProcAddress(GetModuleHandle("GDI"), "CREATEDIBSECTION");
    file = OpenFile("C:\\EMFPRB\\ROWS16.TXT", &of, OF_CREATE | OF_WRITE);
    wsprintf(text, "GetVersion %08lX, CREATEDIBSECTION %s\r\n", GetVersion(),
             (LPSTR)(section ? "found" : "missing"));
    put();
    window = CreateWindow("STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, NULL, NULL,
                          instance, NULL);
    sizes(0, "mono", 0, "mono", window, section);
    sizes(1, "screen-format", 1, "screen-format", window, section);
    sizes(0, "mono", 1, "screen-format", window, section);
    sizes(1, "screen-format", -1, "a window", window, section);
    sizes(2, "8-bit section", 1, "screen-format", window, section);
    sizes(2, "8-bit section", -1, "a window", window, section);
    sizes(2, "8-bit section", 2, "8-bit section", window, section);
    sizes(2, "8-bit section", 0, "mono", window, section);
    DestroyWindow(window);
    lstrcpy(text, "done\r\n");
    put();
    _lclose(file);
    return 0;
}
