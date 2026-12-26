/* What WM_SETREDRAW, handled by DefWindowProc, does to the update
 * regions of a window and its children, as Visual Basic 3 uses it: it
 * sends WM_SETREDRAW FALSE and then TRUE to its MDI client around the
 * showing of a form, and doesn't invalidate anything afterwards.
 * Writes SRDRAW.TXT in its own folder. It looks for no particular
 * result.
 *
 * Each case starts with a parent and its children painted, makes some
 * of them need painting, sends the parent WM_SETREDRAW FALSE, then
 * TRUE, and logs after each the update rectangles (GetUpdateRect) of
 * the parent and the children and whether the parent has WS_VISIBLE.
 * Then it takes the messages there are and logs each WM_PAINT with
 * BeginPaint's rcPaint.
 *  A: a child invalidated whole (InvalidateRect(child, NULL, TRUE)).
 *  B: the parent invalidated whole; it has WS_CLIPCHILDREN.
 *  C: a hidden child shown with ShowWindow(SW_SHOW).
 *  D: as C, under an MDICLIENT window instead of a plain parent.
 *  E: as Mordor's Party Information panel: an MDI child with a child,
 *     hidden with SetWindowPos(SWP_HIDEWINDOW), shown again with
 *     WM_MDIRESTORE, and then WM_SETREDRAW FALSE to the MDI client,
 *     RedrawWindow(client, RDW_ERASENOW | RDW_NOCHILDREN) and
 *     WM_SETREDRAW TRUE, as Visual Basic 3 does as it shows the next
 *     form.
 * WM_NCPAINT, WM_ERASEBKGND and WM_WINDOWPOSCHANGED are logged as they
 * come.
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static char log_name[260];
static char buf[16000];
static int used;
static HINSTANCE inst;
static HWND frame, parent, kid1, kid2;

static void add(const char *text)
{
    int n = strlen(text);
    if (used + n < (int)sizeof(buf) - 1) {
        memcpy(buf + used, text, n);
        used += n;
        buf[used] = 0;
    }
}

static void flush(void)
{
    FILE *f = fopen(log_name, "w");
    if (f) {
        fputs(buf, f);
        fclose(f);
    }
}

/* Set in case E: the window procedure's MDI child is the child of
   parent, the MDI client, even within WM_MDICREATE, before kid1 holds
   its handle. */
static int mdi_child;

static const char *name_of(HWND h)
{
    if (h == frame) return "frame";
    if (h == parent) return "parent";
    if (h == kid1 || (mdi_child && GetParent(h) == parent)) return "kid1";
    if (h == kid2) return "kid2";
    return "other";
}

/* Logs the painting messages a window gets, and WM_WINDOWPOSCHANGED,
   to place them within SetWindowPos. */
static void note(HWND h, UINT msg)
{
    char line[80];
    const char *what = NULL;
    if (msg == WM_NCPAINT) what = "WM_NCPAINT";
    if (msg == WM_ERASEBKGND) what = "WM_ERASEBKGND";
    if (msg == WM_WINDOWPOSCHANGED) what = "WM_WINDOWPOSCHANGED";
    if (what) {
        sprintf(line, "  %s %s\n", what, name_of(h));
        add(line);
    }
}

LRESULT CALLBACK __export kid_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    note(h, msg);
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        char line[120];
        BeginPaint(h, &ps);
        sprintf(line, "  WM_PAINT %s %d,%d-%d,%d\n", name_of(h), ps.rcPaint.left,
                ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom);
        add(line);
        EndPaint(h, &ps);
        return 0;
    }
    if (mdi_child && GetParent(h) == parent) {
        return DefMDIChildProc(h, msg, wp, lp);
    }
    return DefWindowProc(h, msg, wp, lp);
}

static WNDPROC mdi_proc;

/* The MDI client's own procedure, with its WM_PAINT logged. */
LRESULT CALLBACK __export client_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    note(h, msg);
    if (msg == WM_PAINT) {
        RECT r;
        char line[120];
        GetUpdateRect(h, &r, FALSE);
        sprintf(line, "  WM_PAINT %s %d,%d-%d,%d\n", name_of(h), r.left, r.top,
                r.right, r.bottom);
        add(line);
    }
    return CallWindowProc((FARPROC)mdi_proc, h, msg, wp, lp);
}

static void state(const char *when)
{
    HWND list[3];
    char line[200];
    int i;
    sprintf(line, " %s: parent WS_VISIBLE %d\n", when,
            (GetWindowLong(parent, GWL_STYLE) & WS_VISIBLE) != 0);
    add(line);
    list[0] = parent;
    list[1] = kid1;
    list[2] = kid2;
    for (i = 0; i < 3; i++) {
        RECT r;
        BOOL some = GetUpdateRect(list[i], &r, FALSE);
        if (some) {
            sprintf(line, "  %s update %d,%d-%d,%d\n", name_of(list[i]), r.left,
                    r.top, r.right, r.bottom);
        } else {
            sprintf(line, "  %s update none\n", name_of(list[i]));
        }
        add(line);
    }
}

