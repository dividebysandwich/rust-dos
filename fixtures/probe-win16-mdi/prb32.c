#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

#ifndef WM_MDIREFRESHMENU
#define WM_MDIREFRESHMENU 0x0234
#endif

static HWND g_client = NULL;

static LRESULT CALLBACK FrameProc32(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefFrameProcA(hwnd, g_client, msg, wp, lp);
}

static LRESULT CALLBACK ChildProc32(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefMDIChildProcA(hwnd, msg, wp, lp);
}

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    WNDCLASSA wc;
    HMENU hMain, hWin, hAlt, hAltWin, oldm;
    HWND frame;
    CLIENTCREATESTRUCT ccs;
    MDICREATESTRUCTA mcs;
    FILE *f;
    (void)hPrev; (void)lpCmd; (void)nShow;

    f = fopen("C:\\PRB\\PRBMDI32.TXT", "w");
    if (!f) return 1;

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = FrameProc32;
    wc.hInstance = hInst;
    wc.lpszClassName = "PrbMdiFrame32";
    RegisterClassA(&wc);

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = ChildProc32;
    wc.hInstance = hInst;
    wc.lpszClassName = "PrbMdiChild32";
    RegisterClassA(&wc);

    hMain = CreateMenu();
    hWin = CreatePopupMenu();
    AppendMenuA(hWin, MF_STRING, 100, "&Cascade");
    AppendMenuA(hMain, MF_POPUP, (UINT)hWin, "&Window");

    hAlt = CreateMenu();
    hAltWin = CreatePopupMenu();
    AppendMenuA(hAltWin, MF_STRING, 101, "&Tile");
    AppendMenuA(hAlt, MF_POPUP, (UINT)hAltWin, "&AltWin");

    frame = CreateWindowA("PrbMdiFrame32", "Frame32", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          10, 10, 400, 300, NULL, hMain, hInst, NULL);
    ccs.hWindowMenu = hWin;
    ccs.idFirstChild = 500;
    g_client = CreateWindowA("MDICLIENT", "", WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
                             0, 0, 380, 260, frame, (HMENU)1, hInst, &ccs);

    memset(&mcs, 0, sizeof(mcs));
    mcs.szClass = "PrbMdiChild32";
    mcs.szTitle = "C1";
    mcs.hOwner = hInst;
    mcs.cx = 200; mcs.cy = 150;
    SendMessageA(g_client, WM_MDICREATE, 0, (LPARAM)&mcs);
    mcs.szTitle = "C2";
    SendMessageA(g_client, WM_MDICREATE, 0, (LPARAM)&mcs);

    fprintf(f, "w32_handles: hMain=0x%lX hWin=0x%lX hAlt=0x%lX hAltWin=0x%lX\n",
            (unsigned long)hMain, (unsigned long)hWin,
            (unsigned long)hAlt, (unsigned long)hAltWin);
    fprintf(f, "w32_before: win=%d altwin=%d\n", GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    /* (hAlt, NULL) */
    oldm = (HMENU)SendMessageA(g_client, WM_MDISETMENU, (WPARAM)hAlt, 0);
    fprintf(f, "w32_frame_nullwin: oldm=0x%lX cur_eq_alt=%d win=%d altwin=%d\n",
            (unsigned long)oldm, (int)(GetMenu(frame) == hAlt),
            GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    /* (NULL, hAltWin) */
    oldm = (HMENU)SendMessageA(g_client, WM_MDISETMENU, 0, (LPARAM)hAltWin);
    fprintf(f, "w32_nullframe_win: oldm=0x%lX cur_eq_alt=%d win=%d altwin=%d\n",
            (unsigned long)oldm, (int)(GetMenu(frame) == hAlt),
            GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    /* (NULL, NULL) while hAltWin is active */
    oldm = (HMENU)SendMessageA(g_client, WM_MDISETMENU, 0, 0);
    fprintf(f, "w32_both_null: oldm=0x%lX cur_eq_alt=%d win=%d altwin=%d\n",
            (unsigned long)oldm, (int)(GetMenu(frame) == hAlt),
            GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    /* Restore hAltWin, then (hAlt, hWin) [same frame, new win] */
    SendMessageA(g_client, WM_MDISETMENU, 0, (LPARAM)hAltWin);
    oldm = (HMENU)SendMessageA(g_client, WM_MDISETMENU, (WPARAM)hAlt, (LPARAM)hWin);
    fprintf(f, "w32_sameframe_newwin: oldm=0x%lX win=%d altwin=%d\n",
            (unsigned long)oldm, GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    /* (hAlt, NULL) [same frame, NULL win] */
    oldm = (HMENU)SendMessageA(g_client, WM_MDISETMENU, (WPARAM)hAlt, 0);
    fprintf(f, "w32_sameframe_nullwin: oldm=0x%lX win=%d altwin=%d\n",
            (unsigned long)oldm, GetMenuItemCount(hWin), GetMenuItemCount(hAltWin));

    DestroyWindow(frame);
    DestroyMenu(hMain);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
