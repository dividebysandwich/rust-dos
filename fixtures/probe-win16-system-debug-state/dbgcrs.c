#define STRICT
#include <windows.h>
#include <string.h>

typedef LONG (WINAPI *DebugStateProc)(void);

static DebugStateProc debug_state;
static BOOL menu_seen, dialog_seen;
static LPCSTR dialog_state;
static HWND owner;

static void put(LPCSTR line) {
    HFILE output = _lopen("C:\\PRB\\DBGCRS.TXT", OF_WRITE);
    if (output != HFILE_ERROR) {
        _llseek(output, 0, 2);
        _lwrite(output, line, lstrlen(line));
        _lclose(output);
    }
}

static void record(LPCSTR name) {
    DWORD value = (DWORD)debug_state();
    const DWORD known = SDS_MENU | SDS_SYSMODAL | SDS_NOTASKQUEUE |
                        SDS_DIALOG | SDS_TASKLOCKED;
    char line[128];
    wsprintf(line, "%s known=%02X high-zero=%u other-zero=%u\r\n", name,
             (unsigned)(value & known), (unsigned)(HIWORD(value) == 0),
             (unsigned)((value & ~known) == 0));
    put(line);
}

static void observe_menu(LPCSTR phase) {
    menu_seen = TRUE;
    record(phase);
    WinExec("C:\\PRB\\DBGHELP.EXE menu", SW_HIDE);
    record("menu-after-helper");
}

LRESULT CALLBACK _export frame_proc(HWND hwnd, UINT msg, WPARAM wp,
                                           LPARAM lp) {
    if (msg == WM_INITMENUPOPUP) record("menu-init");
    if (msg == WM_ENTERIDLE && wp == MSGF_MENU && !menu_seen) {
        HWND menu = (HWND)LOWORD(lp);
        observe_menu("menu-owner");
        if (menu) PostMessage(menu, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        PostMessage(hwnd, WM_CANCELMODE, 0, 0);
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

void CALLBACK _export close_box(HWND hwnd, UINT msg, UINT id,
                                       DWORD time) {
    HWND box;
    (void)hwnd;
    (void)msg;
    (void)time;
    if (!dialog_state) {
        KillTimer(NULL, id);
        if (!menu_seen) {
            observe_menu("menu-timer");
        }
        SendMessage(owner, WM_CANCELMODE, 0, 0);
        PostMessage(owner, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        return;
    }
    box = FindWindow("#32770", "Owned Debug Probe Box");
    if (box) {
        KillTimer(NULL, id);
        dialog_seen = TRUE;
        record(dialog_state);
        WinExec("C:\\PRB\\DBGHELP.EXE dialog", SW_HIDE);
        record("dialog-after-helper");
        EndDialog(box, IDOK);
    }
}

static void observe_box(HWND frame, TIMERPROC timer, LPCSTR state, UINT style) {
    dialog_state = state;
    dialog_seen = FALSE;
    SetTimer(NULL, 0, 100, timer);
    MessageBox(frame, "Probe-owned dialog", "Owned Debug Probe Box",
               MB_OK | style);
    put(dialog_seen ? "dialog-observed=1\r\n" : "dialog-observed=0\r\n");
    record("after-dialog");
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    HMODULE user = GetModuleHandle("USER");
    FARPROC named = GetProcAddress(user, "GETSYSTEMDEBUGSTATE");
    FARPROC ordinal = GetProcAddress(user, MAKEINTRESOURCE(231));
    WNDCLASS wc;
    HWND frame;
    HMENU menu;
    TIMERPROC timer;
    UINT menu_timer;
    HFILE output;
    (void)previous;
    (void)cmd;
    (void)show;

    output = _lcreat("C:\\PRB\\DBGCRS.TXT", 0);
    if (output == HFILE_ERROR) return 1;
    _lclose(output);
    put(ordinal && ordinal == named ? "ordinal=name\r\n" : "ordinal!=name\r\n");
    if (!ordinal) {
        put("ordinal-missing\r\ndone\r\n");
        return 2;
    }
    debug_state = (DebugStateProc)ordinal;
    record("entry");

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = frame_proc;
    wc.lpszClassName = "Debug State Probe";
    if (!RegisterClass(&wc)) return 3;
    frame = CreateWindow(wc.lpszClassName, "Owned Debug State Probe",
                         WS_OVERLAPPEDWINDOW, 10, 10, 300, 180,
                         NULL, NULL, instance, NULL);
    if (!frame) return 4;
    owner = frame;
    ShowWindow(frame, SW_SHOW);
    UpdateWindow(frame);
    SetActiveWindow(frame);
    record("normal-window");

    timer = (TIMERPROC)MakeProcInstance((FARPROC)close_box, instance);
    observe_box(frame, timer, "task-modal-dialog", MB_TASKMODAL);
    dialog_state = NULL;

    menu = CreatePopupMenu();
    AppendMenu(menu, MF_STRING, 101, "Owned menu item");
    SetActiveWindow(frame);
    record("before-menu");
    menu_timer = SetTimer(NULL, 0, 250, timer);
    TrackPopupMenu(menu, TPM_LEFTALIGN, 30, 30, 0, frame, NULL);
    if (menu_timer) KillTimer(NULL, menu_timer);
    FreeProcInstance((FARPROC)timer);
    put(menu_seen ? "menu-observed=1\r\n" : "menu-observed=0\r\n");
    record("after-menu");
    DestroyMenu(menu);

    put("done\r\n");
    DestroyWindow(frame);
    return 0;
}
