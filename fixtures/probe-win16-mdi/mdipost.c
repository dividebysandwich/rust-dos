#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define POST_DONE (WM_USER + 1)
#ifndef WM_MDIREFRESHMENU
#define WM_MDIREFRESHMENU 0x0234
#endif

static HWND client;

static LRESULT CALLBACK frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefFrameProcA(hwnd, client, msg, wp, lp);
}

static LRESULT CALLBACK child_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefMDIChildProcA(hwnd, msg, wp, lp);
}

static const char *menu_tag(HMENU menu, HMENU frame, HMENU window,
                            HMENU alternate_frame, HMENU alternate_window) {
    if (!menu) return "none";
    if (menu == frame) return "frame";
    if (menu == window) return "window";
    if (menu == alternate_frame) return "alternate-frame";
    if (menu == alternate_window) return "alternate-window";
    return (UINT_PTR)menu == 2 ? "refresh-flag" : "other";
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    WNDCLASSA wc;
    CLIENTCREATESTRUCT ccs;
    MDICREATESTRUCTA create;
    HWND frame;
    HMENU frame_menu, window_menu, alternate_frame, alternate_window;
    MSG msg;
    FILE *log;
    unsigned count = 0;
    (void)previous;
    (void)cmd;
    (void)show;

    log = fopen("C:\\PRB\\MDIPOST.TXT", "w");
    if (!log) return 1;
    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = frame_proc;
    wc.lpszClassName = "MdiPost32Frame";
    if (!RegisterClassA(&wc)) return 2;
    wc.lpfnWndProc = child_proc;
    wc.lpszClassName = "MdiPost32Child";
    if (!RegisterClassA(&wc)) return 3;

    frame_menu = CreateMenu();
    window_menu = CreatePopupMenu();
    alternate_frame = CreatePopupMenu();
    alternate_window = CreatePopupMenu();
    AppendMenuA(window_menu, MF_STRING, 101, "Control");
    AppendMenuA(frame_menu, MF_POPUP, (UINT_PTR)window_menu, "Window");
    AppendMenuA(frame_menu, MF_POPUP, (UINT_PTR)alternate_frame, "Alternate Frame");
    AppendMenuA(frame_menu, MF_POPUP, (UINT_PTR)alternate_window, "Alternate Window");
    frame = CreateWindowA("MdiPost32Frame", "Probe", WS_OVERLAPPEDWINDOW,
                          10, 10, 400, 300, NULL, frame_menu, instance, NULL);
    memset(&ccs, 0, sizeof(ccs));
    ccs.hWindowMenu = window_menu;
    ccs.idFirstChild = 500;
    client = CreateWindowA("MDICLIENT", "", WS_CHILD | WS_CLIPCHILDREN |
                           WS_VISIBLE, 0, 0, 380, 260, frame, (HMENU)1,
                           instance, &ccs);
    if (!frame || !client) return 4;
    ShowWindow(frame, SW_SHOW);

    memset(&create, 0, sizeof(create));
    create.szClass = "MdiPost32Child";
    create.szTitle = "Owned Child";
    create.hOwner = instance;
    create.cx = 200;
    create.cy = 150;
    if (!SendMessageA(client, WM_MDICREATE, 0, (LPARAM)&create)) return 5;
    RemoveMenu(window_menu, 500, MF_BYCOMMAND);
    fprintf(log, "before child=%d menu=%d\n",
            GetMenuState(window_menu, 500, MF_BYCOMMAND) != (UINT)-1,
            GetMenu(frame) == frame_menu);
    if (WinExec("C:\\PRB\\MDISEND.EXE", SW_HIDE) < 32) return 6;

    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        if (msg.hwnd == frame && msg.message == POST_DONE) {
            fprintf(log, "posted=%lu received=%u\n", (unsigned long)msg.wParam, count);
            break;
        }
        if (msg.hwnd == client && (msg.message == WM_MDISETMENU ||
                                   msg.message == WM_MDIREFRESHMENU)) {
            ++count;
            fprintf(log, "received msg=%04x wp_hi=%u wp_lo=%s lp=%s\n",
                    msg.message, HIWORD(msg.wParam),
                    menu_tag((HMENU)(UINT_PTR)LOWORD(msg.wParam), frame_menu,
                             window_menu, alternate_frame, alternate_window),
                    menu_tag((HMENU)msg.lParam, frame_menu, window_menu,
                             alternate_frame, alternate_window));
            DispatchMessageA(&msg);
            fprintf(log, "after child=%d menu=%d\n",
                    GetMenuState(window_menu, 500, MF_BYCOMMAND) != (UINT)-1,
                    GetMenu(frame) == frame_menu);
            RemoveMenu(window_menu, 500, MF_BYCOMMAND);
            SendMessageA(client, msg.message, msg.wParam, msg.lParam);
            fprintf(log, "sent tuple child=%d menu=%d\n",
                    GetMenuState(window_menu, 500, MF_BYCOMMAND) != (UINT)-1,
                    GetMenu(frame) == frame_menu);
            RemoveMenu(window_menu, 500, MF_BYCOMMAND);
        } else {
            DispatchMessageA(&msg);
        }
    }

    fputs("done\n", log);
    fclose(log);
    DestroyWindow(frame);
    return 0;
}
