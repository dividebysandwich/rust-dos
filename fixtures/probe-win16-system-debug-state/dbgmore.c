#define STRICT
#include <windows.h>
#include <string.h>

#define SAMPLE_DIRECT (WM_USER + 1)
#define SAMPLE_POSTED (WM_USER + 2)
#ifndef WM_EXITMENULOOP
#define WM_EXITMENULOOP 0x0212
#endif

typedef LONG (WINAPI *DebugStateProc)(void);

static DebugStateProc debug_state;
static HWND first, second;
static unsigned direct_seen, posted_seen, pointer_seen;
static BOOL modal_dialog, menu_seen, menu_exit_seen;

static void put(LPCSTR line) {
    HFILE out = _lopen("C:\\PRB\\DBGMORE.TXT", OF_WRITE);
    if (out != HFILE_ERROR) {
        _llseek(out, 0, 2);
        _lwrite(out, line, lstrlen(line));
        _lclose(out);
    }
}

static LPCSTR label(HWND hwnd) {
    if (!hwnd) return "none";
    if (hwnd == first) return "first";
    if (hwnd == second) return "second";
    return "other";
}

static void record(LPCSTR phase) {
    char text[96];
    wsprintf(text, "%s known=%02X\r\n", phase,
             (unsigned)((DWORD)debug_state() & 0x001f));
    put(text);
}

static void set_modal(LPCSTR phase, HWND hwnd) {
    char text[160];
    HWND previous = SetSysModalWindow(hwnd);
    wsprintf(text, "%s previous=%s current=%s active=%s focus=%s\r\n",
             phase, label(previous), label(GetSysModalWindow()),
             label(GetActiveWindow()), label(GetFocus()));
    put(text);
    record("debug-state");
}

static void sample_delivery(int offset) {
    MSG msg;
    POINT pt;
    DWORD start;
    char text[160];
    SetActiveWindow(second);
    SetFocus(second);
    direct_seen = posted_seen = pointer_seen = 0;
    SendMessage(second, SAMPLE_DIRECT, 0, 0);
    PostMessage(second, SAMPLE_POSTED, 0, 0);
    pt.x = offset;
    pt.y = offset;
    ClientToScreen(second, &pt);
    SetCursorPos(pt.x, pt.y);
    start = GetTickCount();
    do {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessage(&msg);
        }
    } while (GetTickCount() - start < 150);
    wsprintf(text,
             "delivery active=%s focus=%s enabled=%u direct=%u posted=%u pointer=%u\r\n",
             label(GetActiveWindow()), label(GetFocus()),
             (unsigned)IsWindowEnabled(second), direct_seen, posted_seen,
             (unsigned)(pointer_seen != 0));
    put(text);
}

