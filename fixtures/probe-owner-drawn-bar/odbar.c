/* When Windows measures and draws the owner-drawn items of a menu bar, and
   how high the bar gets. README.md says how to run it. */
#include <windows.h>

/* build.sh builds this as a 16-bit program, build.cmd as a 32-bit one. */
#ifdef _WIN32
#define LOG "C:\\PRB\\ODBAR32.TXT"
#define _export
#define _loadds
#else
#define LOG "C:\\PRB\\ODBAR.TXT"
#endif

static char line[5000];
static HINSTANCE inst;
static int keep, listening, resizes;
static HWND asked;
static int heights[4];

#define END (line + lstrlen(line))
/* What the window keeps from DefWindowProc. */
#define KEEP_PAINT 1
#define KEEP_CALC 2

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

/* Apart from `proc`: a 16-bit compiler loads lParam's selector as soon as it
   sees it used as a pointer, and most messages have none there. */
static void measured(MEASUREITEMSTRUCT FAR *m) {
    wsprintf(END, " measure %u (%d by %d)", m->itemID, m->itemWidth, m->itemHeight);
    m->itemWidth = heights[m->itemID % 10] ? 40 + 10 * (m->itemID % 10) : 0;
    m->itemHeight = heights[m->itemID % 10];
    if (resizes) {
        RECT r;
        resizes--;
        GetWindowRect(asked, &r);
        lstrcat(line, " (resized:");
        SetWindowPos(asked, NULL, 0, 0, r.right - r.left - 10, 200, SWP_NOMOVE | SWP_NOZORDER);
        lstrcat(line, ")");
    }
}

static void drawn(DRAWITEMSTRUCT FAR *d) {
    wsprintf(END, " draw %u (action %d state %X at %d,%d %d by %d)", d->itemID, d->itemAction, d->itemState, d->rcItem.left,
             d->rcItem.top, d->rcItem.right - d->rcItem.left, d->rcItem.bottom - d->rcItem.top);
}

