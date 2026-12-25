/* RGNBEGIN.EXE: a window that takes a new region while it paints, as the
 * arrow of LEGO Creator: Knights' Kingdom does, and what SetWindowRgn
 * sends and repaints. Writes C:\PRB\RGNBEGIN.TXT.
 *
 * The picture after each case is 10 by 10 points of the window's 100x100
 * rectangle: W the window's own drawing, E its erased background, P the
 * window behind it (its drawing) and p that one's erased background. */
#include <windows.h>

static HANDLE out;
static char line[512];
static HWND under, w;
static int logging, in_paint, in_erase, redraw, paints;
static const char *class_name = "RGNBEGIN";

static void put(void)
{
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
}

/* The left strip of the window (old) or the bottom one (new). */
static HRGN shape(int new_one)
{
    return new_one ? CreateRectRgn(0, 60, 100, 100) : CreateRectRgn(0, 0, 50, 100);
}

static void fill(HDC dc, COLORREF c)
{
    RECT all = { 0, 0, 400, 400 };
    HBRUSH b = CreateSolidBrush(c);
    FillRect(dc, &all, b);
    DeleteObject(b);
}

static void name(HWND h, const char *what)
{
    if (logging <= 0)
        return;
    wsprintfA(line, "    %s %s\r\n", h == w ? "window" : "behind", what);
    put();
}

