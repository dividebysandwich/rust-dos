/* CFPRB.EXE: what a child window gets on Windows 98 SE when it is
   invalidated through its parent (InvalidateRect and RedrawWindow on
   the parent), and what RedrawWindow's validation of a parent with
   RDW_ALLCHILDREN leaves of a child's pending frame (Wine's msg.c
   test_paint_messages, "WmParentErasePaint", "WmParentPaintNc" and
   "WmChildPaintNc2"). The parent is 200 by 200 at 100,100; child A is
   WS_BORDER, 100 by 100 at 10,10; child B has no border, 50 by 50 at
   120,10. For each case it validates the windows, makes the call, logs
   GetUpdateRect of each window, and logs every WM_NCPAINT,
   WM_ERASEBKGND and WM_PAINT (with BeginPaint's rectangle and fErase)
   until the queue is empty. Writes C:\CFPRB\CFPRB.TXT. Built without
   the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;
static HWND parent, a, b;
static int logging;

static void put(const char *fmt, ...)
{
    char line[512];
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

static HWND e;

static const char *who(HWND h)
{
    return h == parent ? "parent" : h == a ? "A" : h == b ? "B" : h == e ? "E" : "other";
}

static HWND stat;
static WNDPROC stat_proc;

static LRESULT CALLBACK stat_sub(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (logging && (m == WM_ERASEBKGND || m == WM_PAINT || m == WM_NCPAINT))
        put("  static %s\r\n", m == WM_ERASEBKGND ? "WM_ERASEBKGND"
                               : m == WM_PAINT    ? "WM_PAINT"
                                                  : "WM_NCPAINT");
    return CallWindowProcA(stat_proc, h, m, wp, lp);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (logging && m == WM_CTLCOLORSTATIC)
        put("  parent WM_CTLCOLORSTATIC\r\n");
    if (m == WM_PAINT) {
        PAINTSTRUCT ps;
        BeginPaint(h, &ps);
        if (logging)
            put("  %s WM_PAINT rect %d,%d-%d,%d erase %d\r\n", who(h), ps.rcPaint.left,
                ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom, ps.fErase);
        EndPaint(h, &ps);
        return 0;
    }
    if (logging && m == WM_ERASEBKGND)
        put("  %s WM_ERASEBKGND\r\n", who(h));
    if (logging && m == WM_ICONERASEBKGND)
        put("  %s WM_ICONERASEBKGND\r\n", who(h));
    if (logging && m == WM_NCPAINT)
        put("  %s WM_NCPAINT %s\r\n", who(h), wp == 1 ? "1" : "region");
    return DefWindowProcA(h, m, wp, lp);
}

static void pump(HWND filter)
{
    MSG m;
    while (PeekMessageA(&m, filter, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
}

static void clean(void)
{
    pump(0);
    RedrawWindow(parent, 0, 0, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_ALLCHILDREN);
    pump(0);
}

static void update(HWND h)
{
    RECT r = {0};
    BOOL u = GetUpdateRect(h, &r, FALSE);
    put("  %s update %d %d,%d-%d,%d\r\n", who(h), u, r.left, r.top, r.right, r.bottom);
}

static void pending(void)
{
    update(parent);
    update(a);
    update(b);
}

static void after(void)
{
    logging = 1;
    pump(0);
    logging = 0;
    put("  end\r\n");
}

static void inv(const char *what, int l, int t, int r, int bt, BOOL erase)
{
    RECT rc;
    SetRect(&rc, l, t, r, bt);
    clean();
    put("%s:\r\n", what);
    logging = 1;
    InvalidateRect(parent, l < 0 ? 0 : &rc, erase);
    logging = 0;
    pending();
    after();
}

static void rdw(const char *what, HWND h, int l, int t, int r, int bt, UINT flags)
{
    RECT rc;
    SetRect(&rc, l, t, r, bt);
    put("%s:\r\n", what);
    logging = 1;
    RedrawWindow(h, l == r ? 0 : &rc, 0, flags);
    logging = 0;
    pending();
}

static void cases(const char *style)
{
    put("== parent %s\r\n", style);

    inv("InvalidateRect(parent, NULL, FALSE)", -1, 0, 0, 0, FALSE);
    inv("InvalidateRect(parent, NULL, TRUE)", -1, 0, 0, 0, TRUE);
    inv("InvalidateRect(parent, 20,20-30,30 inside A's client, FALSE)", 20, 20, 30, 30, FALSE);
    inv("InvalidateRect(parent, 5,20-15,30 over A's left border, TRUE)", 5, 20, 15, 30, TRUE);
    inv("InvalidateRect(parent, 150,150-160,160 on no child, TRUE)", 150, 150, 160, 160, TRUE);

    clean();
    rdw("RedrawWindow(parent, 20,20-30,30, INVALIDATE|ERASE|FRAME)", parent, 20, 20, 30, 30,
        RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
    put("PeekMessage filtered to A:\r\n");
    logging = 1;
    pump(a);
    logging = 0;
    put("then all:\r\n");
    after();

    clean();
    rdw("RedrawWindow(parent, 0,0-30,30, INVALIDATE|ALLCHILDREN)", parent, 0, 0, 30, 30,
        RDW_INVALIDATE | RDW_ALLCHILDREN);
    after();

    clean();
    rdw("RedrawWindow(parent, 0,0-200,200, INVALIDATE|NOCHILDREN)", parent, 0, 0, 200, 200,
        RDW_INVALIDATE | RDW_NOCHILDREN);
    after();

    clean();
    rdw("RedrawWindow(parent, 20,20-30,30, INVALIDATE|FRAME|NOCHILDREN)", parent, 20, 20, 30,
        30, RDW_INVALIDATE | RDW_FRAME | RDW_NOCHILDREN);
    after();

    clean();
    rdw("RedrawWindow(A, 10,10-20,20, INVALIDATE|FRAME)", a, 10, 10, 20, 20,
        RDW_INVALIDATE | RDW_FRAME);
    after();

    clean();
    rdw("RedrawWindow(A, -10,0-30,30, INVALIDATE|FRAME|ERASE)", a, -10, 0, 30, 30,
        RDW_INVALIDATE | RDW_FRAME | RDW_ERASE);
    rdw("then RedrawWindow(parent, 0,0-100,100, VALIDATE|ALLCHILDREN)", parent, 0, 0, 100, 100,
        RDW_VALIDATE | RDW_ALLCHILDREN);
    after();

    clean();
    rdw("RedrawWindow(A, -10,0-30,30, INVALIDATE|FRAME|ERASE)", a, -10, 0, 30, 30,
        RDW_INVALIDATE | RDW_FRAME | RDW_ERASE);
    rdw("then RedrawWindow(parent, 0,0-20,20, VALIDATE|ALLCHILDREN)", parent, 0, 0, 20, 20,
        RDW_VALIDATE | RDW_ALLCHILDREN);
    after();
}

/* Part 2: Wine's static.c test_updates, step by step, for a static
   control of each type, made 100 by 100 at 5,5 in the parent: which
   steps give it WM_ERASEBKGND and its parent WM_CTLCOLORSTATIC. */
