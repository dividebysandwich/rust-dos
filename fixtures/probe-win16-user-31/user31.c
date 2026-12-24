/* Calls USER, GDI and MMSYSTEM functions of Windows 3.1 that programs
   import and logs what they return and leave. See README.md. */
#define STRICT
#include <windows.h>
#include <string.h>

#define LOG "C:\\PRB\\USER31.TXT"
#define PROGRAM "C:\\PRB\\USER31.EXE"
#define DIRECTORY "C:\\PRB\\DIR"

static HFILE out;
static HWND frame, dialog;
static FARPROC keybd, mouse;
static int keys, buttons, moves;
static UINT last_button, last_key;

static void put(LPCSTR text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

static void say(LPCSTR format, int a, int b, int c, int d) {
    char line[200];
    wsprintf(line, format, a, b, c, d);
    put(line);
}

static void rect(LPCSTR name, const RECT *r) {
    char line[200];
    wsprintf(line, "%s %d %d %d %d", name, r->left, r->top, r->right, r->bottom);
    put(line);
}

/* USER's entries for the drivers' events take registers. */
static void key(BYTE vk, WORD scan, BOOL up) {
    WORD code = vk | (up ? 0x8000 : 0), from = scan;
    _asm {
        push si
        push di
        mov ax, code
        mov bx, from
        xor si, si
        xor di, di
        call dword ptr keybd
        pop di
        pop si
    }
}

static void mouse_do(WORD flags, int x, int y) {
    _asm {
        push si
        push di
        mov ax, flags
        mov bx, x
        mov cx, y
        xor dx, dx
        xor si, si
        xor di, di
        call dword ptr mouse
        pop di
        pop si
    }
}

LRESULT CALLBACK _export frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_KEYDOWN || msg == WM_KEYUP) {
        keys++;
        last_key = HIWORD(lp);
    }
    if (msg > WM_MOUSEMOVE && msg <= WM_MBUTTONDBLCLK) last_button = msg;
    if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP) buttons++;
    if (msg == WM_MOUSEMOVE) moves++;
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void pump(void) {
    MSG msg;
    DWORD until = GetTickCount() + 300;
    while (GetTickCount() < until)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
}

static void counts(LPCSTR name) {
    char line[200];
    pump();
    wsprintf(line, "%s: key messages %d, button messages %d, moves %s", name, keys, buttons,
             (LPSTR)(moves ? "yes" : "no"));
    put(line);
    keys = buttons = moves = 0;
}

static void press(void) {
    POINT before, after;
    GetCursorPos(&before);
    key('A', 0x1E, FALSE);
    say("  A held: async %d, state %d", GetAsyncKeyState('A') < 0, GetKeyState('A') < 0, 0, 0);
    key('A', 0x1E, TRUE);
    mouse_do(1, 5, 5);
    mouse_do(2, 0, 0);
    say("  button held: async %d, state %d", GetAsyncKeyState(VK_LBUTTON) < 0,
        GetKeyState(VK_LBUTTON) < 0, 0, 0);
    mouse_do(4, 0, 0);
    GetCursorPos(&after);
    say("  pointer moved: %d", after.x != before.x || after.y != before.y, 0, 0, 0);
}