static void box_of(HDC dc, const char *what)
{
    RECT box;
    int kind = GetClipBox(dc, &box);
    int was = logging;
    wsprintfA(line, "    %s: clip box %d %ld,%ld,%ld,%ld\r\n", what, kind, box.left, box.top,
              box.right, box.bottom);
    put();
    logging = was;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    static char t[80];
    switch (m) {
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED:
        wsprintfA(t, "WM_WINDOWPOSCHANG%s, flags %X", m == WM_WINDOWPOSCHANGING ? "ING" : "ED",
                  ((WINDOWPOS *)lp)->flags);
        name(h, t);
        break;
    case WM_NCCALCSIZE:
        name(h, "WM_NCCALCSIZE");
        break;
    case WM_NCPAINT:
        name(h, "WM_NCPAINT");
        break;
    case WM_ERASEBKGND:
        name(h, "WM_ERASEBKGND");
        if (h == w && in_erase) {
            in_erase = 0;
            box_of((HDC)wp, "the DC of WM_ERASEBKGND");
            SetWindowRgn(h, CreateRectRgn(0, 40, 100, 100), FALSE);
            box_of((HDC)wp, "after its own region changed");
        }
        fill((HDC)wp, h == w ? RGB(0, 255, 0) : RGB(0, 255, 255));
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        RECT box;
        int kind;
        paints++;
        BeginPaint(h, &ps);
        wsprintfA(t, "WM_PAINT, fErase %d, rcPaint %ld,%ld,%ld,%ld", ps.fErase != 0, ps.rcPaint.left,
                  ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom);
        name(h, t);
        if (h == w && logging < 0) {
            box_of(ps.hdc, "BeginPaint's DC");
            wsprintfA(line, "    rcPaint %ld,%ld,%ld,%ld\r\n", ps.rcPaint.left, ps.rcPaint.top,
                      ps.rcPaint.right, ps.rcPaint.bottom);
            put();
        }
        if (h == w && in_paint > 1) {
            HWND cover;
            kind = in_paint;
            in_paint = 0;
            box_of(ps.hdc, "BeginPaint's DC");
            switch (kind) {
            case 2:
                SetWindowRgn(under, CreateRectRgn(0, 0, 200, 130), FALSE);
                box_of(ps.hdc, "after its parent's region changed");
                SetWindowRgn(under, NULL, FALSE);
                box_of(ps.hdc, "after its parent's region went");
                break;
            case 3:
                SetWindowPos(h, 0, 60, 60, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                box_of(ps.hdc, "after it moved");
                break;
            case 4:
                SetWindowPos(h, 0, 0, 0, 90, 90, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                box_of(ps.hdc, "after its size changed");
                break;
            case 5:
                cover = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 100, 100,
                    20, 100, 0, 0, 0, 0);
                box_of(ps.hdc, "with a window over its left edge");
                DestroyWindow(cover);
                box_of(ps.hdc, "with that gone");
                break;
            case 6:
                ShowWindow(h, SW_HIDE);
                box_of(ps.hdc, "hidden");
                ShowWindow(h, SW_SHOWNA);
                box_of(ps.hdc, "shown");
                break;
            case 8:
                SetWindowRgn(h, CreateRectRgn(0, 40, 100, 100), FALSE);
                box_of(ps.hdc, "after its own region changed");
                break;
            case 9:
                SetWindowRgn(h, CreateRectRgn(0, 40, 100, 100), TRUE);
                box_of(ps.hdc, "after its own region changed, with a redraw");
                break;
            case 10:
                SetWindowRgn(h, NULL, FALSE);
                box_of(ps.hdc, "after its own region went");
                break;
            case 7:
                SetWindowPos(h, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                    | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                box_of(ps.hdc, "after SWP_FRAMECHANGED");
                break;
            }
        }
        if (h == w && in_paint) {
            in_paint = 0;
            kind = GetClipBox(ps.hdc, &box);
            wsprintfA(t, "clip box %d %ld,%ld,%ld,%ld", kind, box.left, box.top, box.right, box.bottom);
            name(h, t);
            SetWindowRgn(h, shape(1), redraw);
            kind = GetClipBox(ps.hdc, &box);
            wsprintfA(t, "then %d %ld,%ld,%ld,%ld", kind, box.left, box.top, box.right, box.bottom);
            name(h, t);
        }
        fill(ps.hdc, h == w ? RGB(255, 0, 0) : RGB(0, 0, 255));
        EndPaint(h, &ps);
        return 0;
    }
    }
    return DefWindowProcA(h, m, wp, lp);
}

static void pump(void)
{
    MSG msg;
    int i;
    for (i = 0; i < 20; i++) {
        while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(10);
    }
}

static void picture(const char *what)
{
    HDC dc = GetDC(NULL);
    int x, y, n;
    wsprintfA(line, "  %s:", what);
    put();
    for (y = 0; y < 10; y++) {
        line[0] = ' ';
        for (n = 1, x = 0; x < 10; x++) {
            COLORREF c = GetPixel(dc, 105 + 10 * x, 105 + 10 * y);
            line[n++] = c == RGB(255, 0, 0) ? 'W' : c == RGB(0, 255, 0) ? 'E'
                : c == RGB(0, 0, 255) ? 'P' : c == RGB(0, 255, 255) ? 'p' : '?';
        }
        line[n] = 0;
        put();
    }
    lstrcpyA(line, "\r\n");
    put();
    ReleaseDC(NULL, dc);
}

static void to_paint(HWND h, const char *whose)
{
    RECT r;
    HRGN region = CreateRectRgn(0, 0, 0, 0);
    int kind = GetUpdateRgn(h, region, FALSE);
    GetRgnBox(region, &r);
    wsprintfA(line, "    %s GetUpdateRgn %d %ld,%ld,%ld,%ld\r\n", whose, kind, r.left, r.top,
              r.right, r.bottom);
    put();
    DeleteObject(region);
}

static void begin(const char *what, int child, int region, int shown);

static void pending(HWND h, const char *when)
{
    RECT r;
    BOOL some = GetUpdateRect(h, &r, FALSE);
    wsprintfA(line, "    %s: GetUpdateRect %d %ld,%ld,%ld,%ld\r\n", when, some, r.left, r.top,
              r.right, r.bottom);
    put();
    to_paint(h, "    its");
}

/* A child that nobody can see as it is shown, and that comes into view
 * without a redraw. */
static void unseen_child(int kind)
{
    static const char *what[] = { "a child outside its parent", "with a region",
        "a child that its parent's region hides" };
    HWND inner;
    begin(what[kind], 1, kind == 2, 1);
    logging = 0;
    inner = CreateWindowExA(0, "RGNBEGIN", "", WS_CHILD, kind == 2 ? 60 : 120, 30, 30, 30, w, 0, 0,
        0);
    if (kind == 1)
        SetWindowRgn(inner, CreateRectRgn(0, 0, 10, 30), FALSE);
    pending(inner, "before the show");
    ShowWindow(inner, SW_SHOWNA);
    pending(inner, "shown");
    if (kind == 2)
        SetWindowRgn(w, NULL, FALSE);
    else
        SetWindowPos(inner, 0, 20, 30, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW);
    pending(inner, "in view");
    DestroyWindow(w);
    pump();
}

/* child: a child window, which the window behind it then holds. */
static void begin(const char *what, int child, int region, int shown)
{
    logging = 0;
    wsprintfA(line, "%s, %s\r\n", what, child ? "a child" : "a popup");
    put();
    InvalidateRect(under, NULL, TRUE);
    w = CreateWindowExA(0, class_name, "", (child ? WS_CHILD : WS_POPUP) | (shown ? WS_VISIBLE : 0),
        child ? 50 : 100, child ? 50 : 100, 100, 100, under, 0, 0, 0);
    if (region)
        SetWindowRgn(w, shape(0), FALSE);
    pump();
    if (shown) {
        InvalidateRect(under, NULL, TRUE);
        InvalidateRect(w, NULL, TRUE);
        pump();
        picture("before");
    }
    logging = 1;
}

static void end(void)
{
    pump();
    logging = 0;
    picture("after");
    DestroyWindow(w);
    pump();
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    static WNDCLASSA c;
    int child;
    c.lpfnWndProc = proc;
    c.lpszClassName = "RGNBEGIN";
    RegisterClassA(&c);
    c.lpszClassName = "RGNOWN";
    c.style = CS_OWNDC;
    RegisterClassA(&c);
    c.lpszClassName = "RGNCLASS";
    c.style = CS_CLASSDC;
    RegisterClassA(&c);
    c.lpszClassName = "RGNPARENT";
    c.style = CS_PARENTDC;
    RegisterClassA(&c);
    out = CreateFileA("C:\\PRB\\RGNBEGIN.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    under = CreateWindowExA(WS_EX_TOPMOST, "RGNBEGIN", "", WS_POPUP | WS_VISIBLE, 50, 50, 200, 200,
        0, 0, 0, 0);
    pump();
    for (child = 1; child >= 0; child--) {
        for (redraw = 0; redraw < 2; redraw++) {
            begin(redraw ? "SetWindowRgn(TRUE) on a window with a region"
                         : "SetWindowRgn(FALSE) on a window with a region", child, 1, 1);
            SetWindowRgn(w, shape(1), redraw);
            name(w, "SetWindowRgn returned");
            end();

            begin(redraw ? "SetWindowRgn(NULL, TRUE)" : "SetWindowRgn(NULL, FALSE)", child, 1, 1);
            SetWindowRgn(w, NULL, redraw);
            name(w, "SetWindowRgn returned");
            end();

            begin(redraw ? "SetWindowRgn(TRUE) in WM_PAINT, all invalid"
                         : "SetWindowRgn(FALSE) in WM_PAINT, all invalid", child, 1, 1);
            in_paint = 1;
            InvalidateRect(w, NULL, TRUE);
            end();

            begin(redraw ? "SetWindowRgn(TRUE) in WM_PAINT after a show"
                         : "SetWindowRgn(FALSE) in WM_PAINT after a show", child, 1, 0);
            in_paint = 1;
            SetWindowPos(w, 0, 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                | SWP_NOACTIVATE);
            end();

            begin(redraw ? "the game's: hidden, moved, shown, SetWindowRgn(TRUE) in WM_PAINT"
                         : "the game's: hidden, moved, shown, SetWindowRgn(FALSE) in WM_PAINT",
                  child, 1, 1);
            ShowWindow(w, SW_HIDE);
            pump();
            InvalidateRect(w, NULL, TRUE);
            MoveWindow(w, child ? 140 : 190, child ? 50 : 100, 100, 100, TRUE);
            in_paint = 1;
            MoveWindow(w, child ? 50 : 100, child ? 50 : 100, 100, 100, TRUE);
            SetWindowPos(w, 0, 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                | SWP_NOACTIVATE);
            RedrawWindow(under, NULL, NULL, RDW_INTERNALPAINT | 0x0200);
            MoveWindow(w, child ? 50 : 100, child ? 50 : 100, 100, 100, TRUE);
            end();
        }
    }
    /* What else ends the clipping to the update region, which is 20,20 to
     * 60,60 here. */
    for (child = 1; child >= 0; child--) {
        static const char *how[] = { "its parent's region", "a move", "a size", "a cover", "a hide",
            "a new frame" };
        RECT part = { 20, 20, 60, 60 };
        HRGN region;
        HDC dc;
        int i;
        for (i = 0; i < 6; i++) {
            begin(how[i], child, 0, 1);
            logging = 0;
            in_paint = i + 2;
            InvalidateRect(w, &part, FALSE);
            pump();
            DestroyWindow(w);
            pump();
        }
        for (i = 0; i < 2; i++) {
            begin(i ? "GetDCEx(DCX_INTERSECTUPDATE)" : "GetDCEx(DCX_INTERSECTRGN)", child, 1, 1);
            logging = 0;
            region = NULL;
            if (i)
                InvalidateRect(w, &part, FALSE);
            else
                region = CreateRectRgn(120, 120, 160, 180);
            dc = GetDCEx(w, region, DCX_CACHE | (i ? DCX_INTERSECTUPDATE : DCX_INTERSECTRGN));
            box_of(dc, "the DC");
            SetWindowRgn(w, shape(1), FALSE);
            box_of(dc, "after SetWindowRgn");
            ReleaseDC(w, dc);
            DestroyWindow(w);
            pump();
        }
    }
    /* Its own region, with 20,20 to 60,60 to paint, by the class's DC. */
    for (child = 1; child >= 0; child--) {
        static const char *classes[] = { "RGNBEGIN", "RGNOWN", "RGNCLASS", "RGNPARENT" };
        static const char *how[] = { "a new region", "a new region with a redraw", "no region" };
        RECT part = { 20, 20, 60, 60 };
        int i, kind;
        for (i = 0; i < 4; i++) {
            class_name = classes[i];
            for (kind = 0; kind < 3; kind++) {
                begin(classes[i], child, 1, 1);
                logging = 0;
                wsprintfA(line, "   %s\r\n", how[kind]);
                put();
                in_paint = kind + 8;
                InvalidateRect(w, &part, FALSE);
                pump();
                DestroyWindow(w);
                pump();
            }
            /* A window that had no region. */
            begin(classes[i], child, 0, 1);
            logging = 0;
            lstrcpyA(line, "   its first region\r\n");
            put();
            in_paint = 8;
            InvalidateRect(w, &part, FALSE);
            pump();
            DestroyWindow(w);
            pump();
            begin(classes[i], child, 1, 1);
            logging = 0;
            lstrcpyA(line, "   a new region in WM_ERASEBKGND\r\n");
            put();
            logging = -1;
            in_erase = 1;
            InvalidateRect(w, &part, TRUE);
            pump();
            logging = 0;
            DestroyWindow(w);
            pump();
        }
        class_name = "RGNBEGIN";
        /* What is to paint once a window with a region is shown, moved,
         * sized or invalidated, and once its parent is shown. */
        for (i = 0; i < 13; i++) {
            static const char *how[] = { "a show", "InvalidateRect(NULL)", "a move", "a larger size",
                "SWP_FRAMECHANGED", "a hide and a show of the parent",
                "a show, with a child", "a show, moved half off the screen",
                "a window over it going",
                "a show, with a child outside the region",
                "a show, moved half off the screen, with a child",
                "a show, with a frame that the region cuts off",
                "a show under another window" };
            HWND inner = 0, cover = 0;
            begin(how[i], child, 1, i && i != 6 && i != 7 && i < 9);
            logging = 0;
            if (i == 11) {
                DestroyWindow(w);
                w = CreateWindowExA(0, "RGNBEGIN", "", (child ? WS_CHILD : WS_POPUP) | WS_CAPTION
                    | WS_THICKFRAME, child ? 50 : 100, child ? 50 : 100, 100, 100, under, 0, 0, 0);
                SetWindowRgn(w, CreateRectRgn(30, 40, 60, 70), FALSE);
            }
            if (i == 9)
                inner = CreateWindowExA(0, "RGNBEGIN", "", WS_CHILD | WS_VISIBLE, 60, 60, 30, 30, w, 0,
                    0, 0);
            if (i == 6 || i == 10)
                inner = CreateWindowExA(0, "RGNBEGIN", "", WS_CHILD | WS_VISIBLE, 30, 30, 60, 60, w, 0,
                    0, 0);
            ValidateRect(w, NULL);
            switch (i) {
            case 1:
                InvalidateRect(w, NULL, TRUE);
                break;
            case 2:
                SetWindowPos(w, 0, child ? 60 : 110, child ? 60 : 110, 0, 0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                break;
            case 3:
                SetWindowPos(w, 0, 0, 0, 120, 120, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                break;
            case 4:
                SetWindowPos(w, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                    | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                break;
            case 5:
                ShowWindow(under, SW_HIDE);
                ShowWindow(under, SW_SHOWNA);
                break;
            case 12:
                cover = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 90, 90,
                    120, 120, 0, 0, 0, 0);
                ShowWindow(w, SW_SHOWNA);
                break;
            case 7:
            case 10:
                SetWindowPos(w, 0, -50, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                /* fall through */
            case 0:
            case 6:
            case 9:
            case 11:
                ShowWindow(w, SW_SHOWNA);
                break;
            case 8:
                cover = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 100, 100,
                    100, 50, 0, 0, 0, 0);
                ValidateRect(w, NULL);
                DestroyWindow(cover);
                break;
            }
            to_paint(w, "its");
            if (inner)
                to_paint(inner, "its child's");
            if (i == 11) {
                logging = 1;
                pump();
                logging = 0;
            }
            if (cover && i == 12)
                DestroyWindow(cover);
            DestroyWindow(w);
            pump();
        }
    }
    for (child = 0; child < 3; child++)
        unseen_child(child);
    DestroyWindow(under);
    lstrcpyA(line, "done\r\n");
    put();
    CloseHandle(out);
    return 0;
}
