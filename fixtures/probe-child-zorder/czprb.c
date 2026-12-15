/* Probe A: Child window SetWindowPos Z-order invalidation and WM_PAINT restack on Win98 SE.
 * Built without CRT with x86 MSVC and subsys.py (subsystem 4.0).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static HWND g_p, g_a, g_b, g_t1, g_t2;
static int g_paint_mode; /* 0=normal, 1=restack bottom->top in WM_PAINT, 2=invalidate in WM_PAINT */
static int g_a_paint_count;
static int g_log_msgs;

static void log_str(const char *s) {
    DWORD n = 0, written = 0;
    while (s[n]) n++;
    WriteFile(g_log, s, n, &written, NULL);
}

static void log_int(int v) {
    char buf[16];
    int i = 0;
    if (v < 0) {
        log_str("-");
        v = -v;
    }
    if (v == 0) {
        log_str("0");
        return;
    }
    while (v > 0) {
        buf[i++] = (char)('0' + (v % 10));
        v /= 10;
    }
    while (i > 0) {
        char c[2] = { buf[--i], 0 };
        log_str(c);
    }
}

static void log_hex(unsigned v) {
    static const char hex[] = "0123456789ABCDEF";
    char buf[9];
    int i;
    for (i = 7; i >= 0; i--) {
        buf[i] = hex[v & 0xF];
        v >>= 4;
    }
    buf[8] = 0;
    log_str(buf);
}

static const char *wname(HWND h) {
    if (h == g_p) return "P";
    if (h == g_a) return "A";
    if (h == g_b) return "B";
    if (h == g_t1) return "T1";
    if (h == g_t2) return "T2";
    return "?";
}

static void log_upd(const char *tag, HWND h) {
    RECT r;
    BOOL has;
    if (!h) return;
    r.left = r.top = r.right = r.bottom = 0;
    has = GetUpdateRect(h, &r, FALSE);
    log_str("  upd ");
    log_str(tag);
    log_str("=");
    log_int(has ? 1 : 0);
    if (has) {
        log_str(" (");
        log_int(r.left); log_str(",");
        log_int(r.top); log_str(",");
        log_int(r.right); log_str(",");
        log_int(r.bottom); log_str(")");
    }
    log_str("\r\n");
}

static LRESULT CALLBACK wnd_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    if (g_log_msgs) {
        if (msg == WM_NCPAINT) {
            log_str("  msg "); log_str(wname(h));
            log_str(" WM_NCPAINT wp=");
            log_str(wp == 1 ? "1" : "rgn");
            log_str("\r\n");
        } else if (msg == WM_ERASEBKGND) {
            log_str("  msg "); log_str(wname(h));
            log_str(" WM_ERASEBKGND\r\n");
        } else if (msg == WM_PAINT) {
            PAINTSTRUCT ps;
            BeginPaint(h, &ps);
            log_str("  msg "); log_str(wname(h));
            log_str(" WM_PAINT rc=(");
            log_int(ps.rcPaint.left); log_str(",");
            log_int(ps.rcPaint.top); log_str(",");
            log_int(ps.rcPaint.right); log_str(",");
            log_int(ps.rcPaint.bottom);
            log_str(") fErase="); log_int(ps.fErase ? 1 : 0);
            log_str("\r\n");
            if (h == g_a && g_paint_mode == 1 && g_a_paint_count < 3) {
                g_a_paint_count++;
                SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
                SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
            } else if (h == g_a && g_paint_mode == 2 && g_a_paint_count < 1) {
                g_a_paint_count++;
                InvalidateRect(g_a, NULL, TRUE);
            }
            EndPaint(h, &ps);
            return 0;
        }
    }
    return DefWindowProcA(h, msg, wp, lp);
}

static void drain(int limit) {
    MSG m;
    int n = 0;
    while (n < limit && PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
        n++;
    }
}

