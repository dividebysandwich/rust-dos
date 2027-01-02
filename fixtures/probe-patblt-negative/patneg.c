/* Which pixels PatBlt draws when its width or height is negative, on a
 * window, on bitmaps and through a mapping that flips the axes. Writes
 * C:\PATNEG\PATNEG.TXT (the 16-bit build PATNEG16.TXT). The same source
 * builds as a 32-bit and as a 16-bit program; see README.md. */

#include <windows.h>

#define W 12
#define H 8

static HFILE out;

static void say(const char *s)
{
    _lwrite(out, s, lstrlen(s));
    _lwrite(out, "\r\n", 2);
}

/* The pixels of the W by H area that aren't white, as their columns in
 * the first row that has one and its rows in the first such column. */
static void show(HDC dc, const char *what, const char *name, BOOL done)
{
    char line[200];
    char cols[W + 1], rows[H + 1];
    int x, y, n = 0;

    for (x = 0; x < W; x++)
        cols[x] = '.';
    for (y = 0; y < H; y++)
        rows[y] = '.';
    cols[W] = rows[H] = 0;
    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++)
            if (GetPixel(dc, x, y) != RGB(255, 255, 255)) {
                cols[x] = rows[y] = '#';
                n++;
            }
    wsprintf(line, "%s: %s: returns %d, columns %s rows %s pixels %d", (LPSTR)what,
             (LPSTR)name, done != 0, (LPSTR)cols, (LPSTR)rows, n);
    say(line);
}

static const struct {
    int x, y, w, h;
    const char *name;
} sizes[] = {
    {4, 3, 3, 2, "4,3 3x2"},     {4, 3, -3, 2, "4,3 -3x2"},
    {4, 3, 3, -2, "4,3 3x-2"},   {4, 3, -3, -2, "4,3 -3x-2"},
    {4, 3, -1, 1, "4,3 -1x1"},   {4, 3, 1, -1, "4,3 1x-1"},
    {4, 3, -1, -1, "4,3 -1x-1"}, {0, 8, 12, -1, "0,8 12x-1"},
    {12, 0, -1, 8, "12,0 -1x8"}, {0, 0, 12, -1, "0,0 12x-1"},
    {4, 3, 0, 2, "4,3 0x2"},     {4, 3, 3, 0, "4,3 3x0"},
};

static const struct {
    DWORD rop;
    const char *name;
} rops[] = {
    {PATCOPY, "PATCOPY"},
    {BLACKNESS, "BLACKNESS"},
    {DSTINVERT, "DSTINVERT"},
    {PATINVERT, "PATINVERT"},
};

static void clear(HDC dc)
{
    PatBlt(dc, 0, 0, W, H, WHITENESS);
}

/* The calls that fill a rectangle in another way, at every pair of
 * signs: BitBlt and StretchBlt with an operation that has no source,
 * FillRect and InvertRect with their corners exchanged, and PatBlt,
 * BitBlt and StretchBlt played from a metafile. */
