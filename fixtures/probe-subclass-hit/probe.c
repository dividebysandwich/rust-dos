/* In the guest only, click a child whose subclass can override the
 * standard static control or group box's transparent hit test. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND root, child, behind;
static WNDPROC original;
static unsigned queried;
static int claim;

static char tag(HWND w)
{
    if (w == child) return 'C';
    if (w == root) return 'P';
    if (w == behind) return 'B';
    return '?';
}

static LRESULT CALLBACK observe(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCHITTEST) {
        queried++;
        if (claim) return HTCLIENT;
    }
    return CallWindowProcA(original, w, msg, wp, lp);
}

static LRESULT CALLBACK parent(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_DRAWITEM) return TRUE;
    return DefWindowProcA(w, msg, wp, lp);
}

static void drain(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        if (m.message == WM_LBUTTONDOWN || m.message == WM_LBUTTONUP)
            fprintf(out, "%s %c queried %d\n",
                    m.message == WM_LBUTTONDOWN ? "down" : "up",
                    tag(m.hwnd), queried != 0);
        DispatchMessageA(&m);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc = {0};
    int group, sibling, mode;
    out = fopen("C:\\PROBE.TXT", "w");
    if (!out) return 1;
    wc.lpfnWndProc = parent;
    wc.hInstance = inst;
    wc.lpszClassName = "Probe";
    if (!RegisterClassA(&wc)) return 2;
    root = CreateWindowA("Probe", "Probe", WS_POPUP | WS_VISIBLE,
                         20, 20, 320, 240, NULL, NULL, inst, NULL);
    if (!root) return 3;
    SetForegroundWindow(root);
    for (group = 0; group < 2; group++) {
        for (sibling = 0; sibling < 2; sibling++) {
            if (sibling) {
                behind = CreateWindowA("Probe", "", WS_VISIBLE | WS_CHILD,
                         20, 20, 180, 90, root, (HMENU)2, inst, NULL);
                if (!behind) return 4;
            }
            child = CreateWindowA(group ? "BUTTON" : "STATIC", "",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP |
                    (group ? BS_GROUPBOX : SS_OWNERDRAW),
                    20, 20, 180, 90, root, (HMENU)1, inst, NULL);
            if (!child) return 5;
            SetWindowPos(child, HWND_TOP, 0, 0, 0, 0,
                         SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            for (mode = 0; mode < 3; mode++) {
                if (mode == 1) {
                    original = (WNDPROC)SetWindowLongA(child, GWL_WNDPROC,
                                                       (LONG)observe);
                    if (!original) return 6;
                }
                claim = mode == 2;
                SetCursorPos(100, 80);
                Sleep(GetDoubleClickTime() + 50);
                drain();
                fprintf(out, "group %d sibling %d mode %d\n",
                        group, sibling, mode);
                queried = 0;
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                Sleep(50);
                drain();
                queried = 0;
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                Sleep(50);
                drain();
            }
            DestroyWindow(child);
            if (sibling) DestroyWindow(behind);
            behind = NULL;
        }
    }
    DestroyWindow(root);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
