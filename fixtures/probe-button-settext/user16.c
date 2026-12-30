/* USER16.EXE: what a BS_USERBUTTON of a 16-bit program is once it is made,
   and what its parent is told when it is painted, pressed and let go, when
   its text is set and when it gets and loses the focus. Then
   which WM_CTLCOLOR the parent gets as each other kind of button is painted
   (3 is CTLCOLOR_BTN, 6 is CTLCOLOR_STATIC), and the colors that
   DefWindowProc answers with: the DC's background and the brush's. The
   log is C:\PRB\ and the program's name with .TXT, and ends with "done".
   build16.sh marks one copy as made for Windows 3.0, one for 3.10 and one
   for 4.0. */
#include <windows.h>

static HFILE out;
static char line[128];

static void say(LPSTR s)
{
    _lwrite(out, s, lstrlen(s));
}

long FAR PASCAL _export parent(HWND w, UINT m, WPARAM a, LPARAM l)
{
    if (m == WM_COMMAND || m == WM_CTLCOLOR || m == WM_DRAWITEM) {
        wsprintf(line, "  parent gets %04X, high word %u", m, HIWORD(l));
        say(line);
        if (m == WM_CTLCOLOR) {
            long answer = DefWindowProc(w, m, a, l);
            LOGBRUSH b;
            b.lbColor = 0xFFFFFFFFUL;
            GetObject((HGDIOBJ)LOWORD(answer), sizeof b, &b);
            wsprintf(line, ", background %06lX, brush %06lX",
                     GetBkColor((HDC)a), b.lbColor);
            say(line);
            say("\r\n");
            return answer;
        }
        say("\r\n");
    }
    return DefWindowProc(w, m, a, l);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS c;
    HWND p, b;
    MSG msg;
    char name[128];
    int n, i;
    static int kinds[] = { BS_PUSHBUTTON, BS_CHECKBOX, BS_RADIOBUTTON,
                           BS_3STATE, BS_GROUPBOX, BS_OWNERDRAW };

    (void)prev, (void)cmd, (void)show;
    GetModuleFileName(inst, name, sizeof name);
    n = lstrlen(name);
    lstrcpy(name + n - 3, "TXT");
    out = _lcreat(name, 0);
    c.style = c.cbClsExtra = c.cbWndExtra = 0;
    c.hIcon = c.hCursor = 0;
    c.lpszMenuName = 0;
    c.lpfnWndProc = parent;
    c.hInstance = inst;
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    c.lpszClassName = "User16Parent";
    RegisterClass(&c);
    p = CreateWindow("User16Parent", "", WS_POPUP | WS_VISIBLE, 20, 20, 200, 80,
                     0, 0, inst, 0);
    b = CreateWindow("BUTTON", "Old", WS_CHILD | WS_VISIBLE | BS_USERBUTTON,
                     10, 10, 90, 26, p, 7, inst, 0);
    wsprintf(line, "style %08lX\r\npaint\r\n", GetWindowLong(b, GWL_STYLE));
    say(line);
    UpdateWindow(p);
    while (PeekMessage(&msg, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    say("press\r\n");
    SendMessage(b, BM_SETSTATE, 1, 0);
    say("let go\r\n");
    SendMessage(b, BM_SETSTATE, 0, 0);
    say("set text\r\n");
    SetWindowText(b, "New");
    say("then\r\n");
    while (PeekMessage(&msg, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    say("focus\r\n");
    SetFocus(b);
    say("unfocus\r\n");
    SetFocus(p);
    DestroyWindow(b);
    wsprintf(line, "button face %06lX, window %06lX\r\n",
             GetSysColor(COLOR_BTNFACE), GetSysColor(COLOR_WINDOW));
    say(line);
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        wsprintf(line, "kind %d\r\n", kinds[i]);
        say(line);
        b = CreateWindow("BUTTON", "Old", WS_CHILD | WS_VISIBLE | kinds[i],
                         10, 10, 90, 26, p, 7, inst, 0);
        UpdateWindow(b);
        DestroyWindow(b);
    }
    say("done\r\n");
    _lclose(out);
    DestroyWindow(p);
    return 0;
}