static void step(const char *what, HWND h, const RECT *r)
{
    put("%s:\r\n", what);
    logging = 1;
    InvalidateRect(h, r, FALSE);
    UpdateWindow(h);
    logging = 0;
}

static void statics(void)
{
    static const struct {
        DWORD style;
        const char *name;
    } types[] = {
        {SS_LEFT, "SS_LEFT"},
        {SS_SIMPLE, "SS_SIMPLE"},
        {SS_BLACKRECT, "SS_BLACKRECT"},
        {SS_WHITERECT, "SS_WHITERECT"},
        {SS_ETCHEDHORZ, "SS_ETCHEDHORZ"},
        {SS_ETCHEDVERT, "SS_ETCHEDVERT"},
        {SS_ETCHEDFRAME, "SS_ETCHEDFRAME"},
    };
    RECT r1 = {20, 20, 30, 30};
    int i;

    ShowWindow(a, SW_HIDE);
    ShowWindow(b, SW_HIDE);
    SetWindowLongA(parent, GWL_STYLE, GetWindowLongA(parent, GWL_STYLE) & ~WS_CLIPCHILDREN);
    for (i = 0; i < sizeof(types) / sizeof(types[0]); i++) {
        clean();
        put("== static %s\r\n", types[i].name);
        logging = 1;
        stat = CreateWindowA("static", "Test", WS_VISIBLE | WS_CHILD | types[i].style, 5, 5, 100,
                             100, parent, (HMENU)1995, inst, 0);
        logging = 0;
        stat_proc = (WNDPROC)SetWindowLongA(stat, GWL_WNDPROC, (LONG)stat_sub);
        put("created:\r\n");
        after();
        step("parent, all", parent, 0);
        step("parent, 20,20-30,30", parent, &r1);
        step("static, 20,20-30,30", stat, &r1);
        step("static, all", stat, 0);
        DestroyWindow(stat);
    }
}

