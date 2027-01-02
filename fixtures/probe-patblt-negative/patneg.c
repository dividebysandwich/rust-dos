/* Which pixels PatBlt draws when its width or height is negative, on a
 * window, on bitmaps and through a mapping that flips the axes. Writes
 * C:\PATNEG\PATNEG.TXT (the 16-bit build PATNEG16.TXT). The same source
 * builds as a 32-bit and as a 16-bit program; see README.md. */

#include <windows.h>

#define W 12
#define H 8

#ifdef _WIN32
#define LOG "C:\\PATNEG\\PATNEG.TXT"
#else
#define LOG "C:\\PATNEG\\PATNEG16.TXT"
#endif

static HFILE out;

/* Opens the log again now and then, so that it has its lines on the disk
 * if a later call hangs the system. */
static void say(const char *s)
{
    static int lines;

    _lwrite(out, s, lstrlen(s));
    _lwrite(out, "\r\n", 2);
    if (++lines % 20 == 0) {
        _lclose(out);
        out = _lopen(LOG, OF_WRITE);
        _llseek(out, 0, 2);
    }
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
             (LPSTR)name, (int)done, (LPSTR)cols, (LPSTR)rows, n);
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
    for (call = 0; call < 15; call++)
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
                "BitBlt with a source DC in a metafile",
                "StretchBlt at the source's size in a metafile",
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
            case 12:
            case 13:
            case 14: {
                HMETAFILE mf;
                rec = CreateMetaFile(NULL);
                SelectObject(rec, black);
                if (call == 6)
                    PatBlt(rec, 4, 3, w, h, PATCOPY);
                else if (call == 11)
                    BitBlt(rec, 4, 3, w, h, NULL, 0, 0, PATCOPY);
                else if (call == 12)
                    StretchBlt(rec, 4, 3, w, h, NULL, 0, 0, w, h, PATCOPY);
                else if (call == 13)
                    BitBlt(rec, 4, 3, w, h, mem, 5, 5, PATCOPY);
                else
                    StretchBlt(rec, 4, 3, w, h, mem, 5, 5, w, h, PATCOPY);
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

/* One device pixel a unit of the axes that `scale` is 1 for, or `scale`
 * pixels, or one pixel the other way for -1 about 8,6. */
static void map(HDC dc, int scale)
{
    SetMapMode(dc, MM_ANISOTROPIC);
#ifdef _WIN32
    SetWindowExtEx(dc, 1, 1, NULL);
    SetViewportExtEx(dc, scale, scale, NULL);
    SetViewportOrgEx(dc, scale < 0 ? 8 : 0, scale < 0 ? 6 : 0, NULL);
#else
    SetWindowExt(dc, 1, 1);
    SetViewportExt(dc, scale, scale);
    SetViewportOrg(dc, scale < 0 ? 8 : 0, scale < 0 ? 6 : 0);
#endif
}

/* PATCOPY with a source DC that it reads nothing from: `src`, which holds
 * a W by H bitmap. `fit` is inside it for every size here and `past`
 * isn't. */
static void sources(HDC dc, const char *what, HDC src, const char *from)
{
    static const struct {
        int scale, stretch, x, y, sw, sh;
        const char *name;
        int source_scale;
    } c[] = {
        {1, 0, 5, 5, 0, 0, "BitBlt"},
        {1, 0, 11, 7, 0, 0, "BitBlt past the source"},
        {1, 1, 5, 5, 1, 1, "StretchBlt at its size"},
        {1, 1, 11, 7, 1, 1, "StretchBlt at its size past the source"},
        {1, 1, 5, 4, 2, 2, "StretchBlt from twice the size"},
        {1, 1, 11, 7, 2, 2, "StretchBlt from twice the size past the source"},
        {1, 1, 5, 4, 0, 0, "StretchBlt from no size"},
        {2, 0, 5, 5, 0, 0, "BitBlt to a target scaled by 2"},
        {2, 0, 11, 7, 0, 0, "BitBlt to a target scaled by 2 past the source"},
        {-1, 0, 5, 5, 0, 0, "BitBlt to a flipped target"},
        {-1, 0, 11, 7, 0, 0, "BitBlt to a flipped target past the source"},
        {-1, 1, 5, 5, 1, 1, "StretchBlt to a flipped target"},
        {-1, 1, 11, 7, 1, 1, "StretchBlt to a flipped target past the source"},
        {1, 0, 2, 2, 0, 0, "BitBlt from a source scaled by 2", 2},
        {1, 0, 2, 2, 0, 0, "BitBlt from a flipped source", -1},
        {2, 0, 2, 2, 0, 0, "BitBlt with both scaled by 2", 2},
    };
    char name[140];
    int i, k;

    for (k = 0; k < sizeof c / sizeof c[0]; k++)
        for (i = 0; i < 4; i++) {
            int w = i & 1 ? -2 : 2, h = i & 2 ? -1 : 1;
            int save = SaveDC(dc), saved = SaveDC(src);
            BOOL done;

            clear(dc);
            map(dc, c[k].scale);
            if (c[k].source_scale)
                map(src, c[k].source_scale);
            SelectObject(dc, GetStockObject(BLACK_BRUSH));
            if (c[k].stretch)
                done = StretchBlt(dc, 3, 2, w, h, src, c[k].x, c[k].y,
                                  w * c[k].sw, h * c[k].sh, PATCOPY);
            else
                done = BitBlt(dc, 3, 2, w, h, src, c[k].x, c[k].y, PATCOPY);
            RestoreDC(src, saved);
            RestoreDC(dc, save);
            wsprintf(name, "%s: %s 3,2 %dx%d", (LPSTR)from, (LPSTR)c[k].name,
                     w, h);
            show(dc, what, name, done);
        }
}

/* The same from a memory DC's own 1 by 1 bitmap, a monochrome bitmap, one
 * of the screen's format and, in the Win32 build, a 24-bit DIB section;
 * then with a source handle that isn't a DC. */
static void more(HDC dc, const char *what)
{
    HDC src = CreateCompatibleDC(dc);
    HBITMAP bm = CreateBitmap(W, H, 1, 1, NULL), old;
    char name[100];
    int i;

    sources(dc, what, src, "1 by 1");
    old = SelectObject(src, bm);
    sources(dc, what, src, "from mono");
    SelectObject(src, old);
    DeleteObject(bm);
    {
        HDC screen = GetDC(0);

        bm = CreateCompatibleBitmap(screen, W, H);
        ReleaseDC(0, screen);
        old = SelectObject(src, bm);
        sources(dc, what, src, "from screen-format");
        SelectObject(src, old);
        DeleteObject(bm);
    }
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
        old = SelectObject(src, bm);
        sources(dc, what, src, "from a section");
        SelectObject(src, old);
        DeleteObject(bm);
    }
#endif
    DeleteDC(src);
    for (i = 0; i < 2; i++) {
        HBRUSH brush = SelectObject(dc, GetStockObject(BLACK_BRUSH));
        HDC bad = (HDC)0x1235;
        BOOL done;

        clear(dc);
#ifdef _WIN32
        SetLastError(1234);
#endif
        done = i ? StretchBlt(dc, 4, 3, 3, 2, bad, 0, 0, 3, 2, PATCOPY)
                 : BitBlt(dc, 4, 3, 3, 2, bad, 0, 0, PATCOPY);
        wsprintf(name, "%s with a source that isn't a DC, error %d",
                 (LPSTR)(i ? "StretchBlt" : "BitBlt"),
#ifdef _WIN32
                 (int)GetLastError()
#else
                 0
#endif
        );
        SelectObject(dc, brush);
        show(dc, what, name, done);
    }
}

