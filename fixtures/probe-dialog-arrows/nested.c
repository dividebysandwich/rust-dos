/* What `arrows.c` leaves out of Tab, the arrow keys and the default push
 * button on Windows 98 SE: a push button with the default one's look in a
 * child window, also a hidden or disabled one, hidden or disabled itself,
 * or with the focus in a child window, DM_SETDEFID on a button that has the look already, a key
 * that leaves the focus on its push button, Shift+Tab, Tab from the window
 * and without a tab stop, and the arrow keys in message boxes, with their
 * controls' styles. */
#include <windows.h>

static const char file[] = "C:\\PRB\\NESTED.TXT";
static HWND top, inner, item[4];
static int in_box;

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    char *d = p;
    while (n--)
        *d++ = (char)c;
    return p;
}

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

/* A, B and C in the window, X in the child window. */
static const char *who(HWND w)
{
    static const char *const names[] = {"A", "B", "C", "X"};
    int i;
    if (!w)
        return "none";
    if (w == top)
        return "top";
    if (w == inner)
        return "inner";
    for (i = 0; i < 4; i++)
        if (w == item[i])
            return names[i];
    return "other";
}

static void looks(const char *what, int r)
{
    char buf[160], def[8];
    int i, n = 0;
    for (i = 0; i < 4; i++)
        if (item[i] && (GetWindowLongA(item[i], GWL_STYLE) & 15) == BS_DEFPUSHBUTTON)
            def[n++] = "ABCX"[i];
    if (!n)
        def[n++] = '-';
    def[n] = 0;
    wsprintfA(buf, "  %s -> %d, focus %s, default %s", what, r, who(GetFocus()), def);
    line(buf);
}

static INT_PTR CALLBACK dialog(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return FALSE;
}

static HWND child(HWND parent, int id, DWORD style, int y)
{
    return CreateWindowExA(0, "BUTTON", "x", WS_CHILD | WS_VISIBLE | style, 10, y, 80, 24,
        parent, (HMENU)id, GetModuleHandleA(0), 0);
}

enum { NO_INNER, IN_GROUP_BOX, IN_WINDOW, IN_CONTROL_PARENT };

/* Push buttons A and B, a check box C, each in a group of its own if
 * `groups`, and X, with the default button's look, in a child window. */
static void make(int is_dialog, int nest, DWORD stop, int groups)
{
    static struct { DLGTEMPLATE t; WORD menu, cls, title; } tpl;
    DWORD g = groups ? WS_GROUP : 0;
    memset(item, 0, sizeof item);
    inner = 0;
    if (is_dialog) {
        tpl.t.style = WS_POPUP | WS_VISIBLE | WS_CAPTION;
        tpl.t.cx = 200;
        tpl.t.cy = 120;
        top = CreateDialogIndirectParamA(GetModuleHandleA(0), &tpl.t, 0, dialog, 0);
    } else {
        top = CreateWindowExA(0, "NestedTop", "", WS_POPUP | WS_VISIBLE | WS_CAPTION, 20, 20, 400,
            240, 0, 0, GetModuleHandleA(0), 0);
    }
    item[0] = child(top, 100, stop | WS_GROUP, 10);
    item[1] = child(top, 101, stop | g, 40);
    item[2] = child(top, 102, stop | g | BS_AUTOCHECKBOX, 70);
    if (nest) {
        inner = CreateWindowExA(nest == IN_CONTROL_PARENT ? WS_EX_CONTROLPARENT : 0,
            nest == IN_GROUP_BOX ? "BUTTON" : "NestedTop", "",
            WS_CHILD | WS_VISIBLE | WS_GROUP | (nest == IN_GROUP_BOX ? BS_GROUPBOX : 0),
            5, 100, 200, 60, top, (HMENU)50, GetModuleHandleA(0), 0);
        item[3] = child(inner, 103, stop | WS_GROUP | BS_DEFPUSHBUTTON, 20);
    }
    SetForegroundWindow(top);
}

static void key(const char *what, HWND focus, UINT vk)
{
    MSG m;
    HWND to;
    BOOL r;
    SetFocus(focus);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    to = GetFocus();
    memset(&m, 0, sizeof m);
    m.hwnd = to ? to : top;
    m.message = WM_KEYDOWN;
    m.wParam = vk;
    m.lParam = 1;
    r = IsDialogMessageA(top, &m);
    looks(what, r);
}

static void style(HWND w, DWORD s)
{
    SendMessageA(w, BM_SETSTYLE, s, TRUE);
}

