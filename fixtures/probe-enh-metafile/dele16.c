/* Win16 GDI: BitBlt and StretchBlt from DCs that were deleted, and from
   a handle that never was a DC, into a white monochrome bitmap: what
   they return and whether they draw. The Win32 cases are emfprb.c's
   ("a deleted memory DC", "a deleted display DC", "a deleted
   information context", "a made-up value"); #4509 sends Win16's calls
   to the same code. Writes C:\EMFPRB\DELE16.TXT. */
#include <windows.h>
#include <string.h>

static HFILE file;
static char text[256];

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

/* A source handle of `kind`: 0 a deleted memory DC, 1 a deleted display
   DC, 2 a deleted information context, 3 a made-up value. */
static HDC gone(int kind)
{
    HDC dc;
    if (kind == 3)
        return (HDC)0x1234;
    dc = kind == 0 ? CreateCompatibleDC(NULL)
         : kind == 1 ? CreateDC("DISPLAY", NULL, NULL, NULL)
                     : CreateIC("DISPLAY", NULL, NULL, NULL);
    DeleteDC(dc);
    return dc;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *kinds[4] = {"a deleted memory DC", "a deleted display DC",
                                   "a deleted information context", "a made-up value"};
    static const char *calls[4] = {"BitBlt", "StretchBlt at another size",
                                   "StretchBlt mirrored", "StretchBlt at its size"};
    OFSTRUCT of;
    int k, c, x, y, lit;
    file = OpenFile("C:\\EMFPRB\\DELE16.TXT", &of, OF_CREATE | OF_WRITE);
    wsprintf(text, "GetVersion %08lX\r\n", GetVersion());
    put();
    for (k = 0; k < 4; k++)
        for (c = 0; c < 4; c++) {
            HDC to = CreateCompatibleDC(NULL), from = gone(k);
            HBITMAP bm = CreateBitmap(16, 16, 1, 1, NULL), old = SelectObject(to, bm);
            BOOL r;
            PatBlt(to, 0, 0, 16, 16, WHITENESS);
            if (c == 0)
                r = BitBlt(to, 0, 0, 4, 4, from, 0, 0, SRCCOPY);
            else if (c == 1)
                r = StretchBlt(to, 0, 0, 8, 8, from, 0, 0, 4, 4, SRCCOPY);
            else if (c == 2)
                r = StretchBlt(to, 4, 0, -4, 4, from, 0, 0, 4, 4, SRCCOPY);
            else
                r = StretchBlt(to, 0, 0, 4, 4, from, 0, 0, 4, 4, SRCCOPY);
            lit = 0;
            for (y = 0; y < 16; y++)
                for (x = 0; x < 16; x++)
                    lit += (GetPixel(to, x, y) & 0xFFFFFFL) == 0;
            wsprintf(text, "%s from %s: %d, black pixels %d\r\n", (LPSTR)calls[c],
                     (LPSTR)kinds[k], r, lit);
            put();
            SelectObject(to, old);
            DeleteObject(bm);
            DeleteDC(to);
        }
    lstrcpy(text, "done\r\n");
    put();
    _lclose(file);
    return 0;
}
