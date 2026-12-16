#define STRICT
#include <windows.h>
#include <string.h>

#ifndef WM_MDIREFRESHMENU
#define WM_MDIREFRESHMENU 0x0234
#endif

static HFILE g_hf;
static char g_line[256];
static HWND g_client = NULL;
static HWND g_c1 = NULL;
static HWND g_c2 = NULL;
static HWND g_plain = NULL;
static WNDPROC g_old_client = NULL;
static int g_act_seq = 0;
static int g_log_client = 0;

static void put(LPCSTR s) {
    _lwrite(g_hf, s, lstrlen(s));
}

static LPCSTR tag_hwnd(HWND h) {
    if (h == NULL) return "0";
    if (h == g_c1) return "c1";
    if (h == g_c2) return "c2";
    if (h == g_plain) return "plain";
    return "other";
}

static void pump(void) {
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

LRESULT CALLBACK FrameProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefFrameProc(hwnd, g_client, msg, wp, lp);
}

LRESULT CALLBACK PlainProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_MDIACTIVATE || msg == WM_MDIGETACTIVE ||
        msg == WM_MDISETMENU || msg == WM_MDIREFRESHMENU) {
        wsprintf(g_line, "plain_msg: msg=0x%04X wp=%u lo=%u hi=%u\r\n",
                 (unsigned)msg, (unsigned)wp, (unsigned)LOWORD(lp), (unsigned)HIWORD(lp));
        put(g_line);
        return 0x12345678L;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

LRESULT CALLBACK ClientSubProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (g_log_client && (msg == WM_MDISETMENU || msg == WM_MDIREFRESHMENU || msg == WM_MDIACTIVATE)) {
        wsprintf(g_line, "client_sub: msg=0x%04X wp=%u lo=%u hi=%u\r\n",
                 (unsigned)msg, (unsigned)wp, (unsigned)LOWORD(lp), (unsigned)HIWORD(lp));
        put(g_line);
    }
    return CallWindowProc(g_old_client, hwnd, msg, wp, lp);
}

