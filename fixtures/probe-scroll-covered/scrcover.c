/* What ScrollWindow, ScrollWindowEx and ScrollDC copy and invalidate when
 * a part of the window is covered. One source for a 16-bit and a 32-bit
 * program, and with EDGE defined for the second pair of them. See
 * README.md. */
#include <windows.h>

#ifdef _WIN32
#ifdef EDGE
#define LOG "C:\\PRB\\SCREDG32.TXT"
#else
#define LOG "C:\\PRB\\SCRCOV32.TXT"
#endif
#define PROC LRESULT CALLBACK
#define EXPECTED GetProcessVersion(0)
#else
#ifdef EDGE
#define LOG "C:\\PRB\\SCREDG16.TXT"
#else
#define LOG "C:\\PRB\\SCRCOV16.TXT"
#endif
#define PROC LRESULT CALLBACK __export
/* GetExpWinVer is KERNEL.167; the headers lack it. */
typedef WORD (FAR PASCAL *EXPECTS)(HINSTANCE);
#define EXPECTED \
    (DWORD)((EXPECTS)GetProcAddress(GetModuleHandle("KERNEL"), MAKEINTRESOURCE(167)))(inst)
#endif

/* The window is COLS by ROWS cells of CELL pixels. */
#define COLS 16
#define ROWS 12
#define CELL 10
#define WIDE (COLS * CELL)
#define HIGH (ROWS * CELL)

#ifndef CLR_INVALID
#define CLR_INVALID 0xFFFFFFFFUL
#endif

#define COVER_COLOR RGB(255, 255, 255)
#define UNDER_COLOR RGB(0, 0, 0)

static HFILE out;
static HINSTANCE inst;
static char line[600];
static HWND top, target, cover;
static HRGN update, given;
static HWND child;
static int erases, logging, wide;
static char got[400];
static HWND second, hidden, grand;

static void put(LPCSTR s)
{
    _lwrite(out, s, lstrlen(s));
    _lwrite(out, "\r\n", 2);
}

/* The 18 colours every display has at 8 bits and more, but for the
 * cover's white and the black under everything. */
static COLORREF color(int col, int row)
{
    static const COLORREF c[14] = {
        RGB(128, 0, 0), RGB(0, 128, 0), RGB(128, 128, 0), RGB(0, 0, 128),
        RGB(128, 0, 128), RGB(0, 128, 128), RGB(192, 192, 192), RGB(128, 128, 128),
        RGB(255, 0, 0), RGB(0, 255, 0), RGB(255, 255, 0), RGB(0, 0, 255),
        RGB(255, 0, 255), RGB(0, 255, 255) };
    return c[(3 * col + 5 * row + 140) % 14];
}

#ifdef _WIN32
#define SetViewportOrg(d, x, y) SetViewportOrgEx(d, x, y, NULL)
#define SetWindowOrg(d, x, y) SetWindowOrgEx(d, x, y, NULL)
#define SetWindowExt(d, x, y) SetWindowExtEx(d, x, y, NULL)
#define SetViewportExt(d, x, y) SetViewportExtEx(d, x, y, NULL)
#endif

PROC proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_ERASEBKGND && w == target)
        erases++;
    if (logging && wide) {
        int n = w == target ? 'T' : w == child ? 'C' : w == second ? 'S' : w == hidden ? 'H' : w == grand ? 'G' : 0;
        if (n && lstrlen(got) < 370) {
            if (m == WM_MOVE)
                wsprintf(got + lstrlen(got), " %c3:%d,%d", n, (int)(short)LOWORD(lp), (int)(short)HIWORD(lp));
            else
                wsprintf(got + lstrlen(got), " %c%X", n, m);
        }
    } else if (logging && w == child) {
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED)
            wsprintf(got + lstrlen(got), " %X:%X", m, ((WINDOWPOS FAR *)lp)->flags);
        else
            wsprintf(got + lstrlen(got), " %X", m);
    }
    return DefWindowProc(w, m, wp, lp);
}

static void settle(void)
{
    MSG m;
    int i;
    for (i = 0; i < 3; i++)
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
}

/* The cells of `w` in their colours. */
static void pattern(HWND w)
{
    HDC dc = GetDC(w);
    int c, r;
    for (r = 0; r < ROWS; r++)
        for (c = 0; c < COLS; c++) {
            HBRUSH b = CreateSolidBrush(color(c, r));
            RECT q;
            SetRect(&q, c * CELL, r * CELL, (c + 1) * CELL, (r + 1) * CELL);
            FillRect(dc, &q, b);
            DeleteObject(b);
        }
    ReleaseDC(w, dc);
}

/* What the screen shows in each cell: 's' the cell that is dx, dy before
 * it, '.' its own colour, 'C' the cover, '#' black, ' ' off the screen, '?'
 * another colour. Beside it the update region, and the region that the
 * call gave: 'u' and 'g'. */
static void show(int dx, int dy, int gave)
{
    HDC dc = GetDC(0);
    POINT o;
    int c, r;
    o.x = o.y = 0;
    ClientToScreen(target, &o);
    for (r = 0; r < ROWS; r++) {
        LPSTR p = line;
        for (c = 0; c < COLS; c++) {
            int x = o.x + c * CELL + CELL / 2, y = o.y + r * CELL + CELL / 2;
            COLORREF at = x < 0 || y < 0 ? CLR_INVALID : GetPixel(dc, x, y);
            COLORREF from = GetNearestColor(dc, color(c - dx / CELL, r - dy / CELL));
            COLORREF own = GetNearestColor(dc, color(c, r));
            *p++ = at == CLR_INVALID ? ' ' : at == COVER_COLOR ? 'C' : at == UNDER_COLOR ? '#'
                : at == own ? '.' : at == from ? 's' : '?';
        }
        *p++ = ' ';
        *p++ = '|';
        *p++ = ' ';
        for (c = 0; c < COLS; c++)
            *p++ = PtInRegion(update, c * CELL + CELL / 2, r * CELL + CELL / 2) ? 'u' : '.';
        if (gave) {
            *p++ = ' ';
            *p++ = '|';
            *p++ = ' ';
            for (c = 0; c < COLS; c++)
                *p++ = PtInRegion(given, c * CELL + CELL / 2, r * CELL + CELL / 2) ? 'g' : '.';
        }
        *p = 0;
        put(line);
    }
    ReleaseDC(0, dc);
}