static void hardware_input(void) {
    BOOL first, second;
    SetCursorPos(100, 100);
    pump();
    keys = buttons = moves = 0;
    press();
    counts("input enabled");
    first = EnableHardwareInput(TRUE);
    second = EnableHardwareInput(FALSE);
    say("EnableHardwareInput(TRUE) %d, then (FALSE) %d", first, second, 0, 0);
    press();
    counts("input disabled");
    first = EnableHardwareInput(FALSE);
    second = EnableHardwareInput(5);
    say("EnableHardwareInput(FALSE) %d, then (5) %d", first, second, 0, 0);
    counts("enabled again");
    say("EnableHardwareInput(TRUE) %d", EnableHardwareInput(TRUE), 0, 0, 0);
    press();
    counts("input after that");

    /* A key and a button held over the call and let go while it lasts. */
    key('A', 0x1E, FALSE);
    mouse_do(2, 0, 0);
    counts("held");
    EnableHardwareInput(FALSE);
    key('A', 0x1E, TRUE);
    mouse_do(4, 0, 0);
    counts("let go while disabled");
    say("  async: key %d, button %d", GetAsyncKeyState('A') < 0, GetAsyncKeyState(VK_LBUTTON) < 0,
        0, 0);
    EnableHardwareInput(TRUE);
    counts("enabled");
    say("  async: key %d, button %d", GetAsyncKeyState('A') < 0, GetAsyncKeyState(VK_LBUTTON) < 0,
        0, 0);
    say("  state: key %d, button %d", GetKeyState('A') < 0, GetKeyState(VK_LBUTTON) < 0, 0, 0);
    mouse_do(4, 0, 0);
    counts("the button's release again");

    /* The program's own moves of the pointer. */
    EnableHardwareInput(FALSE);
    SetCursorPos(150, 160);
    counts("SetCursorPos while disabled");
    EnableHardwareInput(TRUE);
    counts("enabled");
}

/* The bits of the two entries that the rest doesn't use. */
static void driver_events(void) {
    static const WORD flags[] = {2, 4, 8, 0x10, 0x20, 0x40};
    static const WORD places[] = {0, 0x4000, 0x8000, 0xFFFF};
    POINT p;
    int n;
    for (n = 0; n < 4; n++) {
        last_key = 0;
        key(VK_RIGHT, n & 1 ? 0x14D : 0x4D, n >> 1);
        pump();
        say("key up %d, BH %d: the message's high word %04X", n >> 1, n & 1, last_key, 0);
    }
    for (n = 0; n < 6; n++) {
        last_button = 0;
        mouse_do(flags[n], 0, 0);
        pump();
        say("mouse flags %02X: message %04X", flags[n], last_button, 0, 0);
    }
    for (n = 0; n < 4; n++) {
        mouse_do(0x8001, places[n], places[3 - n]);
        pump();
        GetCursorPos(&p);
        say("mouse to %04X %04X: at %d %d", places[n], places[3 - n], p.x, p.y);
    }
    SetCursorPos(100, 100);
    pump();
    mouse_do(1, -3, -2);
    pump();
    GetCursorPos(&p);
    say("mouse by -3 -2 from 100 100: left %d, up %d", p.x < 100, p.y < 100, 0, 0);
}

/* A null pointer, in a copy of the program started for it, as the call
   may end that. */
static const LPCSTR null_calls[] = {
    "GetClipCursor",
    "LoadMenuIndirect",
    "DlgDirSelectEx",
    "DlgDirSelectComboBoxEx",
    "GetPriorityClipboardFormat",
    "SystemParametersInfo(SPI_GETWORKAREA)",
};

static void null_call(int n) {
    int result = 0;
    SendDlgItemMessage(dialog, 1, LB_ADDSTRING, 0, (LPARAM)(LPSTR)"text");
    SendDlgItemMessage(dialog, 2, CB_ADDSTRING, 0, (LPARAM)(LPSTR)"text");
    SendDlgItemMessage(dialog, 1, LB_SETCURSEL, 0, 0);
    SendDlgItemMessage(dialog, 2, CB_SETCURSEL, 0, 0);
    if (n == 0) GetClipCursor(NULL);
    if (n == 1) result = LoadMenuIndirect(NULL) != 0;
    if (n == 2) result = DlgDirSelectEx(dialog, NULL, 8, 1);
    if (n == 3) result = DlgDirSelectComboBoxEx(dialog, NULL, 8, 2);
    if (n == 4) result = GetPriorityClipboardFormat(NULL, 1);
    if (n == 5) result = SystemParametersInfo(48, 0, NULL, 0);
    out = _lcreat("C:\\PRB\\NULL.TXT", 0);
    say("returns, with %d", result, 0, 0, 0);
    _lclose(out);
}

