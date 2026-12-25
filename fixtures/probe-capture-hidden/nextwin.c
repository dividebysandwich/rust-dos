/* Which window is activated as the active one hides or goes, and what
   happens to the capture in the cases that caphide.h leaves out. A Win32
   program that writes C:\PRB\NEXTWIN.TXT. README.md says how to run it. */
#include <windows.h>

static HANDLE out;
static HINSTANCE instance;
static HWND a, b, c, child, sibling, combo, list;
static char line[1200];

static void put(const char *text) {
    DWORD done;
    WriteFile(out, text, lstrlen(text), &done, NULL);
    WriteFile(out, "\r\n", 2, &done, NULL);
}

static const char *name(HWND h) {
    static char other[80];
    if (!h) return "none";
    if (h == a) return "A";
    if (h == b) return "B";
    if (h == c) return "C";
    if (h == child) return "child";
    if (h == sibling) return "sibling";
    if (h == combo) return "combo";
    if (h == list) return "list";
    other[0] = '(';
    GetClassName(h, other + 1, 70);
    lstrcat(other, ")");
    return other;
}

static void add(const char *text) {
    if (lstrlen(line) < 1000) lstrcat(line, text);
}

static void note(const char *what, HWND h) {
    char text[120];
    wsprintf(text, " %s:%s", what, name(h));
    add(text);
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_MOUSEMOVE: note("move", h); break;
    case WM_LBUTTONDOWN: note("down", h); break;
    case WM_LBUTTONUP: note("up", h); break;
    case WM_CANCELMODE: note("cancelmode", h); break;
    case WM_CAPTURECHANGED: note("capturechanged", h); break;
    case WM_COMMAND:
        if (combo && (HWND)lp == combo) {
            char text[30];
            wsprintf(text, " CBN %d", HIWORD(wp));
            add(text);
        }
        break;
    }
    return DefWindowProc(h, msg, wp, lp);
}

static BOOL CALLBACK dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_CANCELMODE) note("cancelmode", h);
    if (msg == WM_CAPTURECHANGED) note("capturechanged", h);
    if (msg == WM_MOUSEMOVE) note("move", h);
    return FALSE;
}

static void settle(void) {
    MSG msg;
    DWORD end = GetTickCount() + 200;
    while ((LONG)(end - GetTickCount()) > 0)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
}

/* The program's top-level windows from the top, with other visible ones. */
static void order(void) {
    HWND h = GetTopWindow(NULL);
    add(" order:");
    for (; h; h = GetWindow(h, GW_HWNDNEXT))
        if (IsWindowVisible(h)) {
            add(" ");
            add(name(h));
        }
}

typedef struct {
    const char *what;
    DWORD style, ex;
    int place; /* 1 above A, -1 below it, 0 where showing it leaves it */
    int more;
} CASE;
enum { ACTIVE_BEFORE = 1, OWNED = 2, DISABLED = 4, MINIMIZED = 8, C_TOO = 16, HIDDEN_B = 32, OWNER = 64,
       A_POPUP = 128, C_BEFORE = 256, SHELL_BEFORE = 512,
       C_ON_TOP = 1024, C_ANEW = 2048, C_LOW = 4096, B_LEFT = 8192 };

