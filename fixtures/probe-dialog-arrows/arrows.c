/* The arrow keys through IsDialogMessageA, in a window of the program's
 * own class and in a real dialog, on Windows 98 SE. Windows Installer's
 * pages are such windows: their procedure hands WM_NEXTDLGCTL to
 * DefWindowProc, and their radio buttons are children of a group box.
 * Each case puts the focus on a control, passes one key and logs what the
 * window and the controls get, and the focus and the checks after it. */
#include <windows.h>

static const char file[] = "C:\\PRB\\ARROWS.TXT";
static HWND top, box, item[5];
static WNDPROC button_proc, edit_proc, box_proc;
static int logging;
/* For the next window: B is an edit control, and A is its dialog's
 * default push button. */
static int edit_b, default_a;
/* D is the default push button and a push button E follows it. */
static int default_d;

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

static const char *who(HWND w)
{
    static const char *const names[] = {"A", "B", "C", "D", "E"};
    int i;
    if (!w)
        return "none";
    if (w == top)
        return "top";
    if (w == box)
        return "box";
    for (i = 0; i < 5; i++)
        if (w == item[i])
            return names[i];
    return "other";
}

static void note(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    char buf[120];
    const char *name = 0;
    if (!logging)
        return;
    switch (m) {
    case WM_NEXTDLGCTL:
        wsprintfA(buf, "    %s: WM_NEXTDLGCTL %s, %d", who(w),
            LOWORD(lp) ? who((HWND)wp) : (wp ? "previous" : "next"), LOWORD(lp));
        line(buf);
        return;
    case WM_COMMAND:
        wsprintfA(buf, "    %s: WM_COMMAND %s, code %d", who(w), who((HWND)lp), HIWORD(wp));
        line(buf);
        return;
    case WM_GETDLGCODE: name = "WM_GETDLGCODE"; break;
    case WM_SETFOCUS: name = "WM_SETFOCUS"; break;
    case WM_KILLFOCUS: name = "WM_KILLFOCUS"; break;
    case WM_KEYDOWN: name = "WM_KEYDOWN"; break;
    case DM_GETDEFID: name = "DM_GETDEFID"; break;
    case DM_SETDEFID: name = "DM_SETDEFID"; break;
    case BM_CLICK: name = "BM_CLICK"; break;
    case BM_SETCHECK: name = "BM_SETCHECK"; break;
    case BM_SETSTYLE: name = "BM_SETSTYLE"; break;
    case EM_SETSEL:
        wsprintfA(buf, "    %s: EM_SETSEL %d, %d", who(w), (int)wp, (int)lp);
        line(buf);
        return;
    case WM_GETTEXTLENGTH: name = "WM_GETTEXTLENGTH"; break;
    }
    if (name) {
        wsprintfA(buf, "    %s: %s %X", who(w), name, m == WM_SETFOCUS || m == WM_KILLFOCUS ? 0 : (UINT)wp);
        line(buf);
    }
}

/* What C is instead of a button: 1 a label, 2 a group box. */
static int label_c;
static WNDPROC label_proc;

static LRESULT CALLBACK button(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note(w, m, wp, lp);
    if (w == item[2] && label_c)
        return CallWindowProcA(label_proc, w, m, wp, lp);
    return CallWindowProcA(w == item[1] && edit_b ? edit_proc : button_proc, w, m, wp, lp);
}

static LRESULT CALLBACK group(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note(w, m, wp, lp);
    return CallWindowProcA(box_proc, w, m, wp, lp);
}

static LRESULT CALLBACK plain(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note(w, m, wp, lp);
    return DefWindowProcA(w, m, wp, lp);
}

static INT_PTR CALLBACK dialog(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note(w, m, wp, lp);
    return FALSE;
}

/* A window with four controls: `style` for each, the last one starting a
 * new group. `nest` puts them into a group box, with WS_EX_CONTROLPARENT
 * for 2, and for 3 a fifth control follows the box in the box's group. */