static void nulls(void) {
    char line[200], text[60];
    MSG msg;
    OFSTRUCT of;
    DWORD until;
    HFILE in;
    int k, n;
    for (k = 0; k < sizeof null_calls / sizeof *null_calls; k++) {
        OpenFile("C:\\PRB\\NULL.TXT", &of, OF_DELETE);
        wsprintf(line, "%s %d", (LPSTR)PROGRAM, k);
        WinExec(line, SW_SHOWNOACTIVATE);
        until = GetTickCount() + 4000;
        while (GetTickCount() < until)
            while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        n = 0;
        in = _lopen("C:\\PRB\\NULL.TXT", READ);
        if (in != HFILE_ERROR) {
            n = _lread(in, text, sizeof text - 1);
            _lclose(in);
        }
        text[n > 2 ? n - 2 : 0] = 0;
        wsprintf(line, "%s of a null pointer: %s", (LPSTR)null_calls[k],
                 (LPSTR)(n > 2 ? text : "doesn't return"));
        put(line);
    }
}

/* Another program that disables the input and ends. */
static void left_disabled(void) {
    HINSTANCE child = WinExec(PROGRAM " x", SW_SHOWNOACTIVATE);
    DWORD until = GetTickCount() + 3000;
    MSG msg;
    while (GetTickCount() < until)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    say("started %d, left disabled by it: EnableHardwareInput(TRUE) %d", (UINT)child > 32,
        EnableHardwareInput(TRUE), 0, 0);
}

static BYTE template_[] = {
    0, 0, 0, 0,                              /* version, offset */
    0x10, 0, '&', 'G', 'a', 'm', 'e', 0,     /* a popup */
    0, 0, 0x65, 0, 'N', 'e', 'w', 0,         /* New, 101 */
    0, 0, 0, 0, 0,                           /* a separator */
    0x88, 0, 0x66, 0, 'E', 'x', 'i', 't', 0, /* Exit, 102, checked, last */
    0x80, 0, 0x67, 0, 'H', 'e', 'l', 'p', 0, /* Help, 103, last */
};

static void menus(void) {
    char text[40];
    HMENU menu = LoadMenuIndirect(template_), popup;
    say("LoadMenuIndirect %d, items %d", menu != NULL, menu ? GetMenuItemCount(menu) : 0, 0, 0);
    if (!menu) return;
    popup = GetSubMenu(menu, 0);
    say("  popup %d, items %d, ids %d %d", popup != NULL, GetMenuItemCount(popup),
        GetMenuItemID(popup, 0), GetMenuItemID(popup, 2));
    say("  separator's id %d, Exit's state %02X, Help's id %d", GetMenuItemID(popup, 1),
        GetMenuState(popup, 2, MF_BYPOSITION), GetMenuItemID(menu, 1), 0);
    GetMenuString(menu, 0, text, sizeof text, MF_BYPOSITION);
    put(text);
    GetMenuString(menu, 103, text, sizeof text, MF_BYCOMMAND);
    put(text);
    DestroyMenu(menu);
}

static void select_one(int id, int message, int index, LPCSTR name) {
    char text[40], line[200];
    BOOL old, now;
    int n;
    SendDlgItemMessage(dialog, id, message, index, 0);
    lstrcpy(text, "unchanged");
    old = id == 1 ? DlgDirSelect(dialog, text, id) : DlgDirSelectComboBox(dialog, text, id);
    wsprintf(line, "  %s %d: old %d '%s'", name, index, old, (LPSTR)text);
    for (n = 40; n >= 0; n = n == 40 ? 5 : n == 5 ? 1 : n - 1) {
        lstrcpy(text, "unchanged");
        now = id == 1 ? DlgDirSelectEx(dialog, text, n, id)
                      : DlgDirSelectComboBoxEx(dialog, text, n, id);
        /* With nothing selected, a list box's text is whatever Windows
           98's own buffer held, which can be anything. */
        if (index < 0 && id == 1) lstrcpy(text, lstrcmp(text, "unchanged") ? "written" : "unchanged");
        wsprintf(line + lstrlen(line), ", size %d gives %d '%s'", n, now, (LPSTR)text);
    }
    put(line);
}

