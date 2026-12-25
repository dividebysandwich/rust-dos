/* What Windows sends the children of a window that has still to paint, when
   they are shown over it. README.md says how to build it. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#define LOG "C:\\PRB\\PAGES.TXT"

static FILE *out;
static HWND top, page, control, other;
static int quiet;

static void put(const char *f, ...)
{
    va_list a;
    va_start(a, f);
    vfprintf(out, f, a);
    va_end(a);
    fputs("\r\n", out);
    fflush(out);
}

static const char *name(HWND w)
{
    return w == top ? "top" : w == page ? "page" : w == control ? "control"
           : w == other ? "other" : "?";
}

/* The update regions of the windows, which GetUpdateRgn leaves alone. */
static void updates(const char *when)
{
    HWND all[4];
    char line[300], *p = line;
    int i;
    HRGN r = CreateRectRgn(0, 0, 0, 0);
    all[0] = top;
    all[1] = page;
    all[2] = control;
    all[3] = other;
    for (i = 0; i < 4; i++) {
        RECT b = {0, 0, 0, 0};
        int kind = GetUpdateRgn(all[i], r, FALSE);
        GetRgnBox(r, &b);
        p += sprintf(p, "  %s %s", name(all[i]), kind == NULLREGION ? "none" : "");
        if (kind != NULLREGION)
            p += sprintf(p, "%s %ld %ld %ld %ld", kind == SIMPLEREGION ? "simple" : "complex",
                         b.left, b.top, b.right, b.bottom);
    }
    DeleteObject(r);
    put("    %s:%s", when, line);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    RECT c, r;
    HDC dc;
    switch (m) {
    case WM_NCPAINT:
        if (!quiet)
            put("    %s WM_NCPAINT %s", name(w), wp == 1 ? "1" : "region");
        break;
    case WM_ERASEBKGND: {
        HBRUSH b = CreateSolidBrush(w == top ? 0x0000FF : w == page ? 0x00FF00 : 0xFF0000);
        int kind = GetClipBox((HDC)wp, &c);
        if (!quiet)
            put("    %s WM_ERASEBKGND, clip %d %ld %ld %ld %ld", name(w), kind, c.left, c.top,
                c.right, c.bottom);
        GetClientRect(w, &r);
        FillRect((HDC)wp, &r, b);
        DeleteObject(b);
        return 1;
    }
    case WM_PAINT: {
        PAINTSTRUCT ps;
        if (!quiet) {
            put("    %s WM_PAINT", name(w));
            updates("before BeginPaint");
        }
        dc = BeginPaint(w, &ps);
        if (!quiet) {
            put("    %s BeginPaint: erase %d, %ld %ld %ld %ld", name(w), ps.fErase,
                ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom);
            updates("after BeginPaint");
        }
        if (w == top) {
            /* As the program does: the whole client area again. */
            HBRUSH b = CreateSolidBrush(0x00FFFF);
            GetClientRect(w, &r);
            FillRect(dc, &r, b);
            DeleteObject(b);
        }
        EndPaint(w, &ps);
        return 0;
    }
    }
    return DefWindowProcA(w, m, wp, lp);
}

static HWND make(HWND parent, DWORD style, int x, int y, int cx, int cy)
{
    return CreateWindowExA(0, "Pages", "", style, x, y, cx, cy, parent, 0, GetModuleHandleA(0), 0);
}

static void pump(void)
{
    MSG m;
    DWORD end = GetTickCount() + 300;
    while (GetTickCount() < end)
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
}

static void quietly(void)
{
    quiet = 1;
    pump();
    quiet = 0;
}

static const char *color(COLORREF c)
{
    return c == 0x0000FF ? "top's erase" : c == 0x00FFFF ? "top's paint"
           : c == 0x00FF00 ? "page's erase" : c == 0xFF0000 ? "control's erase" : "?";
}

static void end(void)
{
    HDC dc = GetDC(0);
    POINT p = {15, 15}, q = {5, 5};
    ClientToScreen(control, &p);
    ClientToScreen(page, &q);
    put("  drawn: control %s, page %s", color(GetPixel(dc, p.x, p.y)),
        color(GetPixel(dc, q.x, q.y)));
    ReleaseDC(0, dc);
    quiet = 1;
    DestroyWindow(top);
    pump();
    quiet = 0;
}

