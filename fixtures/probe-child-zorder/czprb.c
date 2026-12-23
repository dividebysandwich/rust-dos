/* Probe: Child window SetWindowPos z-order invalidation and DispatchMessageA(WM_PAINT)
 * post-BeginPaint erase handling on Windows 98 SE (#4292).
 * Built without CRT with x86 MSVC and subsys.py (subsystem 4.0).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static HWND g_p, g_a, g_b, g_t, g_g, g_t1, g_t2;
/* Paint modes for g_a:
 * 0 = DefWindowProcA
 * 1 = BeginPaint -> SetWindowPos(BOTTOM) -> SetWindowPos(TOP) -> EndPaint (cap 3)
 * 2 = BeginPaint -> InvalidateRect(A, NULL, TRUE) -> EndPaint (once)
 * 3 = return 0 without BeginPaint or ValidateRect
 * 4 = ValidateRect(A, NULL) without BeginPaint, return 0
 * 5 = BeginPaint -> RedrawWindow(A, NULL, NULL, RDW_INVALIDATE|RDW_FRAME|RDW_ERASE) -> EndPaint (once)
 * 6 = BeginPaint -> EndPaint -> InvalidateRect(A, NULL, TRUE) (once)
 */
static int g_paint_mode;
static int g_a_paint_count;
static int g_log_msgs;
static WNDPROC g_orig_proc;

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
    if (h == g_t) return "T";
    if (h == g_g) return "G";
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
            if (h == g_a && g_paint_mode == 3) {
                log_str("  msg A WM_PAINT (no BeginPaint, no validate)\r\n");
                return 0;
            }
            if (h == g_a && g_paint_mode == 4) {
                log_str("  msg A WM_PAINT (ValidateRect only)\r\n");
                ValidateRect(h, NULL);
                return 0;
            }
            {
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
                } else if (h == g_a && g_paint_mode == 5 && g_a_paint_count < 1) {
                    g_a_paint_count++;
                    RedrawWindow(g_a, NULL, NULL, RDW_INVALIDATE | RDW_FRAME | RDW_ERASE);
                }
                EndPaint(h, &ps);
                if (h == g_a && g_paint_mode == 6 && g_a_paint_count < 1) {
                    g_a_paint_count++;
                    InvalidateRect(g_a, NULL, TRUE);
                }
                return 0;
            }
        }
    }
    return DefWindowProcA(h, msg, wp, lp);
}

static LRESULT CALLBACK sub_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    return CallWindowProcA(g_orig_proc, h, msg, wp, lp);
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
    if (g_t) RedrawWindow(g_t, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_g) RedrawWindow(g_g, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_t1) RedrawWindow(g_t1, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    if (g_t2) RedrawWindow(g_t2, NULL, NULL, RDW_VALIDATE | RDW_NOFRAME | RDW_NOERASE | RDW_NOINTERNALPAINT);
    drain(50);
}