static void make(int is_dialog, DWORD style, int nest)
{
    static struct { DLGTEMPLATE t; WORD menu, cls, title; } tpl;
    int i;
    HWND parent;
    if (is_dialog) {
        tpl.t.style = WS_POPUP | WS_VISIBLE | WS_CAPTION;
        tpl.t.cx = 200;
        tpl.t.cy = 120;
        top = CreateDialogIndirectParamA(GetModuleHandleA(0), &tpl.t, 0, dialog, 0);
    } else {
        top = CreateWindowExA(0, "ArrowsTop", "", WS_POPUP | WS_VISIBLE | WS_CAPTION, 20, 20, 400,
            240, 0, 0, GetModuleHandleA(0), 0);
    }
    parent = top;
    box = 0;
    if (nest) {
        box = CreateWindowExA(nest == 2 ? WS_EX_CONTROLPARENT : 0, "BUTTON", "",
            WS_CHILD | WS_VISIBLE | WS_GROUP | BS_GROUPBOX, 5, 5, 300, 180, top, (HMENU)50,
            GetModuleHandleA(0), 0);
        box_proc = (WNDPROC)SetWindowLongA(box, GWL_WNDPROC, (LONG)group);
        parent = box;
    }
    item[4] = 0;
    for (i = 0; i < (default_d || nest == 3 ? 5 : 4); i++) {
        int edit = i == 1 && edit_b;
        WNDPROC old;
        int label = i == 2 ? label_c : 0;
        DWORD own = edit || label == 1 ? 0 : label == 2 ? BS_GROUPBOX
            : (i == 0 && default_a) || (i == 3 && default_d) ? BS_DEFPUSHBUTTON
            : i == 4 && default_d ? BS_PUSHBUTTON : style;
        item[i] = CreateWindowExA(0, edit ? "EDIT" : label == 1 ? "STATIC" : "BUTTON", "x",
            WS_CHILD | WS_VISIBLE | (label ? 0 : WS_TABSTOP) | own | (i == 0 || i == 3 ? WS_GROUP : 0), 10,
            20 + 30 * i, 100, 24, i == 4 ? top : parent, (HMENU)(100 + i), GetModuleHandleA(0), 0);
        old = (WNDPROC)SetWindowLongA(item[i], GWL_WNDPROC, (LONG)button);
        if (edit)
            edit_proc = old;
        else if (label)
            label_proc = old;
        else
            button_proc = old;
    }
    if (default_a)
        SendMessageA(top, DM_SETDEFID, 100, 0);
    if (default_d)
        SendMessageA(top, DM_SETDEFID, 103, 0);
    SetForegroundWindow(top);
}

static void key(const char *title, HWND focus, UINT vk)
{
    char buf[200];
    MSG m;
    BOOL r;
    HWND to;
    char def[8];
    int i, n = 0;
    SetFocus(focus);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    to = GetFocus();
    memset(&m, 0, sizeof m);
    m.hwnd = to ? to : top;
    m.message = WM_KEYDOWN;
    m.wParam = vk;
    m.lParam = 1;
    wsprintfA(buf, "  %s, focus %s", title, who(to));
    line(buf);
    logging = 1;
    r = IsDialogMessageA(top, &m);
    logging = 0;
    /* The push buttons that look like the default one. */
    for (i = 0; i < 5; i++)
        if (item[i] && !(i == 1 && edit_b) && !(i == 2 && label_c)
            && (GetWindowLongA(item[i], GWL_STYLE) & 15) == BS_DEFPUSHBUTTON)
            def[n++] = (char)('A' + i);
    if (!n)
        def[n++] = '-';
    def[n] = 0;
    wsprintfA(buf, "    -> %d, focus %s, checked %d %d %d %d, default %s", r, who(GetFocus()),
        (int)SendMessageA(item[0], BM_GETCHECK, 0, 0), (int)SendMessageA(item[1], BM_GETCHECK, 0, 0),
        (int)SendMessageA(item[2], BM_GETCHECK, 0, 0), (int)SendMessageA(item[3], BM_GETCHECK, 0, 0),
        def);
    line(buf);
}

static void cases(const char *title, int is_dialog, DWORD style, int nest)
{
    line(title);
    make(is_dialog, style, nest);
    SendMessageA(item[1], BM_SETCHECK, 1, 0);
    key("up", item[1], VK_UP);
    key("down", item[1], VK_DOWN);
    key("left", item[0], VK_LEFT);
    key("right", item[2], VK_RIGHT);
    key("down in a group of one", item[3], VK_DOWN);
    key("down on the window", top, VK_DOWN);
    key("up on the window", top, VK_UP);
    key("tab", item[1], VK_TAB);
    if (label_c)
        key("up", item[0], VK_UP);
    if (edit_b)
        key("tab to the edit control", item[0], VK_TAB);
    if (item[4]) {
        key("down from the fifth", item[4], VK_DOWN);
        key("tab from C", item[2], VK_TAB);
        key("tab from the default button", item[3], VK_TAB);
        key("tab from the fifth", item[4], VK_TAB);
        key("down to the next again", item[0], VK_DOWN);
    }
    EnableWindow(item[2], FALSE);
    key("down, C disabled", item[1], VK_DOWN);
    DestroyWindow(top);
}