static void begin(const char *what, DWORD clip, DWORD page_clip)
{
    put("%s", what);
    top = page = control = other = 0;
    top = make(0, WS_POPUP | clip, 50, 50, 300, 200);
    SetWindowPos(top, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    other = make(top, WS_CHILD | WS_VISIBLE, 10, 10, 60, 20);
    page = make(top, WS_CHILD | page_clip, 80, 40, 200, 140);
    control = make(page, WS_CHILD | WS_VISIBLE, 30, 30, 60, 40);
}

static void show_page(void)
{
    put("  ShowWindow(page)");
    ShowWindow(page, SW_SHOW);
}

static void finish(const char *when)
{
    updates(when);
    pump();
    end();
}

/* All shown and painted. */
static void painted(void)
{
    ShowWindow(page, SW_SHOW);
    ShowWindow(top, SW_SHOW);
    quietly();
}

int WINAPI WinMain(HINSTANCE me, HINSTANCE prev, LPSTR cmd, int show)
{
    static const RECT part = {70, 10, 280, 20};
    static const RECT over = {90, 50, 130, 90};
    WNDCLASSA c;
    int i;
    out = fopen(LOG, "wb");
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = me;
    c.hCursor = LoadCursorA(0, IDC_ARROW);
    c.lpszClassName = "Pages";
    RegisterClassA(&c);
    for (i = 0; i < 2; i++) {
        DWORD clip = i ? WS_CLIPCHILDREN : 0;
        put("== the top window %s WS_CLIPCHILDREN", i ? "with" : "without");
        begin("page shown before the top's first WM_PAINT", clip, 0);
        ShowWindow(top, SW_SHOW);
        show_page();
        finish("after it");
        begin("the same, then a part of the top beside the page is invalidated", clip, 0);
        ShowWindow(top, SW_SHOW);
        show_page();
        InvalidateRect(top, &part, TRUE);
        finish("after InvalidateRect");
        begin("the same without an erase", clip, 0);
        ShowWindow(top, SW_SHOW);
        show_page();
        InvalidateRect(top, &part, FALSE);
        finish("after InvalidateRect");
        begin("the top painted, then the page shown", clip, 0);
        ShowWindow(top, SW_SHOW);
        quietly();
        show_page();
        finish("after it");
        begin("the top painted, invalidated whole without an erase, then the page shown", clip, 0);
        ShowWindow(top, SW_SHOW);
        quietly();
        InvalidateRect(top, 0, FALSE);
        show_page();
        finish("after it");
        begin("the top painted, invalidated whole with an erase, then the page shown", clip, 0);
        ShowWindow(top, SW_SHOW);
        quietly();
        InvalidateRect(top, 0, TRUE);
        show_page();
        finish("after it");
        begin("all painted, then a part under the page invalidated with an erase", clip, 0);
        painted();
        InvalidateRect(top, &over, TRUE);
        finish("after InvalidateRect");
        begin("all painted, then the same without an erase", clip, 0);
        painted();
        InvalidateRect(top, &over, FALSE);
        finish("after InvalidateRect");
        begin("all painted, then the top alone invalidated (RDW_NOCHILDREN)", clip, 0);
        painted();
        RedrawWindow(top, &over, 0, RDW_INVALIDATE | RDW_ERASE | RDW_NOCHILDREN);
        finish("after RedrawWindow");
        begin("page with WS_CLIPCHILDREN shown before the top's first WM_PAINT", clip,
              WS_CLIPCHILDREN);
        ShowWindow(top, SW_SHOW);
        show_page();
        finish("after it");
        begin("page shown, hidden and shown before the top's first WM_PAINT", clip, 0);
        ShowWindow(top, SW_SHOW);
        show_page();
        ShowWindow(page, SW_HIDE);
        put("  shown again");
        ShowWindow(page, SW_SHOW);
        finish("after it");
    }
    put("done");
    fclose(out);
    return 0;
}
