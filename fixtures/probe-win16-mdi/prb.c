#define STRICT
#include <windows.h>
#include <string.h>

static HFILE g_hf;
static char g_line[256];
static HWND g_client = NULL;
static HWND g_c1 = NULL;
static HWND g_c2 = NULL;
static int g_act_seq = 0;

static void put(LPCSTR s) {
    _lwrite(g_hf, s, lstrlen(s));
}

static LPCSTR tag_hwnd(HWND h) {
    if (h == NULL) return "0";
    if (h == g_c1) return "c1";
    if (h == g_c2) return "c2";
    return "other";
}

LRESULT CALLBACK FrameProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefFrameProc(hwnd, g_client, msg, wp, lp);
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
    HMENU oldm;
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

    hMainMenu = CreateMenu();
    hWinMenu = CreatePopupMenu();
    AppendMenu(hMainMenu, MF_POPUP, (UINT)hWinMenu, "&Window");

    hAltMenu = CreateMenu();
    hAltWinMenu = CreatePopupMenu();
    AppendMenu(hAltMenu, MF_POPUP, (UINT)hAltWinMenu, "&AltWin");

    frame = CreateWindow("PrbMdiFrame", "Frame",
                         WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                         10, 10, 400, 300, NULL, hMainMenu, hInst, NULL);
    ShowWindow(frame, SW_SHOW);
    UpdateWindow(frame);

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

    oldm = (HMENU)(UINT)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hAltMenu, hAltWinMenu));
    wsprintf(g_line, "setmenu_swap: ret_eq_main=%d cur_eq_alt=%d\r\n",
             (int)(oldm == hMainMenu), (int)(GetMenu(frame) == hAltMenu));
    put(g_line);

    oldm = (HMENU)(UINT)SendMessage(g_client, WM_MDISETMENU, 1, 0);
    wsprintf(g_line, "setmenu_refresh: ret_eq_alt=%d cur_eq_alt=%d\r\n",
             (int)(oldm == hAltMenu), (int)(GetMenu(frame) == hAltMenu));
    put(g_line);

    oldm = (HMENU)(UINT)SendMessage(g_client, WM_MDISETMENU, 0, MAKELPARAM(hMainMenu, hWinMenu));
    wsprintf(g_line, "setmenu_back: ret_eq_alt=%d cur_eq_main=%d\r\n",
             (int)(oldm == hAltMenu), (int)(GetMenu(frame) == hMainMenu));
    put(g_line);

    put("-- destroy c2 --\r\n");
    SendMessage(g_client, WM_MDIDESTROY, (WPARAM)g_c2, 0);
    r = (DWORD)SendMessage(g_client, WM_MDIGETACTIVE, 0, 0);
    wsprintf(g_line, "getactive_after_destroy_c2: active=%s zoom=%u\r\n", tag_hwnd((HWND)LOWORD(r)), (unsigned)HIWORD(r));
    put(g_line);

    DestroyWindow(frame);
    DestroyMenu(hAltMenu);
    put("done\r\n");
    _lclose(g_hf);
    return 0;
}
