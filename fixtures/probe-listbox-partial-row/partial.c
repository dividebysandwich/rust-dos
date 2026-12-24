/* What a list box draws of its last row where only a part of it fits, and
   the clip box of the DC it draws with. C:\PRB\PARTIAL.TXT, ends with done. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

#define PINK RGB(255, 0, 255)
static HANDLE out;
static int drawn, colors = 2;
static BOOL quiet;

static void line(const char *form, ...)
{
    char s[512];
    DWORD n;
    va_list a;
    va_start(a, form);
    vsprintf(s, form, a);
    va_end(a);
    strcat(s, "\r\n");
    WriteFile(out, s, lstrlenA(s), &n, 0);
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_DRAWITEM) {
        DRAWITEMSTRUCT *d = (DRAWITEMSTRUCT *)lp;
        HBRUSH b = CreateSolidBrush(RGB(0, 128, 0));
        RECT c;
        int kind = GetClipBox(d->hDC, &c);
        if (!quiet)
            line("    WM_DRAWITEM %d action %u item %ld %ld %ld %ld clip %d %ld %ld %ld %ld",
                 d->itemID, d->itemAction, d->rcItem.left, d->rcItem.top, d->rcItem.right,
                 d->rcItem.bottom, kind, c.left, c.top, c.right, c.bottom);
        /* 6 pixels more than the item on each side */
        InflateRect(&d->rcItem, 6, 6);
        FillRect(d->hDC, &d->rcItem, b);
        DeleteObject(b);
        drawn++;
        return TRUE;
    }
    if (msg == WM_MEASUREITEM) {
        MEASUREITEMSTRUCT *m = (MEASUREITEMSTRUCT *)lp;
        if (m->itemID == 0 || (int)m->itemID < 0)
            line("    WM_MEASUREITEM item %d type %u id %u height %u", (int)m->itemID, m->CtlType, m->CtlID, m->itemHeight);
        m->itemHeight = (int)m->itemID < 0 ? 24 : m->itemID % 2 ? 16 : 20;
        return TRUE;
    }
    if (msg == WM_CTLCOLORLISTBOX && colors < 2) {
        RECT c;
        int kind = GetClipBox((HDC)wp, &c);
        colors++;
        line("    WM_CTLCOLORLISTBOX clip %d %ld %ld %ld %ld", kind, c.left, c.top, c.right, c.bottom);
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static void pump(void)
{
    MSG m;
    DWORD end = GetTickCount() + 300;
    while ((int)(GetTickCount() - end) < 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
}

/* the rows and columns of other colors than the window's around the list */
static void around(HWND top, HWND list, const char *when)
{
    HDC dc = GetDC(top);
    RECT r;
    int x, y, n[4] = {0, 0, 0, 0};
    GetWindowRect(list, &r);
    MapWindowPoints(0, top, (POINT *)&r, 2);
    x = r.left + 20;
    for (y = r.bottom; y < r.bottom + 40; y++)
        if (GetPixel(dc, x, y) != PINK) n[0]++;
    for (y = r.top - 30; y < r.top; y++)
        if (GetPixel(dc, x, y) != PINK) n[1]++;
    y = r.top + 20;
    for (x = r.left - 20; x < r.left; x++)
        if (GetPixel(dc, x, y) != PINK) n[2]++;
    for (x = r.right; x < r.right + 20; x++)
        if (GetPixel(dc, x, y) != PINK) n[3]++;
    line("  %s: drawn outside: under %d, over %d, left %d, right %d", when, n[0], n[1], n[2], n[3]);
    ReleaseDC(top, dc);
}

/* the selection's color in a row, and what a click or a key does */
static void input(HWND list)
{
    int h = SendMessageA(list, LB_GETITEMHEIGHT, 0, 0), n;
    RECT r;
    HDC dc;
    GetClientRect(list, &r);
    n = r.bottom / h;
    SendMessageA(list, LB_SETTOPINDEX, 0, 0);
    SendMessageA(list, LB_SETCURSEL, 1, 0);
    UpdateWindow(list);
    dc = GetDC(list);
    line("  LB_SETCURSEL 1: row 1's right edge %06lX, row 2's %06lX, highlight %06lX", GetPixel(dc, r.right - 3, h + 2),
         GetPixel(dc, r.right - 3, 2 * h + 2), GetSysColor(COLOR_HIGHLIGHT));
    ReleaseDC(list, dc);
    SendMessageA(list, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(10, r.bottom - 1));
    SendMessageA(list, WM_LBUTTONUP, 0, MAKELPARAM(10, r.bottom - 1));
    line("  click on the bottom line (row %d): selected %ld, caret %ld, top row %ld", (r.bottom - 1) / h,
         (long)SendMessageA(list, LB_GETCURSEL, 0, 0), (long)SendMessageA(list, LB_GETCARETINDEX, 0, 0),
         (long)SendMessageA(list, LB_GETTOPINDEX, 0, 0));
    SendMessageA(list, LB_SETTOPINDEX, 0, 0);
    SendMessageA(list, LB_SETCURSEL, n - 1, 0);
    SendMessageA(list, WM_KEYDOWN, VK_DOWN, 0x01500001);
    line("  Down from row %d: selected %ld, caret %ld, top row %ld", n - 1, (long)SendMessageA(list, LB_GETCURSEL, 0, 0),
         (long)SendMessageA(list, LB_GETCARETINDEX, 0, 0), (long)SendMessageA(list, LB_GETTOPINDEX, 0, 0));
}

/* what a DC given to the list keeps */
static void given(HWND list, UINT msg, const char *name)
{
    HDC s = GetDC(0), dc = CreateCompatibleDC(s);
    HBITMAP b = CreateCompatibleBitmap(s, 300, 300);
    HFONT f = GetStockObject(ANSI_FIXED_FONT);
    HRGN rgn = CreateRectRgn(0, 0, 0, 0);
    HBRUSH pink = CreateSolidBrush(PINK);
    RECT c = {0, 0, 300, 300};
    int kind, x, y, below = 0;
    SelectObject(dc, b);
    FillRect(dc, &c, pink);
    SelectObject(dc, f);
    SetTextColor(dc, RGB(1, 2, 3));
    SetBkColor(dc, RGB(4, 5, 6));
    SendMessageA(list, msg, (WPARAM)dc, PRF_CLIENT);
    kind = GetClipBox(dc, &c);
    x = GetClipRgn(dc, rgn);
    line("  %s with a DC: clip box %d %ld %ld %ld %ld, clip region %d, font kept %d, colors %06lX %06lX", name, kind,
         c.left, c.top, c.right, c.bottom, x, SelectObject(dc, f) == f, GetTextColor(dc), GetBkColor(dc));
    SelectClipRgn(dc, 0);
    GetClientRect(list, &c);
    for (y = c.bottom; y < 300; y++) if (GetPixel(dc, 20, y) != PINK) below++;
    line("    drawn under the client area: %d, first pixel %06lX", below, GetPixel(dc, 199, 1));
    DeleteDC(dc);
    ReleaseDC(0, s);
    DeleteObject(b);
    DeleteObject(rgn);
    DeleteObject(pink);
}

/* messages for the item that has the caret already, and where the focus
   rectangle is */
static void again(HWND top, HWND list, DWORD style)
{
    BOOL multi = style & (LBS_EXTENDEDSEL | LBS_MULTIPLESEL);
    int h = SendMessageA(list, LB_GETITEMHEIGHT, 0, 0), n, a, b, c, d, i, y, x;
    RECT r;
    HDC dc;
    char rows[40];
    GetClientRect(list, &r);
    n = r.bottom / h;
#define TOP SendMessageA(list, LB_GETTOPINDEX, 0, 0)
    SendMessageA(list, LB_SETTOPINDEX, 0, 0);
    if (multi) SendMessageA(list, LB_SETCARETINDEX, n, TRUE);
    else {
        SendMessageA(list, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(10, r.bottom - 1));
        SendMessageA(list, WM_LBUTTONUP, 0, MAKELPARAM(10, r.bottom - 1));
    }
    a = TOP;
    if (multi) SendMessageA(list, LB_SETCARETINDEX, n, TRUE);
    else SendMessageA(list, LB_SETCURSEL, SendMessageA(list, LB_GETCURSEL, 0, 0), 0);
    b = TOP;
    if (multi) SendMessageA(list, LB_SETCARETINDEX, n, FALSE);
    c = TOP;
    SendMessageA(list, multi ? LB_SETCARETINDEX : LB_SETCURSEL, 0, 0);
    SendMessageA(list, LB_SETTOPINDEX, 12, 0);
    d = TOP;
    SendMessageA(list, multi ? LB_SETCARETINDEX : LB_SETCURSEL, 0, 0);
    line("  the caret's item again: top row %d, then %d, %d; from top row %d %d", a, b, c, d, (int)TOP);
    SetForegroundWindow(top);
    SetFocus(list);
    SendMessageA(list, LB_SETTOPINDEX, 0, 0);
    SendMessageA(list, multi ? LB_SETCARETINDEX : LB_SETCURSEL, 0, 0);
    pump();
    SendMessageA(list, multi ? LB_SETCARETINDEX : LB_SETCURSEL, 2, 0);
    pump();
    dc = GetDC(list);
    for (i = 0; i <= n && i < 39; i++) {
        /* a row with a focus rectangle has dots along its top line */
        y = i * h;
        a = 0;
        for (x = 100; x < 120; x++)
            if (GetPixel(dc, x, y) != GetPixel(dc, x + 1, y)) a++;
        rows[i] = a > 10 ? '1' : '0';
    }
    rows[i] = 0;
    ReleaseDC(list, dc);
    line("  focus %d, caret %d, rows with a focus rectangle %s", GetFocus() == list, (int)SendMessageA(list, LB_GETCARETINDEX, 0, 0), rows);
}

static void combo(const char *name, DWORD style)
{
    HWND top = CreateWindowExA(WS_EX_TOPMOST, "lclip", "", WS_POPUP, 50, 50, 300, 300, 0, 0, 0, 0), c;
    line("%s", name);
    c = CreateWindowExA(0, "COMBOBOX", "", WS_CHILD | WS_VISIBLE | style, 40, 40, 200, 120, top, (HMENU)6, 0, 0);
    line("  heights: field %ld, items %ld", (long)SendMessageA(c, CB_GETITEMHEIGHT, -1, 0), (long)SendMessageA(c, CB_GETITEMHEIGHT, 0, 0));
    DestroyWindow(top);
}

static void one(const char *name, DWORD style, DWORD ex, int height)
{
    HWND top, list;
    RECT r;
    int i;
    HDC dc;
    RECT c;
    line("%s, height %d", name, height);
    top = CreateWindowExA(WS_EX_TOPMOST, "lclip", "", WS_POPUP, 50, 50, 300, 300, 0, 0, 0, 0);
    list = CreateWindowExA(ex, "LISTBOX", "", WS_CHILD | WS_VISIBLE | style, 40, 40, 200, height, top,
                           (HMENU)5, 0, 0);
    quiet = TRUE;
    for (i = 0; i < 30; i++) SendMessageA(list, LB_ADDSTRING, 0, (LPARAM) "Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww");
    quiet = FALSE;
    GetClientRect(list, &r);
    line("  client %ld by %ld, item height %ld", r.right, r.bottom,
         (long)SendMessageA(list, LB_GETITEMHEIGHT, 0, 0));
    dc = GetDC(list);
    i = GetClipBox(dc, &c);
    line("  GetDC's clip %d %ld %ld %ld %ld", i, c.left, c.top, c.right, c.bottom);
    ReleaseDC(list, dc);
    colors = 0;
    ShowWindow(top, SW_SHOWNA);
    UpdateWindow(top);
    pump();
    around(top, list, "shown");
    i = r.bottom / SendMessageA(list, LB_GETITEMHEIGHT, 0, 0);
    SendMessageA(list, LB_SETCURSEL, i, 0);
    pump();
    around(top, list, "last row selected");
    line("  top row %ld", (long)SendMessageA(list, LB_GETTOPINDEX, 0, 0));
    InvalidateRect(top, 0, TRUE);
    pump();
    around(top, list, "all painted again");
    SendMessageA(list, WM_SETREDRAW, TRUE, 0);
    SendMessageA(list, LB_SETTOPINDEX, 3, 0);
    pump();
    around(top, list, "scrolled");
    for (i = 0; i < 4; i++) {
        /* the row at the bottom edge, the one after it, then upwards */
        static const char *what[] = {"LB_SETCURSEL", "LB_SETCARETINDEX, FALSE", "LB_SETCARETINDEX, TRUE",
                                     "LB_SETSEL"};
        int k, n = r.bottom / SendMessageA(list, LB_GETITEMHEIGHT, 0, 0), top_row[3], ret[3], sel[3];
        UINT m = i == 0 ? LB_SETCURSEL : i == 3 ? LB_SETSEL : LB_SETCARETINDEX;
        for (k = 0; k < 3; k++) {
            int row = k == 0 ? n : k == 1 ? n + 1 : n + 9;
            SendMessageA(list, LB_SETTOPINDEX, 0, 0);
            SendMessageA(list, style & (LBS_EXTENDEDSEL | LBS_MULTIPLESEL) ? LB_SETCARETINDEX : LB_SETCURSEL, 0, 0);
            if (i == 3) ret[k] = SendMessageA(list, m, TRUE, row);
            else ret[k] = SendMessageA(list, m, row, i == 2);
            sel[k] = SendMessageA(list, LB_GETCURSEL, 0, 0);
            top_row[k] = SendMessageA(list, LB_GETTOPINDEX, 0, 0);
        }
        line("  %s of row %d, %d, %d: top row %d, %d, %d, gave %d, %d, %d, LB_GETCURSEL %d, %d, %d", what[i], n, n + 1, n + 9,
             top_row[0], top_row[1], top_row[2], ret[0], ret[1], ret[2], sel[0], sel[1], sel[2]);
    }
    input(list);
    given(list, WM_PAINT, "WM_PAINT");
    given(list, WM_PRINTCLIENT, "WM_PRINTCLIENT");
    again(top, list, style);
    DestroyWindow(top);
    pump();
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA c;
    CreateDirectoryA("C:\\PRB", 0);
    out = CreateFileA("C:\\PRB\\PARTIAL.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = proc;
    c.lpszClassName = "lclip";
    c.hbrBackground = CreateSolidBrush(PINK);
    RegisterClassA(&c);
    line("GetVersion %08lX", GetVersion());
    one("no border, whole rows", 0, 0, 100);
    one("no border, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT, 0, 100);
    one("client edge, scroll bar, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | WS_VSCROLL, WS_EX_CLIENTEDGE, 100);
    one("LBS_NOSEL, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_NOSEL | LBS_HASSTRINGS, WS_EX_CLIENTEDGE, 100);
    one("LBS_OWNERDRAWFIXED, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, 0, 100);
    one("LBS_OWNERDRAWFIXED, client edge, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, WS_EX_CLIENTEDGE, 100);
    one("LBS_MULTICOLUMN, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_MULTICOLUMN, 0, 100);
    one("WS_CLIPSIBLINGS, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | WS_CLIPSIBLINGS, 0, 100);
    one("LBS_EXTENDEDSEL, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_EXTENDEDSEL, 0, 100);
    one("LBS_EXTENDEDSEL, whole rows", LBS_EXTENDEDSEL, 0, 96);
    one("LBS_MULTIPLESEL, LBS_NOINTEGRALHEIGHT", LBS_NOINTEGRALHEIGHT | LBS_MULTIPLESEL, 0, 100);
    one("LBS_EXTENDEDSEL, LBS_MULTICOLUMN", LBS_NOINTEGRALHEIGHT | LBS_EXTENDEDSEL | LBS_MULTICOLUMN, 0, 100);
    one("LBS_EXTENDEDSEL, LBS_OWNERDRAWVARIABLE", LBS_EXTENDEDSEL | LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS, 0, 100);
    one("LBS_OWNERDRAWVARIABLE", LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS, 0, 100);
    combo("CBS_SIMPLE, CBS_OWNERDRAWFIXED", CBS_SIMPLE | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS);
    combo("CBS_DROPDOWN, CBS_OWNERDRAWFIXED", CBS_DROPDOWN | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS);
    combo("CBS_DROPDOWNLIST, CBS_OWNERDRAWFIXED", CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS);
    line("done");
    CloseHandle(out);
    return 0;
}
