/* In the guest only, click a child whose subclass can override the
 * standard static control or group box's transparent hit test. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND root, child, behind;
static WNDPROC original;
static unsigned queried;
static int claim;
static HWND claimant;
static unsigned order;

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
        order = order * 10 + (w == child ? 1 : 2);
        if (claim && (!claimant || claimant == w)) return HTCLIENT;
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

static DWORD WINAPI click_later(void *unused)
{
    Sleep(100);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    return 0;
}

static int layers(HINSTANCE inst)
{
    int lower, action, read;
    MSG m;
    for (lower = 0; lower < 2; lower++) {
        behind = CreateWindowA(lower ? "STATIC" : "Probe", "",
                WS_CHILD | WS_VISIBLE | (lower ? SS_OWNERDRAW : 0),
                20, 20, 180, 90, root, (HMENU)2, inst, NULL);
        child = CreateWindowA("STATIC", "", WS_CHILD | WS_VISIBLE |
                SS_OWNERDRAW, 20, 20, 180, 90, root, (HMENU)1, inst, NULL);
        if (!behind || !child) return 7;
        SetWindowPos(child, HWND_TOP, 0, 0, 0, 0,
                     SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        original = (WNDPROC)SetWindowLongA(child, GWL_WNDPROC, (LONG)observe);
        if (!original) return 8;
        if (lower && !SetWindowLongA(behind, GWL_WNDPROC, (LONG)observe))
            return 9;
        for (action = 0; action < 2; action++) {
            for (read = 0; read < 6; read++) {
                BOOL got;
                HANDLE thread = NULL;
                DWORD tid;
                claim = action;
                claimant = lower ? behind : child;
                SetCursorPos(100, 80);
                Sleep(GetDoubleClickTime() + 50);
                drain();
                queried = order = 0;
                if (read == 3) {
                    thread = CreateThread(NULL, 0, click_later, NULL, 0, &tid);
                    if (!thread) return 12;
                } else {
                    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                    Sleep(50);
                }
                if (read >= 4) {
                    HWND filter = read == 4 ? behind : NULL;
                    got = PeekMessageA(&m, filter, 0, 0, PM_NOREMOVE);
                    fprintf(out, "peek %c order %u\n",
                            !got ? '-' : m.message == WM_LBUTTONDOWN ?
                            tag(m.hwnd) : '?', order);
                    order = 0;
                    got = PeekMessageA(&m, filter, 0, 0, PM_REMOVE);
                } else if (read >= 2) {
                    if (!SetTimer(behind, 1, 600, NULL)) return 10;
                    got = GetMessageA(&m, behind, 0, 0);
                    KillTimer(behind, 1);
                    if (thread) {
                        if (WaitForSingleObject(thread, 3000) != WAIT_OBJECT_0)
                            return 13;
                        CloseHandle(thread);
                    }
                } else {
                    got = PeekMessageA(&m, read ? behind : NULL,
                                       0, 0, PM_REMOVE);
                }
                fprintf(out, "lower %d claim %d read %d result %c order %u\n",
                        lower, action, read, !got ? '-' :
                        m.message == WM_TIMER ? 'T' :
                        m.message == WM_LBUTTONDOWN ? tag(m.hwnd) : '?', order);
                if (got && m.message != WM_TIMER) DispatchMessageA(&m);
                drain();
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                Sleep(50);
                drain();
            }
        }
        DestroyWindow(child);
        DestroyWindow(behind);
    }
    return 0;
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
    if (layers(inst)) return 11;
    DestroyWindow(root);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
