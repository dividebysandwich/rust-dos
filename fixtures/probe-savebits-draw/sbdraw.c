/* SBDRAW.EXE: what a window has to paint when a CS_SAVEBITS popup over it
   goes, after the program drew in the window under the popup without
   invalidating anything. The window is white with a grey child. For each
   case the popup shows, the case draws in black, and the popup is
   destroyed. The program then logs, before anything paints, the update
   regions of the window and its child in client coordinates, and the
   pixels of a row under the popup (W white, G grey, B black, P the
   popup's own colour). Writes C:\SBDRAW.TXT. */
#include <windows.h>

static HANDLE log;
static HWND win, child, own;
static HINSTANCE hi;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_PAINT) {
        PAINTSTRUCT p;
        BeginPaint(h, &p);
        EndPaint(h, &p);
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 15; i++) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

static HWND make(const char *name, UINT style, int brush, DWORD ws, int x, int y, int w, int h,
                 HWND parent)
{
    WNDCLASSA wc;
    ZeroMemory(&wc, sizeof(wc));
    wc.style = style;
    wc.lpfnWndProc = proc;
    wc.hInstance = hi;
    wc.hbrBackground = brush ? CreateSolidBrush(brush) : (HBRUSH)GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = name;
    RegisterClassA(&wc);
    return CreateWindowExA(0, name, name, ws | WS_VISIBLE, x, y, w, h, parent, 0, hi, 0);
}

static void update(const char *what, HWND h)
{
    static struct {
        RGNDATAHEADER h;
        RECT r[50];
    } d;
    HRGN r = CreateRectRgn(0, 0, 0, 0);
    DWORD i;
    int k = GetUpdateRgn(h, r, FALSE);
    put("  %s:", what);
    if (k > NULLREGION && GetRegionData(r, sizeof(d), (RGNDATA *)&d))
        for (i = 0; i < d.h.nCount; i++)
            put(" %d,%d-%d,%d", d.r[i].left, d.r[i].top, d.r[i].right, d.r[i].bottom);
    else
        put(" nothing");
    put("\r\n");
    DeleteObject(r);
}

static void black(HDC dc, int l, int t, int r, int b)
{
    RECT c;
    SetRect(&c, l, t, r, b);
    FillRect(dc, &c, (HBRUSH)GetStockObject(BLACK_BRUSH));
}

static const char *cases[] = {
    "nothing drawn",
    "GetDC and ReleaseDC, nothing drawn",
    "20x20 under the popup",
    "20x20 beside the popup",
    "a bar half under the popup",
    "two squares far apart under the popup, one DC",
    "two squares far apart under the popup, two DCs",
    "one pixel under the popup",
    "a square under the popup, clipped to 5x5",
    "a square clipped away",
    "a line of text under the popup",
    "BitBlt from memory under the popup",
    "20x20 on the child under the popup",
    "20x20 of the parent over the child, WS_CLIPCHILDREN off",
    "a square, its DC held until the popup has gone",
    "own DC, held all the time, a square",
    "a square through the screen's DC",
    "the window invalidated under the popup",
    "in WM_PAINT's place: invalidated beside, BeginPaint, a bar drawn",
    "ScrollWindow under the popup",
    "PatBlt that leaves the pixels as they are",
};

