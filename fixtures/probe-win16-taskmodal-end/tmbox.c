/* tmbox.c: what Windows does to a task's window as a task-modal message
 * box ends.
 * After 30 s (a Windows that is still starting takes the activation),
 * a visible, active top-level window W, then
 * MessageBox(NULL, ..., MB_TASKMODAL). A timer finds the box (the dialog
 * class's window titled TmBox) and ends it with EndDialog(box, IDOK),
 * or, built with -DPRESS, posts it the WM_COMMAND its OK button sends
 * (BN_CLICKED, with the button's handle), or, built with -DWAIT, leaves
 * it for a key pressed by hand, writing first whether W is enabled. W's
 * procedure writes each WM_ACTIVATEAPP, WM_ACTIVATE, WM_NCACTIVATE and
 * WM_ENABLE it gets while the box is up or ending, each with whether W
 * is enabled, whether the box is still a window and visible, and the
 * active window. After MessageBox returns: the active window and
 * whether W is enabled. Results go to C:\TMBOX.TXT.
 * Build: wcl -bt=windows -l=windows -zW tmbox.c
 *        wcl386 -bt=nt -l=nt_win tmbox.c -fe=tmbox32.exe */
#include <windows.h>
#include <string.h>

#if defined(__NT__)
#define EXPORT
#else
#define EXPORT _export
#endif

static char line[200];
static HWND w, box;
static int boxed;

/* Each line is written with the file opened and closed again, so that a
 * run that hangs leaves what came before on the disk. */
static void put(const char *s)
{
    OFSTRUCT of;
    HFILE out = OpenFile("C:\\TMBOX.TXT", &of, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, s, lstrlen(s));
    _lclose(out);
}

static void state(const char *what, WPARAM wp, LPARAM lp)
{
    HWND active = GetActiveWindow();
    wsprintf(line, "%s wp=%04X lp=%08lX W.enabled=%d box.window=%d box.visible=%d active=%s\r\n",
             (LPSTR)what, wp, lp, IsWindowEnabled(w) ? 1 : 0, box && IsWindow(box) ? 1 : 0,
             box && IsWindow(box) && IsWindowVisible(box) ? 1 : 0,
             (LPSTR)(active == w ? "W" : active == box && box ? "box" : active ? "other" : "none"));
    put(line);
}

LRESULT CALLBACK EXPORT wndproc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (boxed) {
        switch (msg) {
        case WM_ACTIVATEAPP: state("WM_ACTIVATEAPP", wp, lp); break;
        case WM_ACTIVATE: state("WM_ACTIVATE", wp, lp); break;
        case WM_NCACTIVATE: state("WM_NCACTIVATE", wp, lp); break;
        case WM_ENABLE: state("WM_ENABLE", wp, lp); break;
        }
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

void CALLBACK EXPORT timer(HWND hwnd, UINT msg, UINT id, DWORD time)
{
    KillTimer(NULL, id);
    box = FindWindow("#32770", "TmBox");
    wsprintf(line, "W is %04X, the box %04X\r\n", (UINT)w, (UINT)box);
    put(line);
#if defined(WAIT)
    state("timer: waiting for a key on the box", 0, 0);
#elif defined(PRESS)
    {
        HWND ok = GetDlgItem(box, IDOK);
        state("timer: OK's command", 0, 0);
#if defined(__NT__)
        PostMessage(box, WM_COMMAND, MAKEWPARAM(IDOK, BN_CLICKED), (LPARAM)ok);
#else
        PostMessage(box, WM_COMMAND, IDOK, MAKELPARAM(ok, BN_CLICKED));
#endif
    }
#else
    state("timer: EndDialog of the box", 0, 0);
    EndDialog(box, IDOK);
#endif
}

#if defined(__NT__)
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
#endif
{
    OFSTRUCT of;
    WNDCLASS wc;
    MSG msg;
    int r;
    DWORD start = GetTickCount();
    _lclose(OpenFile("C:\\TMBOX.TXT", &of, OF_CREATE | OF_WRITE));
    /* A Windows that is still starting takes the activation: wait. */
    while (GetTickCount() - start < 30000) {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    }
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wndproc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "TmBox";
    RegisterClass(&wc);
    w = CreateWindow("TmBox", "TmBox", WS_OVERLAPPEDWINDOW, 50, 50, 300, 200, NULL, NULL,
                     inst, NULL);
    ShowWindow(w, SW_SHOW);
    UpdateWindow(w);
    SetActiveWindow(w);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    state("before", 0, 0);
    SetTimer(NULL, 0, 1000, (TIMERPROC)MakeProcInstance((FARPROC)timer, inst));
    boxed = 1;
    r = MessageBox(NULL, "task-modal", "TmBox", MB_TASKMODAL | MB_OK);
    wsprintf(line, "MessageBox returned %d\r\n", r);
    put(line);
    state("after", 0, 0);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    boxed = 0;
    state("after messages", 0, 0);
    put("done\r\n");
    return 0;
}