/* Part 3: what Windows does with an etched static's window. A
   WH_CALLWNDPROC hook logs the messages sent to the static while it is
   made and while its parent is invalidated and painted, and the
   window's and client area's rectangles are logged after it is made. */
static int hooklog;

static LRESULT CALLBACK sent_hook(int code, WPARAM wp, LPARAM lp)
{
    CWPSTRUCT *c = (CWPSTRUCT *)lp;
    char cls[32];
    if (code == HC_ACTION && hooklog && GetClassNameA(c->hwnd, cls, sizeof(cls)) &&
        lstrcmpiA(cls, "static") == 0) {
        WINDOWPOS *p = (WINDOWPOS *)c->lParam;
        RECT *r = (RECT *)c->lParam;
        switch (c->message) {
        case WM_NCCREATE:
            put("  sent WM_NCCREATE\r\n");
            break;
        case WM_CREATE:
            put("  sent WM_CREATE\r\n");
            break;
        case WM_NCCALCSIZE:
            put("  sent WM_NCCALCSIZE %d in %d,%d-%d,%d\r\n", c->wParam, r->left, r->top,
                r->right, r->bottom);
            break;
        case WM_WINDOWPOSCHANGING:
            put("  sent WM_WINDOWPOSCHANGING %d,%d %dx%d flags %04X\r\n", p->x, p->y, p->cx,
                p->cy, p->flags);
            break;
        case WM_WINDOWPOSCHANGED:
            put("  sent WM_WINDOWPOSCHANGED %d,%d %dx%d flags %04X\r\n", p->x, p->y, p->cx,
                p->cy, p->flags);
            break;
        case WM_SIZE:
            put("  sent WM_SIZE %d %dx%d\r\n", c->wParam, LOWORD(c->lParam),
                HIWORD(c->lParam));
            break;
        case WM_SHOWWINDOW:
            put("  sent WM_SHOWWINDOW %d\r\n", c->wParam);
            break;
        case WM_NCPAINT:
            put("  sent WM_NCPAINT\r\n");
            break;
        case WM_ERASEBKGND:
            put("  sent WM_ERASEBKGND\r\n");
            break;
        }
    }
    return CallNextHookEx(0, code, wp, lp);
}

static void rects(HWND h)
{
    RECT w, c;
    POINT o = {0, 0};
    GetWindowRect(h, &w);
    ClientToScreen(parent, &o);
    GetClientRect(h, &c);
    put("  window %d,%d-%d,%d in the parent, client %dx%d, style %08X, ex style %08X\r\n",
        w.left - o.x, w.top - o.y, w.right - o.x, w.bottom - o.y, c.right, c.bottom,
        GetWindowLongA(h, GWL_STYLE), GetWindowLongA(h, GWL_EXSTYLE));
}