static void run_child_pair_rect(const char *label, DWORD p_style,
                                DWORD a_style, DWORD a_ex, int ax, int ay, int aw, int ah,
                                DWORD b_style, DWORD b_ex, int bx, int by, int bw, int bh,
                                int do_paint_restack) {
    log_str("=== "); log_str(label); log_str(" ===\r\n");
    g_log_msgs = 0;
    g_paint_mode = 0;
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE | p_style,
                          40, 40, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    g_a = CreateWindowExA(a_ex, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER | a_style,
                          ax, ay, aw, ah, g_p, (HMENU)1, GetModuleHandleA(NULL), NULL);
    g_b = CreateWindowExA(b_ex, "CZPrb", "B", WS_CHILD | WS_VISIBLE | b_style,
                          bx, by, bw, bh, g_p, (HMENU)2, GetModuleHandleA(NULL), NULL);
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    validate_all();

    log_str("-- A to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p);
    log_upd("A", g_a);
    log_upd("B", g_b);
    drain(20);

    validate_all();

    log_str("-- A to HWND_TOP --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p);
    log_upd("A", g_a);
    log_upd("B", g_b);
    drain(20);

    if (do_paint_restack) {
        validate_all();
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
    }

    g_paint_mode = 0;
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = g_b = NULL;
    drain(30);
}

static void run_child_pair(const char *label, DWORD p_style, DWORD a_style, DWORD a_ex, DWORD b_style, DWORD b_ex) {
    run_child_pair_rect(label, p_style, a_style, a_ex, 40, 40, 200, 160, b_style, b_ex, 0, 0, 360, 240, 1);
}

static void run_c8_sub(const char *label, int mode, int rdw_flags, int subclass, int direct_call, int use_update_win) {
    HINSTANCE hi = GetModuleHandleA(NULL);
    MSG m;
    log_str("=== "); log_str(label); log_str(" ===\r\n");
    g_log_msgs = 0;
    g_paint_mode = 0;
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          40, 40, 300, 200, NULL, NULL, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER,
                          20, 20, 150, 100, g_p, (HMENU)1, hi, NULL);
    if (subclass) {
        g_orig_proc = (WNDPROC)SetWindowLongA(g_a, GWL_WNDPROC, (LONG)sub_proc);
    }
    validate_all();
    g_paint_mode = mode;
    g_a_paint_count = 0;
    g_log_msgs = 1;
    if (rdw_flags) {
        RedrawWindow(g_a, NULL, NULL, rdw_flags);
    } else {
        InvalidateRect(g_a, NULL, FALSE);
    }
    if (direct_call) {
        log_str("  calling CallWindowProcA directly\r\n");
        CallWindowProcA(wnd_proc, g_a, WM_PAINT, 0, 0);
        log_str("  after direct CallWindowProcA:\r\n");
        log_upd("A", g_a);
    } else if (use_update_win) {
        log_str("  calling UpdateWindow\r\n");
        UpdateWindow(g_a);
        log_str("  after UpdateWindow:\r\n");
        log_upd("A", g_a);
        if (PeekMessageA(&m, g_a, WM_PAINT, WM_PAINT, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
    } else {
        if (PeekMessageA(&m, g_a, WM_PAINT, WM_PAINT, PM_REMOVE)) {
            log_str("  dispatching first WM_PAINT\r\n");
            DispatchMessageA(&m);
            log_str("  after first DispatchMessageA:\r\n");
            log_upd("A", g_a);
        }
        if (mode != 3) {
            drain(5);
        }
    }
    g_paint_mode = 0;
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = NULL;
    drain(20);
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

    /* Core child restacking cases C1..C7 */
    run_child_pair("C1: P=0 A=0 B=CLIPSIB|CLIPCHILD", 0, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);
    run_child_pair("C2: P=CLIPCHILD A=0 B=CLIPSIB|CLIPCHILD", WS_CLIPCHILDREN, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);
    run_child_pair("C3: P=0 A=CLIPSIB B=CLIPSIB|CLIPCHILD", 0, WS_CLIPSIBLINGS, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);
    run_child_pair("C3b: P=CLIPCHILD A=CLIPSIB B=CLIPSIB|CLIPCHILD", WS_CLIPCHILDREN, WS_CLIPSIBLINGS, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0);
    run_child_pair("C4: P=0 A=0 B=0", 0, 0, 0, 0, 0);
    run_child_pair("C5: P=0 A=CLIPSIB B=0", 0, WS_CLIPSIBLINGS, 0, 0, 0);
    run_child_pair("C5b: P=CLIPCHILD A=CLIPSIB B=0", WS_CLIPCHILDREN, WS_CLIPSIBLINGS, 0, 0, 0);
    run_child_pair("C6: P=0 A=0 B=EX_TRANSPARENT", 0, 0, 0, 0, WS_EX_TRANSPARENT);
    run_child_pair("C7: P=0 A=CLIPSIB B=EX_TRANSPARENT", 0, WS_CLIPSIBLINGS, 0, 0, WS_EX_TRANSPARENT);

    /* Partial overlap and non-overlapping geometry */
    run_child_pair_rect("C3p: P=0 A=CLIPSIB partial overlap", 0,
                        WS_CLIPSIBLINGS, 0, 40, 40, 200, 160,
                        WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 120, 80, 240, 160, 0);
    run_child_pair_rect("C3bp: P=CLIPCHILD A=CLIPSIB partial overlap", WS_CLIPCHILDREN,
                        WS_CLIPSIBLINGS, 0, 40, 40, 200, 160,
                        WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 120, 80, 240, 160, 0);
    run_child_pair_rect("C3no: P=0 A=CLIPSIB non-overlapping", 0,
                        WS_CLIPSIBLINGS, 0, 10, 10, 90, 90,
                        WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 150, 10, 100, 90, 0);

    /* C8 subcases: DispatchMessageA(WM_PAINT) / CallWindowProcA / UpdateWindow */
    run_c8_sub("C8: BeginPaint + InvalidateRect(TRUE) + EndPaint", 2, 0, 0, 0, 0);
    run_c8_sub("C8a1: no BeginPaint, no validate (RDW_ERASE)", 3, RDW_INVALIDATE | RDW_ERASE, 0, 0, 0);
    run_c8_sub("C8a2: no BeginPaint, no validate (RDW_FRAME|RDW_ERASE)", 3, RDW_INVALIDATE | RDW_FRAME | RDW_ERASE, 0, 0, 0);
    run_c8_sub("C8b: ValidateRect only without BeginPaint (RDW_FRAME|RDW_ERASE)", 4, RDW_INVALIDATE | RDW_FRAME | RDW_ERASE, 0, 0, 0);
    run_c8_sub("C8c: BeginPaint + RDW_FRAME|RDW_ERASE + EndPaint", 5, 0, 0, 0, 0);
    run_c8_sub("C8d: BeginPaint + EndPaint + InvalidateRect(TRUE)", 6, 0, 0, 0, 0);
    run_c8_sub("C8e: Subclassed CallWindowProcA + BeginPaint + InvalidateRect(TRUE)", 2, 0, 1, 0, 0);
    run_c8_sub("C8f: Direct CallWindowProcA without BeginPaint (RDW_FRAME|RDW_ERASE)", 3, RDW_INVALIDATE | RDW_FRAME | RDW_ERASE, 0, 1, 0);
    run_c8_sub("C8g: UpdateWindow + BeginPaint + InvalidateRect(TRUE)", 2, 0, 0, 0, 1);

    /* C9: Top-level overlapping windows T1 and T2 */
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

    /* C10: Children extending into parent's non-client top frame */
    run_child_pair_rect("C10: P=0 A=CLIPSIB B=CLIPSIB extending into P top frame", 0,
                        WS_CLIPSIBLINGS, 0, 0, -15, 60, 40,
                        WS_CLIPSIBLINGS, 0, 0, -15, 60, 40, 0);

    /* C11: Restacked child A has WS_EX_TRANSPARENT, B is opaque */
    run_child_pair_rect("C11: P=0 A=CLIPSIB+EX_TRANSPARENT B=CLIPSIB", 0,
                        WS_CLIPSIBLINGS, WS_EX_TRANSPARENT, 40, 40, 200, 160,
                        WS_CLIPSIBLINGS, 0, 0, 0, 360, 240, 0);

    /* C12: 3 siblings under P=WS_CLIPCHILDREN: T(EX_TRANSPARENT) above A(CLIPSIB) above B(CLIPSIB) */
    log_str("=== C12: 3 siblings P=CLIPCHILD T=EX_TRANSPARENT A=CLIPSIB B=CLIPSIB ===\r\n");
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
                          40, 40, 400, 300, NULL, NULL, hi, NULL);
    g_t = CreateWindowExA(WS_EX_TRANSPARENT, "CZPrb", "T", WS_CHILD | WS_VISIBLE,
                          20, 20, 240, 200, g_p, (HMENU)3, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER | WS_CLIPSIBLINGS,
                          40, 40, 200, 160, g_p, (HMENU)1, hi, NULL);
    g_b = CreateWindowExA(0, "CZPrb", "B", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                          0, 0, 360, 240, g_p, (HMENU)2, hi, NULL);
    SetWindowPos(g_t, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    SetWindowPos(g_a, g_t, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    validate_all();
    log_str("-- A to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p); log_upd("T", g_t); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    validate_all();
    log_str("-- A after T --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, g_t, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p); log_upd("T", g_t); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_t = g_a = g_b = NULL;
    drain(20);

    /* C13: Grandchild G inside B(CLIPSIB|CLIPCHILD) under P=CLIPCHILD */
    log_str("=== C13: Grandchild G inside B(CLIPSIB|CLIPCHILD) ===\r\n");
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
                          40, 40, 400, 300, NULL, NULL, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER | WS_CLIPSIBLINGS,
                          40, 40, 200, 160, g_p, (HMENU)1, hi, NULL);
    g_b = CreateWindowExA(0, "CZPrb", "B", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                          0, 0, 360, 240, g_p, (HMENU)2, hi, NULL);
    g_g = CreateWindowExA(0, "CZPrb", "G", WS_CHILD | WS_VISIBLE,
                          60, 60, 100, 80, g_b, (HMENU)4, hi, NULL);
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    validate_all();
    log_str("-- A to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b); log_upd("G", g_g);
    drain(20);
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = g_b = g_g = NULL;
    drain(20);

    /* C14: SetParent of WS_POPUP (without WS_CLIPSIBLINGS) into P */
    log_str("=== C14: SetParent(WS_POPUP, P) without WS_CLIPSIBLINGS ===\r\n");
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          40, 40, 400, 300, NULL, NULL, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_POPUP | WS_VISIBLE | WS_BORDER,
                          40, 40, 200, 160, NULL, NULL, hi, NULL);
    SetParent(g_a, g_p);
    g_b = CreateWindowExA(0, "CZPrb", "B", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                          0, 0, 360, 240, g_p, (HMENU)2, hi, NULL);
    SetWindowPos(g_a, HWND_TOP, 40, 40, 200, 160, SWP_NOACTIVATE);
    validate_all();
    log_str("-- A to HWND_BOTTOM --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    validate_all();
    log_str("-- A to HWND_TOP --\r\n");
    g_log_msgs = 1;
    SetWindowPos(g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = g_b = NULL;
    drain(20);

    /* C15: BringWindowToTop and DeferWindowPos on child without WS_CLIPSIBLINGS */
    log_str("=== C15: BringWindowToTop and DeferWindowPos on A without WS_CLIPSIBLINGS ===\r\n");
    g_p = CreateWindowExA(0, "CZPrb", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          40, 40, 400, 300, NULL, NULL, hi, NULL);
    g_a = CreateWindowExA(0, "CZPrb", "A", WS_CHILD | WS_VISIBLE | WS_BORDER,
                          40, 40, 200, 160, g_p, (HMENU)1, hi, NULL);
    g_b = CreateWindowExA(0, "CZPrb", "B", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                          0, 0, 360, 240, g_p, (HMENU)2, hi, NULL);
    SetWindowPos(g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
    validate_all();
    log_str("-- BringWindowToTop(A) --\r\n");
    g_log_msgs = 1;
    BringWindowToTop(g_a);
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    validate_all();
    log_str("-- DeferWindowPos(A, BOTTOM) --\r\n");
    g_log_msgs = 1;
    {
        HDWP h = BeginDeferWindowPos(1);
        h = DeferWindowPos(h, g_a, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
        EndDeferWindowPos(h);
    }
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    validate_all();
    log_str("-- DeferWindowPos(A, TOP) --\r\n");
    g_log_msgs = 1;
    {
        HDWP h = BeginDeferWindowPos(1);
        h = DeferWindowPos(h, g_a, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE);
        EndDeferWindowPos(h);
    }
    log_upd("P", g_p); log_upd("A", g_a); log_upd("B", g_b);
    drain(20);
    g_log_msgs = 0;
    DestroyWindow(g_p);
    g_p = g_a = g_b = NULL;

    log_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
