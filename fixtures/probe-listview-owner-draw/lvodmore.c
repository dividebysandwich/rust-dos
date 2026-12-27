/* LVODMORE.EXE: more of what an owner-drawn list view gives its parent
   (lvod.c has the first part): the height that the parent sets in
   WM_MEASUREITEM, the default font and its height, columns in another
   order, scrolling, NM_CUSTOMDRAW with colours, the focused item without
   LVS_SHOWSELALWAYS, WM_PRINTCLIENT with a DC of the program's, and the
   first row of lists with LVS_EX_FULLROWSELECT that aren't owner-drawn.
   Writes C:\LVODMORE.TXT. */
#include <windows.h>
#include <commctrl.h>

#define STAGE_ITEM (CDDS_ITEM | CDDS_PREPAINT)

static HANDLE log;
static HWND win, list;
static HINSTANCE inst;
static int draws, height, answer, custom, before;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void dc_of(const char *what, HDC dc)
{
    put("    %s: mode %d, back %06lX, text %06lX\r\n", what, GetBkMode(dc), GetBkColor(dc),
        GetTextColor(dc));
}

static void font_of(const char *what, HFONT f)
{
    LOGFONTA l;
    TEXTMETRICA t;
    HDC dc = GetDC(0);
    HGDIOBJ old;
    ZeroMemory(&l, sizeof(l));
    if (!f)
        f = GetStockObject(SYSTEM_FONT);
    GetObjectA(f, sizeof(l), &l);
    old = SelectObject(dc, f);
    GetTextMetricsA(dc, &t);
    SelectObject(dc, old);
    ReleaseDC(0, dc);
    put("  %s: %s, height %ld, tmHeight %ld, external leading %ld\r\n", what, l.lfFaceName,
        l.lfHeight, t.tmHeight, t.tmExternalLeading);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_DRAWITEM && draws++ < 6) {
        DRAWITEMSTRUCT *d = (DRAWITEMSTRUCT *)l;
        put("  draw item %d state %04X rect %d,%d-%d,%d\r\n", d->itemID, d->itemState,
            d->rcItem.left, d->rcItem.top, d->rcItem.right, d->rcItem.bottom);
        dc_of("DC", d->hDC);
        return TRUE;
    }
    if (m == WM_MEASUREITEM) {
        MEASUREITEMSTRUCT *d = (MEASUREITEMSTRUCT *)l;
        put("  measure %d, sets %d, returns %d\r\n", d->itemHeight, height, answer);
        if (height >= 0)
            d->itemHeight = height;
        return answer;
    }
    if (m == WM_NOTIFY && ((NMHDR *)l)->code == NM_CUSTOMDRAW && custom) {
        NMLVCUSTOMDRAW *c = (NMLVCUSTOMDRAW *)l;
        if (draws < 6)
            put("  custom draw stage %08lX item %ld, colours %06lX on %06lX\r\n",
                c->nmcd.dwDrawStage, c->nmcd.dwItemSpec, c->clrText, c->clrTextBk);
        if (draws < 6)
            dc_of("its DC", c->nmcd.hdc);
        if (c->nmcd.dwDrawStage == CDDS_PREPAINT) {
            if (before) {
                SetTextColor(c->nmcd.hdc, 0x112233);
                SetBkColor(c->nmcd.hdc, 0x445566);
                SetBkMode(c->nmcd.hdc, OPAQUE);
            }
            return CDRF_NOTIFYITEMDRAW;
        }
        if (c->nmcd.dwDrawStage == STAGE_ITEM) {
            c->clrText = 0x00FF00;
            c->clrTextBk = 0x0000FF;
            if (custom == 3)
                draws++;
            return custom == 2 ? CDRF_NEWFONT : custom == 3 ? CDRF_SKIPDEFAULT : 0;
        }
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 20; i++) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

static void make(DWORD style, DWORD ex, int columns, int width, int items)
{
    LV_COLUMN c;
    LV_ITEM t;
    int i;
    draws = 100;
    win = CreateWindowExA(0, "lvod", "lvod", WS_POPUP | WS_VISIBLE, 40, 40, 300, 160, 0, 0, inst, 0);
    list = CreateWindowExA(0, WC_LISTVIEW, "", WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_SINGLESEL |
                           style, 10, 10, 280, 100, win, (HMENU)5, inst, 0);
    if (ex)
        SendMessageA(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, ex);
    for (i = 0; i < columns; i++) {
        ZeroMemory(&c, sizeof(c));
        c.mask = LVCF_WIDTH | LVCF_SUBITEM;
        c.cx = width - 40 * i;
        c.iSubItem = i;
        SendMessageA(list, LVM_INSERTCOLUMN, i, (LPARAM)&c);
    }
    for (i = 0; i < items; i++) {
        ZeroMemory(&t, sizeof(t));
        t.mask = LVIF_TEXT;
        t.iItem = i;
        t.pszText = "An item";
        SendMessageA(list, LVM_INSERTITEM, 0, (LPARAM)&t);
    }
}