static void directories(HINSTANCE inst) {
    char path[80];
    int i, n;
    (void)inst;
    lstrcpy(path, DIRECTORY "\\*.*");
    DlgDirList(dialog, path, 1, 0, 0x8010);
    lstrcpy(path, DIRECTORY "\\*.*");
    DlgDirListComboBox(dialog, path, 2, 0, 0x8010);
    lstrcpy(path, DIRECTORY "\\*.*");
    DlgDirList(dialog, path, 1, 0, 0x0010);
    n = (int)SendDlgItemMessage(dialog, 1, LB_GETCOUNT, 0, 0);
    say("list box items %d, combo box items %d", n,
        (int)SendDlgItemMessage(dialog, 2, CB_GETCOUNT, 0, 0), 0, 0);
    for (i = -1; i < n; i++) select_one(1, LB_SETCURSEL, i, "list box");
    for (i = -1; i < 2; i++) select_one(2, CB_SETCURSEL, i, "combo box");
}

static void clipboard(void) {
    UINT formats[3];
    HGLOBAL text;
    formats[0] = CF_BITMAP;
    formats[1] = CF_TEXT;
    formats[2] = CF_OEMTEXT;
    say("GetOpenClipboardWindow, closed %d", (int)GetOpenClipboardWindow(), 0, 0, 0);
    say("OpenClipboard %d", OpenClipboard(frame), 0, 0, 0);
    say("GetOpenClipboardWindow, open %d", GetOpenClipboardWindow() == frame, 0, 0, 0);
    EmptyClipboard();
    say("GetPriorityClipboardFormat, empty %d", GetPriorityClipboardFormat(formats, 3), 0, 0, 0);
    text = GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 8);
    lstrcpy(GlobalLock(text), "text");
    GlobalUnlock(text);
    say("SetClipboardData %d", SetClipboardData(CF_TEXT, text) != NULL, 0, 0, 0);
    say("GetPriorityClipboardFormat: bitmap, text %d; bitmap only %d; no formats %d",
        GetPriorityClipboardFormat(formats, 3), GetPriorityClipboardFormat(formats, 1),
        GetPriorityClipboardFormat(formats, 0), 0);
    EmptyClipboard();
    CloseClipboard();
}

/* USER32's GetClipCursor, by KERNEL's generic thunks. */
static void win32_clip_cursor(void) {
    typedef DWORD (WINAPI *Load)(LPCSTR, DWORD, DWORD);
    typedef DWORD (WINAPI *Find)(DWORD, LPCSTR);
    typedef DWORD (WINAPI *Call)(void FAR *, DWORD, DWORD, DWORD);
    HMODULE kernel = GetModuleHandle("KERNEL");
    Load load = (Load)GetProcAddress(kernel, MAKEINTRESOURCE(513));
    Find find = (Find)GetProcAddress(kernel, MAKEINTRESOURCE(515));
    Call call = (Call)GetProcAddress(kernel, MAKEINTRESOURCE(517));
    long r[4];
    char line[200];
    DWORD proc;
    if (!load || !find || !call) {
        put("no generic thunks");
        return;
    }
    proc = find(load("USER32.DLL", 0, 0), "GetClipCursor");
    if (!proc) {
        put("no USER32");
        return;
    }
    call(r, proc, 1, 1);
    wsprintf(line, "USER32's GetClipCursor, the same %ld %ld %ld %ld", r[0], r[1], r[2], r[3]);
    put(line);
}

static void cursor(void) {
    RECT r, now;
    GetClipCursor(&now);
    say("GetClipCursor, free: the screen %d",
        now.left == 0 && now.top == 0 && now.right == GetSystemMetrics(SM_CXSCREEN) &&
            now.bottom == GetSystemMetrics(SM_CYSCREEN),
        0, 0, 0);
    SetRect(&r, 20, 30, 220, 130);
    ClipCursor(&r);
    GetClipCursor(&now);
    rect("GetClipCursor, clipped", &now);
    SetRect(&r, -20, -30, 220, 130);
    ClipCursor(&r);
    GetClipCursor(&now);
    rect("GetClipCursor, clipped past the screen", &now);
    win32_clip_cursor();
    ClipCursor(NULL);
}

