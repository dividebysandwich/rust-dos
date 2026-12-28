/* Whether a window that has the capture keeps it when it is hidden, or
   something else is done to it, with the mouse's button held and without:
   what GetCapture gives, and which window hears of the mouse's move and of
   the button's release. caphid16.c and caphid32.c include this file. */

static HWND frame, child, other, top;
static char line[800];
static HINSTANCE instance;

static void put(LPSTR text) {
    EMIT(text, lstrlen(text));
    EMIT("\r\n", 2);
}

static LPSTR name(HWND hwnd) {
    if (!hwnd) return "none";
    if (hwnd == frame) return "frame";
    if (hwnd == child) return "child";
    if (hwnd == other) return "sibling";
    return hwnd == top ? "top" : "?";
}

static void note(LPSTR what, HWND hwnd) {
    if (lstrlen(line) < 700) wsprintf(line + lstrlen(line), " %s:%s", (LPSTR)what, name(hwnd));
}

LRESULT CALLBACK EXPORT proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_MOUSEMOVE: note("move", hwnd); break;
    case WM_LBUTTONDOWN:
        note("down", hwnd);
        SetCapture(hwnd);
        break;
    case WM_LBUTTONUP: note("up", hwnd); break;
    case WM_CANCELMODE: note("cancelmode", hwnd); break;
    case 0x0215: note("capturechanged", hwnd); break;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void settle(void) {
    MSG msg;
    DWORD end = GetTickCount() + 200;
    while ((LONG)(end - GetTickCount()) > 0)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
}

static LPSTR names[] = {
    "nothing",
    "ShowWindow(SW_HIDE)",
    "the sibling shown over it, ShowWindow(SW_HIDE)",
    "SetWindowPos(SWP_HIDEWINDOW)",
    "ShowWindow(SW_HIDE) of its parent",
    "SetWindowPos(SWP_HIDEWINDOW) of its parent",
    "ShowWindow(SW_MINIMIZE) of its parent",
    "EnableWindow(FALSE)",
    "EnableWindow(FALSE) of its parent",
    "ShowWindow(SW_HIDE) of the sibling",
    "DestroyWindow",
    "a top-level window, ShowWindow(SW_HIDE)",
    "a top-level window, SetWindowPos(SWP_HIDEWINDOW)",
    "a top-level window, ShowWindow(SW_HIDE) of the active one",
    "a top-level window that is active, ShowWindow(SW_HIDE)",
    "SetActiveWindow of another top-level window",
    "ShowWindow(SW_HIDE), then DestroyWindow",
};

static void one(int n, BOOL button) {
    POINT p;
    HWND target;
    frame = CreateWindow("CapHide", "Frame", WS_OVERLAPPEDWINDOW, 20, 20, 250, 220, NULL, NULL,
                         instance, NULL);
    top = CreateWindow("CapHide", "Top", WS_POPUP | WS_BORDER, 300, 20, 100, 100, NULL, NULL, instance,
                       NULL);
    child = CreateWindow("CapHide", "", WS_CHILD | WS_VISIBLE, 40, 40, 60, 60, frame, NULL, instance,
                         NULL);
    other = CreateWindow("CapHide", "", WS_CHILD, 40, 40, 60, 60, frame, NULL, instance, NULL);
    ShowWindow(frame, SW_SHOW);
    ShowWindow(top, SW_SHOWNOACTIVATE);
    if (n == 9) ShowWindow(other, SW_SHOW);
    target = n >= 11 && n <= 14 ? top : child;
    p.x = p.y = 20;
    if (n == 9) SetWindowPos(child, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ClientToScreen(target, &p);
    SetCursorPos(p.x, p.y);
    settle();
    line[0] = 0;
    if (button) {
        MOUSE(MOUSEEVENTF_LEFTDOWN);
        settle();
    } else {
        SetCapture(target);
        settle();
    }
    if (n == 14) SetActiveWindow(top);
    note("| before", GetCapture());
    note("active", GetActiveWindow());
    switch (n) {
    case 1: ShowWindow(child, SW_HIDE); break;
    case 2:
        ShowWindow(other, SW_SHOW);
        ShowWindow(child, SW_HIDE);
        break;
    case 3:
        SetWindowPos(child, NULL, 0, 0, 0, 0,
                     SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        break;
    case 4: ShowWindow(frame, SW_HIDE); break;
    case 5:
        SetWindowPos(frame, NULL, 0, 0, 0, 0,
                     SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        break;
    case 6: ShowWindow(frame, SW_MINIMIZE); break;
    case 7: EnableWindow(child, FALSE); break;
    case 8: EnableWindow(frame, FALSE); break;
    case 9: ShowWindow(other, SW_HIDE); break;
    case 10: DestroyWindow(child); break;
    case 11: ShowWindow(top, SW_HIDE); break;
    case 12:
        SetWindowPos(top, NULL, 0, 0, 0, 0,
                     SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        break;
    case 13: ShowWindow(frame, SW_HIDE); break;
    case 14: ShowWindow(top, SW_HIDE); break;
    case 15: SetActiveWindow(top); break;
    case 16:
        ShowWindow(child, SW_HIDE);
        DestroyWindow(child);
        break;
    }
    note("| after", GetCapture());
    note("active", GetActiveWindow());
    settle();
    note("| settled", GetCapture());
    /* Elsewhere in the frame, off the child. */
    SetCursorPos(p.x + 60, p.y + 60);
    settle();
    if (button) MOUSE(MOUSEEVENTF_LEFTUP);
    settle();
    note("| end", GetCapture());
    ReleaseCapture();
    put(button ? "button held," : "no button,");
    put(names[n]);
    put(line);
    DestroyWindow(frame);
    DestroyWindow(top);
    settle();
}

static void run(void) {
    WNDCLASS wc;
    unsigned i;
    wc.style = 0;
    wc.lpfnWndProc = proc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = instance;
    wc.hIcon = NULL;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszMenuName = NULL;
    wc.lpszClassName = "CapHide";
    RegisterClass(&wc);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        one(i, TRUE);
        one(i, FALSE);
    }
    put("done");
}