static void etched_windows(void)
{
    static const struct {
        DWORD style;
        int cy;
        const char *name;
    } types[] = {
        {SS_LEFT, 100, "SS_LEFT 100x100"},
        {SS_ETCHEDHORZ, 100, "SS_ETCHEDHORZ 100x100"},
        {SS_ETCHEDHORZ, 1, "SS_ETCHEDHORZ 100x1"},
        {SS_ETCHEDVERT, 100, "SS_ETCHEDVERT 100x100"},
        {SS_ETCHEDFRAME, 100, "SS_ETCHEDFRAME 100x100"},
    };
    HHOOK hook = SetWindowsHookExA(WH_CALLWNDPROC, sent_hook, 0, GetCurrentThreadId());
    int i;

    for (i = 0; i < sizeof(types) / sizeof(types[0]); i++) {
        clean();
        put("== part 3: %s\r\n", types[i].name);
        hooklog = 1;
        stat = CreateWindowA("static", "Test", WS_VISIBLE | WS_CHILD | types[i].style, 5, 5, 100,
                             types[i].cy, parent, (HMENU)1995, inst, 0);
        hooklog = 0;
        rects(stat);
        put("created:\r\n");
        hooklog = 1;
        after();
        put("parent, all:\r\n");
        logging = 1;
        InvalidateRect(parent, 0, FALSE);
        UpdateWindow(parent);
        logging = 0;
        hooklog = 0;
        rects(stat);
        DestroyWindow(stat);
    }
    UnhookWindowsHookEx(hook);
}

static void e_rects(void)
{
    RECT w, c;
    BOOL u;
    GetWindowRect(e, &w);
    GetClientRect(e, &c);
    put("  E window %dx%d, client %dx%d, iconic %d\r\n", w.right - w.left, w.bottom - w.top,
        c.right, c.bottom, IsIconic(e) != 0);
    u = GetUpdateRect(e, &c, FALSE);
    put("  E update %d %d,%d-%d,%d\r\n", u, c.left, c.top, c.right, c.bottom);
}

/* A window whose client area is empty: its border takes all of it. The
   probe logs what it gets as it is made and when it is invalidated
   with an erase. */