static void rects(int item)
{
    static const char *names[] = {"bounds", "icon", "label", "select bounds"};
    int i;
    for (i = 0; i < 4; i++) {
        RECT q;
        q.left = i;
        SendMessageA(list, LVM_GETITEMRECT, item, (LPARAM)&q);
        put("  item %d %s %d,%d-%d,%d\r\n", item, names[i], q.left, q.top, q.right, q.bottom);
    }
}

static void bounds(int item)
{
    RECT q;
    q.left = LVIR_BOUNDS;
    SendMessageA(list, LVM_GETITEMRECT, item, (LPARAM)&q);
    put("  item %d bounds %d,%d-%d,%d\r\n", item, q.left, q.top, q.right, q.bottom);
}

static void paint(void)
{
    draws = 0;
    InvalidateRect(list, 0, TRUE);
    pump();
    draws = 100;
}

static void pick(int item)
{
    LV_ITEM t;
    ZeroMemory(&t, sizeof(t));
    t.stateMask = t.state = LVIS_SELECTED | LVIS_FOCUSED;
    SendMessageA(list, LVM_SETITEMSTATE, item, (LPARAM)&t);
}

static void end(void)
{
    DestroyWindow(win);
    pump();
}

int PASCAL WinMain(HINSTANCE i0, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int heights[] = {-1, 30, 14, 5, 1};
    static const int sizes[] = {-8, -11, -16, -24};
    const DWORD drawn = LVS_OWNERDRAWFIXED;
    WNDCLASSA wc;
    LOGFONTA kept, l;
    int i, j;
    inst = i0;
    log = CreateFileA("C:\\LVODMORE.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      *cmd ? OPEN_ALWAYS : CREATE_ALWAYS, 0, 0);
    InitCommonControls();
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(GRAY_BRUSH);
    wc.lpszClassName = "lvod";
    RegisterClassA(&wc);
    height = -1;

    if (*cmd) {
        /* A copy, for a height of 0: the program ends if it faults. */
        SetErrorMode(SEM_NOGPFAULTERRORBOX);
        height = 0;
        answer = *cmd - '0';
        put("a copy: height 0, returns %d\r\n", answer);
        make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
        bounds(0);
        bounds(1);
        paint();
        put("the copy ends\r\n");
        return 5;
    }
    for (i = 0; i < 5; i++)
        for (j = 0; j < 2; j++) {
            put("height %d, returns %d\r\n", heights[i], j);
            height = heights[i];
            answer = j;
            make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
            bounds(0);
            bounds(1);
            paint();
            end();
        }
    height = -1;
    answer = 0;

    SystemParametersInfoA(SPI_GETICONTITLELOGFONT, sizeof(kept), &kept, 0);
    for (i = 0; i < 4; i++) {
        l = kept;
        l.lfHeight = sizes[i];
        put("icon titles' font of height %d\r\n", sizes[i]);
        SystemParametersInfoA(SPI_SETICONTITLELOGFONT, sizeof(l), &l, 0);
        make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
        font_of("the list's font", (HFONT)SendMessageA(list, WM_GETFONT, 0, 0));
        bounds(0);
        end();
    }
    SystemParametersInfoA(SPI_SETICONTITLELOGFONT, sizeof(kept), &kept, 0);
    font_of("the system font", 0);

    for (j = 0; j < 2; j++) {
        static int order[2] = {1, 0};
        put("two columns of 120 and 80, in the order 1 0, style %d\r\n", j);
        make((j ? 0 : drawn) | LVS_NOCOLUMNHEADER, 0, 2, 120, 2);
        SendMessageA(list, LVM_SETCOLUMNORDERARRAY, 2, (LPARAM)order);
        pump();
        rects(0);
        if (!j)
            paint();
        end();
    }

    for (j = 0; j < 2; j++) {
        put("two columns of 200 and 160, 20 items, scrolled, style %d\r\n", j);
        make((j ? 0 : drawn) | LVS_NOCOLUMNHEADER, 0, 2, 200, 20);
        SendMessageA(list, LVM_SCROLL, 30, 0);
        pump();
        rects(0);
        if (!j)
            paint();
        SendMessageA(list, LVM_SCROLL, 0, 28);
        pump();
        put("  top index %ld\r\n", SendMessageA(list, LVM_GETTOPINDEX, 0, 0));
        bounds(0);
        bounds(2);
        if (!j)
            paint();
        end();
    }

    for (i = 1; i < 4; i++) {
        static const char *names[] = {"", "0", "CDRF_NEWFONT", "CDRF_SKIPDEFAULT"};
        put("custom draw for each item, which returns %s\r\n", names[i]);
        custom = i;
        make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
        paint();
        end();
    }
    put("custom draw, the parent sets the DC before the items\r\n");
    custom = before = 1;
    make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
    paint();
    custom = before = 0;
    end();

    for (i = 0; i < 4; i++) {
        put("item 1 selected, %s the focus, %s LVS_SHOWSELALWAYS\r\n", i & 1 ? "with" : "without",
            i & 2 ? "with" : "without");
        make(drawn | LVS_NOCOLUMNHEADER | (i & 2 ? LVS_SHOWSELALWAYS : 0), 0, 1, 120, 2);
        pick(1);
        SetForegroundWindow(win);
        SetFocus(i & 1 ? list : win);
        pump();
        paint();
        end();
    }
    {
        HWND other;
        put("item 1 selected, the focus in another top-level window\r\n");
        make(drawn | LVS_NOCOLUMNHEADER | LVS_SHOWSELALWAYS, 0, 1, 120, 2);
        pick(1);
        SetForegroundWindow(win);
        SetFocus(list);
        pump();
        other = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 400, 40, 50, 50, 0, 0, inst, 0);
        SetForegroundWindow(other);
        pump();
        paint();
        DestroyWindow(other);
        end();
    }

    {
        HDC s = GetDC(0), m = CreateCompatibleDC(s);
        HBITMAP b = CreateCompatibleBitmap(s, 300, 160);
        SelectObject(m, b);
        ReleaseDC(0, s);
        put("WM_PRINTCLIENT into a DC with colours\r\n");
        make(drawn | LVS_NOCOLUMNHEADER, 0, 1, 120, 2);
        pump();
        SetTextColor(m, 0x123456);
        SetBkColor(m, 0x654321);
        SetBkMode(m, OPAQUE);
        draws = 0;
        SendMessageA(list, WM_PRINTCLIENT, (WPARAM)m, PRF_CLIENT);
        dc_of("the DC after it", m);
        draws = 0;
        put("WM_PAINT with the DC\r\n");
        SetBkMode(m, OPAQUE);
        SendMessageA(list, WM_PAINT, (WPARAM)m, 0);
        dc_of("the DC after it", m);
        end();
        DeleteDC(m);
        DeleteObject(b);
    }

    for (i = 0; i < 8; i++) {
        static const int ys[] = {0, 1, 2, 3, 15, 16, 17, 18, 19, 20, 21, 22, 23};
        LV_HITTESTINFO t;
        put("%s, %s, %s whole rows\r\n", i & 1 ? "owner-drawn" : "not owner-drawn",
            i & 2 ? "a header" : "no header", i & 4 ? "with" : "without");
        make((i & 1 ? drawn : 0) | (i & 2 ? 0 : LVS_NOCOLUMNHEADER), i & 4 ? LVS_EX_FULLROWSELECT : 0,
             1, 120, 20);
        pump();
        rects(0);
        bounds(1);
        for (j = 0; j < 13; j++) {
            ZeroMemory(&t, sizeof(t));
            t.pt.x = 20;
            t.pt.y = ys[j];
            SendMessageA(list, LVM_HITTEST, 0, (LPARAM)&t);
            put("  y %d: item %d, flags %04X\r\n", ys[j], t.iItem, t.flags);
        }
        put("  per page %ld\r\n", SendMessageA(list, LVM_GETCOUNTPERPAGE, 0, 0));
        SendMessageA(list, LVM_ENSUREVISIBLE, 19, 0);
        pump();
        put("  item 19 visible: top index %ld\r\n", SendMessageA(list, LVM_GETTOPINDEX, 0, 0));
        bounds(19);
        SendMessageA(list, LVM_ENSUREVISIBLE, 0, 0);
        end();
    }
    put("whole rows, LVS_LIST and LVS_ICON\r\n");
    for (i = 0; i < 2; i++) {
        make(0, LVS_EX_FULLROWSELECT, 1, 120, 2);
        SetWindowLongA(list, GWL_STYLE, (GetWindowLongA(list, GWL_STYLE) & ~LVS_TYPEMASK) |
                       (i ? LVS_ICON : LVS_LIST));
        pump();
        bounds(0);
        end();
    }
    for (i = 0; i < 2; i++) {
        PROCESS_INFORMATION p;
        STARTUPINFOA s;
        DWORD code = 0;
        char line[60];
        ZeroMemory(&s, sizeof(s));
        s.cb = sizeof(s);
        wsprintfA(line, "C:\\LVODMORE.EXE %d", i);
        if (!CreateProcessA(0, line, 0, 0, 0, 0, 0, 0, &s, &p))
            continue;
        if (WaitForSingleObject(p.hProcess, 20000) == WAIT_TIMEOUT)
            TerminateProcess(p.hProcess, 99);
        WaitForSingleObject(p.hProcess, 5000);
        GetExitCodeProcess(p.hProcess, &code);
        put("exit code %08lX\r\n", code);
    }
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
