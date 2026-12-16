/* Probe mdprb2: Edge cases for minimized bare windows, activation fallback
 * priority and WS_EX_TOOLWINDOW exclusion, GetLastActivePopup chains/destruction,
 * fresh P3d restore, and WM_NCACTIVATE wParam on minimized deactivation.
 * Built without CRT with x86 MSVC and subsys.py (subsystem 4.0).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static HWND g_w1, g_w2, g_w3, g_w4;
static const char *g_n1, *g_n2, *g_n3, *g_n4;
static int g_log_msgs;
static HWND g_watch_ncpaint;
static int g_ncpaint_count;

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

static void clear_names(void) {
    g_w1 = g_w2 = g_w3 = g_w4 = NULL;
    g_n1 = g_n2 = g_n3 = g_n4 = NULL;
}

static const char *wname(HWND h) {
    if (!h) return "NULL";
    if (h == g_w1 && g_n1) return g_n1;
    if (h == g_w2 && g_n2) return g_n2;
    if (h == g_w3 && g_n3) return g_n3;
    if (h == g_w4 && g_n4) return g_n4;
    return "EXT";
}

static LRESULT CALLBACK wnd_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_NCPAINT && h == g_watch_ncpaint) {
        g_ncpaint_count++;
    }
    if (g_log_msgs) {
        if (msg == WM_ACTIVATE || msg == WM_NCACTIVATE) {
            log_str("  msg "); log_str(wname(h));
            log_str(" m="); log_hex(msg);
            log_str(" wp="); log_hex((unsigned)wp);
            log_str(" lp="); log_hex((unsigned)lp);
            log_str("\r\n");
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

static void log_rect(const char *tag, RECT *r) {
    log_str("  "); log_str(tag); log_str("=(");
    log_int(r->left); log_str(",");
    log_int(r->top); log_str(",");
    log_int(r->right); log_str(",");
    log_int(r->bottom); log_str(") ");
    log_int(r->right - r->left); log_str("x"); log_int(r->bottom - r->top);
    log_str("\r\n");
}

static int is_above_in_z(HWND upper, HWND lower) {
    HWND cur = GetWindow(upper, GW_HWNDNEXT);
    while (cur) {
        if (cur == lower) return 1;
        cur = GetWindow(cur, GW_HWNDNEXT);
    }
    return 0;
}

static void zero_bytes(void *p, unsigned n) {
    unsigned char *b = (unsigned char *)p;
    unsigned i;
    for (i = 0; i < n; i++) b[i] = 0;
}

void __stdcall start(void) {
    static WNDCLASSA wc;
    HINSTANCE hi = GetModuleHandleA(NULL);
    DWORD ver = GetVersion();

    CreateDirectoryA("C:\\MDPRB2", NULL);
    g_log = CreateFileA("C:\\MDPRB2\\MDPRB2.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    log_str("GetVersion="); log_hex(ver); log_str("\r\n");

    zero_bytes(&wc, sizeof(wc));
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = hi;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "MDPrb2";
    RegisterClassA(&wc);

    /* ==================================================================== */
    log_str("=== E1a: Bare WS_POPUP minimized, SetWindowTextA & WM_PRINT ===\r\n");
    {
        HWND w = CreateWindowExA(0, "MDPrb2", "BareTitle", WS_POPUP | WS_VISIBLE,
                                 50, 50, 300, 200, NULL, NULL, hi, NULL);
        RECT wr;
        int ncp_imm, ncp_drain;
        BITMAPINFO bmi;
        HDC hdcMem;
        HBITMAP hbmp, hold;
        DWORD *bits = NULL;
        int i, changed_total = 0;
        DWORD p00, p11, p8010;

        drain(20);
        ShowWindow(w, SW_SHOWMINNOACTIVE);
        drain(20);
        GetWindowRect(w, &wr);
        log_str("  style="); log_hex((unsigned)GetWindowLongA(w, GWL_STYLE));
        log_str(" iconic="); log_int(IsIconic(w) ? 1 : 0);
        log_str("\r\n");
        log_rect("wr", &wr);

        g_watch_ncpaint = w;
        g_ncpaint_count = 0;
        SetWindowTextA(w, "NewTitle");
        ncp_imm = g_ncpaint_count;
        drain(20);
        ncp_drain = g_ncpaint_count;
        g_watch_ncpaint = NULL;
        log_str("  SetWindowTextA ncpaint_imm="); log_int(ncp_imm);
        log_str(" ncpaint_after_drain="); log_int(ncp_drain);
        log_str("\r\n");

        zero_bytes(&bmi, sizeof(bmi));
        bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        bmi.bmiHeader.biWidth = 160;
        bmi.bmiHeader.biHeight = -24; /* top-down */
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        hdcMem = CreateCompatibleDC(NULL);
        hbmp = CreateDIBSection(hdcMem, &bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
        hold = (HBITMAP)SelectObject(hdcMem, hbmp);
        if (bits) {
            for (i = 0; i < 160 * 24; i++) bits[i] = 0x00FF00FF;
            SendMessageA(w, WM_PRINT, (WPARAM)hdcMem, PRF_NONCLIENT | PRF_CLIENT);
            GdiFlush();
            p00 = bits[0 * 160 + 0] & 0x00FFFFFF;
            p11 = bits[1 * 160 + 1] & 0x00FFFFFF;
            p8010 = bits[10 * 160 + 80] & 0x00FFFFFF;
            for (i = 0; i < 160 * 24; i++) {
                if ((bits[i] & 0x00FFFFFF) != 0x00FF00FF) changed_total++;
            }
            log_str("  WM_PRINT (0,0)="); log_hex(p00);
            log_str(" changed="); log_int(p00 != 0x00FF00FF ? 1 : 0);
            log_str(" (1,1)="); log_hex(p11);
            log_str(" changed="); log_int(p11 != 0x00FF00FF ? 1 : 0);
            log_str(" (80,10)="); log_hex(p8010);
            log_str(" changed="); log_int(p8010 != 0x00FF00FF ? 1 : 0);
            log_str(" total_changed="); log_int(changed_total);
            log_str("\r\n");
        } else {
            log_str("  WM_PRINT DIB failed\r\n");
        }
        SelectObject(hdcMem, hold);
        DeleteObject(hbmp);
        DeleteDC(hdcMem);

        DestroyWindow(w);
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E1b: WS_POPUP | WS_SYSMENU minimized ===\r\n");
    {
        HWND w = CreateWindowExA(0, "MDPrb2", "SysMenuOnly",
                                 WS_POPUP | WS_SYSMENU | WS_VISIBLE,
                                 50, 50, 300, 200, NULL, NULL, hi, NULL);
        RECT wr;
        LRESULT ht_l10, ht_l80, ht_r10, ht_r26;
        int ncp_imm, ncp_drain;

        drain(20);
        ShowWindow(w, SW_SHOWMINNOACTIVE);
        drain(20);
        GetWindowRect(w, &wr);
        log_str("  style="); log_hex((unsigned)GetWindowLongA(w, GWL_STYLE));
        log_str(" iconic="); log_int(IsIconic(w) ? 1 : 0);
        log_str("\r\n");
        log_rect("wr", &wr);

        ht_l10 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.left + 10, wr.top + 10));
        ht_l80 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.left + 80, wr.top + 10));
        ht_r10 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.right - 10, wr.top + 10));
        ht_r26 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.right - 26, wr.top + 10));
        log_str("  ht(l+10,t+10)="); log_int((int)ht_l10);
        log_str(" ht(l+80,t+10)="); log_int((int)ht_l80);
        log_str(" ht(r-10,t+10)="); log_int((int)ht_r10);
        log_str(" ht(r-26,t+10)="); log_int((int)ht_r26);
        log_str("\r\n");

        g_watch_ncpaint = w;
        g_ncpaint_count = 0;
        SetWindowTextA(w, "NewTitle");
        ncp_imm = g_ncpaint_count;
        drain(20);
        ncp_drain = g_ncpaint_count;
        g_watch_ncpaint = NULL;
        log_str("  SetWindowTextA ncpaint_imm="); log_int(ncp_imm);
        log_str(" ncpaint_after_drain="); log_int(ncp_drain);
        log_str("\r\n");

        DestroyWindow(w);
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E1c: WS_POPUP with WS_EX_TOOLWINDOW minimized ===\r\n");
    {
        HWND w = CreateWindowExA(WS_EX_TOOLWINDOW, "MDPrb2", "ToolPopup",
                                 WS_POPUP | WS_VISIBLE,
                                 50, 50, 300, 200, NULL, NULL, hi, NULL);
        RECT wr;
        LRESULT ht_t10, ht_b2;

        drain(20);
        ShowWindow(w, SW_SHOWMINNOACTIVE);
        drain(20);
        GetWindowRect(w, &wr);
        log_str("  style="); log_hex((unsigned)GetWindowLongA(w, GWL_STYLE));
        log_str(" exstyle="); log_hex((unsigned)GetWindowLongA(w, GWL_EXSTYLE));
        log_str(" iconic="); log_int(IsIconic(w) ? 1 : 0);
        log_str("\r\n");
        log_rect("wr", &wr);

        ht_t10 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.left + 80, wr.top + 10));
        ht_b2 = SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(wr.left + 80, wr.bottom - 2));
        log_str("  ht(l+80,t+10)="); log_int((int)ht_t10);
        log_str(" ht(l+80,b-2)="); log_int((int)ht_b2);
        log_str("\r\n");

        DestroyWindow(w);
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E2a: Destroy active DLG with minimized OWNER + normal OTHER ===\r\n");
    {
        HWND own, dlg, other;
        clear_names();
        own = CreateWindowExA(0, "MDPrb2", "Own", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
        other = CreateWindowExA(0, "MDPrb2", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                100, 100, 250, 180, NULL, NULL, hi, NULL);
        drain(20);
        ShowWindow(own, SW_SHOWMINNOACTIVE);
        drain(20);
        dlg = CreateWindowExA(0, "MDPrb2", "Dlg", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                              120, 120, 200, 120, own, NULL, hi, NULL);
        SetForegroundWindow(dlg);
        SetActiveWindow(dlg);
        drain(20);
        g_w1 = own; g_n1 = "OWNER";
        g_w2 = dlg; g_n2 = "DLG";
        g_w3 = other; g_n3 = "OTHER";

        log_str("  before: act="); log_str(wname(GetActiveWindow()));
        log_str(" own(min="); log_int(IsIconic(own) ? 1 : 0);
        log_str(",ena="); log_int(IsWindowEnabled(own) ? 1 : 0);
        log_str(") other(min="); log_int(IsIconic(other) ? 1 : 0);
        log_str(",vis="); log_int(IsWindowVisible(other) ? 1 : 0);
        log_str(") dlg(vis="); log_int(IsWindowVisible(dlg) ? 1 : 0);
        log_str(")\r\n");

        DestroyWindow(dlg);
        drain(20);
        log_str("  after: act="); log_str(wname(GetActiveWindow()));
        log_str(" fg="); log_str(wname(GetForegroundWindow()));
        log_str("\r\n");

        DestroyWindow(other);
        DestroyWindow(own);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E2b: Destroy active DLG with minimized OWNER + higher-Z minimized OTHER ===\r\n");
    {
        HWND own, dlg, other;
        clear_names();
        own = CreateWindowExA(0, "MDPrb2", "Own", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
        other = CreateWindowExA(0, "MDPrb2", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                100, 100, 250, 180, NULL, NULL, hi, NULL);
        drain(20);
        ShowWindow(own, SW_SHOWMINNOACTIVE);
        ShowWindow(other, SW_SHOWMINNOACTIVE);
        drain(20);
        dlg = CreateWindowExA(0, "MDPrb2", "Dlg", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                              120, 120, 200, 120, own, NULL, hi, NULL);
        SetForegroundWindow(dlg);
        SetActiveWindow(dlg);
        drain(20);
        /* Place OTHER directly below DLG and above OWNER in Z-order */
        SetWindowPos(other, dlg, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        drain(20);
        g_w1 = own; g_n1 = "OWNER";
        g_w2 = dlg; g_n2 = "DLG";
        g_w3 = other; g_n3 = "OTHER";

        log_str("  before: act="); log_str(wname(GetActiveWindow()));
        log_str(" own(min="); log_int(IsIconic(own) ? 1 : 0);
        log_str(") other(min="); log_int(IsIconic(other) ? 1 : 0);
        log_str(") other_above_owner="); log_int(is_above_in_z(other, own));
        log_str("\r\n");

        DestroyWindow(dlg);
        drain(20);
        log_str("  after: act="); log_str(wname(GetActiveWindow()));
        log_str(" fg="); log_str(wname(GetForegroundWindow()));
        log_str("\r\n");

        DestroyWindow(other);
        DestroyWindow(own);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E2c: Destroy active OTHER when only remaining is minimized WS_EX_TOOLWINDOW ===\r\n");
    {
        HWND tool, other;
        clear_names();
        tool = CreateWindowExA(WS_EX_TOOLWINDOW, "MDPrb2", "Tool",
                               WS_POPUP | WS_VISIBLE,
                               50, 50, 200, 120, NULL, NULL, hi, NULL);
        drain(20);
        ShowWindow(tool, SW_SHOWMINNOACTIVE);
        drain(20);
        other = CreateWindowExA(0, "MDPrb2", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                100, 100, 250, 180, NULL, NULL, hi, NULL);
        SetForegroundWindow(other);
        drain(20);
        g_w1 = tool; g_n1 = "TOOL";
        g_w2 = other; g_n2 = "OTHER";

        log_str("  before: act="); log_str(wname(GetActiveWindow()));
        log_str(" tool(vis="); log_int(IsWindowVisible(tool) ? 1 : 0);
        log_str(",min="); log_int(IsIconic(tool) ? 1 : 0);
        log_str(",ena="); log_int(IsWindowEnabled(tool) ? 1 : 0);
        log_str(")\r\n");

        DestroyWindow(other);
        drain(20);
        log_str("  after: act="); log_str(wname(GetActiveWindow()));
        log_str(" fg="); log_str(wname(GetForegroundWindow()));
        log_str("\r\n");

        DestroyWindow(tool);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E3a: GetLastActivePopup multi-level chain A->B->C ===\r\n");
    {
        HWND a, b, c;
        clear_names();
        a = CreateWindowExA(0, "MDPrb2", "A", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                            40, 40, 260, 180, NULL, NULL, hi, NULL);
        b = CreateWindowExA(0, "MDPrb2", "B", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                            80, 80, 220, 140, a, NULL, hi, NULL);
        c = CreateWindowExA(0, "MDPrb2", "C", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                            120, 120, 180, 100, b, NULL, hi, NULL);
        SetForegroundWindow(c);
        SetActiveWindow(c);
        drain(20);
        g_w1 = a; g_n1 = "A";
        g_w2 = b; g_n2 = "B";
        g_w3 = c; g_n3 = "C";

        log_str("  act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(A)="); log_str(wname(GetLastActivePopup(a)));
        log_str(" lap(B)="); log_str(wname(GetLastActivePopup(b)));
        log_str(" lap(C)="); log_str(wname(GetLastActivePopup(c)));
        log_str("\r\n");

        DestroyWindow(c);
        DestroyWindow(b);
        DestroyWindow(a);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E3b: GetLastActivePopup after destroying active owned popup ===\r\n");
    {
        HWND a, d1, d2;
        clear_names();
        a = CreateWindowExA(0, "MDPrb2", "A", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                            40, 40, 260, 180, NULL, NULL, hi, NULL);
        d1 = CreateWindowExA(0, "MDPrb2", "DLG1", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                             80, 80, 200, 120, a, NULL, hi, NULL);
        d2 = CreateWindowExA(0, "MDPrb2", "DLG2", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                             120, 120, 200, 120, a, NULL, hi, NULL);
        g_w1 = a; g_n1 = "A";
        g_w2 = d1; g_n2 = "DLG1";
        g_w3 = d2; g_n3 = "DLG2";

        SetForegroundWindow(d1);
        SetActiveWindow(d1);
        drain(20);
        log_str("  after act DLG1: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(A)="); log_str(wname(GetLastActivePopup(a)));
        log_str("\r\n");

        SetForegroundWindow(d2);
        SetActiveWindow(d2);
        drain(20);
        log_str("  after act DLG2: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(A)="); log_str(wname(GetLastActivePopup(a)));
        log_str("\r\n");

        DestroyWindow(d2);
        drain(20);
        log_str("  after destroy DLG2: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(A)="); log_str(wname(GetLastActivePopup(a)));
        log_str("\r\n");

        DestroyWindow(d1);
        DestroyWindow(a);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E3c: Fresh P3d (ShowWindow SW_RESTORE on minimized disabled OWNER) ===\r\n");
    {
        HWND own, dlg;
        clear_names();
        own = CreateWindowExA(0, "MDPrb2", "Own", WS_POPUP | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
        dlg = CreateWindowExA(0, "MDPrb2", "Dlg", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                              120, 120, 200, 120, own, NULL, hi, NULL);
        EnableWindow(own, FALSE);
        SetForegroundWindow(dlg);
        SetActiveWindow(dlg);
        drain(20);
        g_w1 = own; g_n1 = "OWNER";
        g_w2 = dlg; g_n2 = "DLG";

        log_str("  initial: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(OWNER)="); log_str(wname(GetLastActivePopup(own)));
        log_str(" own(min="); log_int(IsIconic(own) ? 1 : 0);
        log_str(") dlg(vis="); log_int(IsWindowVisible(dlg) ? 1 : 0);
        log_str(")\r\n");

        ShowWindow(own, SW_SHOWMINNOACTIVE);
        drain(20);
        log_str("  after minimize: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(OWNER)="); log_str(wname(GetLastActivePopup(own)));
        log_str(" own(min="); log_int(IsIconic(own) ? 1 : 0);
        log_str(") dlg(vis="); log_int(IsWindowVisible(dlg) ? 1 : 0);
        log_str(")\r\n");

        ShowWindow(own, SW_RESTORE);
        drain(20);
        log_str("  after SW_RESTORE: act="); log_str(wname(GetActiveWindow()));
        log_str(" lap(OWNER)="); log_str(wname(GetLastActivePopup(own)));
        log_str(" own(min="); log_int(IsIconic(own) ? 1 : 0);
        log_str(") dlg(vis="); log_int(IsWindowVisible(dlg) ? 1 : 0);
        log_str(")\r\n");

        DestroyWindow(dlg);
        DestroyWindow(own);
        clear_names();
        drain(20);
    }

    /* ==================================================================== */
    log_str("=== E4: WM_NCACTIVATE/WM_ACTIVATE on activating then deactivating minimized window ===\r\n");
    {
        HWND minw, other;
        clear_names();
        minw = CreateWindowExA(0, "MDPrb2", "MinW", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                               50, 50, 260, 180, NULL, NULL, hi, NULL);
        other = CreateWindowExA(0, "MDPrb2", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                100, 100, 260, 180, NULL, NULL, hi, NULL);
        drain(20);
        ShowWindow(minw, SW_SHOWMINNOACTIVE);
        SetForegroundWindow(other);
        SetActiveWindow(other);
        drain(20);
        g_w1 = minw; g_n1 = "MINW";
        g_w2 = other; g_n2 = "OTHER";

        log_str("  -- activating MINW (iconic="); log_int(IsIconic(minw) ? 1 : 0);
        log_str(") --\r\n");
        g_log_msgs = 1;
        SetActiveWindow(minw);
        drain(20);
        g_log_msgs = 0;
        log_str("  after act MINW: act="); log_str(wname(GetActiveWindow()));
        log_str(" iconic="); log_int(IsIconic(minw) ? 1 : 0);
        log_str("\r\n");

        log_str("  -- activating OTHER (deactivating MINW) --\r\n");
        g_log_msgs = 1;
        SetActiveWindow(other);
        drain(20);
        g_log_msgs = 0;
        log_str("  after act OTHER: act="); log_str(wname(GetActiveWindow()));
        log_str(" iconic="); log_int(IsIconic(minw) ? 1 : 0);
        log_str("\r\n");

        DestroyWindow(other);
        DestroyWindow(minw);
        clear_names();
        drain(20);
    }

    log_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