static void scrolling(void) {
    RECT client, part, update;
    HRGN region = CreateRectRgn(0, 0, 0, 0);
    int kind;
    GetClientRect(frame, &client);
    UpdateWindow(frame);
    SetRect(&update, 1, 2, 3, 4);
    kind = ScrollWindowEx(frame, 10, 20, NULL, NULL, region, &update, 0);
    say("ScrollWindowEx 10, 20: %d", kind, 0, 0, 0);
    say("  update %d %d, right and bottom the client's %d %d", update.left, update.top,
        update.right == client.right, update.bottom == client.bottom);
    GetRgnBox(region, &update);
    say("  region's box %d %d, invalidated %d", update.left, update.top,
        GetUpdateRect(frame, NULL, FALSE), 0);
    SetRect(&part, 10, 10, 60, 50);
    kind = ScrollWindowEx(frame, -5, 0, &part, &part, NULL, &update, SW_INVALIDATE);
    say("ScrollWindowEx -5, 0 of a part: %d", kind, 0, 0, 0);
    rect("  update", &update);
    say("  invalidated %d", GetUpdateRect(frame, &update, FALSE), 0, 0, 0);
    rect("  window's update", &update);
    ValidateRect(frame, NULL);
    say("ScrollWindowEx 0, 0: %d", ScrollWindowEx(frame, 0, 0, NULL, NULL, NULL, &update, 0), 0,
        0, 0);
    rect("  update", &update);
    say("ScrollWindowEx of no window: %d", ScrollWindowEx(NULL, 1, 0, NULL, NULL, NULL, NULL, 0),
        0, 0, 0);
    DeleteObject(region);
}

static void messages(void) {
    LONG extra = GetMessageExtraInfo();
    say("GetMessageExtraInfo %04X%04X", HIWORD(extra), LOWORD(extra), 0, 0);
}

static void make_dialog(HINSTANCE inst) {
    dialog = CreateWindow("User31Probe", "", WS_POPUP, 0, 0, 300, 200, NULL, NULL, inst, NULL);
    CreateWindow("LISTBOX", "", WS_CHILD, 0, 0, 100, 100, dialog, (HMENU)1, inst, NULL);
    CreateWindow("COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST, 0, 100, 100, 100, dialog, (HMENU)2,
                 inst, NULL);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show) {
    WNDCLASS wc;
    HMODULE user = GetModuleHandle("USER");
    int n;
    (void)prev;
    (void)show;
    if (*line == 'x') {
        EnableHardwareInput(FALSE);
        return 0;
    }
    if (*line)
        SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    else
        out = _lcreat(LOG, 0);
    keybd = GetProcAddress(user, MAKEINTRESOURCE(289));
    mouse = GetProcAddress(user, MAKEINTRESOURCE(299));
    _fmemset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = frame_proc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "User31Probe";
    RegisterClass(&wc);
    if (*line) {
        make_dialog(inst);
        null_call(*line - '0');
        return 0;
    }
    frame = CreateWindow("User31Probe", "Probe", WS_POPUP | WS_VISIBLE, 40, 40, 400, 300, NULL,
                         NULL, inst, NULL);
    SetWindowPos(frame, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    make_dialog(inst);
    SetFocus(frame);
    /* The window comes to the front a while after it opens. */
    for (n = 0; n < 60 && (n < 10 || GetFocus() != frame); n++) {
        BringWindowToTop(frame);
        SetActiveWindow(frame);
        SetFocus(frame);
        pump();
    }
    say("focus %d", GetFocus() == frame, 0, 0, 0);
    if (keybd && mouse) {
        hardware_input();
        driver_events();
    } else {
        put("no driver entries");
    }
    left_disabled();
    menus();
    directories(inst);
    clipboard();
    cursor();
    scrolling();
    messages();
    nulls();
    put("done");
    _lclose(out);
    DestroyWindow(dialog);
    DestroyWindow(frame);
    return 0;
}
