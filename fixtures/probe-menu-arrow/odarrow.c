/* Where Windows draws the arrow of a popup menu's item that opens a
   submenu, over what the owner drew and in an item of text. README.md says
   how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\ODARROW.TXT"
#define END (line + lstrlen(line))
#define COLUMNS 24

static char line[600];
static HINSTANCE inst;
static int shown, down, only_size, green;
static int asked = 60;

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

static void drawn(DRAWITEMSTRUCT FAR *d) {
    RECT r = d->rcItem;
    HBRUSH fill = green ? CreateSolidBrush(RGB(0, 255, 0)) : GetStockObject(WHITE_BRUSH);
    FillRect(d->hDC, &r, fill);
    if (green) DeleteObject(fill);
}

/* The last columns of the popup's window `popup`, one character a pixel: a
   blank for white, a comma for green. */
static void picture(HWND popup) {
    HDC dc = GetWindowDC(NULL);
    RECT w;
    int x, y;
    GetWindowRect(popup, &w);
    wsprintf(END, "  popup %d by %d", w.right - w.left, w.bottom - w.top);
    put();
    if (only_size) {
        ReleaseDC(NULL, dc);
        return;
    }
    for (y = w.top; y < w.bottom; y++) {
        lstrcpy(line, "    |");
        for (x = w.right - COLUMNS; x < w.right; x++) {
            COLORREF k = GetPixel(dc, x, y);
            lstrcat(line, k == RGB(255, 255, 255) ? " " : k == RGB(0, 255, 0) ? "," : k == GetSysColor(COLOR_MENUTEXT) ? "#" : k == GetSysColor(COLOR_GRAYTEXT) ? "g"
                    : k == GetSysColor(COLOR_MENU) ? "." : k == GetSysColor(COLOR_HIGHLIGHT) ? "-" : "?");
        }
        lstrcat(line, "|");
        put();
    }
    ReleaseDC(NULL, dc);
}

/* Called through pointers: a 16-bit compiler loads lParam's selector as soon
   as it sees it used as a pointer, and most messages have none there. */
static void (*volatile draw)(DRAWITEMSTRUCT FAR *) = drawn;