static void others(HDC dc, const char *what)
{
    char name[100];
    HBRUSH black = GetStockObject(BLACK_BRUSH);
    HBITMAP bm = CreateBitmap(W, H, 1, 1, NULL), old;
    HDC mem = CreateCompatibleDC(dc);
    int i, call;
    BOOL done = 0;

    old = SelectObject(mem, bm);
    for (call = 0; call < 13; call++)
        for (i = 0; i < 4; i++) {
            static const char *const calls[] = {
                "BitBlt with no source DC", "BitBlt with a source DC",
                "StretchBlt with no source DC", "StretchBlt mirrored",
                "FillRect", "InvertRect", "metafile", "enhanced metafile",
                "StretchBlt at the source's size",
                "StretchBlt of a source twice the size",
                "StretchBlt of a source twice the size, mirrored",
                "BitBlt with no source DC in a metafile",
                "StretchBlt with no source DC in a metafile",
            };
            int w = i & 1 ? -3 : 3, h = i & 2 ? -2 : 2;
            int save = SaveDC(dc);
            RECT r;
            HDC rec;

            clear(dc);
            SelectObject(dc, black);
            SetRect(&r, 4, 3, 4 + w, 3 + h);
            switch (call) {
            case 0:
                done = BitBlt(dc, 4, 3, w, h, NULL, 0, 0, PATCOPY);
                break;
            case 1:
                done = BitBlt(dc, 4, 3, w, h, mem, 5, 5, PATCOPY);
                break;
            case 2:
                done = StretchBlt(dc, 4, 3, w, h, NULL, 0, 0, w, h, PATCOPY);
                break;
            case 3:
                done = StretchBlt(dc, 4, 3, w, h, mem, 5, 5, 3, 2, PATCOPY);
                break;
            case 8:
                done = StretchBlt(dc, 4, 3, w, h, mem, 5, 5, w, h, PATCOPY);
                break;
            case 9:
                done = StretchBlt(dc, 4, 3, w, h, mem, 5, 5, w * 2, h * 2,
                                  PATCOPY);
                break;
            case 10:
                done = StretchBlt(dc, 4, 3, w, h, mem, 5, 5, -w * 2, -h * 2,
                                  PATCOPY);
                break;
            case 4:
                done = FillRect(dc, &r, black) != 0;
                break;
            case 5:
                InvertRect(dc, &r);
                done = 1;
                break;
            case 6:
            case 11:
            case 12: {
                HMETAFILE mf;
                rec = CreateMetaFile(NULL);
                SelectObject(rec, black);
                if (call == 6)
                    PatBlt(rec, 4, 3, w, h, PATCOPY);
                else if (call == 11)
                    BitBlt(rec, 4, 3, w, h, NULL, 0, 0, PATCOPY);
                else
                    StretchBlt(rec, 4, 3, w, h, NULL, 0, 0, w, h, PATCOPY);
                mf = CloseMetaFile(rec);
                done = PlayMetaFile(dc, mf);
                DeleteMetaFile(mf);
                break;
            }
            case 7: {
#ifdef _WIN32
                HENHMETAFILE emf;
                HDC screen = GetDC(0);
                RECT frame;
                /* One pixel of the screen to one of the target. */
                int mmx = GetDeviceCaps(screen, HORZSIZE) * 100;
                int mmy = GetDeviceCaps(screen, VERTSIZE) * 100;

                SetRect(&frame, 0, 0,
                        MulDiv(W, mmx, GetDeviceCaps(screen, HORZRES)),
                        MulDiv(H, mmy, GetDeviceCaps(screen, VERTRES)));
                rec = CreateEnhMetaFile(screen, NULL, &frame, NULL);
                SelectObject(rec, black);
                PatBlt(rec, 4, 3, w, h, PATCOPY);
                emf = CloseEnhMetaFile(rec);
                SetRect(&r, 0, 0, W, H);
                done = PlayEnhMetaFile(dc, emf, &r);
                DeleteEnhMetaFile(emf);
                ReleaseDC(0, screen);
#endif
                break;
            }
            }
            RestoreDC(dc, save);
            wsprintf(name, "%s 4,3 %dx%d", (LPSTR)calls[call], w, h);
#ifndef _WIN32
            if (call == 7)
                continue;
#endif
            show(dc, what, name, done);
        }
#ifdef _WIN32
    SetLastError(1234);
    done = StretchBlt(dc, 4, 3, 3, 2, NULL, 0, 0, 3, 2, PATCOPY);
    wsprintf(name, "%s: StretchBlt with no source DC: returns %d, error %d",
             (LPSTR)what, (int)done, (int)GetLastError());
    say(name);
#endif
    SelectObject(mem, old);
    DeleteDC(mem);
    DeleteObject(bm);
}