static void cases(const char *title, int is_dialog, int nest)
{
    line(title);
    make(is_dialog, nest, WS_TABSTOP, 0);
    looks("made", 0);
    key("tab from A to B", item[0], VK_TAB);
    if (item[3])
        style(item[3], BS_DEFPUSHBUTTON);
    key("tab from B to C", item[1], VK_TAB);
    if (item[3])
        style(item[3], BS_DEFPUSHBUTTON);
    key("down from A to B", item[0], VK_DOWN);
    if (item[3]) {
        style(item[3], BS_DEFPUSHBUTTON);
        SendMessageA(top, WM_NEXTDLGCTL, (WPARAM)item[0], 1);
        looks("WM_NEXTDLGCTL to A", 0);
        style(item[3], BS_DEFPUSHBUTTON);
        SendMessageA(top, DM_SETDEFID, 101, 0);
        looks("DM_SETDEFID B", 0);
        style(item[3], BS_DEFPUSHBUTTON);
        key("tab from A to B, B the default", item[0], VK_TAB);
        style(item[3], BS_DEFPUSHBUTTON);
        key("tab from B to C, B the default", item[1], VK_TAB);
    }
    DestroyWindow(top);
}

/* X or B has the look and can't get the focus, or X in a child window that
 * Tab doesn't go into has the look and the focus. */
static void unreachable(const char *title, int is_dialog)
{
    line(title);
    make(is_dialog, IN_CONTROL_PARENT, WS_TABSTOP, 0);
    ShowWindow(inner, SW_HIDE);
    key("tab from A, X in a hidden control parent", item[0], VK_TAB);
    style(item[3], BS_DEFPUSHBUTTON);
    EnableWindow(inner, FALSE);
    ShowWindow(inner, SW_SHOW);
    key("tab from A, X in a disabled control parent", item[0], VK_TAB);
    EnableWindow(inner, TRUE);
    style(item[3], BS_DEFPUSHBUTTON);
    ShowWindow(item[3], SW_HIDE);
    key("tab from A, X hidden in a control parent", item[0], VK_TAB);
    style(item[1], BS_DEFPUSHBUTTON);
    ShowWindow(item[1], SW_HIDE);
    key("tab from A, B hidden", item[0], VK_TAB);
    style(item[1], BS_DEFPUSHBUTTON);
    EnableWindow(item[1], FALSE);
    ShowWindow(item[1], SW_SHOW);
    key("tab from A, B disabled", item[0], VK_TAB);
    DestroyWindow(top);
    make(is_dialog, IN_GROUP_BOX, WS_TABSTOP, 0);
    key("tab from X in a group box", item[3], VK_TAB);
    style(item[3], BS_DEFPUSHBUTTON);
    key("down from X in a group box", item[3], VK_DOWN);
    DestroyWindow(top);
    make(is_dialog, IN_WINDOW, WS_TABSTOP, 0);
    key("tab from X in a window", item[3], VK_TAB);
    style(item[3], BS_DEFPUSHBUTTON);
    key("down from X in a window", item[3], VK_DOWN);
    DestroyWindow(top);
}

/* A in a group of one: an arrow key leaves the focus on it. */
static void staying(const char *title, int is_dialog)
{
    line(title);
    make(is_dialog, NO_INNER, WS_TABSTOP, 1);
    SetFocus(item[0]);
    style(item[0], BS_DEFPUSHBUTTON);
    style(item[1], BS_DEFPUSHBUTTON);
    key("down on A, A and B have the look", item[0], VK_DOWN);
    style(item[0], BS_PUSHBUTTON);
    style(item[1], BS_DEFPUSHBUTTON);
    key("down on A, B has the look", item[0], VK_DOWN);
    SendMessageA(top, DM_SETDEFID, 101, 0);
    looks("DM_SETDEFID B", 0);
    SendMessageA(top, DM_SETDEFID, 101, 0);
    looks("DM_SETDEFID B again", 0);
    style(item[0], BS_DEFPUSHBUTTON);
    style(item[1], BS_DEFPUSHBUTTON);
    key("down on A, B the default, A and B have the look", item[0], VK_DOWN);
    style(item[0], BS_DEFPUSHBUTTON);
    style(item[1], BS_PUSHBUTTON);
    key("down on A, B the default, A has the look", item[0], VK_DOWN);
    style(item[0], BS_PUSHBUTTON);
    style(item[1], BS_PUSHBUTTON);
    key("down on A, B the default, none has the look", item[0], VK_DOWN);
    style(item[1], BS_DEFPUSHBUTTON);
    SendMessageA(top, DM_SETDEFID, 100, 0);
    looks("DM_SETDEFID A", 0);
    DestroyWindow(top);
    make(is_dialog, NO_INNER, WS_TABSTOP, 1);
    style(item[1], BS_DEFPUSHBUTTON);
    looks("new window, B has the look", 0);
    SendMessageA(top, DM_SETDEFID, 101, 0);
    looks("DM_SETDEFID B, which has the look", 0);
    DestroyWindow(top);
}

static void shift(int down)
{
    MSG m;
    keybd_event(VK_SHIFT, 0, down ? 0 : KEYEVENTF_KEYUP, 0);
    Sleep(200);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
}