static LRESULT inner(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_DRAWITEM) {
        draw((DRAWITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    if (message == WM_TIMER) {
        HWND menu = FindWindow("#32768", NULL);
        if (shown || !menu) return 0;
        if (down) {
            down--;
            PostMessage(w, WM_KEYDOWN, VK_DOWN, 0x01500001L);
            return 0;
        }
        shown = 1;
        picture(menu);
        PostMessage(w, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        return 0;
    }
    return DefWindowProc(w, message, wp, lp);
}

static int height;

static void sized(MEASUREITEMSTRUCT FAR *m) {
    m->itemWidth = asked;
    m->itemHeight = height;
}

static void (*volatile measure)(MEASUREITEMSTRUCT FAR *) = sized;

LRESULT CALLBACK _export _loadds outer(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_MEASUREITEM) {
        measure((MEASUREITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    return inner(w, message, wp, lp);
}

static void popup(HWND w, LPCSTR what, int h, UINT kind, int keys) {
    HMENU m = CreatePopupMenu(), sub = CreatePopupMenu(), sub2 = CreatePopupMenu();
    MSG msg;
    AppendMenu(sub, MF_STRING, 50, "Sub");
    AppendMenu(sub2, MF_STRING, 51, "Sub");
    AppendMenu(m, kind, 100, kind ? (LPCSTR)1L : "Plain");
    AppendMenu(m, kind | MF_POPUP, (UINT)sub, kind ? (LPCSTR)1L : "Opens");
    AppendMenu(m, kind | MF_POPUP | MF_GRAYED, (UINT)sub2, kind ? (LPCSTR)1L : "Greyed");
    height = h;
    shown = 0;
    down = keys;
    wsprintf(line, "%s, %d high", what, h);
    put();
    SetTimer(w, 1, 500, NULL);
    TrackPopupMenu(m, 0, 60, 60, 0, w, NULL);
    KillTimer(w, 1);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    DestroyMenu(m);
}

/* How wide the popup of the texts `one` and `two` is, the second of them of
   the kind `kind`. */
static void width(HWND w, LPCSTR one, LPCSTR two, UINT kind) {
    HMENU m = CreatePopupMenu(), sub = CreatePopupMenu();
    HFONT f = CreateFont(-11, 0, 0, 0, FW_NORMAL, 0, 0, 0, 0, 0, 0, 0, 0, "MS Sans Serif");
    HDC dc = GetDC(NULL);
    MSG msg;
    f = SelectObject(dc, f);
    wsprintf(line, "\"%s\" (%u) and \"%s\" (%u), kind %X", one, LOWORD(GetTextExtent(dc, one, lstrlen(one))), two,
             LOWORD(GetTextExtent(dc, two, lstrlen(two))), kind);
    DeleteObject(SelectObject(dc, f));
    ReleaseDC(NULL, dc);
    AppendMenu(sub, MF_STRING, 50, "Sub");
    AppendMenu(m, MF_STRING, 100, one);
    AppendMenu(m, kind, kind & MF_POPUP ? (UINT)sub : 101, two);
    shown = 0;
    down = 0;
    only_size = 1;
    SetTimer(w, 1, 500, NULL);
    TrackPopupMenu(m, 0, 60, 60, 0, w, NULL);
    KillTimer(w, 1);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    DestroyMenu(m);
    if (!(kind & MF_POPUP)) DestroyMenu(sub);
}

/* A popup of a text and an owner-drawn item of the kind `kind` that asks for
   60 by `h`. */
static void drawn_item(HWND w, LPCSTR what, UINT kind, int h) {
    HMENU m = CreatePopupMenu();
    MSG msg;
    AppendMenu(m, MF_STRING, 100, "Plain");
    AppendMenu(m, MF_OWNERDRAW | kind, 101, (LPCSTR)1L);
    wsprintf(line, "a text and an owner-drawn %s, %d high", what, h);
    height = h;
    shown = 0;
    down = 0;
    only_size = 1;
    SetTimer(w, 1, 500, NULL);
    TrackPopupMenu(m, 0, 60, 60, 0, w, NULL);
    KillTimer(w, 1);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    DestroyMenu(m);
}

/* `mixed` adds a separator the system draws. */
static BOOL plain;

/* The same with one or two texts, or none, and an item that asks for `width`
   by 20. */
static void mixed(HWND w, LPCSTR one, LPCSTR two, UINT kind, int width) {
    HMENU m = CreatePopupMenu(), sub = CreatePopupMenu();
    MSG msg;
    AppendMenu(sub, MF_STRING, 50, "Sub");
    if (one) AppendMenu(m, MF_STRING, 100, one);
    if (two) AppendMenu(m, MF_STRING, 102, two);
    AppendMenu(m, MF_OWNERDRAW | kind, kind & MF_POPUP ? (UINT)sub : 101, (LPCSTR)1L);
    if (plain) AppendMenu(m, MF_SEPARATOR, 0, NULL);
    wsprintf(line, plain ? "\"%s\", \"%s\", a plain separator and an owner-drawn item of the kind %X that asks for %d"
                         : "\"%s\", \"%s\" and an owner-drawn item of the kind %X that asks for %d", (LPSTR)(one ? one : "none"),
             (LPSTR)(two ? two : "none"), kind, width);
    height = 20;
    asked = width;
    shown = 0;
    down = 0;
    only_size = 1;
    SetTimer(w, 1, 500, NULL);
    TrackPopupMenu(m, 0, 60, 60, 0, w, NULL);
    KillTimer(w, 1);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    DestroyMenu(m);
    if (!(kind & MF_POPUP)) DestroyMenu(sub);
    asked = 60;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show) {
    WNDCLASS c;
    HWND w;
    inst = instance;
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = (WNDPROC)outer;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = LoadCursor(NULL, IDC_ARROW);
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszMenuName = NULL;
    c.lpszClassName = "OdArrow";
    RegisterClass(&c);
    SetCursorPos(600, 440);
    w = CreateWindow("OdArrow", "Arrows", WS_OVERLAPPEDWINDOW, 20, 20, 400, 300, NULL, NULL, inst, NULL);
    ShowWindow(w, SW_SHOW);
    UpdateWindow(w);
    wsprintf(line, "check mark %d by %d", LOWORD(GetMenuCheckMarkDimensions()), HIWORD(GetMenuCheckMarkDimensions()));
    put();
    popup(w, "owner-drawn", 18, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn", 19, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn", 13, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn", 8, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn", 30, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn, the second selected", 18, MF_OWNERDRAW, 2);
    popup(w, "owner-drawn, the third selected", 18, MF_OWNERDRAW, 3);
    popup(w, "text", 0, MF_STRING, 0);
    popup(w, "text, the second selected", 0, MF_STRING, 2);
    popup(w, "text, the third selected", 0, MF_STRING, 3);
    width(w, "Plain", "Longer text", MF_STRING);
    width(w, "Plain", "Longer text", MF_STRING | MF_POPUP);
    width(w, "Plain", "Longer text", MF_STRING | MF_GRAYED);
    width(w, "Plain", "Longer text", MF_STRING | MF_CHECKED);
    width(w, "A", "B", MF_STRING);
    width(w, "Plain\tF1", "Longer text", MF_STRING);
    width(w, "Plain\tF1", "Longer text", MF_STRING | MF_POPUP);
    width(w, "Plain\tF1", "Longer text\tCtrl+S", MF_STRING);
    width(w, "Plain", "Longer text\tCtrl+S", MF_STRING);
    width(w, "&Plain", "&Longer text", MF_STRING);
    drawn_item(w, "item", 0, 30);
    drawn_item(w, "separator", MF_SEPARATOR, 30);
    drawn_item(w, "separator", MF_SEPARATOR, 50);
    drawn_item(w, "separator", MF_SEPARATOR, 0);
    mixed(w, "Plain", NULL, 0, 10);
    mixed(w, "Plain", NULL, 0, 30);
    mixed(w, "Plain", NULL, 0, 45);
    mixed(w, "Plain", NULL, 0, 90);
    mixed(w, "A longer text", NULL, 0, 10);
    mixed(w, "A longer text", NULL, 0, 60);
    mixed(w, "A longer text", NULL, 0, 90);
    mixed(w, "Plain\tF1", NULL, 0, 10);
    mixed(w, "Plain\tF1", NULL, 0, 60);
    mixed(w, "Plain\tF1", NULL, 0, 90);
    mixed(w, "Plain\tF1", "A longer text", 0, 60);
    mixed(w, "Plain", NULL, MF_POPUP, 60);
    mixed(w, "A longer text", NULL, MF_POPUP, 10);
    mixed(w, NULL, NULL, 0, 10);
    mixed(w, NULL, NULL, 0, 60);
    mixed(w, NULL, NULL, MF_POPUP, 60);
    plain = TRUE;
    mixed(w, NULL, NULL, 0, 10);
    mixed(w, NULL, NULL, 0, 60);
    mixed(w, "Plain", NULL, 0, 60);
    plain = FALSE;
    only_size = 0;
    green = 1;
    popup(w, "owner-drawn in green", 18, MF_OWNERDRAW, 0);
    popup(w, "owner-drawn in green, the second selected", 18, MF_OWNERDRAW, 2);
    popup(w, "owner-drawn in green, the third selected", 18, MF_OWNERDRAW, 3);
    lstrcpy(line, "done");
    put();
    DestroyWindow(w);
    return 0;
}