#ifdef _WIN32
/* What BitBlt and StretchBlt with an operation that has no source return
 * on a metafile DC, the records they make, and what those draw; then a
 * StretchBlt record made by hand. */
static void records(HDC dc)
{
    static const WORD made[] = {
        1, 9, 0x300, 26, 0, 0, 14, 0, 0,
        14, 0, 0x0B41, 0x0042, 0, 2, 3, 0, 0, 0, 2, 3, 3, 4,
        3, 0, 0,
    };
    static const char *const names[] = {
        "BitBlt without a source DC", "BitBlt with a source DC",
        "StretchBlt without a source DC", "StretchBlt with a source DC",
        "StretchBlt from twice the size past the source",
        "a StretchBlt record made by hand",
    };
    HDC src = CreateCompatibleDC(dc);
    HBITMAP bm = CreateBitmap(W, H, 1, 1, NULL), old = SelectObject(src, bm);
    int i, k, n;

    for (i = 0; i < 6; i++) {
        WORD words[100];
        char line[500], name[140];
        HMETAFILE mf;
        BOOL done = 0;
        DWORD error;

        SetLastError(1234);
        if (i == 5) {
            mf = SetMetaFileBitsEx(sizeof made, (const BYTE *)made);
        } else {
            HDC rec = CreateMetaFile(NULL);

            SetLastError(1234);
            switch (i) {
            case 0: done = BitBlt(rec, 4, 3, 3, 2, NULL, 0, 0, BLACKNESS); break;
            case 1: done = BitBlt(rec, 4, 3, 3, 2, src, 5, 5, BLACKNESS); break;
            case 2:
                done = StretchBlt(rec, 4, 3, 3, 2, NULL, 0, 0, 3, 2, BLACKNESS);
                break;
            case 3:
                done = StretchBlt(rec, 4, 3, 3, 2, src, 5, 5, 3, 2, BLACKNESS);
                break;
            case 4:
                done = StretchBlt(rec, 4, 3, 3, 2, src, 11, 7, 6, 4, BLACKNESS);
                break;
            }
            error = GetLastError();
            mf = CloseMetaFile(rec);
        }
        n = GetMetaFileBitsEx(mf, sizeof words, words);
        wsprintf(line, "record: %s: call returns %d, error %d, %d bytes:",
                 names[i], done != 0, i == 5 ? 0 : (int)error,
                 (int)GetMetaFileBitsEx(mf, 0, NULL));
        for (k = 9; k < n / 2 && k < 40; k++)
            wsprintf(line + lstrlen(line), " %04X", words[k]);
        say(line);
        clear(dc);
        done = PlayMetaFile(dc, mf);
        wsprintf(name, "played %s", names[i]);
        show(dc, "record", name, done);
        DeleteMetaFile(mf);
    }
    SelectObject(src, old);
    DeleteObject(bm);
    DeleteDC(src);
}
#endif