LRESULT CALLBACK ChildProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_MDIACTIVATE) {
        HWND lo = (HWND)LOWORD(lp);
        HWND hi = (HWND)HIWORD(lp);
        g_act_seq++;
        wsprintf(g_line, "act%d: self=%s wp=%u lo=%s hi=%s same_lo=%d same_hi=%d\r\n",
                 g_act_seq,
                 tag_hwnd(hwnd),
                 (unsigned)wp,
                 tag_hwnd(lo),
                 tag_hwnd(hi),
                 (int)(lo == hwnd),
                 (int)(hi == hwnd));
        put(g_line);
    }
    return DefMDIChildProc(hwnd, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    WNDCLASS wc;
    HMENU hMainMenu, hWinMenu, hAltMenu, hAltWinMenu;
    HWND frame;
    CLIENTCREATESTRUCT ccs;
    MDICREATESTRUCT mcs;
    DWORD r;
    LRESULT lr;
    HMENU oldm;
    BOOL pok;
    (void)hPrev;
    (void)lpCmd;
    (void)nShow;

    g_hf = _lcreat("C:\\PRB\\PRBMDI.TXT", 0);
    if (g_hf == HFILE_ERROR) return 1;

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = FrameProc;
    wc.hInstance = hInst;
    wc.lpszClassName = "PrbMdiFrame";
    RegisterClass(&wc);

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = ChildProc;
    wc.hInstance = hInst;
    wc.lpszClassName = "PrbMdiChild";
    RegisterClass(&wc);

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = PlainProc;
    wc.hInstance = hInst;
    wc.lpszClassName = "PrbPlain";
    RegisterClass(&wc);

    hMainMenu = CreateMenu();
    hWinMenu = CreatePopupMenu();
    AppendMenu(hWinMenu, MF_STRING, 100, "&Cascade");
    AppendMenu(hMainMenu, MF_POPUP, (UINT)hWinMenu, "&Window");

    hAltMenu = CreateMenu();
    hAltWinMenu = CreatePopupMenu();
    AppendMenu(hAltWinMenu, MF_STRING, 101, "&Tile");
    AppendMenu(hAltMenu, MF_POPUP, (UINT)hAltWinMenu, "&AltWin");

    frame = CreateWindow("PrbMdiFrame", "Frame",
                         WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                         10, 10, 400, 300, NULL, hMainMenu, hInst, NULL);
    ShowWindow(frame, SW_SHOW);
    UpdateWindow(frame);

    g_plain = CreateWindow("PrbPlain", "Plain", WS_OVERLAPPEDWINDOW,
                           0, 0, 100, 100, NULL, NULL, hInst, NULL);
    wsprintf(g_line, "plain_hwnd_nz=%d\r\n", (int)(g_plain != NULL));
    put(g_line);

    ccs.hWindowMenu = hWinMenu;
    ccs.idFirstChild = 500;
    g_client = CreateWindow("MDICLIENT", "",
                            WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
                            0, 0, 380, 260, frame, (HMENU)1, hInst, (LPSTR)&ccs);

    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_empty: lo=%u hi=%u\r\n", (unsigned)LOWORD(r), (unsigned)HIWORD(r));
    put(g_line);

    memset(&mcs, 0, sizeof(mcs));
    mcs.szClass = "PrbMdiChild";
    mcs.szTitle = "C1";
    mcs.hOwner = hInst;
    mcs.x = 0; mcs.y = 0; mcs.cx = 200; mcs.cy = 150;
    put("-- create c1 --\r\n");
    g_c1 = (HWND)(UINT)SendMessage(g_client, WM_MDICREATE, 0, (LPARAM)(LPMDICREATESTRUCT)&mcs);

    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_c1_norm: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    SendMessage(g_client, WM_MDIMAXIMIZE, (WPARAM)g_c1, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_c1_max: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    SendMessage(g_client, WM_MDIRESTORE, (WPARAM)g_c1, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_c1_rest: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    mcs.szTitle = "C2";
    put("-- create c2 --\r\n");
    g_c2 = (HWND)(UINT)SendMessage(g_client, WM_MDICREATE, 0, (LPARAM)(LPMDICREATESTRUCT)&mcs);

    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_c2_norm: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    put("-- activate c1 --\r\n");
    SendMessage(g_client, WM_MDIACTIVATE, (WPARAM)g_c1, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_after_act_c1: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    put("-- maximize c1 then activate c2 --\r\n");
    SendMessage(g_client, WM_MDIMAXIMIZE, (WPARAM)g_c1, 0);
    SendMessage(g_client, WM_MDIACTIVATE, (WPARAM)g_c2, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_c2_zoomed: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    wsprintf(g_line, "w16_handles: hMain=0x%04X hWin=0x%04X hAlt=0x%04X hAltWin=0x%04X\r\n",
             (unsigned)hMainMenu, (unsigned)hWinMenu, (unsigned)hAltMenu, (unsigned)hAltWinMenu);
    put(g_line);
    /* Menu counts before swap: hWinMenu has Cascade + sep + C1 + C2 (4), hAltWinMenu has Tile (1). */
    wsprintf(g_line, "menus_before: win=%d altwin=%d\r\n",
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);

    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hAltMenu, hAltWinMenu));
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_swap: raw=0x%08lX ret_eq_main=%d cur_eq_alt=%d win=%d altwin=%d\r\n",
             r, (int)(oldm == hMainMenu), (int)(GetMenu(frame) == hAltMenu),
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);

    /* Remove one child item from hAltWinMenu (4->3), then WM_MDISETMENU(2, non-zero lp) refreshes (3->6) without swapping. */
    RemoveMenu(hAltWinMenu, 2, MF_BYPOSITION);
    wsprintf(g_line, "after_remove_altwin: altwin=%d\r\n", GetMenuItemCount(hAltWinMenu));
    put(g_line);
    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 2, MAKELPARAM(hMainMenu, hWinMenu));
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_refresh_w2: raw=0x%08lX ret_eq_alt=%d cur_eq_alt=%d win=%d altwin=%d\r\n",
             r, (int)(oldm == hAltMenu), (int)(GetMenu(frame) == hAltMenu),
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);

    /* Partial-NULL: frame=0, window=hWinMenu */
    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(0, hWinMenu));
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_win_only: raw=0x%08lX ret_zero=%d ret_eq_alt=%d cur_eq_alt=%d win=%d altwin=%d\r\n",
             r, (int)(oldm == NULL), (int)(oldm == hAltMenu), (int)(GetMenu(frame) == hAltMenu),
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);

    /* Remove one child item from hWinMenu (4->3), then WM_MDIREFRESHMENU (0x0234) refreshes (3->6). */
    RemoveMenu(hWinMenu, 2, MF_BYPOSITION);
    wsprintf(g_line, "after_remove_win: win=%d\r\n", GetMenuItemCount(hWinMenu));
    put(g_line);
    g_old_client = (WNDPROC)SetWindowLong(g_client, GWL_WNDPROC, (LONG)ClientSubProc);
    g_log_client = 1;
    r = (DWORD)SendMessage(g_client, WM_MDIREFRESHMENU, 0, 0);
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "refresh_0234: raw=0x%08lX ret_zero=%d ret_eq_alt=%d win=%d\r\n",
             r, (int)(oldm == NULL), (int)(oldm == hAltMenu), GetMenuItemCount(hWinMenu));
    put(g_line);

    /* Partial-NULL: frame=hMainMenu, window=0, followed by refresh to see if window_menu was cleared to NULL. */
    g_log_client = 0;
    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, 0));
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_frame_only: raw=0x%08lX ret_eq_alt=%d cur_eq_main=%d win=%d altwin=%d\r\n",
             r, (int)(oldm == hAltMenu), (int)(GetMenu(frame) == hMainMenu),
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);
    SendMessage(g_client, WM_MDIREFRESHMENU, 0, 0);
    wsprintf(g_line, "after_frame_only_refresh: win=%d altwin=%d\r\n",
             GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);

    /* Both NULL: WM_MDISETMENU(0, 0) */
    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 0, 0);
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_both_null: raw=0x%08lX ret_zero=%d ret_eq_main=%d cur_eq_main=%d win=%d\r\n",
             r, (int)(oldm == NULL), (int)(oldm == hMainMenu), (int)(GetMenu(frame) == hMainMenu),
             GetMenuItemCount(hWinMenu));
    put(g_line);

    /* Restore hWinMenu, then test WM_MDISETMENU(0, 0) while hWinMenu is active. */
    SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(0, hWinMenu));
    wsprintf(g_line, "before_both_null_active: win=%d\r\n", GetMenuItemCount(hWinMenu));
    put(g_line);
    r = (DWORD)SendMessage(g_client, WM_MDISETMENU, 0, 0);
    oldm = (HMENU)LOWORD(r);
    wsprintf(g_line, "setmenu_both_null_active: raw=0x%08lX ret_eq_main=%d win=%d\r\n",
             r, (int)(oldm == hMainMenu), GetMenuItemCount(hWinMenu));
    put(g_line);

    /* Same frame_menu (hMainMenu) with different window_menu (hAltWinMenu), then with window_menu=0. */
    oldm = (HMENU)(UINT)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, hAltWinMenu));
    wsprintf(g_line, "setmenu_same_frame_newwin: ret_eq_main=%d win=%d altwin=%d\r\n",
             (int)(oldm == hMainMenu), GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);
    oldm = (HMENU)(UINT)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, 0));
    wsprintf(g_line, "setmenu_same_frame_nullwin: ret_eq_main=%d win=%d altwin=%d\r\n",
             (int)(oldm == hMainMenu), GetMenuItemCount(hWinMenu), GetMenuItemCount(hAltWinMenu));
    put(g_line);
    SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(0, hWinMenu));

    /* Non-MDI plain window tests with valid and zero handles. */
    put("-- plain window --\r\n");
    lr = SendMessage(g_plain, WM_MDIACTIVATE, 1, MAKELPARAM(g_c1, g_c2));
    wsprintf(g_line, "plain_send_act_valid_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDIACTIVATE, 0, 0);
    wsprintf(g_line, "plain_send_act_zero_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDIGETACTIVE, 3, MAKELPARAM(4, 5));
    wsprintf(g_line, "plain_send_get_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, hWinMenu));
    wsprintf(g_line, "plain_send_set_valid_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDISETMENU, 1, 0);
    wsprintf(g_line, "plain_send_set_ref_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDISETMENU, 0, 0);
    wsprintf(g_line, "plain_send_set_zero_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    lr = SendMessage(g_plain, WM_MDIREFRESHMENU, 8, MAKELPARAM(9, 10));
    wsprintf(g_line, "plain_send_ref_ret=0x%08lX\r\n", (unsigned long)lr);
    put(g_line);
    pok = PostMessage(g_plain, WM_MDIACTIVATE, 1, MAKELPARAM(g_c1, g_c2));
    wsprintf(g_line, "plain_post_act_valid_ok=%d\r\n", (int)pok);
    put(g_line);
    pump();

    /* PostMessage to client: WM_MDISETMENU, WM_MDIREFRESHMENU, WM_MDIGETACTIVE */
    {
        MSG pm;
        pok = PostMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hAltMenu, hAltWinMenu));
        wsprintf(g_line, "client_post_setmenu_ok=%d\r\n", (int)pok);
        put(g_line);
        if (PeekMessage(&pm, g_client, WM_MDISETMENU, WM_MDISETMENU, PM_REMOVE)) {
            wsprintf(g_line, "peek_setmenu: wp=%u lo_eq_alt=%d hi_eq_altwin=%d\r\n",
                     (unsigned)pm.wParam, (int)((HMENU)LOWORD(pm.lParam) == hAltMenu),
                     (int)((HMENU)HIWORD(pm.lParam) == hAltWinMenu));
            put(g_line);
            DispatchMessage(&pm);
            wsprintf(g_line, "after_dispatch_setmenu: cur_eq_alt=%d\r\n", (int)(GetMenu(frame) == hAltMenu));
            put(g_line);
            SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, hWinMenu));
        }
        RemoveMenu(hWinMenu, 500, MF_BYCOMMAND);
        wsprintf(g_line, "before_post_w1: win=%d\r\n", GetMenuItemCount(hWinMenu));
        put(g_line);
        pok = PostMessage(g_client, WM_MDISETMENU, 1, MAKELPARAM(hAltMenu, hAltWinMenu));
        wsprintf(g_line, "client_post_setmenu_w1_ok=%d\r\n", (int)pok);
        put(g_line);
        if (PeekMessage(&pm, g_client, 0, 0, PM_REMOVE)) {
            wsprintf(g_line, "peek_setmenu_w1: msg=0x%04X wp=%u lo_eq_alt=%d hi_eq_altwin=%d\r\n",
                     (unsigned)pm.message, (unsigned)pm.wParam,
                     (int)((HMENU)LOWORD(pm.lParam) == hAltMenu),
                     (int)((HMENU)HIWORD(pm.lParam) == hAltWinMenu));
            put(g_line);
            g_log_client = 1;
            DispatchMessage(&pm);
            g_log_client = 0;
            wsprintf(g_line, "after_dispatch_setmenu_w1: cur_eq_main=%d win=%d\r\n",
                     (int)(GetMenu(frame) == hMainMenu), GetMenuItemCount(hWinMenu));
            put(g_line);
        }
        RemoveMenu(hWinMenu, 500, MF_BYCOMMAND);
        wsprintf(g_line, "before_post_ref: win=%d\r\n", GetMenuItemCount(hWinMenu));
        put(g_line);
        pok = PostMessage(g_client, WM_MDIREFRESHMENU, 0, 0);
        wsprintf(g_line, "client_post_ref_ok=%d\r\n", (int)pok);
        put(g_line);
        if (PeekMessage(&pm, g_client, 0, 0, PM_REMOVE)) {
            wsprintf(g_line, "peek_ref: msg=0x%04X wp=%u lo=%u hi=%u\r\n",
                     (unsigned)pm.message, (unsigned)pm.wParam,
                     (unsigned)LOWORD(pm.lParam), (unsigned)HIWORD(pm.lParam));
            put(g_line);
            g_log_client = 1;
            DispatchMessage(&pm);
            g_log_client = 0;
            wsprintf(g_line, "after_dispatch_ref: cur_eq_main=%d win=%d\r\n",
                     (int)(GetMenu(frame) == hMainMenu), GetMenuItemCount(hWinMenu));
            put(g_line);
        }
        pok = PostMessage(g_client, WM_MDIGETACTIVE, 0, 0);
        wsprintf(g_line, "client_post_get_ok=%d\r\n", (int)pok);
        put(g_line);
        pump();
    }

    /* PostMessage to client and directly to child. */
    put("-- postmessage --\r\n");
    pok = PostMessage(g_client, WM_MDIACTIVATE, (WPARAM)g_c1, 0);
    wsprintf(g_line, "client_post_act_ok=%d\r\n", (int)pok);
    put(g_line);
    pok = PostMessage(g_c1, WM_MDIACTIVATE, 1, MAKELPARAM(g_c1, g_c2));
    wsprintf(g_line, "child_post_act_ok=%d\r\n", (int)pok);
    put(g_line);
    pump();
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_after_post_c1: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    /* Keep ClientSubProc logging during WM_MDIDESTROY to see internal menu refresh messages. */
    g_log_client = 1;
    put("-- destroy c2 --\r\n");
    SendMessage(g_client, WM_MDIDESTROY, (WPARAM)g_c2, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_after_destroy_c2: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    put("-- destroy c1 (last) --\r\n");
    SendMessage(g_client, WM_MDIDESTROY, (WPARAM)g_c1, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_after_destroy_c1: lo=%u hi=%u\r\n", (unsigned)LOWORD(r), (unsigned)HIWORD(r));
    put(g_line);
    g_log_client = 0;
    SetWindowLong(g_client, GWL_WNDPROC, (LONG)g_old_client);

    DestroyWindow(g_plain);
    DestroyWindow(frame);
    DestroyMenu(hAltMenu);
    put("done\r\n");
    _lclose(g_hf);
    return 0;
}