/* What covers the window. */
#define NONE 0
#define POPUP 1        /* a popup over the middle */
#define POPUP_LEFT 2   /* a popup over the left edge */
#define POPUP_ALL 3    /* a popup over all of it */
#define SIBLING 4      /* the window is a child, under a sibling, with WS_CLIPSIBLINGS */
#define SIBLING_NC 5   /* as before, without WS_CLIPSIBLINGS */
#define CHILD 6        /* its own child, with WS_CLIPCHILDREN */
#define CHILD_NC 7     /* its own child, without WS_CLIPCHILDREN */
#define OFF_SCREEN 8   /* its left part is off the screen */
#define OFF_PARENT 9   /* a child whose left part is out of its parent */
#define REGION 10      /* a window region leaves out the middle */
#define PARENT_REGION 11 /* its parent's region leaves out the middle */
#define CHILD_POPUP 12 /* its own child, whose left half is under a popup */
#define KINDS 13

static const char *const kinds[KINDS] = {
    "nothing", "a popup", "a popup over its left edge", "a popup over all of it",
    "a sibling, WS_CLIPSIBLINGS", "a sibling, no WS_CLIPSIBLINGS",
    "its child, WS_CLIPCHILDREN", "its child, no WS_CLIPCHILDREN",
    "off the screen on the left", "out of its parent on the left",
    "its own region", "its parent's region", "its child, half under a popup" };

static HWND make(DWORD style, int x, int y, int w, int h, HWND parent, int white)
{
    return CreateWindow(white ? "SCRCOVER" : "SCRUNDER", "", style | WS_VISIBLE, x, y, w, h,
        parent, 0, inst, NULL);
}

#ifdef _WIN32
static HRGN holed(void)
{
    HRGN all = CreateRectRgn(0, 0, WIDE, HIGH), hole = CreateRectRgn(50, 40, 90, 80);
    CombineRgn(all, all, hole, RGN_DIFF);
    DeleteObject(hole);
    return all;
}
#endif

