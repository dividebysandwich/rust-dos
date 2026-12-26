/* RGNPAINT.EXE: what SetWindowRgn invalidates and which messages it sends,
   before it returns and after. Logs C:\RGNPAINT.LOG. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define MANY 6
static FILE *out;
static HINSTANCE inst;
static HWND w[MANY];
static const char *names[MANY] = {"below", "top", "child", "inner", "sibling", "glass"};
static int logging;

static const char *name(HWND h)
{
    int i;
    for (i = 0; i < MANY; ++i)
        if (w[i] == h)
            return names[i];
    return "?";
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM a, LPARAM b)
{
    if (logging) {
        const char *s = m == WM_PAINT ? "PAINT" : m == WM_ERASEBKGND ? "ERASEBKGND"
            : m == WM_NCPAINT ? "NCPAINT" : m == WM_NCCALCSIZE ? "NCCALCSIZE"
            : m == WM_WINDOWPOSCHANGING ? "WINDOWPOSCHANGING"
            : m == WM_WINDOWPOSCHANGED ? "WINDOWPOSCHANGED" : 0;
        if (s)
            fprintf(out, " %s:%s", name(h), s);
    }
    return DefWindowProc(h, m, a, b);
}

/* An update region: its rectangles, in the window's client coordinates. */
static void updates(void)
{
    static BYTE data[4096];
    RGNDATA *d = (RGNDATA *)data;
    int i;
    DWORD k;
    for (i = 0; i < MANY; ++i) {
        HRGN r = CreateRectRgn(0, 0, 0, 0);
        if (w[i] && GetUpdateRgn(w[i], r, FALSE) > NULLREGION) {
            GetRegionData(r, sizeof data, d);
            fprintf(out, "\n    %s to paint:", names[i]);
            for (k = 0; k < d->rdh.nCount; ++k) {
                RECT *q = (RECT *)d->Buffer + k;
                fprintf(out, " %ld,%ld-%ld,%ld", q->left, q->top, q->right, q->bottom);
            }
        }
        DeleteObject(r);
    }
    fprintf(out, "\n");
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 30; ++i) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
        Sleep(5);
    }
}

static void pixels(const char *when)
{
    static const POINT at[] = {{105, 150}, {115, 150}, {150, 150}, {185, 150}, {195, 150}, {150, 105}, {150, 195}};
    HDC dc = GetDC(0);
    int i;
    fprintf(out, "    pixels %s:", when);
    for (i = 0; i < sizeof at / sizeof at[0]; ++i)
        fprintf(out, " %06lX", GetPixel(dc, at[i].x, at[i].y));
    ReleaseDC(0, dc);
    fprintf(out, "\n");
}

static void region(int i, HRGN r, BOOL redraw, const char *what)
{
    pump();
    fprintf(out, "  %s of %s%s\n    in the call:", what, names[i], redraw ? "" : ", no redraw");
    logging = 1;
    SetWindowRgn(w[i], r, redraw);
    updates();
    logging = 0;
    pixels("then");
    fprintf(out, "    after it:");
    logging = 1;
    pump();
    logging = 0;
    fprintf(out, "\n");
    pixels("last");
    fflush(out);
}

static void add(const char *n, COLORREF c, UINT style)
{
    WNDCLASS k;
    ZeroMemory(&k, sizeof k);
    k.style = style;
    k.lpfnWndProc = proc;
    k.hInstance = inst;
    k.hbrBackground = CreateSolidBrush(c);
    k.lpszClassName = n;
    RegisterClass(&k);
}

