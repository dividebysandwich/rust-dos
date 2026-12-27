/* What Windows sends a window whose procedure changes it while it is being
   created: its style, its menu, its place, its frame. README.md says how to
   run it. */
#include <windows.h>

#ifdef HANG
#define LOG "C:\\PRB\\HANG.TXT"
#else
#define LOG "C:\\PRB\\CREATING.TXT"
#endif

static char buf[4000];
static HINSTANCE inst;
static HMENU menu;
static HWND parent, nested;
static BOOL listening, acting;
static int stage, action, done_it;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static void flush(void) {
    put(buf);
    buf[0] = 0;
}

/* The window as the calls give it. */
static void info(HWND w, LPCSTR what) {
    HWND c;
    BOOL linked = FALSE;
    int n = 0;
    RECT r;
    HDC dc;
    int box;
    for (c = GetWindow(GetParent(w) && (GetWindowLong(w, GWL_STYLE) & WS_CHILD) ? GetParent(w) : GetDesktopWindow(), GW_CHILD); c && n++ < 500;
         c = GetWindow(c, GW_HWNDNEXT))
        if (c == w)
            linked = TRUE;
    dc = GetWindowDC(w);
    box = GetClipBox(dc, &r);
    ReleaseDC(w, dc);
    wsprintf(buf + lstrlen(buf), "  %s: style %08lX visible %d linked %d clip %d (%d by %d) update %d", what,
             GetWindowLong(w, GWL_STYLE), IsWindowVisible(w), linked, box, r.right - r.left, r.bottom - r.top,
             GetUpdateRect(w, NULL, FALSE));
    flush();
}

static void visible(HWND w) {
    LONG old = SetWindowLong(w, GWL_STYLE, GetWindowLong(w, GWL_STYLE) | WS_VISIBLE);
    wsprintf(buf + lstrlen(buf), " | was %08lX |", old);
}

static const char *actions[] = {
    "nothing", "visible", "SetMenu", "visible, SetMenu", "visible, SetWindowPos FRAMECHANGED",
    "visible, RedrawWindow", "visible, InvalidateRect, UpdateWindow", "visible, SetMenu, DrawMenuBar",
    "visible, SetWindowPos moved", "ShowWindow SHOWNA", "visible, SetWindowText",
    "visible, SetWindowPos SHOWWINDOW", "visible, SetScrollRange", "visible, ShowWindow SHOWNA",
    "SetWindowPos SHOWWINDOW", "hidden, SetWindowPos FRAMECHANGED", "visible, ShowWindow HIDE",
    "visible, RedrawWindow INVALIDATE", "visible, RedrawWindow INVALIDATE ERASE UPDATENOW",
    "visible, RedrawWindow FRAME INVALIDATE", "visible, a child made"};
#define ACTIONS 21

/* A window that is shown in WM_NCCREATE gets into its parent's list twice on
   Windows 98 SE, which never comes to that list's end again. */
static BOOL shows(int a) { return a == 9 || a == 11 || a == 13 || a == 14 || a == 16; }

static BOOL has_menu(int a) { return a == 2 || a == 3 || a == 7; }

static void act(HWND w) {
    UINT keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    int r = -1;
    done_it = 1;
    info(w, "before");
    lstrcat(buf, "  sent:");
    listening = TRUE;
    acting = TRUE;
    if (action != 0 && action != 2 && action != 9 && action != 14 && action != 15)
        visible(w);
    switch (action) {
    case 2:
    case 3: r = SetMenu(w, menu); break;
    case 4:
    case 15: r = SetWindowPos(w, 0, 0, 0, 0, 0, keep | SWP_FRAMECHANGED); break;
    case 5: r = RedrawWindow(w, NULL, NULL, RDW_FRAME | RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW); break;
    case 6: InvalidateRect(w, NULL, TRUE); UpdateWindow(w); break;
    case 7: SetMenu(w, menu); lstrcat(buf, " | bar |"); DrawMenuBar(w); break;
    case 8: r = SetWindowPos(w, 0, 30, 40, 210, 120, SWP_NOZORDER | SWP_NOACTIVATE); break;
    case 13:
    case 9: r = ShowWindow(w, SW_SHOWNA); break;
    case 10: SetWindowText(w, "new text"); break;
    case 14:
    case 11: r = SetWindowPos(w, 0, 0, 0, 0, 0, keep | SWP_SHOWWINDOW); break;
    case 12: SetScrollRange(w, SB_VERT, 0, 50, TRUE); break;
    case 17: r = RedrawWindow(w, NULL, NULL, RDW_INVALIDATE); break;
    case 18: r = RedrawWindow(w, NULL, NULL, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW); break;
    case 19: r = RedrawWindow(w, NULL, NULL, RDW_FRAME | RDW_INVALIDATE); break;
    case 20: nested = CreateWindow("Creating", "in it", WS_CHILD | WS_VISIBLE | WS_BORDER, 5, 5, 40, 30, w, 0, inst, NULL); break;
    case 16: r = ShowWindow(w, SW_HIDE); break;
    }
    acting = FALSE;
    listening = FALSE;
    wsprintf(buf + lstrlen(buf), " = %d", r);
    flush();
    info(w, "after");
    if (nested) info(nested, "its child after");
    lstrcat(buf, "  then:");
    listening = TRUE;
}