static void build(int kind)
{
    int within = kind == SIBLING || kind == SIBLING_NC || kind == OFF_PARENT || kind == PARENT_REGION;
    DWORD style = WS_POPUP | (kind == CHILD ? WS_CLIPCHILDREN : 0);
    cover = child = 0;
    top = make(style, kind == OFF_SCREEN ? -40 : 100, 100, WIDE, HIGH, 0, 0);
    target = top;
    if (within)
        target = make(WS_CHILD | (kind == SIBLING_NC ? 0 : WS_CLIPSIBLINGS),
            kind == OFF_PARENT ? -40 : 0, 0, WIDE, HIGH, top, 0);
    switch (kind) {
    case POPUP: cover = make(WS_POPUP, 150, 140, 40, 40, top, 1); break;
    case POPUP_LEFT: cover = make(WS_POPUP, 90, 140, 40, 40, top, 1); break;
    case POPUP_ALL: cover = make(WS_POPUP, 100, 100, WIDE, HIGH, top, 1); break;
    case SIBLING: case SIBLING_NC:
        cover = make(WS_CHILD | WS_CLIPSIBLINGS, 50, 40, 40, 40, top, 1);
        SetWindowPos(cover, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        break;
    case CHILD: case CHILD_NC: child = cover = make(WS_CHILD, 50, 40, 40, 40, target, 1); break;
    case CHILD_POPUP:
        child = make(WS_CHILD, 50, 40, 40, 40, target, 0);
        cover = make(WS_POPUP, 150, 130, 20, 60, top, 1);
        break;
#ifdef _WIN32
    case REGION: SetWindowRgn(target, holed(), TRUE); break;
    case PARENT_REGION: SetWindowRgn(top, holed(), TRUE); break;
#endif
    }
    settle();
    UpdateWindow(top);
    pattern(target);
    if (child) {
        InvalidateRect(child, NULL, TRUE);
        UpdateWindow(child);
    }
    if (cover) {
        InvalidateRect(cover, NULL, TRUE);
        UpdateWindow(cover);
    }
    settle();
    ValidateRect(target, NULL);
    if (cover)
        ValidateRect(cover, NULL);
    if (child)
        ValidateRect(child, NULL);
}

static void box(LPSTR to, LPCSTR name, const RECT FAR *r)
{
    wsprintf(to, ", %s %d %d %d %d", name, (int)r->left, (int)r->top, (int)r->right, (int)r->bottom);
}

#ifndef EDGE
/* How it scrolls. */
#define WINDOW 0       /* ScrollWindow */
#define EX_0 1         /* ScrollWindowEx, no flags */
#define EX_INVALIDATE 2
#define EX_ERASE 3
#define EX_CHILDREN 4
#define DC 5           /* ScrollDC */
#define DC_CLIPPED 6   /* ScrollDC of a DC with a clip region */
#define WINDOW_PART 7  /* ScrollWindow with a rectangle and a clip */
#define WINDOW_DIRTY 8 /* ScrollWindow with a part that was to be painted */
#define DC_DIRTY 9     /* ScrollDC with such a part */
#define EX_0_DIRTY 10  /* ScrollWindowEx with such a part, without flags */
#define EX_INVALIDATE_DIRTY 11
#define EX_CHILDREN_DIRTY 12
#define PART_DIRTY 13  /* WINDOW_PART with such a part */
#define EX_CHILDREN_PART 14 /* children, and a rectangle that cuts one */
#define CALLS 15

static const char *const calls[CALLS] = {
    "ScrollWindow", "ScrollWindowEx 0", "ScrollWindowEx SW_INVALIDATE",
    "ScrollWindowEx SW_INVALIDATE | SW_ERASE",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN", "ScrollDC", "ScrollDC, clip region",
    "ScrollWindow, rectangle 20 20 130 100, clip 30 10 140 90",
    "ScrollWindow, 60 50 120 100 invalid", "ScrollDC, 60 50 120 100 invalid",
    "ScrollWindowEx 0, 60 50 120 100 invalid",
    "ScrollWindowEx SW_INVALIDATE, 60 50 120 100 invalid",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN, 60 50 120 100 invalid",
    "ScrollWindow, rectangle 20 20 130 100, clip 30 10 140 90, 60 50 120 100 invalid",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN, rectangle 20 20 70 100" };

static void run(int kind, int call, int dx, int dy)
{
    RECT part, clip, dirty, gave, box_of, at;
    int answer, r, regions = 0;
    HDC dc;
    build(kind);
    SetRect(&part, 20, 20, 130, 100);
    SetRect(&clip, 30, 10, 140, 90);
    SetRect(&dirty, 60, 50, 120, 100);
    SetRect(&gave, -1, -1, -1, -1);
    SetRectRgn(given, 0, 0, 0, 0);
    if (call == WINDOW_DIRTY || (call >= DC_DIRTY && call <= PART_DIRTY))
        InvalidateRect(target, &dirty, FALSE);
    erases = 0;
    got[0] = 0;
    logging = 1;
    switch (call) {
    case WINDOW: case WINDOW_DIRTY:
        answer = 0;
        ScrollWindow(target, dx, dy, NULL, NULL);
        break;
    case WINDOW_PART: case PART_DIRTY:
        answer = 0;
        ScrollWindow(target, dx, dy, &part, &clip);
        break;
    case DC: case DC_CLIPPED: case DC_DIRTY:
        dc = GetDC(target);
        if (call == DC_CLIPPED)
            IntersectClipRect(dc, 30, 10, 140, 90);
        answer = ScrollDC(dc, dx, dy, NULL, NULL, given, &gave) != 0;
        ReleaseDC(target, dc);
        regions = 1;
        break;
    default:
        SetRect(&part, 20, 20, 70, 100);
        answer = ScrollWindowEx(target, dx, dy, call == EX_CHILDREN_PART ? &part : NULL, NULL, given,
            &gave, call == EX_0 || call == EX_0_DIRTY ? 0
            : call == EX_INVALIDATE || call == EX_INVALIDATE_DIRTY ? SW_INVALIDATE
            : call == EX_ERASE ? SW_INVALIDATE | SW_ERASE : SW_INVALIDATE | SW_SCROLLCHILDREN);
        regions = 1;
    }
    logging = 0;
    r = GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &box_of);
    wsprintf(line, "== under %s: %s by %d, %d", kinds[kind], calls[call], dx, dy);
    put(line);
    wsprintf(line, "returned %d, erases %d, update region %d", answer, erases, r);
    box(line + lstrlen(line), "its box", &box_of);
    if (regions) {
        GetRgnBox(given, &box_of);
        box(line + lstrlen(line), "given", &box_of);
        box(line + lstrlen(line), "rectangle", &gave);
    }
    if (child) {
        put(line);
        lstrcpy(line, "the child");
        GetWindowRect(child, &at);
        OffsetRect(&at, -100, -100);
        box(line + lstrlen(line), "at", &at);
        r = GetUpdateRgn(child, update, FALSE);
        GetRgnBox(update, &box_of);
        wsprintf(line + lstrlen(line), ", its update region %d", r);
        box(line + lstrlen(line), "its box", &box_of);
        wsprintf(line + lstrlen(line), ", messages%s", got[0] ? (LPSTR)got : (LPSTR)" none");
        GetUpdateRgn(target, update, FALSE);
    }
    put(line);
    show(dx, dy, regions);
    /* What the window paints when nothing covers it any more. */
    if (cover && kind <= SIBLING_NC) {
        DestroyWindow(cover);
        r = GetUpdateRgn(target, update, FALSE);
        GetRgnBox(update, &box_of);
        wsprintf(line, "without the cover: update region %d", r);
        box(line + lstrlen(line), "its box", &box_of);
        put(line);
    }
    DestroyWindow(top);
    settle();
}

static void all(void)
{
    static const int by[5][2] = { { 20, 0 }, { -20, 0 }, { 0, 20 }, { 20, 10 }, { -7, 3 } };
    int k, c, i;
    for (k = 0; k < KINDS; k++) {
#ifndef _WIN32
        if (k == REGION || k == PARENT_REGION)
            continue; /* a 16-bit program has no SetWindowRgn to link with */
#endif
        for (i = 0; i < 5; i++)
            run(k, WINDOW, by[i][0], by[i][1]);
        for (c = 1; c < CALLS; c++)
            run(k, c, 20, 0);
        run(k, DC, -20, 10);
        run(k, EX_INVALIDATE, 200, 0);
    }
    put("done");
}

#else
/* The rest: what is left when the scroll has nothing to copy, or a clip that
 * misses the child, and what ScrollDC gives where a unit isn't a pixel or
 * the origin has moved. The child is at 50, 40 and is 40 by 40. */
#define EDGES 19
static const char *const edges[EDGES] = {
    "ScrollWindow of a client area without height",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN of a client area without height",
    "ScrollWindow of a hidden window",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN of a hidden window",
    "ScrollWindow, clip 0 0 40 30", "ScrollWindow, clip 0 0 70 120",
    "ScrollWindow, clip 10 10 10 10", "ScrollWindow, rectangle 10 10 10 10",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN, clip 0 0 40 30",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN, clip 0 0 70 120",
    "ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN, clip 10 10 10 10",
    "ScrollWindow, the child minimized", "ScrollWindow, the pointer over the child",
    "ScrollWindow by 0, 0",
    "ScrollDC, viewport origin 10 5", "ScrollDC, viewport origin 10 5, rectangle 20 20 60 60, clip 0 0 70 70",
    "ScrollDC, window origin 10 5, rectangle 20 20 60 60, clip 0 0 70 70",
    "ScrollDC, 3 pixels to 2 units, rectangle 20 20 60 60, clip 0 0 70 70",
    "ScrollDC, 3 pixels to 2 units, by half as much" };

static void edge(int kind, int n, int dx, int dy)
{
    RECT a, b, gave, box_of, at;
    int answer = 0, r, regions = 0;
    build(kind);
    SetRect(&gave, -1, -1, -1, -1);
    SetRectRgn(given, 0, 0, 0, 0);
    if (n < 2)
        SetWindowPos(target, 0, 0, 0, WIDE, 0, SWP_NOMOVE | SWP_NOZORDER);
    else if (n < 4)
        ShowWindow(target, SW_HIDE);
    else if (n == 11)
        ShowWindow(child, SW_SHOWMINNOACTIVE);
    else if (n == 12)
        SetCursorPos(160, 150);
    settle();
    ValidateRect(target, NULL);
    ValidateRect(child, NULL);
    erases = 0;
    got[0] = 0;
    logging = 1;
    SetRect(&a, 0, 0, 40, 30);
    if (n == 5 || n == 9)
        SetRect(&a, 0, 0, 70, 120);
    if (n == 6 || n == 7 || n == 10)
        SetRect(&a, 10, 10, 10, 10);
    if (n == 1 || n == 3 || (n >= 8 && n <= 10)) {
        answer = ScrollWindowEx(target, dx, dy, NULL, n < 8 ? NULL : &a, given, &gave,
            SW_INVALIDATE | SW_SCROLLCHILDREN);
        regions = 1;
    } else if (n < 14) {
#ifdef _WIN32
        answer =
#endif
        ScrollWindow(target, dx, dy, n == 7 ? &a : NULL, n >= 4 && n <= 6 ? &a : NULL);
        if (n == 12)
            settle();
    } else {
        HDC dc = GetDC(target);
        if (n < 16)
            SetViewportOrg(dc, 10, 5);
        else if (n == 16)
            SetWindowOrg(dc, 10, 5);
        else {
            SetMapMode(dc, MM_ANISOTROPIC);
            SetWindowExt(dc, 2, 2);
            SetViewportExt(dc, 3, 3);
        }
        SetRect(&a, 20, 20, 60, 60);
        SetRect(&b, 0, 0, 70, 70);
        answer = ScrollDC(dc, n == 18 ? dx / 2 : dx, dy, n == 14 ? NULL : &a, n == 14 ? NULL : &b, given,
            &gave) != 0;
        ReleaseDC(target, dc);
        regions = 1;
    }
    logging = 0;
    wsprintf(line, "== under %s: %s by %d, %d", kinds[kind], edges[n], dx, dy);
    put(line);
    r = GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &box_of);
    wsprintf(line, "returned %d, erases %d, update region %d", answer, erases, r);
    box(line + lstrlen(line), "its box", &box_of);
    if (regions) {
        GetRgnBox(given, &box_of);
        box(line + lstrlen(line), "given", &box_of);
        box(line + lstrlen(line), "rectangle", &gave);
    }
    put(line);
    GetWindowRect(child, &at);
    OffsetRect(&at, -100, -100);
    lstrcpy(line, "the child");
    box(line + lstrlen(line), "at", &at);
    r = GetUpdateRgn(child, update, FALSE);
    GetRgnBox(update, &box_of);
    wsprintf(line + lstrlen(line), ", its update region %d", r);
    box(line + lstrlen(line), "its box", &box_of);
    wsprintf(line + lstrlen(line), ", messages%s", got[0] ? (LPSTR)got : (LPSTR)" none");
    put(line);
    GetUpdateRgn(target, update, FALSE);
    if (n >= 4)
        show(n >= 17 ? dx * 3 / 2 : dx, n >= 17 ? dy * 3 / 2 : dy, regions);
    if (n == 12)
        SetCursorPos(600, 440);
    DestroyWindow(top);
    settle();
}

