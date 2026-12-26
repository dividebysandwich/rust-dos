/* BARMENU.EXE: where a menu opens whose bar the program builds anew while
   the menu opens, and which item is selected then. Logs C:\BARMENU.LOG.
   Each case is run by a click on the bar's second title, then by its
   letter. The last cases change other things while the menu opens. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND wnd;
static HMENU bar, kept, subs[3];
/* when: 1 WM_INITMENU, 2 WM_INITMENUPOPUP, 3 WM_ENTERMENULOOP. With 16 the
   old bar is destroyed before the new one is made, and with 32 it stays.
   Instead of a new bar, 64 puts the system menu back, 128 changes the
   first item, which the window draws, and 256 takes the bar away. */
static int when, redraw, wider, idle, built;
static const char *step;

/* A bar of three menus. With `wider` the first title is longer than it was. */
static HMENU make(int wide)
{
    HMENU m;
    static const char *names[] = {"&First", "&Second", "&Third"};
    int i, k;
    m = CreateMenu();
    for (i = 0; i < 3; ++i) {
        subs[i] = CreatePopupMenu();
        for (k = 0; k < 3 + i; ++k)
            AppendMenu(subs[i], MF_STRING, 100 * i + k + 1, "An item");
        AppendMenu(m, MF_POPUP, (UINT)subs[i], !i && wide ? "&First and longer" : names[i]);
    }
    return m;
}

static void rebuild(void)
{
    HMENU old = bar;
    if (built)
        return;
    built = 1;
    if (when & 64) {
        GetSystemMenu(wnd, TRUE);
        fprintf(out, "  system menu put back\n");
        return;
    }
    if (when & 128) {
        ModifyMenu(bar, 0, MF_BYPOSITION | MF_POPUP | MF_OWNERDRAW, (UINT)subs[0], (LPCSTR)1);
        fprintf(out, "  first item changed\n");
        return;
    }
    if (when & 256) {
        SetMenu(wnd, 0);
        fprintf(out, "  bar taken away\n");
        return;
    }
    if (when & 16)
        DestroyMenu(old);
    bar = make(wider);
    SetMenu(wnd, bar);
    if (redraw)
        DrawMenuBar(wnd);
    if (!(when & (16 | 32)))
        DestroyMenu(old);
    fprintf(out, "  new bar, handle %s\n", bar == old ? "as before" : "another");
    if (when & 32)
        kept = old;
}

static void state(const char *what)
{
    HWND p = FindWindow("#32768", 0);
    RECT r, w;
    int i;
    GetWindowRect(wnd, &w);
    fprintf(out, "%s, %s:", step, what);
    if (p && IsWindowVisible(p)) {
        GetWindowRect(p, &r);
        fprintf(out, " menu at %ld,%ld of %ldx%ld", r.left - w.left, r.top - w.top, r.right - r.left,
                r.bottom - r.top);
    } else {
        fprintf(out, " no menu");
    }
    for (i = 0; i < 3; ++i) {
        RECT q;
        BOOL ok = GetMenuItemRect(wnd, bar, i, &q);
        fprintf(out, " | %d: %ld-%ld%s", ok, q.left - w.left, q.right - w.left,
                GetMenuState(bar, i, MF_BYPOSITION) & MF_HILITE ? " selected" : "");
    }
    fprintf(out, "\n");
    fflush(out);
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    switch (msg) {
    case WM_INITMENU:
        if ((when & 15) == 1)
            rebuild();
        break;
    case WM_INITMENUPOPUP:
        if ((when & 15) == 2)
            rebuild();
        break;
    case WM_ENTERMENULOOP:
        if ((when & 15) == 3)
            rebuild();
        break;
    case WM_MEASUREITEM:
        fprintf(out, "  WM_MEASUREITEM\n");
        ((MEASUREITEMSTRUCT *)lp)->itemWidth = 60;
        ((MEASUREITEMSTRUCT *)lp)->itemHeight = 18;
        return TRUE;
    case WM_DRAWITEM:
        return TRUE;
    case WM_EXITMENULOOP:
        fprintf(out, "  WM_EXITMENULOOP\n");
        break;
    case WM_MENUSELECT:
        fprintf(out, "  select %d flags %X %s\n", LOWORD(wp), HIWORD(wp),
                (HMENU)lp == bar ? "bar" : kept && (HMENU)lp == kept ? "old bar" : lp ? "popup" : "none");
        break;
    case WM_TIMER:
        /* 0 the menu is open, 1 after Right, then out. */
        if (idle == 0)
            state("open");
        else if (idle == 1)
            state("after Right");
        else if (idle == 2)
            state("after Down");
        ++idle;
        if (idle == 1)
            PostMessage(h, WM_KEYDOWN, VK_RIGHT, 1);
        else if (idle == 2)
            PostMessage(h, WM_KEYDOWN, VK_DOWN, 1);
        else {
            KillTimer(h, 1);
            PostMessage(h, WM_KEYDOWN, VK_ESCAPE, 1);
            PostMessage(h, WM_KEYDOWN, VK_ESCAPE, 1);
            PostMessage(h, WM_KEYDOWN, VK_ESCAPE, 1);
        }
        return 0;
    }
    return DefWindowProc(h, msg, wp, lp);
}

