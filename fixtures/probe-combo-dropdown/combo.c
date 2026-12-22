/* COMBO.EXE: what a drop-down combo box's state is in each notification
   that its owner gets, and what the list does when the owner changes the
   combo box while it handles CBN_DROPDOWN. Logs C:\COMBO.LOG. */
#include <windows.h>

static HWND top, combo, list;
static HFILE out;
static int answer;

typedef struct {
    DWORD cbSize;
    RECT rcItem, rcButton;
    DWORD stateButton;
    HWND hwndCombo, hwndItem, hwndList;
} INFO;
typedef BOOL (WINAPI *GETINFO)(HWND, INFO *);

static void say(const char *s)
{
    _lwrite(out, s, lstrlen(s));
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
    } while ((LONG)(end - GetTickCount()) > 0);
}

/* The list from the combo box's top left corner. */
static void look(const char *what)
{
    char line[300];
    RECT c, l;
    HWND cap = GetCapture();
    GetWindowRect(combo, &c);
    GetWindowRect(list, &l);
    wsprintf(line, "  %s: dropped %d list visible %d at %d,%d size %d,%d capture %s "
             "count %d cur %d top %d combo %d,%d visible %d\r\n", what,
             (int)SendMessage(combo, CB_GETDROPPEDSTATE, 0, 0), IsWindowVisible(list),
             l.left - c.left, l.top - c.top, l.right - l.left, l.bottom - l.top,
             cap == list ? "list" : cap == combo ? "combo" : cap ? "other" : "none",
             (int)SendMessage(combo, CB_GETCOUNT, 0, 0), (int)SendMessage(combo, CB_GETCURSEL, 0, 0),
             (int)SendMessage(list, LB_GETTOPINDEX, 0, 0), c.right - c.left, c.bottom - c.top,
             IsWindowVisible(combo));
    say(line);
}

static const char *name(int code)
{
    static const char *names[] = {"0", "SELCHANGE", "DBLCLK", "SETFOCUS", "KILLFOCUS",
        "EDITCHANGE", "EDITUPDATE", "DROPDOWN", "CLOSEUP", "SELENDOK", "SELENDCANCEL"};
    return code == CBN_ERRSPACE ? "ERRSPACE" : code <= 10 ? names[code] : "?";
}

static void items(int from, int n)
{
    char s[20];
    for (; n--; ++from) {
        wsprintf(s, "item %d", from);
        SendMessage(combo, CB_ADDSTRING, 0, (LPARAM)s);
    }
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_COMMAND && combo && (HWND)lp == combo) {
        look(name(HIWORD(wp)));
        if (HIWORD(wp) == CBN_DROPDOWN) {
            switch (answer) {
            case 1: /* As Borland's VCL makes room for the items. */
                SetWindowPos(combo, 0, 0, 0, 120, 120, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
                             | SWP_NOREDRAW | SWP_HIDEWINDOW);
                look("  hidden");
                SetWindowPos(combo, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                             | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_SHOWWINDOW);
                look("  shown");
                break;
            case 2: /* The items when they are asked for. */
                SendMessage(combo, CB_RESETCONTENT, 0, 0);
                items(10, 3);
                SendMessage(combo, CB_SETCURSEL, 1, 0);
                look("  filled");
                break;
            case 3:
                MoveWindow(combo, 10, 10, 160, 200, TRUE);
                look("  moved");
                break;
            }
        }
        if (HIWORD(wp) == CBN_SELCHANGE && answer == 4) {
            SendMessage(combo, CB_SHOWDROPDOWN, TRUE, 0);
            look("  shown again");
        }
        return 0;
    }
    return DefWindowProc(w, m, wp, lp);
}

static void click(HWND w, int x, int y)
{
    LPARAM at = MAKELPARAM(x, y);
    PostMessage(w, WM_LBUTTONDOWN, MK_LBUTTON, at);
    PostMessage(w, WM_LBUTTONUP, 0, at);
    pump(300);
}

static void key(int vk)
{
    PostMessage(GetFocus(), WM_KEYDOWN, vk, 1);
    pump(300);
}

static void run(DWORD style, const char *kind, int how, GETINFO get)
{
    static const char *hows[] = {"plain", "resized as the VCL does", "filled", "moved",
        "shown again on SELCHANGE"};
    char line[200];
    INFO i;
    answer = how;
    wsprintf(line, "%s, %s\r\n", kind, hows[how]);
    say(line);
    combo = CreateWindow("COMBOBOX", "", WS_CHILD | WS_VISIBLE | WS_VSCROLL | style, 10, 10,
                         120, 100, top, (HMENU)5, GetModuleHandle(0), 0);
    i.cbSize = sizeof i;
    list = get(combo, &i) ? i.hwndList : 0;
    if (!list)
        say("no list\r\n");
    items(0, 4);
    SendMessage(combo, CB_SETCURSEL, 0, 0);
    SetFocus(combo);
    pump(200);

    say(" CB_SHOWDROPDOWN 1\r\n");
    SendMessage(combo, CB_SHOWDROPDOWN, TRUE, 0);
    pump(200);
    look("after");
    say(" CB_SHOWDROPDOWN 0\r\n");
    SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
    pump(200);
    look("after");
    say(" a click on the arrow\r\n");
    click(combo, 112, 10);
    look("after");
    say(" a click on the list's third item\r\n");
    click(list, 10, 40);
    look("after");
    if (SendMessage(combo, CB_GETDROPPEDSTATE, 0, 0))
        SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
    say(" F4\r\n");
    key(VK_F4);
    look("after");
    say(" Down\r\n");
    key(VK_DOWN);
    look("after");
    say(" Enter\r\n");
    key(VK_RETURN);
    look("after");
    say(" F4, Escape\r\n");
    key(VK_F4);
    key(VK_ESCAPE);
    look("after");
    if (SendMessage(combo, CB_GETDROPPEDSTATE, 0, 0))
        SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
    say(" F4, the focus goes\r\n");
    key(VK_F4);
    SetFocus(top);
    pump(200);
    look("after");
    say(" CB_SHOWDROPDOWN 1, then the combo box is made wider\r\n");
    SetFocus(combo);
    answer = 0;
    SendMessage(combo, CB_SHOWDROPDOWN, TRUE, 0);
    pump(200);
    MoveWindow(combo, 10, 10, 140, 100, TRUE);
    look("after");
    SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
    DestroyWindow(combo);
    combo = 0;
    pump(100);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int show)
{
    WNDCLASS c = {0};
    GETINFO get = (GETINFO)GetProcAddress(GetModuleHandle("USER32"), "GetComboBoxInfo");
    int how;
    out = _lcreat("C:\\COMBO.LOG", 0);
    if (!get) {
        say("no GetComboBoxInfo\r\ndone\r\n");
        return 1;
    }
    c.lpfnWndProc = proc;
    c.hInstance = inst;
    c.lpszClassName = "probe";
    c.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    RegisterClass(&c);
    top = CreateWindow("probe", "combo", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 400, 300, 0,
                       0, inst, 0);
    pump(500);
    for (how = 0; how <= 4; ++how) {
        run(CBS_DROPDOWNLIST, "drop-down list", how, get);
        run(CBS_DROPDOWN | CBS_AUTOHSCROLL, "drop-down", how, get);
    }
    say("done\r\n");
    _lclose(out);
    return 0;
}