/* BitBlt and StretchBlt with the other operations that have no source, and
 * PatBlt and BitBlt through more mappings: a scale of 2, and
 * MM_LOENGLISH, which counts its rows upwards, to the same pixels. */
static void rest(HDC dc, const char *what)
{
    static const char *const calls[] = {
        "BitBlt with no source DC", "BitBlt with a source DC",
        "StretchBlt at the source's size",
    };
    HBITMAP bm = CreateBitmap(W, H, 1, 1, NULL), old;
    HDC mem = CreateCompatibleDC(dc);
    char name[140];
    int i, r, call;

    old = SelectObject(mem, bm);
    for (r = 1; r < 4; r++)
        for (call = 0; call < 3; call++)
            for (i = 0; i < 4; i++) {
                int w = i & 1 ? -3 : 3, h = i & 2 ? -2 : 2;
                HBRUSH was = SelectObject(dc, GetStockObject(WHITE_BRUSH));
                BOOL done;

                clear(dc);
                if (call == 2)
                    done = StretchBlt(dc, 4, 3, w, h, mem, 5, 5, w, h,
                                      rops[r].rop);
                else
                    done = BitBlt(dc, 4, 3, w, h, call ? mem : NULL, 5, 5,
                                  rops[r].rop);
                SelectObject(dc, was);
                wsprintf(name, "%s %s 4,3 %dx%d", (LPSTR)calls[call],
                         (LPSTR)rops[r].name, w, h);
                show(dc, what, name, done);
            }
    for (r = 0; r < 2; r++)
        for (call = 0; call < 2; call++)
            for (i = 0; i < 4; i++) {
                int w = i & 1 ? -3 : 3, h = i & 2 ? -2 : 2;
                int save = SaveDC(dc);
                POINT p[2];
                BOOL done;

                clear(dc);
                SelectObject(dc, GetStockObject(BLACK_BRUSH));
                if (r) {
                    SetMapMode(dc, MM_LOENGLISH);
                    p[0].x = 4;
                    p[0].y = 3;
                    p[1].x = 4 + w;
                    p[1].y = 3 + h;
                    DPtoLP(dc, p, 2);
                } else {
                    map(dc, 2);
                    p[0].x = 3;
                    p[0].y = 2;
                    p[1].x = 3 + w;
                    p[1].y = 2 + h;
                }
                done = call ? BitBlt(dc, p[0].x, p[0].y, p[1].x - p[0].x,
                                     p[1].y - p[0].y, NULL, 0, 0, PATCOPY)
                            : PatBlt(dc, p[0].x, p[0].y, p[1].x - p[0].x,
                                     p[1].y - p[0].y, PATCOPY);
                RestoreDC(dc, save);
                wsprintf(name, "%s %s %dx%d",
                         (LPSTR)(call ? "BitBlt with no source DC" : "PatBlt"),
                         (LPSTR)(r ? "in MM_LOENGLISH 4,3"
                                   : "scaled by 2 3,2"), w, h);
                show(dc, what, name, done);
            }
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
    more(dc, what);
    rest(dc, what);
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
    out = _lcreat(LOG, 0);
    w = CreateWindow("patneg", "patneg", WS_POPUP | WS_VISIBLE, 40, 40, 200,
                     100, 0, 0, inst, NULL);
    SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    UpdateWindow(w);
    dc = GetDC(w);
    wsprintf(line, "screen: %d bits", GetDeviceCaps(dc, BITSPIXEL)
                                          * GetDeviceCaps(dc, PLANES));
    say(line);
    target(dc, "window");
#ifdef _WIN32
    records(dc);
#endif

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