static void pump(DWORD ms)
{
    MSG m;
    DWORD end = GetTickCount() + ms;
    while (GetTickCount() < end) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
        Sleep(10);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const struct {
        int when, redraw, wider;
        const char *name;
    } cases[] = {
        {0, 0, 0, "bar kept"},
        {1, 1, 0, "WM_INITMENU, drawn"},
        {1, 0, 0, "WM_INITMENU, not drawn"},
        {1, 1, 1, "WM_INITMENU, drawn, wider"},
        {2, 1, 0, "WM_INITMENUPOPUP, drawn"},
        {2, 0, 0, "WM_INITMENUPOPUP, not drawn"},
        {2, 1, 1, "WM_INITMENUPOPUP, drawn, wider"},
        {2, 0, 1, "WM_INITMENUPOPUP, not drawn, wider"},
        {3, 1, 1, "WM_ENTERMENULOOP, drawn, wider"},
        {16 + 1, 1, 1, "WM_INITMENU, destroyed first"},
        {16 + 2, 1, 1, "WM_INITMENUPOPUP, destroyed first"},
        {16 + 3, 1, 1, "WM_ENTERMENULOOP, destroyed first"},
        {32 + 1, 1, 1, "WM_INITMENU, old bar kept"},
        {32 + 2, 1, 1, "WM_INITMENUPOPUP, old bar kept"},
        {32 + 3, 1, 1, "WM_ENTERMENULOOP, old bar kept"},
        {128 + 1, 0, 0, "WM_INITMENU, own item changed"},
        {128 + 3, 0, 0, "WM_ENTERMENULOOP, own item changed"},
        {256 + 1, 0, 0, "WM_INITMENU, bar taken away"},
        {256 + 3, 0, 0, "WM_ENTERMENULOOP, bar taken away"},
        {64, 0, 0, "system menu kept"},
        {64 + 1, 0, 0, "WM_INITMENU, system menu put back"},
        {64 + 3, 0, 0, "WM_ENTERMENULOOP, system menu put back"},
    };
    WNDCLASS wc;
    int i, n;
    out = fopen("C:\\BARMENU.LOG", "w");
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(0, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "BarMenu";
    RegisterClass(&wc);
    SetCursorPos(600, 440);
    wnd = CreateWindowEx(WS_EX_TOPMOST, "BarMenu", "Bar menu", WS_OVERLAPPEDWINDOW, 60, 60, 420, 260, 0, 0, inst, 0);
    bar = make(0);
    SetMenu(wnd, bar);
    ShowWindow(wnd, SW_SHOW);
    SetForegroundWindow(wnd);
    pump(3000);
    for (n = 0; n < 3 * sizeof cases / sizeof *cases; ++n) {
        static const char *hows[] = {"", "Alt+S, ", "F10, "};
        HMENU old = bar;
        int how = n / (sizeof cases / sizeof *cases);
        i = n % (sizeof cases / sizeof *cases);
        when = 0;
        bar = make(0);
        SetMenu(wnd, bar);
        DestroyMenu(old);
        if (kept)
            DestroyMenu(kept);
        kept = 0;
        if (cases[i].when & 128) {
            ModifyMenu(bar, 0, MF_BYPOSITION | MF_POPUP | MF_OWNERDRAW, (UINT)subs[0], 0);
            DrawMenuBar(wnd);
        }
        pump(200);
        step = cases[i].name;
        fprintf(out, "%s%s\n", hows[how], step);
        when = cases[i].when;
        redraw = cases[i].redraw;
        wider = cases[i].wider;
        built = idle = 0;
        SetTimer(wnd, 1, 250, 0);
        if (how == 0) {
            if (when & 64)
                SetCursorPos(60 + 12, 60 + 12);
            else
                SetCursorPos(60 + 58 + (when & 128 ? 40 : 0), 60 + 32);
            pump(100);
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        } else {
            PostMessage(wnd, WM_SYSCOMMAND, SC_KEYMENU, how == 2 ? 0 : when & 64 ? ' ' : 's');
        }
        pump(1300);
        SetCursorPos(600, 440);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