static HWND maker(LPCSTR name, DWORD style, int x, int y, int w, int h, HWND parent)
{
    return CreateWindow(name, "", style, x, y, w, h, parent, 0, inst, NULL);
}

static void said(LPCSTR what, int answer, int map, int dx, int dy)
{
    RECT b, at;
    int r = GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &b);
    wsprintf(line, "== %s", what);
    put(line);
    wsprintf(line, "answer %d, update region %d", answer, r);
    box(line + lstrlen(line), "its box", &b);
    put(line);
    if (child) {
        GetWindowRect(child, &at);
        OffsetRect(&at, -100, -100);
        lstrcpy(line, "the child");
        box(line + lstrlen(line), "at", &at);
        r = GetUpdateRgn(child, update, FALSE);
        GetRgnBox(update, &b);
        wsprintf(line + lstrlen(line), ", its update region %d", r);
        box(line + lstrlen(line), "its box", &b);
        put(line);
        GetUpdateRgn(target, update, FALSE);
    }
    wsprintf(line, "messages%s", got[0] ? (LPSTR)got : (LPSTR)" none");
    put(line);
    if (map)
        show(dx, dy, 0);
}

static void end(void)
{
    logging = wide = 0;
    DestroyWindow(top);
    settle();
}

#ifdef _WIN32
#define SCROLL(a, b, c, d, e) ScrollWindow(a, b, c, d, e)
#else
#define SCROLL(a, b, c, d, e) (ScrollWindow(a, b, c, d, e), 0)
#endif
#define EX(dx, dy, r, c, f) ScrollWindowEx(target, dx, dy, r, c, NULL, NULL, f)

static void caret(int n)
{
    static const char *const names[12] = { "caret: ScrollWindow", "caret: ScrollWindow, rectangle and clip",
        "caret: ScrollWindowEx SW_INVALIDATE", "caret: ScrollWindowEx SW_INVALIDATE | SW_SCROLLCHILDREN",
        "caret: ScrollWindow, rectangle 100 0 160 120",
        "caret: ScrollWindowEx with children, rectangle 20 20 130 100", "caret in a child: ScrollWindow",
        "hidden caret: ScrollWindow", "caret: ScrollWindowEx with children, rectangle 100 0 160 120",
        "caret: ScrollWindowEx with children, rectangle 61 0 160 120",
        "caret: ScrollWindowEx with children, rectangle 160 0 0 120",
        "caret: ScrollWindowEx with children, clip 150 110 10 10" };
    RECT part, clip;
    POINT p;
    HDC dc;
    int a = 0;
    build(n == 6 ? CHILD_NC : NONE);
    got[0] = 0;
    SetRect(&part, 20, 20, 130, 100);
    SetRect(&clip, 30, 10, 140, 90);
    SetFocus(n == 6 ? child : target);
    settle();
    CreateCaret(n == 6 ? child : target, 0, 2, 10);
    SetCaretPos(n == 6 ? 10 : 60, n == 6 ? 10 : 50);
    if (n != 7)
        ShowCaret(n == 6 ? child : target);
    ValidateRect(target, NULL);
    if (n == 4 || n >= 8)
        SetRect(&part, n == 10 ? 160 : n == 9 ? 61 : 100, 0, n == 10 ? 0 : 160, 120);
    if (n == 0) a = SCROLL(target, 20, 0, NULL, NULL);
    if (n == 1) a = SCROLL(target, 20, 0, &part, &clip);
    if (n == 2) a = EX(20, 0, NULL, NULL, SW_INVALIDATE);
    if (n == 3) a = EX(20, 0, NULL, NULL, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 4) a = SCROLL(target, 20, 0, &part, NULL);
    if (n == 11) SetRect(&clip, 150, 110, 10, 10);
    if (n == 11) a = EX(20, 0, NULL, &clip, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 5 || (n >= 8 && n < 11)) a = EX(20, 0, &part, NULL, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 6 || n == 7) a = SCROLL(target, 20, 0, NULL, NULL);
    GetCaretPos(&p);
    DestroyCaret();
    said(names[n], a, 0, 0, 0);
    dc = GetDC(target);
    wsprintf(line, "the caret at %d %d; its old place clean %d, its new one %d", (int)p.x, (int)p.y,
        GetPixel(dc, 61, 55) == GetPixel(dc, 65, 55), GetPixel(dc, 81, 55) == GetPixel(dc, 85, 55));
    put(line);
    ReleaseDC(target, dc);
    end();
}

