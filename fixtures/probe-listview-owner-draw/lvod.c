/* LVOD.EXE: the DC an owner-drawn list view (LVS_OWNERDRAWFIXED) gives its
   parent in WM_DRAWITEM: background mode and colour, text colour, font,
   brush, pen and clip box, and the pixel in the middle of the item, for
   lists with other background and text colours, with the second item
   selected and with the list having the focus or not. FireTeam draws its
   messages there with TextOut and sets only the text's colour and font.
   Writes C:\LVOD.TXT. */
#include <windows.h>
#include <commctrl.h>

static HANDLE log;
static HWND list;
static HFONT font;
static int draws, leave;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_DRAWITEM && draws++ < 8) {
        DRAWITEMSTRUCT *d = (DRAWITEMSTRUCT *)l;
        RECT c;
        HFONT f = GetCurrentObject(d->hDC, OBJ_FONT);
        GetClipBox(d->hDC, &c);
        put("  item %d action %d state %04X rect %d,%d-%d,%d\r\n", d->itemID, d->itemAction,
            d->itemState, d->rcItem.left, d->rcItem.top, d->rcItem.right, d->rcItem.bottom);
        put("    mode %d, back %06lX, text %06lX, align %d, rop %d, pixel %06lX, clip "
            "%d,%d-%d,%d\r\n",
            GetBkMode(d->hDC), GetBkColor(d->hDC), GetTextColor(d->hDC), GetTextAlign(d->hDC),
            GetROP2(d->hDC),
            GetPixel(d->hDC, (d->rcItem.left + d->rcItem.right) / 2,
                     (d->rcItem.top + d->rcItem.bottom) / 2),
            c.left, c.top, c.right, c.bottom);
        put("    font %s, brush %s, pen %s\r\n",
            f == font ? "the list's" : f == GetStockObject(SYSTEM_FONT) ? "system" : "another",
            GetCurrentObject(d->hDC, OBJ_BRUSH) == GetStockObject(WHITE_BRUSH) ? "white" : "another",
            GetCurrentObject(d->hDC, OBJ_PEN) == GetStockObject(BLACK_PEN) ? "black" : "another");
        if (leave) {
            SetTextColor(d->hDC, 0x123456);
            SetBkColor(d->hDC, 0x654321);
            SetBkMode(d->hDC, OPAQUE);
            SetTextAlign(d->hDC, TA_RIGHT);
        }
        return TRUE;
    }
    if (m == WM_MEASUREITEM) {
        MEASUREITEMSTRUCT *d = (MEASUREITEMSTRUCT *)l;
        put("  measure type %d id %d item %d, %dx%d, data %ld\r\n", d->CtlType, d->CtlID, d->itemID,
            d->itemWidth, d->itemHeight, d->itemData);
        return FALSE;
    }
    if (m == WM_CTLCOLORLISTBOX || m == WM_CTLCOLOREDIT || m == WM_CTLCOLORSTATIC)
        put("  message %04X\r\n", m);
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

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    /* Colours, 1 for not set. */
    static const struct {
        DWORD back, textback, text, ex;
        int select, focus, columns;
        const char *name;
        int header, leave, deffont;
    } cases[] = {
        {1, 1, 1, 0, 0, 0, 1, "nothing set"},
        {0, 1, 1, 0, 0, 0, 1, "black background"},
        {0, 0x0000FF, 0x00FF00, 0, 0, 0, 1, "black, red behind green text"},
        {0, CLR_NONE, 0x00FF00, 0, 0, 0, 1, "black, no colour behind the text"},
        {CLR_NONE, 1, 1, 0, 0, 0, 1, "no background"},
        {CLR_NONE, CLR_NONE, 1, 0, 0, 0, 1, "no background, none behind the text"},
        {0x800000, 1, 1, 0, 1, 0, 1, "blue background, item 1 selected"},
        {0x800000, 1, 1, 0, 1, 1, 1, "blue background, item 1 selected, focus"},
        {0x800000, 0x0000FF, 0x00FF00, LVS_EX_FULLROWSELECT, 1, 1, 2, "blue, red, green, whole rows, two columns"},
        {1, 0x0000FF, 0x00FF00, 0, 1, 1, 1, "red behind green text only"},
        {0, 1, 1, 0, 0, 0, 1, "black, the parent leaves its own colours in the DC", 0, 1},
        {0, 1, 1, 0, 0, 0, 1, "black, a header", 1},
        {0, 1, 1, LVS_EX_FULLROWSELECT, 0, 0, 1, "black, a header, whole rows", 1},
        {0, 1, 1, 0, 0, 0, 1, "black, the default font", 0, 0, 1},
    };
    WNDCLASSA wc;
    HWND win;
    int n, i;
    log = CreateFileA("C:\\LVOD.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    InitCommonControls();
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)GetStockObject(GRAY_BRUSH);
    wc.lpszClassName = "lvod";
    RegisterClassA(&wc);
    font = CreateFontA(-12, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
    put("window %06lX, window text %06lX, highlight %06lX, its text %06lX\r\n",
        GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_WINDOWTEXT), GetSysColor(COLOR_HIGHLIGHT),
        GetSysColor(COLOR_HIGHLIGHTTEXT));
    for (n = 0; n < sizeof(cases) / sizeof(cases[0]); n++) {
        LV_ITEM t;
        LV_COLUMN c;
        put("%s\r\n", cases[n].name);
        draws = 100;
        leave = cases[n].leave;
        win = CreateWindowExA(0, "lvod", "lvod", WS_POPUP | WS_VISIBLE, 40, 40, 300, 160, 0, 0, inst,
                              0);
        list = CreateWindowExA(0, WC_LISTVIEW, "", WS_CHILD | WS_VISIBLE | LVS_REPORT |
                               (cases[n].header ? 0 : LVS_NOCOLUMNHEADER) | LVS_OWNERDRAWFIXED | LVS_SINGLESEL |
                               LVS_SHOWSELALWAYS, 10, 10, 280, 100, win, (HMENU)5, inst, 0);
        if (!cases[n].deffont)
            SendMessageA(list, WM_SETFONT, (WPARAM)font, 0);
        if (cases[n].ex)
            SendMessageA(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, cases[n].ex);
        for (i = 0; i < cases[n].columns; i++) {
            ZeroMemory(&c, sizeof(c));
            c.mask = LVCF_WIDTH | LVCF_SUBITEM;
            c.cx = 120;
            c.iSubItem = i;
            SendMessageA(list, LVM_INSERTCOLUMN, i, (LPARAM)&c);
        }
        for (i = 0; i < 2; i++) {
            ZeroMemory(&t, sizeof(t));
            t.mask = LVIF_TEXT;
            t.iItem = i;
            t.pszText = "An item";
            SendMessageA(list, LVM_INSERTITEM, 0, (LPARAM)&t);
        }
        if (cases[n].back != 1)
            SendMessageA(list, LVM_SETBKCOLOR, 0, cases[n].back);
        if (cases[n].textback != 1)
            SendMessageA(list, LVM_SETTEXTBKCOLOR, 0, cases[n].textback);
        if (cases[n].text != 1)
            SendMessageA(list, LVM_SETTEXTCOLOR, 0, cases[n].text);
        if (cases[n].select) {
            ZeroMemory(&t, sizeof(t));
            t.stateMask = t.state = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageA(list, LVM_SETITEMSTATE, 1, (LPARAM)&t);
        }
        SetForegroundWindow(win);
        SetFocus(cases[n].focus ? list : win);
        pump();
        {
            RECT q;
            q.left = LVIR_BOUNDS;
            SendMessageA(list, LVM_GETITEMRECT, 0, (LPARAM)&q);
            put("  LVM_GETITEMRECT %d,%d-%d,%d\r\n", q.left, q.top, q.right, q.bottom);
        }
        draws = 0;
        InvalidateRect(list, 0, TRUE);
        pump();
        DestroyWindow(win);
    }
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
