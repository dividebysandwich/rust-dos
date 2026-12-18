/* Probe B: Minimized popup without WS_CAPTION, and minimized disabled owner with hidden owned popup on Win98 SE.
 * Built without CRT with x86 MSVC and subsys.py (subsystem 4.0).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static HWND g_owner, g_dlg, g_other, g_other2;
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
    if (!h) return "NULL";
    if (h == g_owner) return "OWNER";
    if (h == g_dlg) return "DLG";
    if (h == g_other) return "OTHER";
    if (h == g_other2) return "OTHER2";
    return "EXT";
}

static LRESULT CALLBACK wnd_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    if (g_log_msgs) {
        if (msg == WM_ACTIVATE || msg == WM_NCACTIVATE || msg == WM_SHOWWINDOW ||
            msg == WM_SYSCOMMAND || msg == WM_ACTIVATEAPP || msg == WM_SETCURSOR ||
            msg == WM_MOUSEACTIVATE || msg == WM_LBUTTONDOWN || msg == WM_NCLBUTTONDOWN ||
            msg == WM_NCLBUTTONDBLCLK) {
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

static void log_state(const char *tag) {
    HWND act = GetActiveWindow();
    HWND fg = GetForegroundWindow();
    HWND lap = g_owner ? GetLastActivePopup(g_owner) : NULL;
    log_str("  state["); log_str(tag); log_str("]: act="); log_str(wname(act));
    log_str(" fg="); log_str(wname(fg));
    if (g_owner) {
        log_str(" own(vis="); log_int(IsWindowVisible(g_owner) ? 1 : 0);
        log_str(",min="); log_int(IsIconic(g_owner) ? 1 : 0);
        log_str(",ena="); log_int(IsWindowEnabled(g_owner) ? 1 : 0);
        log_str(",lap="); log_str(wname(lap));
        log_str(")");
    }
    if (g_dlg) {
        log_str(" dlg(vis="); log_int(IsWindowVisible(g_dlg) ? 1 : 0);
        log_str(",ena="); log_int(IsWindowEnabled(g_dlg) ? 1 : 0);
        log_str(")");
    }
    log_str("\r\n");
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

typedef void (WINAPI *SwitchToThisWindowFn)(HWND, BOOL);

void __stdcall start(void) {
    static WNDCLASSA wc;
    HINSTANCE hi = GetModuleHandleA(NULL);
    DWORD ver = GetVersion();
    HMODULE u32 = GetModuleHandleA("user32.dll");
    SwitchToThisWindowFn pSwitch = (SwitchToThisWindowFn)GetProcAddress(u32, "SwitchToThisWindow");

    CreateDirectoryA("C:\\MDPRB", NULL);
    g_log = CreateFileA("C:\\MDPRB\\MDPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    log_str("GetVersion="); log_hex(ver);
    log_str(" SwitchToThisWindow="); log_int(pSwitch ? 1 : 0);
    log_str("\r\n");

    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = hi;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "MDPrb";
    RegisterClassA(&wc);

    /* Part 1: Borderless WS_POPUP minimized (like DirectDraw fullscreen game window) */
    log_str("=== P1: Borderless WS_POPUP minimized ===\r\n");
    g_owner = CreateWindowExA(0, "MDPrb", "PopupTitle", WS_POPUP | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
    drain(20);
    ShowWindow(g_owner, SW_SHOWMINNOACTIVE);
    drain(20);
    {
        RECT wr, cr;
        LRESULT ht_mid, ht_edge;
        GetWindowRect(g_owner, &wr);
        GetClientRect(g_owner, &cr);
        log_str("  style="); log_hex((unsigned)GetWindowLongA(g_owner, GWL_STYLE));
        log_str(" iconic="); log_int(IsIconic(g_owner) ? 1 : 0);
        log_str("\r\n");
        log_rect("wr", &wr);
        log_rect("cr", &cr);
        ht_mid = SendMessageA(g_owner, WM_NCHITTEST, 0, MAKELPARAM((wr.left + wr.right)/2, (wr.top + wr.bottom)/2));
        ht_edge = SendMessageA(g_owner, WM_NCHITTEST, 0, MAKELPARAM(wr.right - 10, (wr.top + wr.bottom)/2));
        log_str("  ht_mid="); log_int((int)ht_mid);
        log_str(" ht_right10="); log_int((int)ht_edge);
        log_str("\r\n");
        /* Test WM_NCLBUTTONDBLCLK(HTCAPTION) on minimized borderless WS_POPUP */
        SendMessageA(g_owner, WM_NCLBUTTONDBLCLK, HTCAPTION, MAKELPARAM((wr.left + wr.right)/2, (wr.top + wr.bottom)/2));
        drain(20);
        log_str("  after dblclk iconic="); log_int(IsIconic(g_owner) ? 1 : 0);
        log_str("\r\n");
    }
    DestroyWindow(g_owner);
    g_owner = NULL;
    drain(20);

    /* Part 2a: Closing active OTHER when only remaining window is MINIMIZED ENABLED OWNER */
    log_str("=== P2a: Destroy OTHER with minimized enabled OWNER ===\r\n");
    g_owner = CreateWindowExA(0, "MDPrb", "Own", WS_POPUP | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
    g_other = CreateWindowExA(0, "MDPrb", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              100, 100, 200, 150, NULL, NULL, hi, NULL);
    SetForegroundWindow(g_other);
    drain(20);
    ShowWindow(g_owner, SW_SHOWMINNOACTIVE);
    drain(20);
    log_state("before destroy other");
    g_log_msgs = 1;
    DestroyWindow(g_other);
    g_other = NULL;
    drain(20);
    g_log_msgs = 0;
    log_state("after destroy other");
    DestroyWindow(g_owner);
    g_owner = NULL;
    drain(20);

    /* Part 2b: Closing active OTHER when OWNER is MINIMIZED + DISABLED with hidden owned DLG */
    log_str("=== P2b: Destroy OTHER with minimized disabled OWNER + hidden DLG ===\r\n");
    g_owner = CreateWindowExA(0, "MDPrb", "Own", WS_POPUP | WS_VISIBLE,
                              50, 50, 300, 200, NULL, NULL, hi, NULL);
    g_dlg = CreateWindowExA(0, "MDPrb", "Dlg", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                            120, 120, 200, 120, g_owner, NULL, hi, NULL);
    EnableWindow(g_owner, FALSE);
    SetActiveWindow(g_dlg);
    g_other = CreateWindowExA(0, "MDPrb", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              200, 100, 200, 150, NULL, NULL, hi, NULL);
    SetForegroundWindow(g_other);
    drain(20);
    ShowWindow(g_owner, SW_SHOWMINNOACTIVE);
    drain(20);
    log_state("before destroy other");
    g_log_msgs = 1;
    DestroyWindow(g_other);
    g_other = NULL;
    drain(20);
    g_log_msgs = 0;
    log_state("after destroy other");

    /* Part 3a: SendMessage(OWNER, WM_SYSCOMMAND, SC_RESTORE, 0) while MINIMIZED + DISABLED */
    log_str("=== P3a: WM_SYSCOMMAND SC_RESTORE on minimized disabled OWNER ===\r\n");
    g_log_msgs = 1;
    SendMessageA(g_owner, WM_SYSCOMMAND, SC_RESTORE, 0);
    drain(20);
    g_log_msgs = 0;
    log_state("after SC_RESTORE");

    /* Part 3b: SendMessage(OWNER, WM_NCLBUTTONDBLCLK, HTCAPTION, 0) while MINIMIZED + DISABLED */
    log_str("=== P3b: WM_NCLBUTTONDBLCLK HTCAPTION on minimized disabled OWNER ===\r\n");
    g_log_msgs = 1;
    SendMessageA(g_owner, WM_NCLBUTTONDBLCLK, HTCAPTION, 0);
    drain(20);
    g_log_msgs = 0;
    log_state("after NCLBUTTONDBLCLK");

    /* Part 3c: SetForegroundWindow(OWNER) while MINIMIZED + DISABLED */
    log_str("=== P3c: SetForegroundWindow(OWNER) while minimized disabled ===\r\n");
    g_other = CreateWindowExA(0, "MDPrb", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              200, 100, 200, 150, NULL, NULL, hi, NULL);
    SetForegroundWindow(g_other);
    drain(20);
    g_log_msgs = 1;
    SetForegroundWindow(g_owner);
    drain(20);
    g_log_msgs = 0;
    log_state("after SetForegroundWindow(min disabled)");

    /* Part 3d: ShowWindow(OWNER, SW_RESTORE) while MINIMIZED + DISABLED */
    log_str("=== P3d: ShowWindow(OWNER, SW_RESTORE) while minimized disabled ===\r\n");
    if (!IsIconic(g_owner)) {
        ShowWindow(g_owner, SW_SHOWMINNOACTIVE);
        drain(20);
    }
    SetForegroundWindow(g_other);
    drain(20);
    g_log_msgs = 1;
    ShowWindow(g_owner, SW_RESTORE);
    drain(20);
    g_log_msgs = 0;
    log_state("after ShowWindow(SW_RESTORE)");

    /* Part 3e: SwitchToThisWindow(OWNER, TRUE) while MINIMIZED + DISABLED */
    if (pSwitch) {
        log_str("=== P3e: SwitchToThisWindow(OWNER, TRUE) while minimized disabled ===\r\n");
        ShowWindow(g_owner, SW_SHOWMINNOACTIVE);
        SetForegroundWindow(g_other);
        drain(20);
        g_log_msgs = 1;
        pSwitch(g_owner, TRUE);
        drain(20);
        g_log_msgs = 0;
        log_state("after SwitchToThisWindow");
    }

    /* Part 3f: SetForegroundWindow(OWNER) while NOT minimized, DISABLED, with visible DLG */
    log_str("=== P3f: SetForegroundWindow(OWNER) while restored disabled + visible DLG ===\r\n");
    ShowWindow(g_owner, SW_RESTORE);
    SetForegroundWindow(g_other);
    drain(20);
    g_log_msgs = 1;
    SetForegroundWindow(g_owner);
    drain(20);
    g_log_msgs = 0;
    log_state("after SetForegroundWindow(restored disabled)");

    /* Part 4: Click on restored DISABLED OWNER (at 70,70) while OTHER is active */
    log_str("=== P4: mouse click on restored disabled OWNER ===\r\n");
    SetWindowPos(g_owner, HWND_TOP, 40, 40, 200, 150, SWP_NOACTIVATE);
    SetWindowPos(g_dlg, HWND_TOP, 260, 40, 150, 100, SWP_NOACTIVATE);
    SetWindowPos(g_other, HWND_TOP, 430, 40, 150, 100, 0);
    SetForegroundWindow(g_other);
    drain(20);
    log_state("before click disabled owner");
    g_log_msgs = 1;
    SetCursorPos(100, 100);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    drain(30);
    g_log_msgs = 0;
    log_state("after click disabled owner");

    DestroyWindow(g_other);
    DestroyWindow(g_dlg);
    DestroyWindow(g_owner);
    drain(20);

    log_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