static void tabs(const char *title, int is_dialog)
{
    int i;
    line(title);
    make(is_dialog, NO_INNER, WS_TABSTOP, 0);
    key("tab from C", item[2], VK_TAB);
    key("tab on the window", top, VK_TAB);
    SetFocus(item[1]);
    shift(1);
    key("shift+tab from B", item[1], VK_TAB);
    key("shift+tab from A", item[0], VK_TAB);
    key("shift+tab on the window", top, VK_TAB);
    shift(0);
    DestroyWindow(top);
    make(is_dialog, NO_INNER, 0, 0);
    key("no tab stops, tab from A", item[0], VK_TAB);
    key("no tab stops, tab on the window", top, VK_TAB);
    for (i = 0; i < 3; i++) {
        DestroyWindow(item[i]);
        item[i] = 0;
    }
    key("no controls, tab on the window", top, VK_TAB);
    DestroyWindow(top);
}

static void box_key(HWND w, const char *what, UINT vk)
{
    char buf[120];
    MSG m;
    BOOL r;
    memset(&m, 0, sizeof m);
    m.hwnd = GetFocus();
    m.message = WM_KEYDOWN;
    m.wParam = vk;
    m.lParam = 1;
    r = IsDialogMessageA(w, &m);
    wsprintfA(buf, "  %s -> %d, focus on %d", what, r, GetDlgCtrlID(GetFocus()));
    line(buf);
}

static void CALLBACK in_message_box(HWND h, UINT m, UINT_PTR id, DWORD time)
{
    char buf[160], cls[32];
    HWND w = FindWindowA("#32770", "nested"), c;
    if (!w || in_box++)
        return;
    KillTimer(NULL, id);
    for (c = GetWindow(w, GW_CHILD); c; c = GetWindow(c, GW_HWNDNEXT)) {
        GetClassNameA(c, cls, sizeof cls);
        wsprintfA(buf, "  %s id %d style %08lX", cls, GetDlgCtrlID(c), GetWindowLongA(c, GWL_STYLE));
        line(buf);
    }
    wsprintfA(buf, "  focus on %d", GetDlgCtrlID(GetFocus()));
    line(buf);
    box_key(w, "right", VK_RIGHT);
    box_key(w, "right", VK_RIGHT);
    box_key(w, "right", VK_RIGHT);
    box_key(w, "right", VK_RIGHT);
    box_key(w, "left", VK_LEFT);
    box_key(w, "left", VK_LEFT);
    box_key(w, "left", VK_LEFT);
    box_key(w, "left", VK_LEFT);
    box_key(w, "tab", VK_TAB);
    c = GetWindow(w, GW_CHILD);
    while (c && !(GetWindowLongA(c, GWL_STYLE) & WS_TABSTOP))
        c = GetWindow(c, GW_HWNDNEXT);
    PostMessageA(w, WM_COMMAND, GetDlgCtrlID(c), (LPARAM)c);
}

static void message_box(const char *title, UINT type)
{
    line(title);
    in_box = 0;
    SetTimer(NULL, 0, 400, (TIMERPROC)in_message_box);
    MessageBoxA(NULL, "text", "nested", type);
}

/* Windows 98's Welcome screen can open after this program and take the
 * foreground. Wait for it and close it. */
static void close_welcome(void)
{
    int i;
    for (i = 0; i < 100; i++) {
        HWND w = FindWindowA(NULL, "Welcome to Windows 98");
        MSG m;
        if (w) {
            Sleep(1000);
            PostMessageA(w, WM_CLOSE, 0, 0);
            Sleep(1000);
            return;
        }
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(200);
    }
}

void start(void)
{
    static const char *const nests[] = {"no child window", "a group box", "a window",
        "a control parent"};
    char buf[80];
    WNDCLASSA wc;
    int d, n;
    DeleteFileA(file);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "NestedTop";
    RegisterClassA(&wc);
    close_welcome();
    for (d = 0; d < 2; d++)
        for (n = 0; n < 4; n++) {
            wsprintfA(buf, "%s, %s", d ? "dialog" : "plain window", nests[n]);
            cases(buf, d, n);
        }
    staying("plain window, groups of one", 0);
    staying("dialog, groups of one", 1);
    unreachable("plain window, out of reach", 0);
    unreachable("dialog, out of reach", 1);
    message_box("message box, OK", MB_OK);
    message_box("message box, Yes and No", MB_YESNO);
    message_box("message box, Yes, No and Cancel with an icon", MB_YESNOCANCEL | MB_ICONQUESTION);
    message_box("message box, OK and Cancel, the second the default", MB_OKCANCEL | MB_DEFBUTTON2);
    message_box("message box, Retry and Cancel", MB_RETRYCANCEL);
    message_box("message box, Retry, Cancel and Help", MB_RETRYCANCEL | MB_HELP);
    message_box("message box, Yes, No, Cancel and Help", MB_YESNOCANCEL | MB_HELP);
    message_box("message box, Abort, Retry and Ignore", MB_ABORTRETRYIGNORE);
    tabs("plain window, tab", 0);
    tabs("dialog, tab", 1);
    line("done");
    ExitProcess(0);
}
