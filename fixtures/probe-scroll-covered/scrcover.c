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
static int erases, logging;
static char got[200];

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
    if (logging && w == child) {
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

static void all(void)
{
    int n;
    for (n = 0; n < EDGES; n++) {
        edge(CHILD_NC, n, n == 13 ? 0 : 20, 0);
        edge(CHILD, n, n == 13 ? 0 : 20, 0);
        if (n < 13)
            edge(CHILD_NC, n, 0, -20);
    }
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