LRESULT CALLBACK _export _loadds proc(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    LRESULT r;
    if (!listening) return DefWindowProc(w, message, wp, lp);
    if (message == WM_MEASUREITEM) {
        measured((MEASUREITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    if (message == WM_DRAWITEM) {
        drawn((DRAWITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    if (message == WM_NCCALCSIZE) {
        if (keep & KEEP_CALC) {
            lstrcat(line, " NCCALCSIZE kept");
            return 0;
        }
        lstrcat(line, " NCCALCSIZE[");
        r = DefWindowProc(w, message, wp, lp);
        lstrcat(line, " ]");
        return r;
    }
    if (message == WM_NCPAINT) {
        if (keep & KEEP_PAINT) {
            lstrcat(line, " NCPAINT kept");
            return 0;
        }
        lstrcat(line, " NCPAINT[");
        r = DefWindowProc(w, message, wp, lp);
        lstrcat(line, " ]");
        return r;
    }
    if (message == WM_NCACTIVATE) {
        wsprintf(END, " NCACTIVATE(%u)[", (UINT)wp);
        r = DefWindowProc(w, message, wp, lp);
        lstrcat(line, " ]");
        return r;
    }
    return DefWindowProc(w, message, wp, lp);
}

static void drain(void) {
    MSG m;
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&m);
}

/* What the step sent, and where that left the window. */
static void after(HWND w, HMENU menu, LPCSTR step) {
    static char sent[4500];
    RECT r, c;
    POINT p;
    drain();
    lstrcpy(sent, line);
    wsprintf(line, "  %s:%s", step, (LPSTR)sent);
    put();
    GetWindowRect(w, &r);
    GetClientRect(w, &c);
    p.x = p.y = 0;
    ClientToScreen(w, &p);
    wsprintf(line, "    client at %d,%d, %d by %d", p.x - r.left, p.y - r.top, c.right, c.bottom);
#ifdef _WIN32
    {
        int i;
        RECT t;
        for (i = 0; i < GetMenuItemCount(menu); i++)
            if (GetMenuItemRect(w, menu, i, &t))
                wsprintf(END, "; item %d at %d,%d %d by %d", i, t.left - r.left, t.top - r.top, t.right - t.left, t.bottom - t.top);
            else
                wsprintf(END, "; item %d nowhere", i);
    }
#endif
    put();
}

static HMENU bar(int from, int count, BOOL plain) {
    HMENU m = CreateMenu();
    int i;
    for (i = 0; i < count; i++) AppendMenu(m, MF_OWNERDRAW, from + i, (LPCSTR)1L);
    if (plain) AppendMenu(m, MF_STRING, from + i, "Plain");
    return m;
}

static void run(LPCSTR what, int kept, int h0, int h1, BOOL plain) {
    HMENU one = bar(100, 2, plain), two = bar(200, 1, plain);
    HWND w;
    int calc = GetSystemMetrics(SM_CYMENU);
    wsprintf(line, "%s: heights %d and %d, SM_CYMENU %d", what, h0, h1, calc);
    put();
    heights[0] = h0;
    heights[1] = h1;
    keep = kept;
    listening = 1;
    w = CreateWindow("OdBar", "Owner-drawn bar", WS_OVERLAPPEDWINDOW, 20, 20, 400, 200, NULL, one, inst, NULL);
    after(w, one, "created hidden with the menu");
    ShowWindow(w, SW_SHOW);
    after(w, one, "ShowWindow");
    UpdateWindow(w);
    SetMenu(w, two);
    after(w, two, "SetMenu of another");
    SetMenu(w, one);
    after(w, one, "SetMenu of the first again");
    AppendMenu(one, MF_OWNERDRAW, 111, (LPCSTR)1L);
    after(w, one, "AppendMenu");
    DrawMenuBar(w);
    after(w, one, "DrawMenuBar");
    ModifyMenu(one, 0, MF_BYPOSITION | MF_OWNERDRAW, 101, (LPCSTR)2L);
    after(w, one, "ModifyMenu");
    SetWindowPos(w, NULL, 0, 0, 420, 200, SWP_NOMOVE | SWP_NOZORDER);
    after(w, one, "SetWindowPos wider");
    SetWindowPos(w, NULL, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
    after(w, one, "SetWindowPos FRAMECHANGED");
    SendMessage(w, WM_NCPAINT, 1, 0);
    after(w, one, "WM_NCPAINT");
    listening = 0;
    SetMenu(w, NULL);
    DestroyWindow(w);
    DestroyMenu(one);
    DestroyMenu(two);
    line[0] = 0;
    drain();
}

/* An item that is new when the bar is painted, and one menu in two windows. */
static void more(void) {
    HMENU one = bar(100, 2, FALSE), sep = CreateMenu();
    HWND w, v;
    lstrcpy(line, "more: heights 23 and 23");
    put();
    heights[0] = heights[1] = heights[2] = heights[3] = 23;
    keep = 0;
    listening = 1;
    w = CreateWindow("OdBar", "Owner-drawn bar", WS_OVERLAPPEDWINDOW, 20, 20, 400, 200, NULL, one, inst, NULL);
    ShowWindow(w, SW_SHOW);
    after(w, one, "shown");
    AppendMenu(one, MF_OWNERDRAW, 113, (LPCSTR)1L);
    SendMessage(w, WM_NCPAINT, 1, 0);
    after(w, one, "AppendMenu, WM_NCPAINT");
    SendMessage(w, WM_NCACTIVATE, 0, 0);
    after(w, one, "WM_NCACTIVATE");
    SendMessage(w, WM_NCPAINT, 1, 0);
    after(w, one, "WM_NCPAINT again");
    DrawMenuBar(w);
    after(w, one, "DrawMenuBar");

    v = CreateWindow("OdBar", "Narrow", WS_OVERLAPPEDWINDOW, 220, 220, 130, 200, NULL, one, inst, NULL);
    ShowWindow(v, SW_SHOWNA);
    after(v, one, "the same menu in a narrow window");
    SendMessage(w, WM_NCPAINT, 1, 0);
    after(w, one, "WM_NCPAINT of the wide one");
    SetWindowPos(w, NULL, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
    after(w, one, "SetWindowPos FRAMECHANGED of the wide one");
    SendMessage(v, WM_NCPAINT, 1, 0);
    after(v, one, "WM_NCPAINT of the narrow one");
    SetMenu(v, NULL);
    DestroyWindow(v);
    after(w, one, "the narrow one destroyed");

    AppendMenu(sep, MF_OWNERDRAW, 100, (LPCSTR)1L);
    AppendMenu(sep, MF_OWNERDRAW | MF_SEPARATOR, 101, (LPCSTR)1L);
    AppendMenu(sep, MF_OWNERDRAW, 102, (LPCSTR)1L);
    SetMenu(w, sep);
    after(w, sep, "SetMenu with an owner-drawn separator");
    SetMenu(w, NULL);
    DestroyMenu(one);
    one = bar(100, 3, FALSE);
    asked = w;
    resizes = 2;
    SetMenu(w, one);
    after(w, one, "SetMenu, the owner resizes the window at each question");
    wsprintf(line, "    %d of 2 resizes left", resizes);
    put();
    resizes = 0;
    listening = 0;
    SetMenu(w, NULL);
    DestroyWindow(w);
    DestroyMenu(one);
    DestroyMenu(sep);
    line[0] = 0;
    drain();
}

static int all(HINSTANCE instance) {
    WNDCLASS c;
    inst = instance;
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = (WNDPROC)proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = LoadCursor(NULL, IDC_ARROW);
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszMenuName = NULL;
    c.lpszClassName = "OdBar";
    RegisterClass(&c);
    SetCursorPos(600, 440);
    run("all to DefWindowProc", 0, 23, 23, FALSE);
    run("with a plain item", 0, 23, 30, TRUE);
    run("low items", 0, 8, 10, FALSE);
    run("a low and a high one", 0, 8, 40, FALSE);
    run("0 by 0", 0, 0, 0, FALSE);
    run("WM_NCPAINT kept", KEEP_PAINT, 23, 23, FALSE);
    run("WM_NCCALCSIZE kept", KEEP_CALC, 23, 23, FALSE);
    run("both kept", KEEP_CALC | KEEP_PAINT, 23, 23, FALSE);
    more();
    lstrcpy(line, "done");
    put();
    return 0;
}

#ifdef _WIN32
void start32(void) { ExitProcess(all(GetModuleHandle(NULL))); }
#else
int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show) { return all(instance); }
#endif
