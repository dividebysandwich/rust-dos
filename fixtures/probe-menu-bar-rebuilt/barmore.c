/* BARMORE.EXE: more of what a program can do to its menu bar while a menu
   opens, with the handles that the messages name. Logs C:\BARMORE.LOG.
   Each case has a script that runs while the menu is open: R, L, D and E
   press Right, Left, Down and Esc, m, n, r and e move the pointer to 100,
   30, 200 and 380 pixels from the window's left edge, on the bar, and c
   clicks there. 200 is the third title of the long bar, right of the open
   system menu, and 380 is past every title. */
#include <windows.h>
#include <stdio.h>

enum {
    KEPT, SAME_HANDLE, LONGER, INSERTED, DELETED, REVERSED, OTHER_LETTER, GETS_BAR,
    OLD_KEPT, SHORTER, NOT_DRAWN, SYSTEM, OWN_DRAWN, NO_SYSTEM, DESTROYED, OWN_BAR, RESTING,
    OWN_KEPT, LONG_KEPT
};

static FILE *out;
static HWND wnd;
static HMENU bar, old, sys, spare[600];
static int when, what, done, at, own_width;
static const char *script, *step;

static HMENU make(int count, const char **names, int own)
{
    HMENU m = CreateMenu(), sub;
    int i, k;
    for (i = 0; i < count; ++i) {
        sub = CreatePopupMenu();
        for (k = 0; k < 3 + i; ++k)
            AppendMenu(sub, MF_STRING, 100 * i + k + 1, "An item");
        AppendMenu(m, MF_POPUP | (own ? MF_OWNERDRAW : 0), (UINT)sub, own ? (LPCSTR)i : names[i]);
    }
    return m;
}

static const char *plain[] = {"&First", "&Second", "&Third"};
static const char *wide[] = {"&First and longer", "&Second", "&Third"};
static const char *reversed[] = {"&Third", "&First and longer", "&Second"};
static const char *longer[] = {"&First and longer", "&Second and longer", "&Third"};
static const char *other[] = {"&Xylophone", "&Yes", "&Zebra"};

static void change(void)
{
    int i, n;
    if (done)
        return;
    done = 1;
    switch (what) {
    case SAME_HANDLE:
        DestroyMenu(old);
        for (n = 0; n < 600; ++n) {
            spare[n] = CreateMenu();
            if (spare[n] == old || !spare[n])
                break;
        }
        for (i = 0; i < n; ++i)
            DestroyMenu(spare[i]);
        if (n < 600 && spare[n]) {
            bar = spare[n];
            for (i = 0; i < 3; ++i) {
                HMENU sub = CreatePopupMenu();
                int k;
                for (k = 0; k < 5; ++k)
                    AppendMenu(sub, MF_STRING, 900 + k, "An item");
                AppendMenu(bar, MF_POPUP, (UINT)sub, wide[i]);
            }
        } else {
            bar = make(3, wide, 0);
        }
        SetMenu(wnd, bar);
        DrawMenuBar(wnd);
        fprintf(out, "  new bar, handle %s\n", bar == old ? "as before" : "another");
        return;
    case LONGER:
        ModifyMenu(bar, 0, MF_BYPOSITION | MF_POPUP, (UINT)GetSubMenu(bar, 0), wide[0]);
        return;
    case INSERTED:
        InsertMenu(bar, 0, MF_BYPOSITION | MF_POPUP, (UINT)CreatePopupMenu(), "&New");
        AppendMenu(GetSubMenu(bar, 0), MF_STRING, 800, "An item");
        return;
    case DELETED:
        DeleteMenu(bar, 0, MF_BYPOSITION);
        return;
    case SYSTEM:
        n = GetMenuItemCount(sys);
        GetSystemMenu(wnd, TRUE);
        fprintf(out, "  system menu put back, had %d items\n", n);
        return;
    case OWN_DRAWN:
        own_width = 90;
        ModifyMenu(bar, 0, MF_BYPOSITION | MF_POPUP | MF_OWNERDRAW, (UINT)GetSubMenu(bar, 0), (LPCSTR)9);
        DrawMenuBar(wnd);
        fprintf(out, "  first item changed, drawn\n");
        return;
    case NO_SYSTEM:
        SetMenu(wnd, 0);
        SetWindowLong(wnd, GWL_STYLE, GetWindowLong(wnd, GWL_STYLE) & ~WS_SYSMENU);
        return;
    case DESTROYED:
        DestroyMenu(old);
        return;
    case KEPT:
    case RESTING:
    case OWN_KEPT:
    case LONG_KEPT:
        return;
    }
    bar = what == REVERSED ? make(3, reversed, 0) : what == OTHER_LETTER ? make(3, other, 0)
        : what == SHORTER ? make(1, plain, 0) : make(3, wide, what == OWN_BAR);
    SetMenu(wnd, bar);
    if (what != NOT_DRAWN)
        DrawMenuBar(wnd);
    if (what != OLD_KEPT && old)
        DestroyMenu(old);
}

