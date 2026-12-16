#define STRICT
#include <windows.h>
#include <string.h>

static HWND client, first, second;
static HFILE log_file;
static BOOL recording;

static void put(LPCSTR line) {
    _lwrite(log_file, line, lstrlen(line));
}

static LPCSTR label(HWND hwnd) {
    if (hwnd == first && hwnd) return "first";
    if (hwnd == second && hwnd) return "second";
    if (hwnd == client && hwnd) return "client";
    return hwnd ? "other" : "none";
}

static LRESULT CALLBACK frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefFrameProc(hwnd, client, msg, wp, lp);
}

static LRESULT CALLBACK child_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    LPCSTR event = NULL;
    char line[128];
    DWORD active;
    if (recording) {
        switch (msg) {
        case WM_MDIACTIVATE:
            active = SendMessage(client, WM_MDIGETACTIVE, 0, 0);
            wsprintf(line, "%s MDI %u %s %s active=%s\r\n", label(hwnd), wp,
                     label((HWND)LOWORD(lp)), label((HWND)HIWORD(lp)),
                     label((HWND)LOWORD(active)));
            put(line);
            break;
        case WM_CHILDACTIVATE: event = "CHILDACTIVATE"; break;
        case WM_SETFOCUS: event = "SETFOCUS"; break;
        case WM_KILLFOCUS: event = "KILLFOCUS"; break;
        case WM_WINDOWPOSCHANGING: event = "WINDOWPOSCHANGING"; break;
        case WM_WINDOWPOSCHANGED: event = "WINDOWPOSCHANGED"; break;
        }
        if (event) {
            if (msg == WM_CHILDACTIVATE) {
                active = SendMessage(client, WM_MDIGETACTIVE, 0, 0);
                wsprintf(line, "%s %s active=%s\r\n", label(hwnd), event,
                         label((HWND)LOWORD(active)));
            } else {
                wsprintf(line, "%s %s\r\n", label(hwnd), event);
            }
            put(line);
        }
    }
    return DefMDIChildProc(hwnd, msg, wp, lp);
}

static void record_state(void) {
    DWORD active = SendMessage(client, WM_MDIGETACTIVE, 0, 0);
    char line[128];
    wsprintf(line, "active=%s max=%u first-max=%u second-max=%u focus=%s\r\n",
             label((HWND)LOWORD(active)), HIWORD(active),
             (unsigned)IsZoomed(first), (unsigned)IsZoomed(second),
             label(GetFocus()));
    put(line);
}

static void observe(LPCSTR name, UINT operation, HWND target) {
    put(name);
    record_state();
    recording = TRUE;
    SendMessage(client, operation, (WPARAM)target, 0);
    recording = FALSE;
    record_state();
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    WNDCLASS wc;
    CLIENTCREATESTRUCT ccs;
    MDICREATESTRUCT create;
    HWND frame;
    (void)previous;
    (void)cmd;
    (void)show;

    log_file = _lcreat("C:\\PRB\\MDISW.TXT", 0);
    if (log_file == HFILE_ERROR) return 1;

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = frame_proc;
    wc.lpszClassName = "MdiSwitchFrame";
    if (!RegisterClass(&wc)) return 2;
    wc.lpfnWndProc = child_proc;
    wc.lpszClassName = "MdiSwitchChild";
    if (!RegisterClass(&wc)) return 3;

    frame = CreateWindow("MdiSwitchFrame", "Probe", WS_OVERLAPPEDWINDOW,
                         10, 10, 400, 300, NULL, NULL, instance, NULL);
    memset(&ccs, 0, sizeof(ccs));
    ccs.idFirstChild = 100;
    client = CreateWindow("MDICLIENT", "", WS_CHILD | WS_CLIPCHILDREN |
                          WS_VISIBLE, 0, 0, 380, 260, frame, (HMENU)1,
                          instance, (LPSTR)&ccs);
    if (!frame || !client) return 4;
    ShowWindow(frame, SW_SHOW);
    UpdateWindow(frame);
    SetActiveWindow(frame);

    memset(&create, 0, sizeof(create));
    create.szClass = "MdiSwitchChild";
    create.hOwner = instance;
    create.cx = 200;
    create.cy = 150;
    create.szTitle = "First";
    first = (HWND)(UINT)SendMessage(client, WM_MDICREATE, 0, (LPARAM)(LPMDICREATESTRUCT)&create);
    create.szTitle = "Second";
    second = (HWND)(UINT)SendMessage(client, WM_MDICREATE, 0, (LPARAM)(LPMDICREATESTRUCT)&create);
    if (!first || !second || GetActiveWindow() != frame) return 5;

    SendMessage(client, WM_MDIACTIVATE, (WPARAM)first, 0);
    SendMessage(client, WM_MDIMAXIMIZE, (WPARAM)first, 0);
    observe("-- maximize second while first is maximized --\r\n",
            WM_MDIMAXIMIZE, second);
    observe("-- activate first while second is maximized --\r\n",
            WM_MDIACTIVATE, first);
    observe("-- next from first while it is maximized --\r\n",
            WM_MDINEXT, first);
    observe("-- maximize already maximized second --\r\n",
            WM_MDIMAXIMIZE, second);
    SendMessage(client, WM_MDIRESTORE, (WPARAM)second, 0);
    observe("-- activate first from normal second --\r\n",
            WM_MDIACTIVATE, first);
    observe("-- maximize second from normal first --\r\n",
            WM_MDIMAXIMIZE, second);

    put("done\r\n");
    _lclose(log_file);
    DestroyWindow(frame);
    return 0;
}