static void draw(int n, HDC mem)
{
    HDC dc;
    PAINTSTRUCT p;
    RECT r;
    int i;
    switch (n) {
    case 0:
        return;
    case 12:
        dc = GetDC(child);
        black(dc, 5, 5, 25, 25);
        ReleaseDC(child, dc);
        return;
    case 14:
        black(mem, 60, 60, 80, 80);
        return;
    case 15:
        dc = GetDC(own);
        black(dc, 10, 10, 30, 30);
        return;
    case 16:
        dc = GetDC(0);
        black(dc, 60, 60, 80, 80);
        ReleaseDC(0, dc);
        return;
    case 17:
        SetRect(&r, 60, 60, 80, 80);
        InvalidateRect(win, &r, FALSE);
        return;
    case 18:
        SetRect(&r, 0, 60, 80, 80);
        InvalidateRect(win, &r, FALSE);
        dc = BeginPaint(win, &p);
        put("  the paint's rectangle %d,%d-%d,%d\r\n", p.rcPaint.left, p.rcPaint.top,
            p.rcPaint.right, p.rcPaint.bottom);
        black(dc, 0, 60, 80, 80);
        EndPaint(win, &p);
        return;
    case 19:
        SetRect(&r, 0, 60, 120, 80);
        ScrollWindow(win, 10, 0, &r, &r);
        return;
    }
    dc = GetDC(win);
    switch (n) {
    case 2:
        black(dc, 60, 60, 80, 80);
        break;
    case 3:
        black(dc, 5, 5, 25, 25);
        break;
    case 4:
        black(dc, 0, 60, 80, 80);
        break;
    case 5:
    case 6:
        black(dc, 55, 60, 65, 70);
        if (n == 6) {
            ReleaseDC(win, dc);
            dc = GetDC(win);
        }
        black(dc, 130, 130, 140, 140);
        break;
    case 7:
        SetPixel(dc, 65, 65, 0);
        break;
    case 8:
    case 9:
        i = n == 8 ? 60 : 300;
        IntersectClipRect(dc, i, i, i + 5, i + 5);
        black(dc, 60, 60, 80, 80);
        break;
    case 10:
        TextOutA(dc, 60, 60, "Under", 5);
        break;
    case 11:
        BitBlt(dc, 60, 60, 20, 20, mem, 0, 0, SRCCOPY);
        break;
    case 13:
        black(dc, 160, 60, 180, 80);
        break;
    case 20:
        PatBlt(dc, 60, 60, 20, 20, 0x00AA0029);
        break;
    }
    ReleaseDC(win, dc);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int n, x;
    HDC dc, mem;
    HWND pop;
    hi = inst;
    log = CreateFileA("C:\\SBDRAW.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    win = make("sbwin", 0, 0, WS_POPUP, 50, 50, 400, 300, 0);
    child = make("sbchild", 0, RGB(128, 128, 128), WS_CHILD, 155, 50, 45, 100, win);
    own = make("sbown", CS_OWNDC, RGB(128, 128, 128), WS_CHILD, 70, 120, 50, 40, win);
    SetForegroundWindow(win);
    for (n = 0; n < sizeof(cases) / sizeof(cases[0]); n++) {
        RECT r;
        char row[80];
        InvalidateRect(win, 0, TRUE);
        InvalidateRect(child, 0, TRUE);
        InvalidateRect(own, 0, TRUE);
        pump();
        dc = GetDC(win);
        mem = CreateCompatibleDC(dc);
        SelectObject(mem, CreateCompatibleBitmap(dc, 20, 20));
        ReleaseDC(win, dc);
        /* The popup covers 50,50-200,200 of the window. */
        pop = make("sbpop", CS_SAVEBITS, RGB(255, 0, 0), WS_POPUP, 100, 100, 150, 150, win);
        pump();
        put("%s\r\n", cases[n]);
        update("before, window", win);
        dc = n == 14 ? GetDC(win) : 0;
        draw(n, dc ? dc : mem);
        DestroyWindow(pop);
        update("window", win);
        update("child", child);
        update("own", own);
        if (dc)
            ReleaseDC(win, dc);
        dc = GetDC(0);
        for (x = 0; x < 60; x++) {
            COLORREF c = GetPixel(dc, 50 + 40 + x * 3, 50 + 65);
            row[x] = c == 0 ? 'B' : (c & 0xF0F0F0) == 0xF0F0F0 ? 'W' : (c & 0xFFFF00) == 0 ? 'P' : 'G';
        }
        row[60] = 0;
        ReleaseDC(0, dc);
        put("  pixels 40-220: %s\r\n", row);
        SetRect(&r, 0, 0, 0, 0);
        DeleteDC(mem);
    }
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