static void empty_case(const char *what, const char *cls, DWORD style, int x, int y, int cx,
                       int cy, HWND owner)
{
    clean();
    put("== part 4: %s\r\n", what);
    logging = 1;
    e = CreateWindowExA(0, cls, "E", style, x, y, cx, cy, owner, 0, inst, 0);
    logging = 0;
    e_rects();
    put("created:\r\n");
    after();
    put("InvalidateRect(parent, NULL, TRUE):\r\n");
    logging = 1;
    InvalidateRect(parent, 0, TRUE);
    logging = 0;
    after();
    put("InvalidateRect(E, NULL, TRUE):\r\n");
    logging = 1;
    InvalidateRect(e, 0, TRUE);
    logging = 0;
    e_rects();
    after();
    put("RedrawWindow(E, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME):\r\n");
    logging = 1;
    RedrawWindow(e, 0, 0, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
    logging = 0;
    e_rects();
    after();
    put("RedrawWindow(E, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW):\r\n");
    logging = 1;
    RedrawWindow(e, 0, 0, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
    logging = 0;
    after();
    DestroyWindow(e);
    e = 0;
    pump(0);
}

static void empty_windows(void)
{
    WNDCLASSA wc = {0};
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "CfEmpty";
    RegisterClassA(&wc);
    wc.style = CS_PARENTDC;
    wc.lpszClassName = "CfEmptyParentDC";
    RegisterClassA(&wc);

    empty_case("child, WS_BORDER, 2 by 2", "CfEmpty", WS_CHILD | WS_VISIBLE | WS_BORDER, 5, 5,
               2, 2, parent);
    empty_case("child, WS_BORDER, 100 by 2", "CfEmpty", WS_CHILD | WS_VISIBLE | WS_BORDER, 5, 5,
               100, 2, parent);
    empty_case("child, CS_PARENTDC, WS_BORDER, 100 by 2", "CfEmptyParentDC",
               WS_CHILD | WS_VISIBLE | WS_BORDER, 5, 5, 100, 2, parent);
    empty_case("child, CS_PARENTDC, WS_DLGFRAME, 100 by 2", "CfEmptyParentDC",
               WS_CHILD | WS_VISIBLE | WS_DLGFRAME, 5, 5, 100, 2, parent);
    empty_case("popup, WS_BORDER, 100 by 2", "CfEmpty", WS_POPUP | WS_VISIBLE | WS_BORDER, 300,
               300, 100, 2, 0);
    empty_case("child, no border, 0 by 0", "CfEmpty", WS_CHILD | WS_VISIBLE, 5, 5, 0, 0, parent);

    /* A minimized top-level window, whose class has no icon. */
    clean();
    put("== part 4: minimized overlapped window\r\n");
    e = CreateWindowExA(0, "CfEmpty", "E", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 300, 100, 100,
                        0, 0, inst, 0);
    pump(0);
    logging = 1;
    ShowWindow(e, SW_MINIMIZE);
    logging = 0;
    e_rects();
    put("minimized:\r\n");
    after();
    put("InvalidateRect(E, NULL, TRUE):\r\n");
    logging = 1;
    InvalidateRect(e, 0, TRUE);
    logging = 0;
    e_rects();
    after();
    DestroyWindow(e);
    e = 0;
    pump(0);
    SetForegroundWindow(parent);
    pump(0);
}

/* A window with a client area, invalidated only over its top border. */
static void border_case(const char *what, const char *cls)
{
    RECT r;
    clean();
    put("== part 5: %s\r\n", what);
    e = CreateWindowExA(0, cls, "E", WS_CHILD | WS_VISIBLE | WS_BORDER, 5, 5, 100, 100, parent,
                        0, inst, 0);
    pump(0);
    clean();
    put("RedrawWindow(E, -1,-1-99,0, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME):\r\n");
    SetRect(&r, -1, -1, 99, 0);
    logging = 1;
    RedrawWindow(e, &r, 0, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
    logging = 0;
    e_rects();
    after();
    put("InvalidateRect(parent, 5,5-105,6, TRUE):\r\n");
    SetRect(&r, 5, 5, 105, 6);
    logging = 1;
    InvalidateRect(parent, &r, TRUE);
    logging = 0;
    e_rects();
    after();
    DestroyWindow(e);
    e = 0;
    pump(0);
}

/* An etched line that the program makes 10 pixels high after it is
   made: what it erases, and how many WM_CTLCOLORSTATIC its parent gets. */
static void resized_line(void)
{
    HHOOK hook = SetWindowsHookExA(WH_CALLWNDPROC, sent_hook, 0, GetCurrentThreadId());
    clean();
    put("== part 5: SS_ETCHEDHORZ made 100x100, then SetWindowPos to 100x10\r\n");
    stat = CreateWindowA("static", "Test", WS_VISIBLE | WS_CHILD | SS_ETCHEDHORZ, 5, 5, 100,
                         100, parent, (HMENU)1995, inst, 0);
    pump(0);
    SetWindowPos(stat, 0, 0, 0, 100, 10, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    pump(0);
    rects(stat);
    clean();
    put("parent, all:\r\n");
    hooklog = 1;
    logging = 1;
    InvalidateRect(parent, 0, FALSE);
    UpdateWindow(parent);
    logging = 0;
    put("the static, all, erase:\r\n");
    logging = 1;
    InvalidateRect(stat, 0, TRUE);
    UpdateWindow(stat);
    logging = 0;
    hooklog = 0;
    put("  end\r\n");
    DestroyWindow(stat);
    UnhookWindowsHookEx(hook);
    pump(0);
}

void start(void)
{
    WNDCLASSA wc = {0};
    MSG m;

    log = CreateFileA("C:\\CFPRB\\CFPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "CfPrb";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "CfPrb", "Parent", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100,
                             200, 200, 0, 0, inst, 0);
    a = CreateWindowExA(0, "CfPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER, 10, 10, 100, 100,
                        parent, 0, inst, 0);
    b = CreateWindowExA(0, "CfPrb", "B", WS_CHILD | WS_VISIBLE, 120, 10, 50, 50, parent, 0,
                        inst, 0);
    /* Windows 98 gives the foreground back to the desktop after a run
       from WIN.INI: wait for that before the cases. */
    Sleep(8000);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    SetForegroundWindow(parent);
    UpdateWindow(parent);

    cases("without WS_CLIPCHILDREN");
    SetWindowLongA(parent, GWL_STYLE, GetWindowLongA(parent, GWL_STYLE) | WS_CLIPCHILDREN);
    cases("with WS_CLIPCHILDREN");
    statics();
    etched_windows();
    empty_windows();
    border_case("child, WS_BORDER, 100 by 100", "CfEmpty");
    border_case("child, CS_PARENTDC, WS_BORDER, 100 by 100", "CfEmptyParentDC");
    resized_line();

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