static void pump(void)
{
    MSG m;
    DWORD end = GetTickCount() + 500;
    while (GetTickCount() < end) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
    }
}

static void make(int mdi, int kid2_visible)
{
    DWORD kid = WS_CHILD | WS_BORDER;
    if (mdi) {
        CLIENTCREATESTRUCT ccs;
        ccs.hWindowMenu = 0;
        ccs.idFirstChild = 100;
        parent = CreateWindow("MDICLIENT", NULL, WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
                              0, 0, 400, 300, frame, 0, inst, (LPSTR)&ccs);
        mdi_proc = (WNDPROC)SetWindowLong(parent, GWL_WNDPROC, (LONG)client_proc);
    } else {
        parent = CreateWindow("SrdKid", NULL, WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
                              0, 0, 400, 300, frame, 0, inst, NULL);
    }
    kid1 = CreateWindow("SrdKid", NULL, kid | WS_VISIBLE, 10, 10, 100, 50, parent,
                        (HMENU)1, inst, NULL);
    kid2 = CreateWindow("SrdKid", NULL, kid | (kid2_visible ? WS_VISIBLE : 0), 10, 100,
                        120, 60, parent, (HMENU)2, inst, NULL);
    UpdateWindow(frame);
    pump();
}

static void redraw_cycle(void)
{
    SendMessage(parent, WM_SETREDRAW, FALSE, 0);
    state("after WM_SETREDRAW FALSE");
    SendMessage(parent, WM_SETREDRAW, TRUE, 0);
    state("after WM_SETREDRAW TRUE");
    add(" messages:\n");
    pump();
    state("after the messages");
}

int PASCAL WinMain(HINSTANCE hi, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    char *slash;
    (void)prev;
    (void)cmd;
    inst = hi;
    GetModuleFileName(hi, log_name, sizeof(log_name));
    slash = strrchr(log_name, '\\');
    strcpy(slash ? slash + 1 : log_name, "SRDRAW.TXT");

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = kid_proc;
    wc.hInstance = hi;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.hCursor = LoadCursor(0, IDC_ARROW);
    wc.lpszClassName = "SrdKid";
    RegisterClass(&wc);

    frame = CreateWindow("SrdKid", "srdraw", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, 0, 0,
                         450, 360, 0, 0, hi, NULL);
    ShowWindow(frame, show);

    add("A: child invalidated whole\n");
    make(0, 1);
    state("before");
    InvalidateRect(kid1, NULL, TRUE);
    redraw_cycle();
    DestroyWindow(parent);

    add("B: parent invalidated whole\n");
    make(0, 1);
    InvalidateRect(parent, NULL, TRUE);
    redraw_cycle();
    DestroyWindow(parent);

    add("C: hidden child shown\n");
    make(0, 0);
    ShowWindow(kid2, SW_SHOW);
    redraw_cycle();
    DestroyWindow(parent);

    add("D: hidden child of an MDICLIENT shown\n");
    make(1, 0);
    ShowWindow(kid2, SW_SHOW);
    redraw_cycle();
    DestroyWindow(parent);


    add("E: hidden MDI child shown with WM_MDIRESTORE, as Mordor's panel\n");
    make(1, 0);
    DestroyWindow(kid1);
    DestroyWindow(kid2);
    {
        MDICREATESTRUCT mcs;
        memset(&mcs, 0, sizeof(mcs));
        mcs.szClass = "SrdKid";
        mcs.szTitle = "kid1";
        mcs.hOwner = inst;
        mcs.x = 10;
        mcs.y = 10;
        mcs.cx = 200;
        mcs.cy = 150;
        mcs.style = WS_CLIPCHILDREN;
        mdi_child = 1;
        kid1 = 0;
        kid1 = (HWND)SendMessage(parent, WM_MDICREATE, 0, (LONG)(LPSTR)&mcs);
    }
    kid2 = CreateWindow("SrdKid", NULL, WS_CHILD | WS_BORDER | WS_VISIBLE, 10, 10, 120, 60,
                        kid1, (HMENU)2, inst, NULL);
    pump();
    SetWindowPos(kid1, 0, 0, 0, 0, 0,
                 SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    pump();
    add(" WM_MDIRESTORE:\n");
    SendMessage(parent, WM_MDIRESTORE, (WPARAM)kid1, 0);
    state("after WM_MDIRESTORE");
    SendMessage(parent, WM_SETREDRAW, FALSE, 0);
    state("after WM_SETREDRAW FALSE");
    add(" RedrawWindow(client, RDW_ERASENOW | RDW_NOCHILDREN):\n");
    RedrawWindow(parent, NULL, 0, RDW_ERASENOW | RDW_NOCHILDREN);
    SendMessage(parent, WM_SETREDRAW, TRUE, 0);
    state("after WM_SETREDRAW TRUE");
    add(" messages:\n");
    pump();
    state("after the messages");
    mdi_child = 0;
    DestroyWindow(parent);

    add("done\n");
    flush();
    DestroyWindow(frame);
    return 0;
}