static void own(int n)
{
    static const char *const names[17] = { "own DC, 3 pixels to 2 units: ScrollWindow by 20, 0",
        "own DC, 3 to 2: ScrollWindow by 20, 0, rectangle 20 20 60 60",
        "own DC, 3 to 2: ScrollWindowEx by 20, 0", "own DC, 3 to 2: ScrollWindowEx, rectangle 20 20 60 60",
        "own DC, origin 10 5: ScrollWindow by 20, 0, rectangle 20 20 60 60",
        "own DC, clip region 0 0 80 60: ScrollWindow by 20, 0",
        "own DC, origin 10 5: ScrollWindowEx by 20, 0, rectangle 20 20 60 60",
        "own DC, clip region 0 0 80 60: ScrollWindowEx by 20, 0",
        "own DC, 3 to 2: ScrollWindow, rectangle 20 20 60 60, clip 30 10 90 50",
        "own DC, 3 to 2: ScrollWindow by 20, 0 with a child", "class DC, 3 to 2: ScrollWindow, rectangle 20 20 60 60",
        "own DC, 3 to 2, 60 50 120 100 invalid: ScrollWindow by 20, 0",
        "own DC, 3 to 2: ScrollWindow by -1, 0 with a child", "own DC, 3 to 2: ScrollWindow by -3, 0 with a child",
        "own DC, MM_LOENGLISH: ScrollWindow by 0, -20 with a child",
        "own DC, MM_LOENGLISH: ScrollWindow by 0, -20, rectangle 20 -20 60 -60",
        "own DC, MM_LOENGLISH: ScrollWindow by 0, -20, rectangle 20 -60 60 -20" };
    RECT part, c;
    HDC dc;
    int a = 0;
    cover = child = 0;
    top = target = maker(n == 10 ? "SCRCLASS" : "SCROWN", WS_POPUP | WS_VISIBLE, 100, 100, WIDE, HIGH, 0);
    settle();
    pattern(target);
    if (n == 9 || (n >= 12 && n <= 14)) {
        child = make(WS_CHILD, 50, 40, 40, 40, target, 1);
        settle();
        ValidateRect(child, NULL);
    }
    ValidateRect(target, NULL);
    SetRect(&c, 60, 50, 120, 100);
    if (n == 11)
        InvalidateRect(target, &c, FALSE);
    dc = GetDC(target);
    if (n >= 14)
        SetMapMode(dc, MM_LOENGLISH);
    else if (n < 4 || n >= 8) {
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExt(dc, 2, 2);
        SetViewportExt(dc, 3, 3);
    } else if (n == 4 || n == 6)
        SetViewportOrg(dc, 10, 5);
    else
        IntersectClipRect(dc, 0, 0, 80, 60);
    got[0] = 0;
    SetRect(&part, 20, 20, 60, 60);
    SetRect(&c, 30, 10, 90, 50);
    if (n == 8) a = SCROLL(target, 20, 0, &part, &c);
    if (n == 7) a = EX(20, 0, NULL, NULL, SW_INVALIDATE);
    if (n == 6) a = EX(20, 0, &part, NULL, SW_INVALIDATE);
    logging = wide = 1;
    if (n == 0 || n == 5 || n == 9 || n == 11) a = SCROLL(target, 20, 0, NULL, NULL);
    logging = 0;
    if (n >= 14) {
        POINT to[2];
        to[0].x = to[0].y = 0;
        to[1].x = to[1].y = 20;
        LPtoDP(dc, to, 2);
        wsprintf(line, "20 units are %d %d pixels", (int)(to[1].x - to[0].x), (int)(to[1].y - to[0].y));
        put(line);
        SetRect(&part, 20, n == 15 ? -20 : -60, 60, n == 15 ? -60 : -20);
    }
    logging = 1;
    if (n == 12 || n == 13) a = SCROLL(target, n == 12 ? -1 : -3, 0, NULL, NULL);
    if (n == 14) a = SCROLL(target, 0, -20, NULL, NULL);
    logging = 0;
    if (n >= 15) a = SCROLL(target, 0, -20, &part, NULL);
    if (n == 1 || n == 4 || n == 10) a = SCROLL(target, 20, 0, &part, NULL);
    if (n == 2) a = EX(20, 0, NULL, NULL, SW_INVALIDATE);
    if (n == 3) a = EX(20, 0, &part, NULL, SW_INVALIDATE);
    SetMapMode(dc, MM_TEXT);
    SetViewportOrg(dc, 0, 0);
    SelectClipRgn(dc, 0);
    said(names[n], a, 1, n == 0 || n == 1 || n >= 8 ? 30 : 20, 0);
    end();
}