static void validate_all(void) {
    g_log_msgs = 0;
    if (g_p) RedrawWindow(g_p, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT | RDW_ALLCHILDREN);
    if (g_a) RedrawWindow(g_a, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_b) RedrawWindow(g_b, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_t1) RedrawWindow(g_t1, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_t2) RedrawWindow(g_t2, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    drain(50);
}

static void run_child_pair(const char *label, DWORD p_style, DWORD a_style, DWORD a_ex, DWORD b_style, DWORD b_ex) {
    log_str("=== "); log_str(label); log_str(" ===\r\n");
    g_log_msgs = 0;
    g_paint_mode = 0;
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE | p_style,
                          40, 40, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    /* Create A first (so A is initially on top of B), then B */
    g_a = CreateWindowExA(a_ex, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER | a_style,
                          40, 40, 200, 160, g_p, (HMENU)1, GetModuleHandleA(NULL), NULL);
    g_b = CreateWindowExA(b_ex, "CZPrb", "B", WS_CHILD | WS_VISIBLE | b_style,
                          0, 0, 360, 240, g_p, (HMENU)2, GetModuleHandleA(NULL), NULL);
    /* Ensure A is at top initially */
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    validate_all();

    /* Step 1: Move A to HWND_BOTTOM */
    log_str("-- A to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p);
    log_upd("A", g_a);
    log_upd("B", g_b);
    drain(20);

    validate_all();

    /* Step 2: Move A back to HWND_TOP */
    log_str("-- A to HWND_TOP --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p);
    log_upd("A", g_a);
    log_upd("B", g_b);
    drain(20);

    validate_all();

    /* Step 3: Air Warrior II WM_PAINT restack (BeginPaint -> BOTTOM -> TOP -> EndPaint) */
    log_str("-- WM_PAINT restack (BOTTOM then TOP) --\r\n");
    g_paint_mode = 1;
    g_a_paint_count = 0;
    g_log_msgs = 1;
    InvalidateRect(g_a, NULL, FALSE);
    drain(15);
    log_str("  a_paint_count="); log_int(g_a_paint_count); log_str("\r\n");
    log_upd("P", g_p);
    log_upd("A", g_a);
    log_upd("B", g_b);

    g_paint_mode = 0;
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = g_b = NULL;
    drain(30);
}

void __stdcall start(void) {
    static WNDCLASSA wc;
    HINSTANCE hi = GetModuleHandleA(NULL);
    DWORD ver = GetVersion();

    CreateDirectoryA("C:\\CZPRB", NULL);
    g_log = CreateFileA("C:\\CZPRB\\CZPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    log_str("GetVersion="); log_hex(ver); log_str("\r\n");

    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = hi;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "CZPrb";
    RegisterClassA(&wc);

    /* Case 1: Exact Air Warrior II styles: P without WS_CLIPCHILDREN, A without WS_CLIPSIBLINGS, B with WS_CLIPSIBLINGS|WS_CLIPCHILDREN */
    run_child_pair("C1: P=0 A=0 B=CLIPSIB|CLIPCHILD",
                   0, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);

    /* Case 2: P with WS_CLIPCHILDREN, A without WS_CLIPSIBLINGS, B with WS_CLIPSIBLINGS|WS_CLIPCHILDREN */
    run_child_pair("C2: P=CLIPCHILD A=0 B=CLIPSIB|CLIPCHILD",
                   WS_CLIPCHILDREN, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);

    /* Case 3: P=0 A WITH WS_CLIPSIBLINGS, B WITH WS_CLIPSIBLINGS|WS_CLIPCHILDREN */
    run_child_pair("C3: P=0 A=CLIPSIB B=CLIPSIB|CLIPCHILD",
                   0, WS_CLIPSIBLINGS, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);

    /* Case 3b: P=WS_CLIPCHILDREN A WITH WS_CLIPSIBLINGS, B WITH WS_CLIPSIBLINGS|WS_CLIPCHILDREN */
    run_child_pair("C3b: P=CLIPCHILD A=CLIPSIB B=CLIPSIB|CLIPCHILD",
                   WS_CLIPCHILDREN, WS_CLIPSIBLINGS, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);

    /* Case 4: Neither A nor B has WS_CLIPSIBLINGS */
    run_child_pair("C4: P=0 A=0 B=0",
                   0, 0, 0, 0, 0);

    /* Case 5: A WITH WS_CLIPSIBLINGS, B WITHOUT WS_CLIPSIBLINGS */
    run_child_pair("C5: P=0 A=CLIPSIB B=0",
                   0, WS_CLIPSIBLINGS, 0, 0, 0);

    /* Case 6: A without WS_CLIPSIBLINGS, B with WS_EX_TRANSPARENT */
    run_child_pair("C6: P=0 A=0 B=EX_TRANSPARENT",
                   0, 0, 0, 0, WS_EX_TRANSPARENT);

    /* Case 7: A WITH WS_CLIPSIBLINGS, B with WS_EX_TRANSPARENT */
    run_child_pair("C7: P=0 A=CLIPSIB B=EX_TRANSPARENT",
                   0, WS_CLIPSIBLINGS, 0, 0, WS_EX_TRANSPARENT);

    /* Case 8: InvalidateRect(A, NULL, TRUE) inside WM_PAINT between BeginPaint and EndPaint */
    log_str("=== C8: InvalidateRect inside WM_PAINT ===\r\n");
    g_log_msgs = 0;
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          40, 40, 300, 200, NULL, NULL, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER,
                          20, 20, 150, 100, g_p, (HMENU)1, hi, NULL);
    validate_all();
    g_paint_mode = 2;
    g_a_paint_count = 0;
    g_log_msgs = 1;
    InvalidateRect(g_a, NULL, FALSE);
    {
        MSG m;
        if (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            log_str("  dispatching first msg="); log_hex(m.message); log_str("\r\n");
            DispatchMessageA(&m);
            log_str("  after first DispatchMessageA:\r\n");
            log_upd("A", g_a);
        }
        drain(10);
    }
    g_paint_mode = 0;
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = NULL;
    drain(20);

    /* Case 9: Top-level overlapping windows T1 and T2 */
    log_str("=== C9: Top-level T1/T2 ===\r\n");
    g_t1 = CreateWindowExA(0, "CZPrb", "T1", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                           60, 60, 200, 150, NULL, NULL, hi, NULL);
    g_t2 = CreateWindowExA(0, "CZPrb", "T2", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                           100, 100, 200, 150, NULL, NULL, hi, NULL);
    SetWindowPos(g_t1, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    validate_all();
    log_str("-- T1 to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_t1, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    log_upd("T1", g_t1);
    log_upd("T2", g_t2);
    drain(20);
    validate_all();
    log_str("-- T1 to HWND_TOP --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_t1, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    log_upd("T1", g_t1);
    log_upd("T2", g_t2);
    drain(20);
    g_log_msgs = 0;
    DestroyWindow(g_t1);
    DestroyWindow(g_t2);
    g_t1 = g_t2 = NULL;

    log_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