LRESULT CALLBACK _export frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (hwnd == second) {
        if (msg == SAMPLE_DIRECT) ++direct_seen;
        if (msg == SAMPLE_POSTED) ++posted_seen;
        if (msg == WM_MOUSEMOVE) ++pointer_seen;
    }
    if (msg == WM_INITMENUPOPUP) record("menu-init");
    if (msg == WM_ENTERIDLE && wp == MSGF_MENU && !menu_seen) {
        HWND menu = (HWND)LOWORD(lp);
        menu_seen = TRUE;
        record("menu-idle");
        if (menu) PostMessage(menu, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        PostMessage(hwnd, WM_CANCELMODE, 0, 0);
    }
    if (msg == WM_EXITMENULOOP) {
        menu_exit_seen = TRUE;
        record("menu-exit");
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

void CALLBACK _export close_menu(HWND hwnd, UINT msg, UINT id, DWORD time) {
    (void)hwnd;
    (void)msg;
    (void)time;
    KillTimer(NULL, id);
    if (!menu_seen) {
        menu_seen = TRUE;
        record("menu-timer");
    }
    SendMessage(second, WM_CANCELMODE, 0, 0);
    PostMessage(second, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
}

BOOL CALLBACK _export dialog_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    (void)wp;
    (void)lp;
    if (msg == WM_INITDIALOG) {
        record(modal_dialog ? "modal-init" : "modeless-init");
        if (modal_dialog) PostMessage(hwnd, WM_CLOSE, 0, 0);
        return TRUE;
    }
    if (msg == WM_CLOSE && modal_dialog) {
        record("modal-close");
        EndDialog(hwnd, 1);
        return TRUE;
    }
    if (msg == WM_DESTROY) record(modal_dialog ? "modal-destroy" :
                                                 "modeless-destroy");
    return FALSE;
}

#pragma pack(push, 1)
static const struct {
    DWORD style;
    BYTE items;
    short x, y, width, height;
    BYTE menu, class_name;
    char title[13];
} template = {
    WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
    0, 10, 10, 100, 40, 0, 0, "Owned dialog"
};
#pragma pack(pop)

static void dialog_cases(HINSTANCE instance) {
    DLGPROC proc = (DLGPROC)MakeProcInstance((FARPROC)dialog_proc, instance);
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof(template));
    void FAR *data = GlobalLock(memory);
    HWND dialog = CreateDialogIndirect(instance, &template, second, proc);
    if (dialog) {
        SetActiveWindow(dialog);
        record("modeless-active");
        DestroyWindow(dialog);
    }
    put(dialog ? "modeless-created=1\r\n" : "modeless-created=0\r\n");
    if (data) {
        _fmemcpy(data, &template, sizeof(template));
        GlobalUnlock(memory);
        modal_dialog = TRUE;
        DialogBoxIndirect(instance, memory, second, proc);
        modal_dialog = FALSE;
    }
    record("after-modal");
    FreeProcInstance((FARPROC)proc);
    GlobalFree(memory);
}

static int peer(HINSTANCE instance) {
    HWND owner = FindWindow("Debug Boundary Probe", "Owned First");
    HWND window = CreateWindow("STATIC", "Owned Peer", WS_OVERLAPPEDWINDOW,
                               30, 30, 200, 120, NULL, NULL, instance, NULL);
    char text[96];
    ShowWindow(window, SW_SHOW);
    SetActiveWindow(window);
    SetFocus(window);
    wsprintf(text, "peer modal-owner=%u active=%u focus=%u\r\n",
             (unsigned)(owner && GetSysModalWindow() == owner),
             (unsigned)(window && GetActiveWindow() == window),
             (unsigned)(window && GetFocus() == window));
    put(text);
    record("peer");
    DestroyWindow(window);
    return 0;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    HMODULE user = GetModuleHandle("USER");
    WNDCLASS wc;
    HMENU menu;
    TIMERPROC timer;
    UINT timer_id;
    HFILE out;
    (void)previous;
    (void)show;
    debug_state = (DebugStateProc)GetProcAddress(user, MAKEINTRESOURCE(231));
    if (!debug_state) return 1;
    if (cmd && *cmd) return peer(instance);

    out = _lcreat("C:\\PRB\\DBGMORE.TXT", 0);
    if (out == HFILE_ERROR) return 2;
    _lclose(out);
    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = frame_proc;
    wc.lpszClassName = "Debug Boundary Probe";
    if (!RegisterClass(&wc)) return 3;
    first = CreateWindow(wc.lpszClassName, "Owned First", WS_OVERLAPPEDWINDOW,
                         10, 10, 220, 160, NULL, NULL, instance, NULL);
    second = CreateWindow(wc.lpszClassName, "Owned Second", WS_OVERLAPPEDWINDOW,
                          250, 10, 220, 160, NULL, NULL, instance, NULL);
    if (!first || !second || GetSysModalWindow()) return 4;
    ShowWindow(first, SW_SHOW);
    ShowWindow(second, SW_SHOW);
    sample_delivery(10);
    set_modal("set-first", first);
    sample_delivery(30);
    WinExec("C:\\PRB\\DBGMORE.EXE peer", SW_HIDE);
    set_modal("replace-second", second);
    set_modal("clear", NULL);

    set_modal("set-before-destroy", first);
    DestroyWindow(first);
    record("after-destroy");
    set_modal("clear-after-destroy", NULL);
    set_modal("set-stale", first);
    set_modal("clear-after-stale", NULL);

    dialog_cases(instance);
    SetActiveWindow(second);
    record("before-menu");
    timer = (TIMERPROC)MakeProcInstance((FARPROC)close_menu, instance);
    timer_id = SetTimer(NULL, 0, 250, timer);
    menu = CreatePopupMenu();
    AppendMenu(menu, MF_STRING, 101, "Owned menu item");
    TrackPopupMenu(menu, TPM_LEFTALIGN, 270, 30, 0, second, NULL);
    if (timer_id) KillTimer(NULL, timer_id);
    FreeProcInstance((FARPROC)timer);
    put(menu_exit_seen ? "exit-message=1\r\n" : "exit-message=0\r\n");
    record("after-menu");
    DestroyMenu(menu);

    put("done\r\n");
    DestroyWindow(second);
    return 0;
}