static void target(HDC dc, const char *what)
{
    char name[80];
    HBRUSH brush = CreateSolidBrush(RGB(255, 0, 0));
    HBRUSH old;
    int i, r;
    BOOL done;

    for (r = 0; r < 4; r++) {
        /* A white brush leaves a white target white with PATCOPY and
         * turns it black with PATINVERT. */
        old = SelectObject(dc, rops[r].rop == PATINVERT
                                   ? GetStockObject(WHITE_BRUSH)
                                   : rops[r].rop == PATCOPY
                                         ? GetStockObject(BLACK_BRUSH)
                                         : brush);
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            clear(dc);
            done = PatBlt(dc, sizes[i].x, sizes[i].y, sizes[i].w,
                          sizes[i].h, rops[r].rop);
            wsprintf(name, "%s %s", (LPSTR)rops[r].name,
                     (LPSTR)sizes[i].name);
            show(dc, what, name, done);
        }
        SelectObject(dc, old);
    }

    /* Mapped: one device pixel a unit, one axis or both flipped about
     * 8,6. The sizes are positive and negative there. */
    for (i = 0; i < 12; i++) {
        int fx = i & 1, fy = i & 2;
        int w = i / 4 == 1 ? -3 : 3, h = i / 4 == 2 ? -2 : 2;
        int save = SaveDC(dc);

        clear(dc);
        SetMapMode(dc, MM_ANISOTROPIC);
#ifdef _WIN32
        SetWindowExtEx(dc, 1, 1, NULL);
        SetViewportExtEx(dc, fx ? -1 : 1, fy ? -1 : 1, NULL);
        SetViewportOrgEx(dc, fx ? 8 : 0, fy ? 6 : 0, NULL);
#else
        SetWindowExt(dc, 1, 1);
        SetViewportExt(dc, fx ? -1 : 1, fy ? -1 : 1);
        SetViewportOrg(dc, fx ? 8 : 0, fy ? 6 : 0);
#endif
        SelectObject(dc, GetStockObject(BLACK_BRUSH));
        done = PatBlt(dc, 4, 3, w, h, PATCOPY);
        RestoreDC(dc, save);
        wsprintf(name, "mapped%s%s 4,3 %dx%d",
                 (LPSTR)(fx ? " x flipped" : ""),
                 (LPSTR)(fy ? " y flipped" : ""), w, h);
        show(dc, what, name, done);
    }

    others(dc, what);
    DeleteObject(brush);
}

/* MFC 2.5 draws the line under a toolbar with PatBlt(0, bottom, width,
 * -1), bottom being the height of its client area. */
static void toolbar(HWND w)
{
    HDC dc = GetDC(w);
    RECT r;
    char line[100];
    int y;

    GetClientRect(w, &r);
    PatBlt(dc, 0, 0, r.right, r.bottom, WHITENESS);
    SelectObject(dc, GetStockObject(BLACK_BRUSH));
    PatBlt(dc, 0, r.bottom, r.right, -1, PATCOPY);
    for (y = r.bottom - 1; y >= 0; y--)
        if (GetPixel(dc, 5, y) == RGB(0, 0, 0))
            break;
    wsprintf(line, "toolbar: client height %d, line in row %d",
             (int)r.bottom, y);
    say(line);
    ReleaseDC(w, dc);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int how)
{
    WNDCLASS c;
    HWND w;
    HDC dc, mem;
    HBITMAP bm, old;
    char line[80];

    if (!prev) {
        c.style = CS_OWNDC;
        c.lpfnWndProc = DefWindowProc;
        c.cbClsExtra = c.cbWndExtra = 0;
        c.hInstance = inst;
        c.hIcon = 0;
        c.hCursor = 0;
        c.hbrBackground = GetStockObject(WHITE_BRUSH);
        c.lpszMenuName = NULL;
        c.lpszClassName = "patneg";
        RegisterClass(&c);
    }
#ifdef _WIN32
    out = _lcreat("C:\\PATNEG\\PATNEG.TXT", 0);
#else
    out = _lcreat("C:\\PATNEG\\PATNEG16.TXT", 0);
#endif
    w = CreateWindow("patneg", "patneg", WS_POPUP | WS_VISIBLE, 40, 40, 200,
                     100, 0, 0, inst, NULL);
    SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    UpdateWindow(w);
    dc = GetDC(w);
    wsprintf(line, "screen: %d bits", GetDeviceCaps(dc, BITSPIXEL)
                                          * GetDeviceCaps(dc, PLANES));
    say(line);
    target(dc, "window");

    mem = CreateCompatibleDC(dc);
    bm = CreateCompatibleBitmap(dc, W, H);
    old = SelectObject(mem, bm);
    target(mem, "screen-format");
    SelectObject(mem, old);
    DeleteObject(bm);

    bm = CreateBitmap(W, H, 1, 1, NULL);
    old = SelectObject(mem, bm);
    target(mem, "mono");
    SelectObject(mem, old);
    DeleteObject(bm);

#ifdef _WIN32
    {
        BITMAPINFO bi;
        void *bits;

        ZeroMemory(&bi, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = W;
        bi.bmiHeader.biHeight = H;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        bm = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
        old = SelectObject(mem, bm);
        target(mem, "24-bit section");
        SelectObject(mem, old);
        DeleteObject(bm);
    }
#endif
    DeleteDC(mem);
    ReleaseDC(w, dc);
    toolbar(w);
    say("done");
    _lclose(out);
    DestroyWindow(w);
    return 0;
}
