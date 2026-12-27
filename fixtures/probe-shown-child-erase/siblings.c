/* What Windows sends the siblings of a child window that is shown over them,
   and which other calls show or move one. README.md says how to build it. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#define LOG "C:\\PRB\\SIBLINGS.TXT"

static FILE *out;
static HWND top, page, control, below, above, client, form;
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
           : w == below ? "below" : w == above ? "above" : w == client ? "client"
           : w == form ? "form" : "?";
}

/* The update regions of the windows, which GetUpdateRgn leaves alone. */
static void updates(const char *when)
{
    HWND all[7];
    char line[500], *p = line;
    int i;
    HRGN r = CreateRectRgn(0, 0, 0, 0);
    all[0] = top;
    all[1] = page;
    all[2] = control;
    all[3] = below;
    all[4] = above;
    all[5] = client;
    all[6] = form;
    *p = 0;
    for (i = 0; i < 7; i++) {
        RECT b = {0, 0, 0, 0};
        int kind;
        if (!all[i])
            continue;
        kind = GetUpdateRgn(all[i], r, FALSE);
        GetRgnBox(r, &b);
        p += sprintf(p, "  %s %s", name(all[i]), kind == NULLREGION ? "none" : "");
        if (kind != NULLREGION)
            p += sprintf(p, "%s %ld %ld %ld %ld", kind == SIMPLEREGION ? "simple" : "complex",
                         b.left, b.top, b.right, b.bottom);
    }
    DeleteObject(r);
    put("    %s:%s", when, line);
}

/* Each window's own color, by its number: erased, and for the top window
   painted. */
static COLORREF erase_color(HWND w)
{
    return w == top ? 0x0000FF : w == page ? 0x00FF00 : w == control ? 0xFF0000
           : w == below ? 0xFF00FF : w == above ? 0xFFFF00 : w == form ? 0x808080 : 0x008080;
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
        HBRUSH b = CreateSolidBrush(erase_color(w));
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
    return w == form ? DefMDIChildProcA(w, m, wp, lp) : DefWindowProcA(w, m, wp, lp);
}

/* The MDI client's own procedure draws its background. */
static WNDPROC client_proc;
static LRESULT CALLBACK on_client(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    RECT c;
    if (!quiet && m == WM_NCPAINT)
        put("    client WM_NCPAINT %s", wp == 1 ? "1" : "region");
    if (!quiet && m == WM_ERASEBKGND) {
        int kind = GetClipBox((HDC)wp, &c);
        put("    client WM_ERASEBKGND, clip %d %ld %ld %ld %ld", kind, c.left, c.top, c.right,
            c.bottom);
    }
    if (!quiet && m == WM_PAINT)
        put("    client WM_PAINT");
    return CallWindowProcA(client_proc, w, m, wp, lp);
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
    HWND all[5];
    static char s[40];
    int i;
    all[0] = top;
    all[1] = page;
    all[2] = control;
    all[3] = below;
    all[4] = above;
    if (c == 0x00FFFF)
        return "top's paint";
    for (i = 0; i < 5; i++)
        if (all[i] && c == erase_color(all[i])) {
            sprintf(s, "%s", name(all[i]));
            return s;
        }
    sprintf(s, "%06lX", (unsigned long)c);
    return s;
}

static void pixel(const char *what, int x, int y)
{
    HDC dc = GetDC(0);
    POINT p;
    p.x = x;
    p.y = y;
    ClientToScreen(top, &p);
    put("  drawn at %s: %s", what, color(GetPixel(dc, p.x, p.y)));
    ReleaseDC(0, dc);
}

static void end(void)
{
    if (below) {
        pixel("the overlap of page and below", 90, 50);
        pixel("the rest of below", 60, 50);
        pixel("the overlap of page and above", 90, 150);
        pixel("the rest of above", 60, 150);
    }
    if (control)
        pixel("control", 130, 90);
    pixel("page", 250, 100);
    quiet = 1;
    DestroyWindow(top);
    pump();
    quiet = 0;
}

/* The top window with the hidden page, which overlaps a sibling under it
   and one over it, and the control in the page. */