static void children(int kind, int n)
{
    static const char *const names[25] = { "rectangle 0 0 40 120 that misses the child, SW_SCROLLCHILDREN",
        "rectangle -60 0 -10 120, a child at -50, SW_SCROLLCHILDREN",
        "ScrollWindow, the child's 10 10 30 30 invalid", "ScrollWindowEx with children, the child's 10 10 30 30 invalid",
        "ScrollWindowEx, the child's 10 10 30 30 invalid", "SW_ERASE alone", "SW_ERASE | SW_SCROLLCHILDREN",
        "ScrollWindow, 60 50 120 100 invalid, clip 10 10 10 10", "ScrollWindow of a hidden window, 60 50 120 100 invalid",
        "more children: ScrollWindow", "the pointer leaves the child", "the pointer gets the child",
        "the pointer over a child that a rectangle moves", "ScrollWindow by 20, 10", "flags 0, no region or rectangle, by 20, 10",
        "flags 0, no region or rectangle, by 0, 0", "ScrollWindowEx, rectangle -30 0 60 120",
        "flags 0, no region or rectangle, by 20, 10, clip 10 10 100 100",
        "flags 0, no region or rectangle, by 20, 10, 60 50 120 100 invalid", "flags 0, a rectangle, by 20, 10",
        "ScrollWindowEx, rectangle -30 0 60 120, clip 10 10 150 110",
        "ScrollWindowEx, rectangle 0 0 20 120, clip 30 0 160 120",
        "ScrollWindowEx with children, rectangle 60 0 20 120",
        "ScrollWindowEx with children, rectangle 0 120 160 0",
        "ScrollWindowEx with children, clip 150 110 10 10" };
    RECT part, c;
    int a = 0, dx = 20, dy = 0;
    build(kind);
    second = hidden = grand = 0;
    if (n == 1)
        SetWindowPos(child, 0, -50, 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    if (n == 9) {
        second = make(WS_CHILD, 100, 10, 20, 20, target, 1);
        hidden = maker("SCRCOVER", WS_CHILD, 10, 90, 20, 20, target);
        grand = make(WS_CHILD, 5, 5, 10, 10, child, 0);
    }
    if (n == 10) SetCursorPos(155, 160);
    if (n == 11) SetCursorPos(195, 160);
    if (n == 12) SetCursorPos(175, 160);
    settle();
    pattern(target);
    if (child) {
        InvalidateRect(child, NULL, TRUE);
        UpdateWindow(child);
    }
    ValidateRect(target, NULL);
    if (child) ValidateRect(child, NULL);
    SetRect(&c, 10, 10, 30, 30);
    if (n >= 2 && n <= 4 && child)
        InvalidateRect(child, &c, FALSE);
    SetRect(&c, 60, 50, 120, 100);
    if (n == 8)
        ShowWindow(target, SW_HIDE);
    if (n == 7 || n == 8 || n == 18)
        InvalidateRect(target, &c, FALSE);
    got[0] = 0;
    logging = wide = 1;
    SetRect(&part, 0, 0, 40, 120);
    if (n == 1) SetRect(&part, -60, 0, -10, 120);
    if (n == 12) SetRect(&part, 40, 0, 120, 120);
    SetRect(&c, 10, 10, 10, 10);
    if (n == 0 || n == 1 || n == 12) a = EX(dx, dy, &part, NULL, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 2 || (n >= 8 && n <= 11)) a = SCROLL(target, dx, dy, NULL, NULL);
    if (n == 3) a = EX(dx, dy, NULL, NULL, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 4) a = EX(dx, dy, NULL, NULL, SW_INVALIDATE);
    if (n == 5) a = EX(dx, dy, NULL, NULL, SW_ERASE);
    if (n == 6) a = EX(dx, dy, NULL, NULL, SW_ERASE | SW_SCROLLCHILDREN);
    if (n == 7) a = SCROLL(target, dx, dy, NULL, &c);
    if (n == 13) a = SCROLL(target, dx, dy = 10, NULL, NULL);
    if (n == 14) a = EX(dx, dy = 10, NULL, NULL, 0);
    if (n == 15) a = EX(dx = 0, 0, NULL, NULL, 0);
    if (n == 16 || n == 20) SetRect(&part, -30, 0, 60, 120);
    if (n == 16) a = EX(dx, dy, &part, NULL, SW_INVALIDATE);
    if (n == 17) SetRect(&c, 10, 10, 100, 100);
    if (n == 17) a = EX(dx, dy = 10, NULL, &c, 0);
    if (n == 18) a = EX(dx, dy = 10, NULL, NULL, 0);
    if (n == 19) a = ScrollWindowEx(target, dx, dy = 10, NULL, NULL, NULL, &c, 0);
    if (n == 20) SetRect(&c, 10, 10, 150, 110);
    if (n == 20) a = EX(dx, dy, &part, &c, SW_INVALIDATE);
    if (n == 21) SetRect(&part, 0, 0, 20, 120);
    if (n == 21) SetRect(&c, 30, 0, 160, 120);
    if (n == 21) a = EX(dx, dy, &part, &c, SW_INVALIDATE);
    if (n == 22) SetRect(&part, 60, 0, 20, 120);
    if (n == 23) SetRect(&part, 0, 120, 160, 0);
    if (n == 22 || n == 23) a = EX(dx, dy, &part, NULL, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n == 24) SetRect(&c, 150, 110, 10, 10);
    if (n == 24) a = EX(dx, dy, NULL, &c, SW_INVALIDATE | SW_SCROLLCHILDREN);
    if (n >= 10 && n <= 12)
        settle();
    logging = 0;
    said(names[n], a, n != 8 && (n < 10 || n > 12), dx, dy);
    SetCursorPos(600, 440);
    end();
}

/* Where the colours change along the middle of row 5, and the child's place. */
static void exact(int n)
{
    static const char *const names[7] = { "by 1", "by -1", "by 1, clip 11 0 100 80", "by -1, clip 11 0 100 80",
        "by 3, clip 11 0 100 80", "by -3, clip 11 0 100 80", "by -1, the left pixel off the screen" };
    static const int by[7] = { 1, -1, 1, -1, 3, -3, -1 };
    COLORREF was, now;
    RECT c, b;
    POINT p;
    HDC dc;
    int a, x;
    cover = child = 0;
    top = target = maker("SCROWN", WS_POPUP | WS_VISIBLE, n == 6 ? -1 : 100, 100, WIDE, HIGH, 0);
    settle();
    pattern(target);
    child = make(WS_CHILD, 50, 40, 40, 40, target, 1);
    settle();
    ValidateRect(child, NULL);
    ValidateRect(target, NULL);
    dc = GetDC(target);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExt(dc, 2, 2);
    SetViewportExt(dc, 3, 3);
    SetRect(&c, 11, 0, 100, 80);
    a = SCROLL(target, by[n], 0, NULL, n >= 2 && n < 6 ? &c : NULL);
    SetMapMode(dc, MM_TEXT);
    GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &b);
    GetWindowRect(child, &c);
    p.x = c.left;
    p.y = c.top;
    ScreenToClient(target, &p);
    wsprintf(line, "== own DC, 3 to 2: ScrollWindow %s: %d, the child at %d", names[n], a, (int)p.x);
    box(line + lstrlen(line), "to paint", &b);
    put(line);
    ReleaseDC(target, dc);
    dc = GetDC(0);
    x = n == 6 ? 0 : 100;
    was = GetPixel(dc, x, 155);
    lstrcpy(line, "colours change at");
    for (a = x + 1; a < (n == 6 ? 159 : 260); a++) {
        now = GetPixel(dc, a, 155);
        if (now != was)
            wsprintf(line + lstrlen(line), " %d", a - (n == 6 ? -1 : 100));
        was = now;
    }
    ReleaseDC(0, dc);
    put(line);
    end();
}

