/* What WinG's WinGBitBlt and WinGStretchBlt give back, between two
   WinG DCs and from one into a window, for the sizes ROWS16.EXE and
   emfprb.c's "rule32" and "rule34" lines use. Built as Win16
   (WINGR16.EXE, WING.DLL) and as Win32 (WINGR32.EXE, WING32.DLL); the
   DLLs are WinG 1.0's, put in C:\WINDOWS\SYSTEM for the run and not
   part of this folder. Writes C:\EMFPRB\WINGROWS.TXT. */
#include <windows.h>

#ifdef __NT__
#define CALL WINAPI
#define DLL "WING32.DLL"
#define BITS
#else
#define CALL FAR PASCAL
#define DLL "WING.DLL"
#define BITS FAR
#endif

typedef HDC(CALL *WING_DC)(void);
typedef BOOL(CALL *WING_RECOMMEND)(BITMAPINFO BITS *);
typedef HBITMAP(CALL *WING_BITMAP)(HDC, BITMAPINFO BITS *, void BITS *BITS *);
typedef BOOL(CALL *WING_BITBLT)(HDC, int, int, int, int, HDC, int, int);
typedef BOOL(CALL *WING_STRETCHBLT)(HDC, int, int, int, int, HDC, int, int, int, int);

static HFILE file;
static char text[400];
static WING_DC create_dc;
static WING_RECOMMEND recommend;
static WING_BITMAP create_bitmap;
static WING_BITBLT bit_blt;
static WING_STRETCHBLT stretch_blt;

static void put(void)
{
    _lwrite(file, text, lstrlen(text));
}

static HDC wing(int size, HBITMAP *bm)
{
    static struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[256];
    } info;
    void BITS *bits;
    HDC dc = create_dc();
    int i;
    recommend((BITMAPINFO BITS *)&info);
    info.h.biWidth = size;
    info.h.biHeight = info.h.biHeight < 0 ? -size : size;
    for (i = 0; i < 256; i++)
        info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)i;
    *bm = create_bitmap(dc, (BITMAPINFO BITS *)&info, &bits);
    if (*bm)
        SelectObject(dc, *bm);
    return dc;
}

static void sizes(HDC s, HDC t, const char *tname)
{
    static const int by[][2] = {{4, 6}, {4, 4}, {5, 5}, {3, 5}, {5, 6}, {3, 4},
                                {5, 4}, {3, 6}, {4, 7}, {6, 5}, {4, 5}, {8, 9}};
    int k, n = wsprintf(text, "wing %s to %s:", (LPSTR)DLL, (LPSTR)tname);
    for (k = 0; k < 12; k++)
        n += wsprintf(text + n, " %dx%d %d", by[k][0], by[k][1],
                      (int)stretch_blt(t, 0, 0, by[k][0], by[k][1], s, 1, 1, 4, 5));
    n += wsprintf(text + n, "; mirrored 4x6 %d; BitBlt 4x5 %d, 7x9 %d\r\n",
                  (int)stretch_blt(t, 4, 0, -4, 6, s, 1, 1, 4, 5),
                  (int)bit_blt(t, 0, 0, 4, 5, s, 1, 1), (int)bit_blt(t, 0, 0, 7, 9, s, 0, 0));
    put();
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HINSTANCE lib = LoadLibrary(DLL);
    file = OpenFile("C:\\EMFPRB\\WINGROWS.TXT", &of, OF_CREATE | OF_WRITE);
    wsprintf(text, "GetVersion %08lX, %s %s\r\n", GetVersion(), (LPSTR)DLL,
             (LPSTR)((UINT)lib >= 32 ? "loaded" : "not loaded"));
    put();
    if ((UINT)lib >= 32) {
        create_dc = (WING_DC)GetProcAddress(lib, "WinGCreateDC");
        recommend = (WING_RECOMMEND)GetProcAddress(lib, "WinGRecommendDIBFormat");
        create_bitmap = (WING_BITMAP)GetProcAddress(lib, "WinGCreateBitmap");
        bit_blt = (WING_BITBLT)GetProcAddress(lib, "WinGBitBlt");
        stretch_blt = (WING_STRETCHBLT)GetProcAddress(lib, "WinGStretchBlt");
    }
    if (create_dc && recommend && create_bitmap && bit_blt && stretch_blt) {
        HBITMAP sb, tb;
        HDC s = wing(12, &sb), t = wing(16, &tb);
        HWND window = CreateWindow("STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, NULL,
                                   NULL, instance, NULL);
        HDC w = GetDC(window);
        if (sb && tb) {
            sizes(s, t, "a WinG DC");
            sizes(s, w, "a window");
        } else {
            lstrcpy(text, "no WinG bitmap\r\n");
            put();
        }
        ReleaseDC(window, w);
        DestroyWindow(window);
        DeleteDC(s);
        DeleteDC(t);
        DeleteObject(sb);
        DeleteObject(tb);
    } else {
        lstrcpy(text, "no WinG functions\r\n");
        put();
    }
    lstrcpy(text, "done\r\n");
    put();
    _lclose(file);
    return 0;
}