static void run(const char *what, DWORD style, const char *cls, const char *childcls, DWORD more)
{
    int i;
    fprintf(out, "== %s\n", what);
    w[0] = CreateWindowEx(WS_EX_TOPMOST, "BACK", "", WS_POPUP | WS_VISIBLE, 50, 50, 250, 250, 0, 0, inst, 0);
    w[1] = CreateWindowEx(WS_EX_TOPMOST, cls, "Top", WS_POPUP | WS_VISIBLE | style, 100, 100, 100, 100, w[0], 0, inst, 0);
    w[2] = CreateWindowEx(0, childcls, "", WS_CHILD | WS_VISIBLE | more, 10, 10, 60, 60, w[1], 0, inst, 0);
    w[3] = CreateWindowEx(0, "INNER", "", WS_CHILD | WS_VISIBLE, 0, 20, 60, 20, w[2], 0, inst, 0);
    w[4] = CreateWindowEx(0, "SIB", "", WS_CHILD | WS_VISIBLE | more, 40, 5, 40, 60, w[1], 0, inst, 0);
    w[5] = CreateWindowEx(WS_EX_TRANSPARENT, "GLASS", "", WS_CHILD | WS_VISIBLE, 5, 40, 80, 10, w[1], 0, inst, 0);
    SetWindowPos(w[4], HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    for (i = 0; i < 2; ++i) {
        region(1, CreateRectRgn(20, 20, 80, 80), !i, "a region");
        region(1, CreateRectRgn(10, 20, 70, 90), !i, "one that shrinks and grows");
        region(1, CreateRectRgn(5, 5, 95, 95), !i, "a larger one");
        region(1, 0, !i, "none");
        region(2, CreateRectRgn(0, 0, 30, 60), !i, "a region");
        region(2, 0, !i, "none");
    }
    /* A child that paints before its parent where a region cuts it off. */
    region(2, CreateRectRgn(0, 0, 30, 60), TRUE, "a region");
    for (i = 2; i < 4; ++i) {
        InvalidateRect(w[1], 0, TRUE);
        fprintf(out, "  the top invalidated, then UpdateWindow of %s:", names[i]);
        logging = 1;
        UpdateWindow(w[i]);
        updates();
        logging = 0;
        pump();
    }
    InvalidateRect(w[1], 0, TRUE);
    InvalidateRect(w[2], 0, TRUE);
    fprintf(out, "  the top and the child invalidated:");
    updates();
    fprintf(out, "  then UpdateWindow of child:");
    logging = 1;
    UpdateWindow(w[2]);
    updates();
    logging = 0;
    region(2, 0, TRUE, "none");
    /* A region on the inner window, and the glass above the child. */
    region(3, CreateRectRgn(0, 0, 30, 20), TRUE, "a region");
    region(3, 0, TRUE, "none");
    SetWindowPos(w[5], HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    fprintf(out, "  the glass on top\n");
    region(2, CreateRectRgn(0, 0, 30, 60), TRUE, "a region");
    region(2, CreateRectRgn(0, 0, 30, 60), TRUE, "the same region");
    region(2, 0, TRUE, "none");
    DestroyWindow(w[0]);
    ZeroMemory(w, sizeof w);
    pump();
}

/* What a minimized window with a region shows and is hit on, and whether
   ChildWindowFromPoint goes by a region. */
static void others(void)
{
    POINT p;
    HWND h, c;
    int i;
    fprintf(out, "== others\n");
    h = CreateWindowEx(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, "TOP", "Tool", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 200, 100, 0, 0, inst, 0);
    c = CreateWindowEx(0, "CHILD", "", WS_CHILD | WS_VISIBLE, 10, 10, 60, 40, h, 0, inst, 0);
    SetWindowRgn(c, CreateRectRgn(0, 0, 20, 40), TRUE);
    pump();
    for (i = 5; i < 60; i += 10) {
        p.x = 10 + i;
        p.y = 30;
        fprintf(out, "  %d of the child: ChildWindowFromPoint %s, Ex %s, ", i,
                ChildWindowFromPoint(h, p) == c ? "it" : "not",
                ChildWindowFromPointEx(h, p, CWP_SKIPINVISIBLE) == c ? "it" : "not");
        ClientToScreen(h, &p);
        fprintf(out, "WindowFromPoint %s\n", WindowFromPoint(p) == c ? "it" : "not");
    }
    SetWindowRgn(h, CreateRectRgn(0, 60, 200, 100), TRUE);
    p.x = p.y = 15;
    fprintf(out, "  the parent's region without the child: ChildWindowFromPoint %s, Ex %s, ",
            ChildWindowFromPoint(h, p) == c ? "the child" : ChildWindowFromPoint(h, p) == h ? "the parent" : "none",
            ChildWindowFromPointEx(h, p, CWP_SKIPINVISIBLE) == c ? "the child" : "not");
    ClientToScreen(h, &p);
    fprintf(out, "WindowFromPoint %s\n", WindowFromPoint(p) == c ? "the child" : "not");
    for (i = -1; i < 2; ++i) {
        HWND m = i > 0 ? c : h;
        RECT r;
        HDC dc;
        if (i < 0)
            SetWindowRgn(h, 0, TRUE);
        if (!i) {
            ShowWindow(h, SW_RESTORE);
            SetWindowRgn(h, CreateRectRgn(0, 60, 200, 100), TRUE);
        }
        if (i > 0) {
            ShowWindow(h, SW_RESTORE);
            SetWindowRgn(h, 0, TRUE);
            SetWindowPos(h, HWND_TOP, 100, 100, 300, 250, 0);
            SetWindowLong(c, GWL_STYLE, WS_CHILD | WS_VISIBLE | WS_OVERLAPPEDWINDOW);
            SetWindowRgn(c, CreateRectRgn(0, 60, 200, 100), TRUE);
        }
        ShowWindow(m, SW_MINIMIZE);
        pump();
        GetWindowRect(m, &r);
        p.x = (r.left + r.right) / 2;
        p.y = (r.top + r.bottom) / 2;
        dc = GetDC(0);
        fprintf(out, "  %s minimized at %ld,%ld %ldx%ld: WindowFromPoint %s, pixel %06lX\n",
                i > 0 ? "child" : i ? "tool window without a region" : "tool window", r.left, r.top, r.right - r.left, r.bottom - r.top,
                WindowFromPoint(p) == m ? "it" : "not", GetPixel(dc, p.x, p.y));
        ReleaseDC(0, dc);
    }
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE prev, LPSTR line, int show)
{
    inst = i;
    out = fopen("C:\\RGNPAINT.LOG", "w");
    add("BACK", RGB(1, 2, 3), 0);
    add("TOP", RGB(255, 0, 0), 0);
    add("SAVE", RGB(255, 0, 0), CS_SAVEBITS);
    add("CHILD", RGB(0, 255, 0), 0);
    add("PARENTDC", RGB(0, 255, 0), CS_PARENTDC);
    add("INNER", RGB(0, 0, 255), 0);
    add("SIB", RGB(255, 0, 255), 0);
    add("GLASS", RGB(255, 255, 0), 0);
    run("plain", 0, "TOP", "CHILD", 0);
    run("clipping", WS_CLIPCHILDREN, "TOP", "CHILD", WS_CLIPSIBLINGS);
    run("framed", WS_CAPTION | WS_THICKFRAME, "TOP", "CHILD", 0);
    run("saves bits", 0, "SAVE", "CHILD", 0);
    run("parent's DC", 0, "TOP", "PARENTDC", 0);
    others();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
