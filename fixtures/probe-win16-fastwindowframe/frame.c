/* What GDI's FastWindowFrame (ordinal 400) draws and returns. README.md
   says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\FRAME.TXT"
#define W 18
#define H 12

typedef DWORD(WINAPI *FRAME)(HDC, RECT FAR *, int, int, DWORD);

static char line[400];
static FRAME frame;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static char letter(COLORREF c) {
    BOOL r = GetRValue(c) > 127, g = GetGValue(c) > 127, b = GetBValue(c) > 127;
    return "kbgcrmy."[r * 4 + g * 2 + b];
}

/* The picture, a row of letters for each line. */
static void picture(HDC dc) {
    int x, y;
    for (y = 0; y < H; y++) {
        line[0] = line[1] = ' ';
        for (x = 0; x < W; x++) line[2 + x] = letter(GetPixel(dc, x, y));
        line[2 + W] = 0;
        put(line);
    }
}

static HDC fresh(HBRUSH brush) {
    HDC screen = GetDC(0), dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, W, H));
    ReleaseDC(0, screen);
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    SelectObject(dc, brush);
    return dc;
}

static void done(HDC dc) {
    HBITMAP old = SelectObject(dc, CreateBitmap(1, 1, 1, 1, 0));
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
    DeleteDC(dc);
    DeleteObject(old);
}

static DWORD call(HDC dc, int l, int t, int r, int b, int cx, int cy, DWORD rop, LPCSTR what) {
    RECT rc;
    DWORD got;
    SetRect(&rc, l, t, r, b);
    got = frame(dc, &rc, cx, cy, rop);
    wsprintf(line, "%s: %d,%d,%d,%d by %d,%d rop %08lX = %u, the rectangle %d,%d,%d,%d", what, l, t, r, b, cx, cy, rop,
             LOWORD(got), rc.left, rc.top, rc.right, rc.bottom);
    put(line);
    return got;
}

int PASCAL WinMain(HINSTANCE me, HINSTANCE before, LPSTR args, int how) {
    static const int sizes[][2] = {{1, 1}, {2, 1}, {1, 3}, {3, 2}, {0, 1}, {1, 0}, {0, 0}, {-1, -1}, {-3, -2},
                                   {-2, 1}, {5, 4}, {6, 5}, {9, 2}, {2, 9}, {20, 20}};
    static const int rects[][4] = {{14, 10, 2, 2}, {14, 2, 2, 10}, {2, 2, 2, 10}, {2, 2, 3, 3}, {2, 2, 4, 4}, {-3, -2, 9, 8}};
    static const DWORD rops[] = {PATINVERT, DSTINVERT, BLACKNESS, WHITENESS, 0x00F00000L, 0x000F0001L, SRCCOPY, PATPAINT};
    static const WORD hatch[8] = {0x7F, 0xBF, 0xDF, 0xEF, 0xF7, 0xFB, 0xFD, 0xFE};
    HBRUSH red, pattern;
    HBITMAP bits;
    HDC dc;
    HRGN clip;
    int i;

    _lclose(_lcreat(LOG, 0));
    frame = (FRAME)GetProcAddress(GetModuleHandle("GDI"), MAKEINTRESOURCE(400));
    if (!frame) {
        put("GDI has no ordinal 400");
        put("done");
        return 0;
    }
    red = CreateSolidBrush(RGB(255, 0, 0));
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        dc = fresh(red);
        call(dc, 2, 2, 14, 10, sizes[i][0], sizes[i][1], PATCOPY, "size");
        picture(dc);
        done(dc);
    }
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        dc = fresh(red);
        call(dc, rects[i][0], rects[i][1], rects[i][2], rects[i][3], 2, 1, PATCOPY, "rectangle");
        picture(dc);
        done(dc);
    }
    for (i = 0; i < sizeof rops / sizeof rops[0]; i++) {
        dc = fresh(red);
        call(dc, 2, 2, 14, 10, 2, 2, rops[i], "raster operation");
        picture(dc);
        done(dc);
    }
    bits = CreateBitmap(8, 8, 1, 1, hatch);
    pattern = CreatePatternBrush(bits);
    for (i = 0; i < 4; i++) {
        dc = fresh(pattern);
        SetTextColor(dc, RGB(0, 0, 255));
        SetBkColor(dc, RGB(0, 255, 0));
        if (i == 1) SetBkMode(dc, TRANSPARENT);
        if (i == 2) {
            SetBrushOrg(dc, 3, 0);
            SelectObject(dc, GetStockObject(WHITE_BRUSH));
            UnrealizeObject(pattern);
            SelectObject(dc, pattern);
        }
        if (i == 3) PatBlt(dc, 2, 2, 12, 8, PATCOPY);
        else
            call(dc, 2, 2, 14, 10, 3, 3, PATCOPY,
                 i == 0 ? "pattern, text blue, background green" : i == 1 ? "pattern, transparent" : "pattern, origin 3,0");
        if (i == 3) put("pattern by PatBlt of the whole rectangle");
        picture(dc);
        done(dc);
    }
    dc = fresh(GetStockObject(NULL_BRUSH));
    call(dc, 2, 2, 14, 10, 2, 2, PATCOPY, "null brush");
    picture(dc);
    done(dc);

    dc = fresh(red);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExt(dc, 1, 1);
    SetViewportExt(dc, 2, 2);
    SetViewportOrg(dc, 1, 0);
    call(dc, 1, 1, 7, 5, 1, 1, PATCOPY, "2 pixels a unit, origin 1,0");
    picture(dc);
    done(dc);

    dc = fresh(red);
    clip = CreateRectRgn(0, 0, 8, 7);
    SelectClipRgn(dc, clip);
    call(dc, 2, 2, 14, 10, 2, 2, PATCOPY, "clip 0,0,8,7");
    SelectClipRgn(dc, 0);
    picture(dc);
    DeleteObject(clip);
    clip = CreateRectRgn(16, 0, 17, 1);
    SelectClipRgn(dc, clip);
    call(dc, 2, 2, 14, 10, 2, 2, PATCOPY, "nothing of it in the clip region");
    done(dc);
    DeleteObject(clip);

    call(0, 2, 2, 14, 10, 2, 2, PATCOPY, "no DC");
    call((HDC)red, 2, 2, 14, 10, 2, 2, PATCOPY, "a brush as the DC");

    dc = GetDC(0);
    SelectObject(dc, red);
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    call(dc, 2, 2, 14, 10, 2, 1, PATCOPY, "the screen's DC");
    picture(dc);
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
    ReleaseDC(0, dc);
    put("done");
    DeleteObject(red);
    return 0;
}