#define POPUP (WS_POPUP | WS_BORDER)
static const CASE cases[] = {
    {"alone", 0, 0, 0, HIDDEN_B},
    {"popup, shown after it", POPUP, 0, 0, 0},
    {"popup above", POPUP, 0, 1, 0},
    {"popup below", POPUP, 0, -1, 0},
    {"overlapped, shown after it", WS_OVERLAPPEDWINDOW, 0, 0, 0},
    {"overlapped above", WS_OVERLAPPEDWINDOW, 0, 1, 0},
    {"overlapped below", WS_OVERLAPPEDWINDOW, 0, -1, 0},
    {"overlapped above, active before", WS_OVERLAPPEDWINDOW, 0, 1, ACTIVE_BEFORE},
    {"overlapped below, active before", WS_OVERLAPPEDWINDOW, 0, -1, ACTIVE_BEFORE},
    {"popup above, active before", POPUP, 0, 1, ACTIVE_BEFORE},
    {"popup below, active before", POPUP, 0, -1, ACTIVE_BEFORE},
    {"captioned popup above", WS_POPUP | WS_CAPTION | WS_SYSMENU, 0, 1, 0},
    {"captioned popup below", WS_POPUP | WS_CAPTION | WS_SYSMENU, 0, -1, 0},
    {"tool window above", WS_POPUP | WS_CAPTION, WS_EX_TOOLWINDOW, 1, 0},
    {"tool window below", WS_POPUP | WS_CAPTION, WS_EX_TOOLWINDOW, -1, 0},
    {"topmost popup", POPUP, WS_EX_TOPMOST, 0, 0},
    {"topmost overlapped", WS_OVERLAPPEDWINDOW, WS_EX_TOPMOST, 0, 0},
    {"popup that A owns", POPUP, 0, 0, OWNED},
    {"popup that A owns, active before", POPUP, 0, 0, OWNED | ACTIVE_BEFORE},
    {"A's owner", WS_OVERLAPPEDWINDOW, 0, 0, OWNER},
    {"disabled below", WS_OVERLAPPEDWINDOW, 0, -1, DISABLED},
    {"minimized below", WS_OVERLAPPEDWINDOW, 0, -1, MINIMIZED},
    {"minimized above", WS_OVERLAPPEDWINDOW, 0, 1, MINIMIZED},
    {"overlapped above, C overlapped below", WS_OVERLAPPEDWINDOW, 0, 1, C_TOO},
    {"overlapped above and active before, C overlapped below", WS_OVERLAPPEDWINDOW, 0, 1, C_TOO | ACTIVE_BEFORE},
    {"overlapped below, C overlapped below it", WS_OVERLAPPEDWINDOW, 0, -1, C_TOO},
    /* An owner against the window that was active before. */
    {"owner of the popup A", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | A_POPUP},
    {"A's owner, active before the shell", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | ACTIVE_BEFORE | SHELL_BEFORE},
    {"owner of the popup A, active before the shell", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | A_POPUP | ACTIVE_BEFORE | SHELL_BEFORE},
    {"A's owner, active before C", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | ACTIVE_BEFORE | C_TOO | C_BEFORE},
    {"owner of the popup A, active before C", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | A_POPUP | ACTIVE_BEFORE | C_TOO | C_BEFORE},
    {"active before the shell", WS_OVERLAPPEDWINDOW, 0, 0, ACTIVE_BEFORE | SHELL_BEFORE},
    {"active before the shell, A a popup", WS_OVERLAPPEDWINDOW, 0, 0, A_POPUP | ACTIVE_BEFORE | SHELL_BEFORE},
    /* The window active before against another one above it. */
    {"active before, C above it", WS_OVERLAPPEDWINDOW, 0, 0, ACTIVE_BEFORE | C_TOO},
    {"active before, C above A", WS_OVERLAPPEDWINDOW, 0, 0, ACTIVE_BEFORE | C_TOO | C_ON_TOP},
    {"active before, C above it, A a popup", WS_OVERLAPPEDWINDOW, 0, 0, A_POPUP | ACTIVE_BEFORE | C_TOO},
    /* The window active before can't be active any more. */
    {"tool window, active before, C above it", WS_POPUP | WS_CAPTION, WS_EX_TOOLWINDOW, 0, ACTIVE_BEFORE | C_TOO},
    {"active before and disabled, C above it", WS_OVERLAPPEDWINDOW, 0, 0, ACTIVE_BEFORE | DISABLED | C_TOO},
    {"active before and minimized, C above it", WS_OVERLAPPEDWINDOW, 0, 0, ACTIVE_BEFORE | MINIMIZED | C_TOO},
    {"below another C, the C active before destroyed", WS_OVERLAPPEDWINDOW, 0, 0, C_TOO | C_BEFORE | C_ANEW},
    {"A's owner below another C, the C active before destroyed", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | C_TOO | C_BEFORE | C_ANEW},
    {"below A, another C above A, the C active before destroyed", WS_OVERLAPPEDWINDOW, 0, 0, C_TOO | C_BEFORE | C_ANEW | C_ON_TOP},
    {"owner of the popup A, C below it active before", WS_OVERLAPPEDWINDOW, 0, 0, OWNER | A_POPUP | C_TOO | C_BEFORE | C_LOW},
    /* B was active after A, and the program minimized it. */
    {"minimized while it was active, C below A", WS_OVERLAPPEDWINDOW, 0, 0, C_TOO | B_LEFT},
};