/* With the focus on the window, down goes into it: A is hidden or
 * disabled. (With no control left that takes the focus, IsDialogMessageA
 * doesn't return on Windows 98 SE.) */
static void first_cases(const char *title, int nest)
{
    line(title);
    make(0, BS_PUSHBUTTON, nest);
    ShowWindow(item[0], SW_HIDE);
    key("down on the window, A hidden", top, VK_DOWN);
    ShowWindow(item[0], SW_SHOW);
    EnableWindow(item[0], FALSE);
    key("down on the window, A disabled", top, VK_DOWN);
    DestroyWindow(top);
}

void start(void)
{
    WNDCLASSA wc;
    DeleteFileA(file);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = plain;
    wc.hInstance = GetModuleHandleA(0);
    wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "ArrowsTop";
    RegisterClassA(&wc);
    cases("plain window, BS_RADIOBUTTON in a group box", 0, BS_RADIOBUTTON, 1);
    cases("plain window, BS_RADIOBUTTON in a control parent", 0, BS_RADIOBUTTON, 2);
    cases("plain window, BS_RADIOBUTTON", 0, BS_RADIOBUTTON, 0);
    cases("plain window, BS_AUTORADIOBUTTON", 0, BS_AUTORADIOBUTTON, 0);
    cases("plain window, BS_AUTORADIOBUTTON in a group box", 0, BS_AUTORADIOBUTTON, 1);
    cases("plain window, BS_PUSHBUTTON", 0, BS_PUSHBUTTON, 0);
    cases("plain window, BS_AUTOCHECKBOX", 0, BS_AUTOCHECKBOX, 0);
    cases("dialog, BS_RADIOBUTTON in a group box", 1, BS_RADIOBUTTON, 1);
    cases("dialog, BS_RADIOBUTTON", 1, BS_RADIOBUTTON, 0);
    cases("dialog, BS_AUTORADIOBUTTON", 1, BS_AUTORADIOBUTTON, 0);
    cases("dialog, BS_PUSHBUTTON", 1, BS_PUSHBUTTON, 0);
    default_a = 1;
    cases("dialog, BS_PUSHBUTTON, A the default", 1, BS_PUSHBUTTON, 0);
    default_a = 0;
    edit_b = 1;
    cases("dialog, BS_PUSHBUTTON, B an edit control", 1, BS_PUSHBUTTON, 0);
    cases("plain window, BS_PUSHBUTTON, B an edit control", 0, BS_PUSHBUTTON, 0);
    edit_b = 0;
    label_c = 1;
    cases("dialog, BS_PUSHBUTTON, C a label", 1, BS_PUSHBUTTON, 0);
    cases("plain window, BS_AUTORADIOBUTTON, C a label", 0, BS_AUTORADIOBUTTON, 0);
    label_c = 2;
    cases("dialog, BS_PUSHBUTTON, C a group box", 1, BS_PUSHBUTTON, 0);
    label_c = 0;
    cases("plain window, BS_RADIOBUTTON in a group box, E after the box", 0, BS_RADIOBUTTON, 3);
    cases("dialog, BS_RADIOBUTTON in a group box, E after the box", 1, BS_RADIOBUTTON, 3);
    first_cases("plain window, BS_PUSHBUTTON", 0);
    first_cases("plain window, BS_PUSHBUTTON in a control parent", 2);
    default_d = 1;
    cases("dialog, BS_RADIOBUTTON, D the default", 1, BS_RADIOBUTTON, 0);
    cases("dialog, BS_AUTORADIOBUTTON, D the default", 1, BS_AUTORADIOBUTTON, 0);
    cases("dialog, BS_AUTOCHECKBOX, D the default", 1, BS_AUTOCHECKBOX, 0);
    cases("plain window, BS_RADIOBUTTON, D the default", 0, BS_RADIOBUTTON, 0);
    edit_b = 1;
    cases("dialog, BS_AUTOCHECKBOX, B an edit control, D the default", 1, BS_AUTOCHECKBOX, 0);
    line("done");
    ExitProcess(0);
}