/* GetSystemMenu makes a copy of the system menu, also while it is open, so
   only the cases that change the menu call it, before the loop. `sys` is
   the copy they changed. */
static const char *name_of(HMENU m)
{
    return !m ? "none" : m == bar ? "the window's bar" : m == old ? "the old bar"
        : m == sys ? "the changed system menu" : "another";
}

static void state(const char *label)
{
    HWND p = FindWindow("#32768", 0);
    RECT r, w;
    int i;
    GetWindowRect(wnd, &w);
    fprintf(out, " %s:", label);
    if (p && IsWindowVisible(p)) {
        GetWindowRect(p, &r);
        fprintf(out, " menu at %ld,%ld of %ldx%ld", r.left - w.left, r.top - w.top, r.right - r.left,
                r.bottom - r.top);
    } else {
        fprintf(out, " no menu");
    }
    for (i = 0; IsMenu(bar) && i < GetMenuItemCount(bar); ++i) {
        RECT q;
        GetMenuItemRect(wnd, bar, i, &q);
        fprintf(out, " | %ld-%ld%s", q.left - w.left, q.right - w.left,
                GetMenuState(bar, i, MF_BYPOSITION) & MF_HILITE ? " selected" : "");
    }
    fprintf(out, "\n");
    fflush(out);
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    char label[2];
    switch (msg) {
    case WM_ENTERMENULOOP:
        fprintf(out, "  WM_ENTERMENULOOP\n");
        if (when == 3)
            change();
        break;
    case WM_INITMENU:
        fprintf(out, "  WM_INITMENU %s\n", name_of((HMENU)wp));
        if (when == 1)
            change();
        break;
    case WM_INITMENUPOPUP:
        fprintf(out, "  WM_INITMENUPOPUP place %d%s\n", LOWORD(lp), HIWORD(lp) ? " system" : "");
        if (when == 2)
            change();
        break;
    case WM_EXITMENULOOP:
        fprintf(out, "  WM_EXITMENULOOP\n");
        break;
    case WM_MEASUREITEM:
        fprintf(out, "  WM_MEASUREITEM %ld\n", (long)((MEASUREITEMSTRUCT *)lp)->itemData);
        ((MEASUREITEMSTRUCT *)lp)->itemWidth = own_width;
        ((MEASUREITEMSTRUCT *)lp)->itemHeight = 18;
        return TRUE;
    case WM_DRAWITEM:
        if (at >= -1 && GetCapture() == wnd)
            fprintf(out, "  WM_DRAWITEM %ld action %X state %X\n", (long)((DRAWITEMSTRUCT *)lp)->itemData,
                    ((DRAWITEMSTRUCT *)lp)->itemAction, ((DRAWITEMSTRUCT *)lp)->itemState);
        return TRUE;
    case WM_NEXTMENU:
        fprintf(out, "  WM_NEXTMENU %s\n", wp == VK_LEFT ? "left" : "right");
        break;
    case WM_MENUCHAR:
        fprintf(out, "  WM_MENUCHAR %c\n", LOWORD(wp));
        break;
    case WM_MENUSELECT:
        fprintf(out, "  select %d flags %X of %s\n", LOWORD(wp), HIWORD(wp), name_of((HMENU)lp));
        break;
    case WM_TIMER:
        label[0] = at < 0 ? '-' : script[at];
        label[1] = 0;
        state(label);
        if (at >= 0 && !script[at]) {
            KillTimer(h, 1);
            return 0;
        }
        ++at;
        switch (script[at]) {
        case 'R': PostMessage(h, WM_KEYDOWN, VK_RIGHT, 1); break;
        case 'L': PostMessage(h, WM_KEYDOWN, VK_LEFT, 1); break;
        case 'D': PostMessage(h, WM_KEYDOWN, VK_DOWN, 1); break;
        case 'E': PostMessage(h, WM_KEYDOWN, VK_ESCAPE, 1); break;
        case 'm': SetCursorPos(60 + 100, 60 + 32); break;
        case 'n': SetCursorPos(60 + 30, 60 + 32); break;
        case 'r': SetCursorPos(60 + 200, 60 + 32); break;
        case 'e': SetCursorPos(60 + 380, 60 + 32); break;
        case 'c':
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
            break;
        case 0: KillTimer(h, 1); break;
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
    /* when: 1 WM_INITMENU, 2 WM_INITMENUPOPUP, 3 WM_ENTERMENULOOP. how: 0 a
       click, 1 F10, else the letter. */
    static const struct {
        int what, when, how;
        const char *script, *name;
    } cases[] = {
        {KEPT, 0, 0, "LLRDEE", "kept"},
        {KEPT, 0, 0, "mnEE", "kept, pointer moved"},
        {KEPT, 0, ' ', "RLEE", "kept, system menu"},
        {SAME_HANDLE, 1, 0, "REE", "WM_INITMENU, new bar with the old handle"},
        {SAME_HANDLE, 1, 's', "REE", "WM_INITMENU, new bar with the old handle"},
        {SAME_HANDLE, 1, 1, "DREE", "WM_INITMENU, new bar with the old handle"},
        {SAME_HANDLE, 2, 0, "REE", "WM_INITMENUPOPUP, new bar with the old handle"},
        {SAME_HANDLE, 2, 's', "REE", "WM_INITMENUPOPUP, new bar with the old handle"},
        {LONGER, 3, 0, "REE", "WM_ENTERMENULOOP, first title longer"},
        {LONGER, 1, 0, "REE", "WM_INITMENU, first title longer"},
        {LONGER, 2, 0, "REE", "WM_INITMENUPOPUP, first title longer"},
        {INSERTED, 3, 0, "REE", "WM_ENTERMENULOOP, title put in front"},
        {INSERTED, 1, 0, "REE", "WM_INITMENU, title put in front"},
        {INSERTED, 1, 's', "REE", "WM_INITMENU, title put in front"},
        {DELETED, 3, 0, "REE", "WM_ENTERMENULOOP, first title deleted"},
        {DELETED, 1, 0, "REE", "WM_INITMENU, first title deleted"},
        {DELETED, 1, 's', "REE", "WM_INITMENU, first title deleted"},
        {REVERSED, 3, 0, "REE", "WM_ENTERMENULOOP, other order"},
        {REVERSED, 3, 's', "REE", "WM_ENTERMENULOOP, other order"},
        {OTHER_LETTER, 3, 'y', "REE", "WM_ENTERMENULOOP, letter only the new bar has"},
        {OTHER_LETTER, 3, 's', "REE", "WM_ENTERMENULOOP, letter only the old bar had"},
        {GETS_BAR, 3, 's', "REE", "WM_ENTERMENULOOP, window without a bar gets one"},
        {GETS_BAR, 3, 1, "DREE", "WM_ENTERMENULOOP, window without a bar gets one"},
        {OLD_KEPT, 1, 0, "mnmEE", "WM_INITMENU, old bar kept, pointer moved"},
        {OLD_KEPT, 2, 0, "mnmEE", "WM_INITMENUPOPUP, old bar kept, pointer moved"},
        {SHORTER, 3, 0, "REE", "WM_ENTERMENULOOP, no title at the click"},
        {NOT_DRAWN, 3, 0, "REE", "WM_ENTERMENULOOP, not drawn, wider"},
        {NOT_DRAWN, 3, 's', "REE", "WM_ENTERMENULOOP, not drawn, wider"},
        {OWN_BAR, 3, 0, "REE", "WM_ENTERMENULOOP, new bar drawn by the window"},
        {SYSTEM, 3, ' ', "DEE", "WM_ENTERMENULOOP, changed system menu put back"},
        {SYSTEM, 1, ' ', "DEE", "WM_INITMENU, changed system menu put back"},
        {SYSTEM, 1, 2, "DEE", "WM_INITMENU, changed system menu put back, by a click"},
        {SYSTEM, 2, ' ', "DEE", "WM_INITMENUPOPUP, changed system menu put back"},
        {OWN_DRAWN, 1, 0, "REE", "WM_INITMENU, own item changed and drawn"},
        {DESTROYED, 1, 0, "REE", "WM_INITMENU, bar destroyed"},
        {DESTROYED, 1, 's', "REE", "WM_INITMENU, bar destroyed"},
        {DESTROYED, 2, 0, "REE", "WM_INITMENUPOPUP, bar destroyed"},
        {NO_SYSTEM, 3, 1, "DEE", "WM_ENTERMENULOOP, bar and WS_SYSMENU taken away"},
        {KEPT, 0, 0, "RREE", "kept"},
        {KEPT, 0, 0, "LLREE", "kept"},
        {KEPT, 0, 0, "RRREE", "kept"},
        {KEPT, 0, 0, "LRDEE", "kept"},
        {KEPT, 0, ' ', "LEE", "kept, system menu"},
        {KEPT, 0, ' ', "RDEE", "kept, system menu"},
        {KEPT, 0, 1, "LLRE", "kept"},
        {KEPT, 0, 0, "LLmEE", "kept, pointer moved from the system menu"},
        {KEPT, 0, 0, "LLmcEE", "kept, click from the system menu"},
        {RESTING, 0, 's', "DEE", "kept, pointer rests where the menu opens"},
        {OWN_KEPT, 0, 0, "LLREE", "kept, bar drawn by the window"},
        {LONG_KEPT, 0, 0, "LrEE", "long bar, open system menu, to a title"},
        {LONG_KEPT, 0, 0, "LrcEE", "long bar, open system menu, click on a title"},
        {LONG_KEPT, 0, 0, "LeEE", "long bar, open system menu, past the titles"},
        {LONG_KEPT, 0, 0, "LecEE", "long bar, open system menu, click past the titles"},
        {LONG_KEPT, 0, 0, "LDrEE", "long bar, item of the system menu, to a title"},
        {LONG_KEPT, 0, 0, "LDeEE", "long bar, item of the system menu, past the titles"},
        {LONG_KEPT, 0, ' ', "rEE", "long bar, open system menu, to a title"},
        {LONG_KEPT, 0, ' ', "rcEE", "long bar, open system menu, click on a title"},
        {LONG_KEPT, 0, 1, "LrEE", "long bar, system menu selected, to a title"},
        {LONG_KEPT, 0, 1, "LrcEE", "long bar, system menu selected, click on a title"},
        {LONG_KEPT, 0, 1, "LeEE", "long bar, system menu selected, past the titles"},
        {LONG_KEPT, 0, 1, "LecEE", "long bar, system menu selected, click past the titles"},
        {LONG_KEPT, 0, 1, "rEE", "long bar, title selected, to a title"},
        {LONG_KEPT, 0, 1, "rcEE", "long bar, title selected, click on a title"},
        {LONG_KEPT, 0, 1, "eEE", "long bar, title selected, past the titles"},
        {LONG_KEPT, 0, 1, "ecEE", "long bar, title selected, click past the titles"},
        {LONG_KEPT, 0, 0, "eEE", "long bar, open menu, past the titles"},
        {LONG_KEPT, 0, 0, "ecEE", "long bar, open menu, click past the titles"},
    };
    WNDCLASS wc;
    int n;
    out = fopen("C:\\BARMORE.LOG", "w");
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(0, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "BarMore";
    RegisterClass(&wc);
    for (n = 0; n < sizeof cases / sizeof *cases; ++n) {
        int how = cases[n].how;
        when = 0;
        own_width = 60;
        what = cases[n].what;
        step = cases[n].name;
        SetCursorPos(600, 440);
        /* A window of its own, so that no case leaves anything behind. */
        bar = what == GETS_BAR ? 0 : make(3, what == LONG_KEPT ? longer : plain, what == OWN_KEPT);
        if (what == OWN_DRAWN)
            ModifyMenu(bar, 0, MF_BYPOSITION | MF_POPUP | MF_OWNERDRAW, (UINT)GetSubMenu(bar, 0), 0);
        old = bar;
        fprintf(out, "%s, by %s\n", step, !how ? "a click" : how == 1 ? "F10" : how == 2 ? "its button"
                : how == ' ' ? "Alt+Space" : how == 's' ? "Alt+S" : "Alt+Y");
        wnd = CreateWindowEx(WS_EX_TOPMOST, "BarMore", "Bar menu", WS_OVERLAPPEDWINDOW, 60, 60, 420, 260,
                             0, bar, inst, 0);
        sys = what == SYSTEM ? GetSystemMenu(wnd, FALSE) : 0;
        if (sys)
            AppendMenu(sys, MF_STRING, 700, "One more");
        ShowWindow(wnd, SW_SHOW);
        SetForegroundWindow(wnd);
        pump(n ? 500 : 3000);
        when = cases[n].when;
        script = cases[n].script;
        done = 0;
        at = -1;
        SetTimer(wnd, 1, 250, 0);
        if (how == 0 || how == 2) {
            if (how)
                SetCursorPos(60 + 12, 60 + 12);
            else
                SetCursorPos(60 + 58 + (what == OWN_DRAWN ? 40 : 0), 60 + 32);
            pump(100);
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        } else {
            if (what == RESTING) {
                SetCursorPos(60 + 60, 60 + 80);
                pump(100);
            }
            PostMessage(wnd, WM_SYSCOMMAND, SC_KEYMENU, how == 1 ? 0 : how);
        }
        pump(2300);
        when = 0;
        KillTimer(wnd, 1);
        if (what == DESTROYED)
            SetMenu(wnd, 0);
        DestroyWindow(wnd);
        pump(100);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