#define ONLY_Z (SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)

static HWND window(DWORD ex, DWORD style, int x, HWND owner) {
    return CreateWindowEx(ex, "NextWin", "w", style, x, 20, 110, 110, owner, NULL, instance, NULL);
}

static void next(const CASE *k, int how) {
    static const char *hows[] = {"ShowWindow(SW_HIDE)", "DestroyWindow", "SetWindowPos(SWP_HIDEWINDOW)",
                                 "ShowWindow(SW_MINIMIZE)"};
    HWND first = a = b = c = NULL;
    if (k->more & OWNER) first = b = window(k->ex, k->style, 160, NULL);
    a = window(0, k->more & A_POPUP ? WS_POPUP | WS_CAPTION : WS_OVERLAPPEDWINDOW, 20, b);
    if (!first && !(k->more & HIDDEN_B)) b = window(k->ex, k->style, 160, k->more & OWNED ? a : NULL);
    if (k->more & C_TOO) c = window(0, WS_OVERLAPPEDWINDOW, 300, NULL);
    if (b && (k->more & ACTIVE_BEFORE)) {
        ShowWindow(b, SW_SHOW);
        SetForegroundWindow(b);
        settle();
    }
    if (k->more & C_BEFORE) {
        ShowWindow(c, SW_SHOW);
        SetForegroundWindow(c);
        settle();
    }
    if (k->more & SHELL_BEFORE) {
        SetForegroundWindow(FindWindow("Progman", NULL));
        settle();
    }
    ShowWindow(a, SW_SHOW);
    SetForegroundWindow(a);
    settle();
    if (b && !(k->more & ACTIVE_BEFORE)) ShowWindow(b, k->more & MINIMIZED ? SW_SHOWMINNOACTIVE : SW_SHOWNOACTIVATE);
    if ((k->more & ACTIVE_BEFORE) && (k->more & MINIMIZED)) ShowWindow(b, SW_SHOWMINNOACTIVE);
    if (k->more & C_ANEW) {
        DestroyWindow(c);
        c = window(0, WS_OVERLAPPEDWINDOW, 300, NULL);
    }
    if (c) {
        ShowWindow(c, SW_SHOWNOACTIVATE);
        SetWindowPos(c, k->more & C_ON_TOP ? HWND_TOP : a, 0, 0, 0, 0, ONLY_Z);
    }
    if (k->place > 0) SetWindowPos(b, HWND_TOP, 0, 0, 0, 0, ONLY_Z);
    if (k->place < 0) SetWindowPos(b, a, 0, 0, 0, 0, ONLY_Z);
    if (k->more & C_LOW) SetWindowPos(c, b, 0, 0, 0, 0, ONLY_Z);
    if (k->more & B_LEFT) {
        SetForegroundWindow(b);
        settle();
        ShowWindow(b, SW_MINIMIZE);
    }
    if (k->more & DISABLED) EnableWindow(b, FALSE);
    settle();
    wsprintf(line, "%s, %s:", hows[how], k->what);
    order();
    note("| active", GetActiveWindow());
    note("foreground", GetForegroundWindow());
    first = a;
    switch (how) {
    case 0: ShowWindow(a, SW_HIDE); break;
    case 1: DestroyWindow(a); break;
    case 2: SetWindowPos(a, NULL, 0, 0, 0, 0, ONLY_Z | SWP_NOZORDER | SWP_HIDEWINDOW); break;
    case 3: ShowWindow(a, SW_MINIMIZE); break;
    }
    note("| after, active", GetActiveWindow());
    settle();
    note("| later, active", GetActiveWindow());
    note("foreground", GetForegroundWindow());
    put(line);
    if (c) DestroyWindow(c);
    if (b) DestroyWindow(b);
    if (IsWindow(first)) DestroyWindow(first);
    settle();
}