long FAR PASCAL _export proc(HWND w, UINT m, WPARAM wp, LPARAM lp) {
    LRESULT r;
    if (listening && lstrlen(buf) < 3800) {
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED)
            wsprintf(buf + lstrlen(buf), " %02X/%04X", m, ((WINDOWPOS FAR *)lp)->flags);
        else if (m == WM_NCPAINT || m == WM_SHOWWINDOW || m == WM_NCCALCSIZE || m == WM_NCACTIVATE)
            wsprintf(buf + lstrlen(buf), " %02X(%X)", m, m == WM_NCPAINT ? wp > 1 ? 2 : wp : wp);
        else
            wsprintf(buf + lstrlen(buf), " %02X", m);
    }
    if (!done_it && !acting && (stage == 0 && m == WM_NCCREATE || stage == 1 && m == WM_NCCALCSIZE || stage == 2 && m == WM_CREATE)) {
        listening = FALSE;
        if (m == WM_CREATE || m == WM_NCCREATE) {
            wsprintf(buf, "  CREATESTRUCT style %08lX", ((CREATESTRUCT FAR *)lp)->style);
            flush();
        }
        act(w);
    }
    if (m == WM_PAINT) {
        PAINTSTRUCT ps;
        BeginPaint(w, &ps);
        EndPaint(w, &ps);
        return 0;
    }
    r = DefWindowProc(w, m, wp, lp);
    return r;
}

static void pump(void) {
    MSG m;
    int i;
    for (i = 0; i < 30; i++)
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
}

static void one(LPCSTR kind, DWORD style) {
    static const char *stages[] = {"WM_NCCREATE", "WM_NCCALCSIZE", "WM_CREATE", "created"};
    BOOL child = (style & WS_CHILD) != 0;
    for (stage = 0; stage < 4; stage++)
        for (action = 0; action < ACTIONS; action++) {
            HWND w;
            if (child && has_menu(action) || stage == 0 && shows(action))
                continue;
            wsprintf(buf, "%s, in %s: %s", kind, (LPSTR)stages[stage], (LPSTR)actions[action]);
            flush();
            done_it = 0;
            listening = FALSE;
            w = CreateWindow("Creating", "text", style, 20, 20, 200, 100, child ? parent : 0, 0, inst, NULL);
            if (stage == 3 && w)
                act(w);
            lstrcat(buf, " | made |");
            pump();
            listening = FALSE;
            flush();
            if (w) {
                info(w, "at the end");
                if (nested) info(nested, "its child at the end");
                nested = 0;
                /* What makes a window drawable that is visible by its style. */
                if (stage == 0 && action == 1) {
                    SetWindowPos(w, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    info(w, "SetWindowPos without changes");
                    SetWindowPos(w, 0, 30, 30, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    info(w, "moved");
                    ShowWindow(w, SW_SHOWNA);
                    info(w, "ShowWindow SHOWNA");
                    ShowWindow(w, SW_HIDE);
                    ShowWindow(w, SW_SHOWNA);
                    info(w, "hidden and shown");
                    pump();
                }
                SetMenu(w, 0);
                DestroyWindow(w);
            } else
                put("  no window");
            pump();
        }
}

int PASCAL WinMain(HINSTANCE i, HINSTANCE prev, LPSTR cmd, int show) {
    WNDCLASS c;
    inst = i;
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = (WNDPROC)proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = i;
    c.hIcon = 0;
    c.hCursor = 0;
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    c.lpszMenuName = NULL;
    c.lpszClassName = "Creating";
    RegisterClass(&c);
    menu = CreateMenu();
    AppendMenu(menu, MF_STRING, 1, "&One");
    done_it = 1;
    parent = CreateWindow("Creating", "parent", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 250, 200, 300, 200, 0, 0, i, NULL);
    pump();
#ifdef HANG
    /* The call that Windows 98 SE doesn't get past the window's making with:
       the log ends there. */
    put("ShowWindow in WM_NCCREATE");
    done_it = 0;
    stage = 0;
    action = 9;
    parent = CreateWindow("Creating", "text", WS_OVERLAPPEDWINDOW, 20, 20, 200, 100, 0, 0, i, NULL);
    lstrcat(buf, " | made |");
    flush();
    pump();
    put("messages read");
    info(parent, "at the end");
    DestroyWindow(parent);
    put("done");
    return 0;
#endif
    one("overlapped visible", WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    one("overlapped hidden", WS_OVERLAPPEDWINDOW);
    one("popup visible", WS_POPUP | WS_BORDER | WS_VISIBLE);
    one("child visible", WS_CHILD | WS_BORDER | WS_VISIBLE);
    put("done");
    return 0;
}