/* As exact, up and down, with the y axis down (n < 2) and up. */
static void upright(int n)
{
    static const int by[4] = { 1, -1, 1, -1 };
    COLORREF was, now;
    RECT b;
    HDC dc;
    int a, y;
    cover = child = 0;
    top = target = maker("SCROWN", WS_POPUP | WS_VISIBLE, 100, 100, WIDE, HIGH, 0);
    settle();
    pattern(target);
    ValidateRect(target, NULL);
    dc = GetDC(target);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExt(dc, 2, 2);
    SetViewportExt(dc, 3, n < 2 ? 3 : -3);
    a = SCROLL(target, 0, by[n], NULL, NULL);
    SetMapMode(dc, MM_TEXT);
    ReleaseDC(target, dc);
    GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &b);
    wsprintf(line, "== own DC, 3 to 2, y axis %s: ScrollWindow by 0, %d: %d", n < 2 ? (LPSTR)"down" : (LPSTR)"up", by[n], a);
    box(line + lstrlen(line), "to paint", &b);
    put(line);
    dc = GetDC(0);
    was = GetPixel(dc, 130, 100);
    lstrcpy(line, "colours change at");
    for (y = 1; y < HIGH; y++) {
        now = GetPixel(dc, 130, 100 + y);
        if (now != was)
            wsprintf(line + lstrlen(line), " %d", y);
        was = now;
    }
    ReleaseDC(0, dc);
    put(line);
    end();
}

/* Up and down in a scaled DC whose origin has moved, with a child. */
static void moved(int n)
{
    RECT c;
    static const int by[12] = { 1, -1, 1, -1, 20, -20, 20, -20, 20, -20, 1, -1 };
    static const int org[12] = { 1, 1, 1, 1, -13, -13, -30, -30, -77, -77, 0, 0 };
    COLORREF was, now;
    RECT b;
    POINT p;
    HDC dc;
    int a, y;
    cover = 0;
    top = target = maker("SCROWN", WS_POPUP | WS_VISIBLE, 100, 100, WIDE, HIGH, 0);
    settle();
    pattern(target);
    child = make(WS_CHILD, 50, 40, 40, 40, target, 1);
    settle();
    ValidateRect(child, NULL);
    ValidateRect(target, NULL);
    dc = GetDC(target);
    if (n < 4 || n >= 10) {
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExt(dc, 2, 2);
        SetViewportExt(dc, 3, n < 2 ? 3 : -3);
    } else
        SetMapMode(dc, MM_LOENGLISH);
    SetWindowOrg(dc, 0, org[n]);
    a = SCROLL(target, 0, by[n], NULL, NULL);
    SetWindowOrg(dc, 0, 0);
    SetMapMode(dc, MM_TEXT);
    ReleaseDC(target, dc);
    GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &b);
    GetWindowRect(child, &c);
    p.x = c.left;
    p.y = c.top;
    ScreenToClient(target, &p);
    wsprintf(line, "== own DC, %s, window origin 0 %d: ScrollWindow by 0, %d: %d, the child at %d",
        n < 2 ? (LPSTR)"3 to 2, y axis down" : n < 4 || n >= 10 ? (LPSTR)"3 to 2, y axis up" : (LPSTR)"MM_LOENGLISH", org[n], by[n], a, (int)p.y);
    box(line + lstrlen(line), "to paint", &b);
    put(line);
    dc = GetDC(0);
    was = GetPixel(dc, 130, 100);
    lstrcpy(line, "colours change at");
    for (y = 1; y < HIGH; y++) {
        now = GetPixel(dc, 130, 100 + y);
        if (now != was)
            wsprintf(line + lstrlen(line), " %d", y);
        was = now;
    }
    ReleaseDC(0, dc);
    put(line);
    end();
}

/* A part that waits to be painted or that a popup covers, where the bits move by another number of
 * pixels than the distance is: which rows of the update region column 30 has,
 * and where the colours change along it. */
static void band(int n)
{
    RECT c;
    POINT to[2];
    COLORREF was, now;
    HDC dc;
    int a, y, in, before = 0;
    cover = child = 0;
    top = target = maker("SCROWN", WS_POPUP | WS_VISIBLE, 100, 100, WIDE, HIGH, 0);
    settle();
    pattern(target);
    ValidateRect(target, NULL);
    SetRect(&c, 0, 20, WIDE, 30);
    if (n == 1)
        InvalidateRect(target, &c, FALSE);
    if (n == 2) {
        cover = make(WS_POPUP, 100, 120, WIDE, 10, top, 1);
        settle();
        ValidateRect(target, NULL);
    }
    dc = GetDC(target);
    SetMapMode(dc, MM_LOENGLISH);
    to[0].x = to[0].y = to[1].x = 0;
    to[0].y = -17;
    to[1].y = -42;
    LPtoDP(dc, to, 2);
    SetRect(&c, 20, -17, 60, -42);
    a = SCROLL(target, 0, -20, &c, NULL);
    SetMapMode(dc, MM_TEXT);
    ReleaseDC(target, dc);
    GetUpdateRgn(target, update, FALSE);
    wsprintf(line, "== own DC, MM_LOENGLISH: ScrollWindow by 0, -20, rectangle 20 -17 60 -42, rows %d to %d%s: %d", (int)to[0].y,
        (int)to[1].y, n == 1 ? (LPSTR)", 20 to 30 invalid" : n ? (LPSTR)", 20 to 30 covered" : (LPSTR)"", a);
    put(line);
    lstrcpy(line, "to paint from or to");
    for (y = 0; y <= HIGH; y++) {
        in = y < HIGH && PtInRegion(update, 30, y);
        if (in != before)
            wsprintf(line + lstrlen(line), " %d", y);
        before = in;
    }
    put(line);
    dc = GetDC(0);
    was = GetPixel(dc, 130, 100);
    lstrcpy(line, "colours change at");
    for (y = 1; y < HIGH; y++) {
        now = GetPixel(dc, 130, 100 + y);
        if (now != was)
            wsprintf(line + lstrlen(line), " %d", y);
        was = now;
    }
    ReleaseDC(0, dc);
    put(line);
    end();
}