static void begin(const char *what, DWORD clip, DWORD siblings)
{
    DWORD keep = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOREDRAW;
    put("%s", what);
    top = page = control = below = above = client = form = 0;
    top = make(0, WS_POPUP | clip, 50, 50, 300, 200);
    SetWindowPos(top, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    above = make(top, WS_CHILD | WS_VISIBLE | siblings, 50, 140, 60, 20);
    page = make(top, WS_CHILD | siblings, 80, 40, 200, 140);
    below = make(top, WS_CHILD | WS_VISIBLE | siblings, 50, 40, 60, 20);
    SetWindowPos(above, HWND_TOP, 0, 0, 0, 0, keep);
    SetWindowPos(below, HWND_BOTTOM, 0, 0, 0, 0, keep);
    control = make(page, WS_CHILD | WS_VISIBLE, 30, 30, 60, 40);
}

static void finish(const char *when)
{
    updates(when);
    pump();
    end();
}

static void shown(const char *what, DWORD clip, DWORD siblings, int page_too)
{
    begin(what, clip, siblings);
    if (page_too)
        ShowWindow(page, SW_SHOW);
    ShowWindow(top, SW_SHOW);
    quietly();
}

#define KEEP (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)

static void mdi(DWORD clip)
{
    CLIENTCREATESTRUCT cs;
    MDICREATESTRUCTA mc;
    put("a hidden MDI child restored in a client %s WS_CLIPCHILDREN, then WM_SETREDRAW FALSE",
        clip ? "with" : "without");
    top = page = control = below = above = client = form = 0;
    top = make(0, WS_POPUP | WS_CLIPCHILDREN, 50, 50, 300, 200);
    SetWindowPos(top, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    cs.hWindowMenu = 0;
    cs.idFirstChild = 100;
    client = CreateWindowExA(0, "MDICLIENT", "", WS_CHILD | WS_VISIBLE | clip, 0, 0, 300, 200,
                             top, (HMENU)1, GetModuleHandleA(0), &cs);
    put("  the client's style %08lX", GetWindowLongA(client, GWL_STYLE));
    client_proc = (WNDPROC)SetWindowLongA(client, GWL_WNDPROC, (LONG)on_client);
    ShowWindow(top, SW_SHOW);
    quietly();
    memset(&mc, 0, sizeof mc);
    mc.szClass = "Pages";
    mc.szTitle = "";
    mc.hOwner = GetModuleHandleA(0);
    mc.x = 20;
    mc.y = 20;
    mc.cx = 150;
    mc.cy = 100;
    quiet = 1;
    form = (HWND)0;
    form = (HWND)SendMessageA(client, WM_MDICREATE, 0, (LPARAM)&mc);
    ShowWindow(form, SW_HIDE);
    pump();
    quiet = 0;
    put("  WM_MDIRESTORE");
    SendMessageA(client, WM_MDIRESTORE, (WPARAM)form, 0);
    updates("after it");
    put("  WM_SETREDRAW FALSE");
    SendMessageA(client, WM_SETREDRAW, FALSE, 0);
    updates("after it");
    pump();
    put("  WM_SETREDRAW TRUE");
    SendMessageA(client, WM_SETREDRAW, TRUE, 0);
    pump();
    quiet = 1;
    DestroyWindow(top);
    pump();
    quiet = 0;
}

int WINAPI WinMain(HINSTANCE me, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA c;
    HDWP d;
    int i;
    out = fopen(LOG, "wb");
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = me;
    c.hCursor = LoadCursorA(0, IDC_ARROW);
    c.lpszClassName = "Pages";
    RegisterClassA(&c);
    for (i = 0; i < 4; i++) {
        DWORD clip = i & 1 ? WS_CLIPCHILDREN : 0;
        DWORD sib = i & 2 ? WS_CLIPSIBLINGS : 0;
        put("== the top window %s WS_CLIPCHILDREN, its children %s WS_CLIPSIBLINGS",
            clip ? "with" : "without", sib ? "with" : "without");
        shown("all painted, then ShowWindow(page)", clip, sib, 0);
        ShowWindow(page, SW_SHOW);
        finish("after it");
        shown("all painted, then SetWindowPos(page) with SWP_SHOWWINDOW", clip, sib, 0);
        SetWindowPos(page, 0, 0, 0, 0, 0, KEEP | SWP_SHOWWINDOW);
        finish("after it");
        shown("the page shown before, then the same", clip, sib, 1);
        SetWindowPos(page, 0, 0, 0, 0, 0, KEEP | SWP_SHOWWINDOW);
        finish("after it");
        shown("the page shown before, then moved by 10 with SWP_SHOWWINDOW", clip, sib, 1);
        SetWindowPos(page, 0, 90, 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_SHOWWINDOW);
        finish("after it");
        shown("the page shown before, then moved by 10", clip, sib, 1);
        SetWindowPos(page, 0, 90, 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        finish("after it");
        shown("the page shown before, then 10 wider", clip, sib, 1);
        SetWindowPos(page, 0, 0, 0, 210, 140, SWP_NOMOVE | SWP_NOZORDER);
        finish("after it");
        shown("all painted, then DeferWindowPos(page) with SWP_SHOWWINDOW", clip, sib, 0);
        d = BeginDeferWindowPos(1);
        d = DeferWindowPos(d, page, 0, 0, 0, 0, 0, KEEP | SWP_SHOWWINDOW);
        put("  EndDeferWindowPos");
        EndDeferWindowPos(d);
        finish("after it");
        shown("the page shown before, then SetWindowPos(top) with SWP_FRAMECHANGED", clip, sib, 1);
        SetWindowPos(top, 0, 0, 0, 0, 0, KEEP | SWP_FRAMECHANGED);
        finish("after it");
        shown("all painted, then a visible window made over below", clip, sib, 0);
        DestroyWindow(page);
        control = 0;
        page = 0;
        put("  CreateWindow");
        page = make(top, WS_CHILD | WS_VISIBLE | sib, 80, 40, 200, 140);
        finish("after it");
    }
    put("== MDI");
    mdi(0);
    mdi(WS_CLIPCHILDREN);
    put("done");
    fclose(out);
    return 0;
}