/* The capture. */
static void begin(void) {
    a = window(0, WS_OVERLAPPEDWINDOW, 20, NULL);
    SetWindowPos(a, NULL, 0, 0, 300, 250, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    child = CreateWindow("NextWin", "", WS_CHILD | WS_VISIBLE, 40, 40, 60, 60, a, NULL, instance, NULL);
    sibling = CreateWindow("NextWin", "", WS_CHILD | WS_VISIBLE, 140, 40, 60, 60, a, NULL, instance, NULL);
    b = c = NULL;
    ShowWindow(a, SW_SHOW);
    SetForegroundWindow(a);
    settle();
}

static void at(HWND h, int x, int y) {
    POINT p;
    p.x = x;
    p.y = y;
    ClientToScreen(h, &p);
    SetCursorPos(p.x, p.y);
    settle();
}

static void state(const char *when) {
    char text[60];
    wsprintf(text, "| %s, capture", when);
    note(text, GetCapture());
    note("active", GetActiveWindow());
}

static void finish(const char *what) {
    settle();
    state("later");
    ReleaseCapture();
    put(what);
    put(line);
    if (IsWindow(a)) DestroyWindow(a);
    if (b && IsWindow(b)) DestroyWindow(b);
    a = b = c = child = sibling = NULL;
    settle();
}

static void captures(void) {
    static const struct {
        WORD d[14];
    } box = {{0, 0x90C0, 0, 0, 0, 20, 20, 60, 40, 0, 0, 0, 0, 0}}; /* WS_POPUP | WS_VISIBLE | WS_CAPTION */
    static const char *where[] = {"with the pointer in it", "with the pointer on its sibling", "with the pointer on A alone",
                                  "with the pointer outside the program's windows"};
    char what[200];
    int i, hidden;
    for (i = 0; i < 2; i++) {
        begin();
        at(child, 20, 20);
        if (i) SetForegroundWindow(FindWindow("Shell_TrayWnd", NULL));
        settle();
        line[0] = 0;
        SetCapture(child);
        state("before");
        note("foreground", GetForegroundWindow());
        ShowWindow(a, SW_HIDE);
        state("after");
        finish(i ? "a child has the capture, the program in the background, its only window hides"
                 : "a child has the capture, the program's only window hides");
    }
    for (hidden = 0; hidden < 2; hidden++)
        for (i = 0; i < 4; i++) {
            begin();
            at(i == 1 ? sibling : i == 0 ? child : a, i == 3 ? 400 : i == 2 ? 20 : 20, i == 2 ? 150 : 20);
            SetCapture(child);
            settle();
            line[0] = 0;
            if (hidden) ShowWindow(child, SW_HIDE);
            settle();
            settle();
            state("before");
            DestroyWindow(child);
            state("after");
            wsprintf(what, "DestroyWindow of the child with the capture, %s%s", where[i],
                     hidden ? ", long after it hid" : "");
            finish(what);
        }
    for (i = 0; i < 2; i++) {
        /* B under A, or beside it. */
        begin();
        b = window(0, WS_OVERLAPPEDWINDOW, 20, NULL);
        SetWindowPos(b, a, 20, 20, 300, 250, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        at(child, 20, 20);
        SetCapture(child);
        settle();
        line[0] = 0;
        state("before");
        if (i) DestroyWindow(a);
        else ShowWindow(a, SW_HIDE);
        state("after");
        finish(i ? "DestroyWindow of the parent of the child with the capture, B under it"
                 : "ShowWindow(SW_HIDE) of the parent of the child with the capture, B under it");
    }
    for (i = 0; i < 4; i++) {
        begin();
        b = window(0, POPUP, 350, a);
        ShowWindow(b, SW_SHOWNOACTIVATE);
        at(b, 20, 20);
        SetCapture(b);
        settle();
        line[0] = 0;
        state("before");
        ShowWindow(a, i & 1 ? SW_HIDE : SW_MINIMIZE);
        if (i > 1) ShowWindow(b, SW_HIDE);
        state("after");
        add(IsWindowVisible(b) ? " B visible" : " B hidden");
        wsprintf(what, "a popup B that A owns has the capture, ShowWindow(%s) of A%s", i & 1 ? "SW_HIDE" : "SW_MINIMIZE",
                 i > 1 ? ", then ShowWindow(SW_HIDE) of B" : "");
        finish(what);
    }
    for (i = 0; i < 3; i++) {
        begin();
        b = CreateDialogIndirect(instance, (LPCDLGTEMPLATE)&box, a, dialog);
        settle();
        at(b, 5, 5);
        SetCapture(b);
        settle();
        line[0] = 0;
        state("before");
        if (i == 0) EndDialog(b, 1);
        if (i == 1) ShowWindow(b, SW_HIDE);
        if (i == 2) DestroyWindow(b);
        state("after");
        finish(i == 0 ? "a modeless dialog B has the capture, EndDialog"
               : i == 1 ? "a modeless dialog B has the capture, ShowWindow(SW_HIDE)"
                        : "a modeless dialog B has the capture, DestroyWindow");
    }
}

/* A combo box. */
static BOOL CALLBACK find_list(HWND h, LPARAM p) {
    char text[20];
    GetClassName(h, text, sizeof text);
    if (lstrcmpi(text, "ComboLBox") == 0) list = h;
    return TRUE;
}

static void look(const char *when) {
    char text[120];
    state(when);
    wsprintf(text, " dropped %d list visible %d cur %d", (int)SendMessage(combo, CB_GETDROPPEDSTATE, 0, 0),
             IsWindowVisible(list), (int)SendMessage(combo, CB_GETCURSEL, 0, 0));
    add(text);
}

static void press(DWORD button) {
    mouse_event(button, 0, 0, 0, 0);
    settle();
}

static void combos(void) {
    static const char *kinds[] = {"drop-down list", "drop-down"}, *hows[] = {
        "ShowWindow(SW_HIDE) of the combo box with the button held", "ShowWindow(SW_HIDE) of A with the button held",
        "CB_SHOWDROPDOWN 0 with the button held", "CB_SHOWDROPDOWN 0 with the pointer on the third item"};
    char what[200];
    int kind, how, i;
    for (kind = 0; kind < 2; kind++)
        for (how = 0; how < 4; how++) {
            begin();
            DestroyWindow(child);
            DestroyWindow(sibling);
            combo = CreateWindow("COMBOBOX", "", WS_CHILD | WS_VISIBLE | WS_VSCROLL | (kind ? CBS_DROPDOWN : CBS_DROPDOWNLIST),
                                 10, 10, 120, 100, a, (HMENU)5, instance, NULL);
            list = NULL;
            EnumThreadWindows(GetCurrentThreadId(), (WNDENUMPROC)find_list, 0);
            for (i = 0; i < 4; i++) SendMessage(combo, CB_ADDSTRING, 0, (LPARAM) "item");
            SendMessage(combo, CB_SETCURSEL, 0, 0);
            SetFocus(combo);
            settle();
            line[0] = 0;
            if (how < 3) {
                at(a, 120, 21);
                press(MOUSEEVENTF_LEFTDOWN);
                look("down");
                if (how == 0) ShowWindow(combo, SW_HIDE);
                if (how == 1) ShowWindow(a, SW_HIDE);
                if (how == 2) SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
                look("after");
                settle();
                look("later");
                at(a, 30, 44);
                at(a, 31, 59);
                look("on the second item");
                press(MOUSEEVENTF_LEFTUP);
                look("up");
                /* A click elsewhere in A. */
                at(a, 200, 150);
                press(MOUSEEVENTF_LEFTDOWN);
                press(MOUSEEVENTF_LEFTUP);
                look("clicked");
            } else {
                SendMessage(combo, CB_SHOWDROPDOWN, TRUE, 0);
                at(a, 30, 44);
                at(a, 31, 73);
                look("on it");
                SendMessage(combo, CB_SETCURSEL, 0, 0);
                SendMessage(combo, CB_SHOWDROPDOWN, FALSE, 0);
                look("after");
            }
            settle();
            look("later");
            wsprintf(what, "%s, %s", kinds[kind], hows[how]);
            ReleaseCapture();
            put(what);
            put(line);
            DestroyWindow(a);
            a = combo = list = NULL;
            settle();
        }
}

void start(void) {
    WNDCLASS wc;
    unsigned i;
    int how;
    instance = GetModuleHandle(NULL);
    out = CreateFile("C:\\PRB\\NEXTWIN.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    wc.style = 0;
    wc.lpfnWndProc = proc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = instance;
    wc.hIcon = NULL;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszMenuName = NULL;
    wc.lpszClassName = "NextWin";
    RegisterClass(&wc);
    /* SPI_SETFOREGROUNDLOCKTIMEOUT: the windows of each case come to the
       front. */
    SystemParametersInfo(0x2001, 0, NULL, 0);
    SetCursorPos(500, 400);
    settle();
    for (how = 0; how < 4; how++)
        for (i = 0; i < sizeof cases / sizeof cases[0]; i++) next(&cases[i], how);
    captures();
    combos();
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}