static void units(int n)
{
    static const char *const names[13] = { "ScrollDC, 3 to 1, no rectangle, by 1", "ScrollDC, 3 to 1, no rectangle, by -1",
        "ScrollDC, 3 to 2, no rectangle, by 1", "ScrollDC, 3 to 2, no rectangle, by -1",
        "ScrollDC, 3 to 2, no rectangle, by 2, off the screen",
        "ScrollDC by 20, rectangle -60 0 -10 120", "ScrollDC by 20, rectangle 0 0 20 120, clip 30 0 160 120",
        "ScrollDC, MM_LOENGLISH, by 0, -20, no rectangle", "ScrollDC, MM_LOENGLISH, by 0, -20, rectangle 20 -20 60 -60",
        "ScrollDC, MM_LOENGLISH, by 0, -20, rectangle 20 -60 60 -20", "ScrollDC by 20, rectangle 0 100 160 20",
        "ScrollDC by 20, rectangle 160 0 0 120", "ScrollDC by 20, no rectangle, clip 150 110 10 10" };
    RECT gave, b, part, clip;
    HDC dc;
    int a;
    build(n == 4 ? OFF_SCREEN : NONE);
    dc = GetDC(target);
    SetRect(&part, n == 5 ? -60 : 0, 0, n == 5 ? -10 : 20, 120);
    SetRect(&clip, 30, 0, 160, 120);
    if (n < 5)
        SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExt(dc, n < 2 ? 1 : 2, n < 2 ? 1 : 2);
    SetViewportExt(dc, 3, 3);
    if (n >= 7 && n <= 9) {
        SetMapMode(dc, MM_LOENGLISH);
        SetRect(&part, 20, n == 8 ? -20 : -60, 60, n == 8 ? -60 : -20);
        a = ScrollDC(dc, 0, -20, n == 7 ? NULL : &part, NULL, given, &gave) != 0;
    } else if (n >= 10) {
        SetRect(&part, n == 11 ? 160 : 0, n == 11 ? 0 : 100, n == 11 ? 0 : 160, n == 11 ? 120 : 20);
        SetRect(&clip, 150, 110, 10, 10);
        a = ScrollDC(dc, 20, 0, n == 12 ? NULL : &part, n == 12 ? &clip : NULL, given, &gave) != 0;
    } else if (n >= 5)
        a = ScrollDC(dc, 20, 0, &part, n == 6 ? &clip : NULL, given, &gave) != 0;
    else
        a = ScrollDC(dc, n == 4 ? 2 : n & 1 ? -1 : 1, 0, NULL, NULL, given, &gave) != 0;
    ReleaseDC(target, dc);
    GetRgnBox(given, &b);
    wsprintf(line, "== %s: %d", names[n], a);
    box(line + lstrlen(line), "given", &b);
    box(line + lstrlen(line), "rectangle", &gave);
    put(line);
    end();
}

#ifdef _WIN32
static void shared(void)
{
    HWND other;
    HDC dc;
    RECT b;
    cover = child = 0;
    top = target = maker("SCRCLASS", WS_POPUP | WS_VISIBLE, 100, 100, WIDE, HIGH, 0);
    other = maker("SCRCLASS", WS_POPUP | WS_VISIBLE, 300, 100, WIDE, HIGH, 0);
    settle();
    ValidateRect(target, NULL);
    ValidateRect(other, NULL);
    dc = GetDC(other);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExt(dc, 2, 2);
    SetViewportExt(dc, 3, 3);
    ScrollWindow(target, 20, 0, NULL, NULL);
    GetUpdateRgn(target, update, FALSE);
    GetRgnBox(update, &b);
    wsprintf(line, "== class DC of another window, 3 to 2: ScrollWindow by 20, 0; %s",
        WindowFromDC(dc) == other ? (LPSTR)"the DC stays the other's" :
        WindowFromDC(dc) == target ? (LPSTR)"the DC is this one's" : (LPSTR)"the DC is of no window");
    box(line + lstrlen(line), "to paint", &b);
    put(line);
    SetMapMode(dc, MM_TEXT);
    DestroyWindow(other);
    end();
}
#endif

static void all(void)
{
    int n;
    for (n = 0; n < EDGES; n++) {
        edge(CHILD_NC, n, n == 13 ? 0 : 20, 0);
        edge(CHILD, n, n == 13 ? 0 : 20, 0);
        if (n < 13)
            edge(CHILD_NC, n, 0, -20);
    }
    for (n = 0; n < 12; n++) caret(n);
    for (n = 0; n < 17; n++) own(n);
    for (n = 0; n < 7; n++) exact(n);
    band(0);
    band(1);
    band(2);
    for (n = 0; n < 4; n++) upright(n);
    for (n = 0; n < 12; n++) moved(n);
    for (n = 0; n < 25; n++) {
        children(CHILD_NC, n);
        if (n < 7)
            children(CHILD, n);
    }
    children(POPUP, 13);
    children(POPUP, 14);
    for (n = 0; n < 13; n++) units(n);
#ifdef _WIN32
    shared();
    SetLastError(0x1234);
    n = ScrollWindow((HWND)0x7770, 20, 0, NULL, NULL);
    wsprintf(line, "== no window: ScrollWindow %d, error %lu", n, GetLastError());
    put(line);
    SetLastError(0x1234);
    n = ScrollWindowEx((HWND)0x7770, 20, 0, NULL, NULL, NULL, NULL, 0);
    wsprintf(line, "== no window: ScrollWindowEx %d, error %lu", n, GetLastError());
    put(line);
#endif
    put("done");
}
#endif

static void classes(LPCSTR name, COLORREF c)
{
    WNDCLASS w;
    w.style = 0;
    w.lpfnWndProc = proc;
    w.cbClsExtra = w.cbWndExtra = 0;
    w.hInstance = inst;
    w.hIcon = 0;
    w.hCursor = 0;
    w.hbrBackground = CreateSolidBrush(c);
    w.lpszMenuName = NULL;
    w.lpszClassName = name;
    RegisterClass(&w);
}

static void probe(void)
{
    DWORD v = GetVersion();
    HDC dc = GetDC(0);
    out = _lcreat(LOG, 0);
    wsprintf(line, "Windows %d.%d, %d bits a pixel, a program for %lX", LOBYTE(LOWORD(v)),
        HIBYTE(LOWORD(v)),
        GetDeviceCaps(dc, BITSPIXEL) * GetDeviceCaps(dc, PLANES), EXPECTED);
    ReleaseDC(0, dc);
    put(line);
    put("cells: s scrolled there, . as before, C the cover, # black, ? another colour");
    put("u: in the update region, g: in the region the call gave");
    classes("SCRUNDER", UNDER_COLOR);
    classes("SCRCOVER", COVER_COLOR);
    {
        WNDCLASS w;
        GetClassInfo(inst, "SCRUNDER", &w);
        w.style = CS_OWNDC;
        w.lpszClassName = "SCROWN";
        RegisterClass(&w);
        w.style = CS_CLASSDC;
        w.lpszClassName = "SCRCLASS";
        RegisterClass(&w);
    }
    update = CreateRectRgn(0, 0, 0, 0);
    given = CreateRectRgn(0, 0, 0, 0);
    SetCursorPos(600, 440);
    settle();
    all();
    _lclose(out);
}

#ifdef _WIN32
void start(void)
{
    inst = GetModuleHandle(NULL);
    probe();
    ExitProcess(0);
}
#else
int PASCAL WinMain(HINSTANCE i, HINSTANCE prev, LPSTR args, int cmd)
{
    inst = i;
    probe();
    return 0;
}
#endif
