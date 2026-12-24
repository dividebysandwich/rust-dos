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
static LONG last_extra;
/* What the driver entries get in SI, DI and DX, and the registers after
   the call. */
static WORD give_si, give_di, give_dx, got[6];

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
    WORD ra, rb, rc, rd, rs, rt;
    _asm {
        push si
        push di
        mov ax, code
        mov bx, from
        mov cx, 3333h
        mov dx, 4444h
        mov si, give_si
        mov di, give_di
        call dword ptr keybd
        mov ra, ax
        mov rb, bx
        mov rc, cx
        mov rd, dx
        mov rs, si
        mov rt, di
        pop di
        pop si
    }
    got[0] = ra, got[1] = rb, got[2] = rc, got[3] = rd, got[4] = rs, got[5] = rt;
}

static void mouse_do(WORD flags, int x, int y) {
    WORD ra, rb, rc, rd, rs, rt;
    _asm {
        push si
        push di
        mov ax, flags
        mov bx, x
        mov cx, y
        mov dx, give_dx
        mov si, give_si
        mov di, give_di
        call dword ptr mouse
        mov ra, ax
        mov rb, bx
        mov rc, cx
        mov rd, dx
        mov rs, si
        mov rt, di
        pop di
        pop si
    }
    got[0] = ra, got[1] = rb, got[2] = rc, got[3] = rd, got[4] = rs, got[5] = rt;
}

static void registers(LPCSTR name) {
    char line[200];
    wsprintf(line, "  %s leaves AX %04X BX %04X CX %04X DX %04X SI %04X DI %04X", name, got[0],
             got[1], got[2], got[3], got[4], got[5]);
    put(line);
}

LRESULT CALLBACK _export frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_KEYDOWN || msg == WM_KEYUP) {
        keys++;
        last_key = HIWORD(lp);
        last_extra = GetMessageExtraInfo();
    }
    if (msg > WM_MOUSEMOVE && msg <= WM_MBUTTONDBLCLK) {
        last_button = msg;
        last_extra = GetMessageExtraInfo();
    }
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

/* A function of USER32, by KERNEL's generic thunks. */
typedef DWORD (WINAPI *Call1)(void FAR *, DWORD, DWORD, DWORD);
typedef DWORD (WINAPI *Call4)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
static FARPROC call_32;

static DWORD win32_function(LPCSTR name) {
    typedef DWORD (WINAPI *Load)(LPCSTR, DWORD, DWORD);
    typedef DWORD (WINAPI *Find)(DWORD, LPCSTR);
    HMODULE kernel = GetModuleHandle("KERNEL");
    Load load = (Load)GetProcAddress(kernel, MAKEINTRESOURCE(513));
    Find find = (Find)GetProcAddress(kernel, MAKEINTRESOURCE(515));
    DWORD proc = 0;
    call_32 = GetProcAddress(kernel, MAKEINTRESOURCE(517));
    if (load && find && call_32) proc = find(load("USER32.DLL", 0, 0), name);
    if (!proc) put("no USER32 function");
    return proc;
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
    press();
    counts("input with the value 5");
    say("EnableHardwareInput(TRUE) %d", EnableHardwareInput(TRUE), 0, 0, 0);
    press();
    counts("input after that");

    /* A key that waits in the queue when the call comes. */
    key('A', 0x1E, FALSE);
    key('A', 0x1E, TRUE);
    EnableHardwareInput(FALSE);
    counts("typed just before disabling");
    /* A key and a button that go down while it lasts. */
    key('A', 0x1E, FALSE);
    mouse_do(2, 0, 0);
    counts("down while disabled");
    EnableHardwareInput(TRUE);
    counts("enabled");
    last_key = last_button = 0;
    key('A', 0x1E, TRUE);
    mouse_do(4, 0, 0);
    counts("let go after that");
    say("  the key's high word %04X, the button's message %04X", last_key, last_button, 0, 0);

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

/* How far a move goes, below and above the speed's two thresholds. */
static void distances(void) {
    static const int steps[] = {1, 5, 6, 7, 10, 11, 12, 20, 40};
    int speed[3], n;
    POINT p, q;
    SystemParametersInfo(SPI_GETMOUSE, 0, speed, 0);
    say("SPI_GETMOUSE %d %d %d", speed[0], speed[1], speed[2], 0);
    for (n = 0; n < sizeof steps / sizeof *steps; n++) {
        SetCursorPos(200, 200);
        mouse_do(1, steps[n], 0);
        GetCursorPos(&p);
        SetCursorPos(200, 200);
        mouse_do(1, -steps[n], steps[n]);
        GetCursorPos(&q);
        say("mouse by %d: %d; by its negative and it: %d %d", steps[n], p.x - 200, q.x - 200,
            q.y - 200);
    }
}

static void released(LPCSTR what) {
    pump();
    say(what, last_key, GetAsyncKeyState('A') < 0, 0, 0);
    last_key = 0;
}

/* Which state a release's bit 30 comes from. */
static void states(void) {
    static long args[4];
    DWORD proc = win32_function("keybd_event");
    key(VK_SHIFT, 0x2A, FALSE);
    key(VK_SHIFT, 0x36, FALSE);
    key(VK_SHIFT, 0x2A, TRUE);
    released("both Shifts down, the left one's release %04X");
    key(VK_SHIFT, 0x36, TRUE);
    released("  then the right one's %04X");
    key('A', 0x1E, FALSE);
    pump();
    EnableHardwareInput(FALSE);
    key('A', 0x1E, TRUE);
    EnableHardwareInput(TRUE);
    pump();
    say("A let go while disabled: async %d, state %d", GetAsyncKeyState('A') < 0,
        GetKeyState('A') < 0, 0, 0);
    key('A', 0x1E, TRUE);
    released("  its release again %04X");
    if (!proc) return;
    ((Call4)call_32)('A', 0x1E, 0, 0, proc, 0, 4);
    released("USER32's keybd_event, down %04X");
    ((Call4)call_32)('A', 0x1E, 2, 0, proc, 0, 4);
    released("  up %04X");
    ((Call4)call_32)('A', 0x1E, 2, 0, proc, 0, 4);
    released("  up again %04X");
}

/* What the entries do with SI, DI and DX. */
static void extras(void) {
    give_si = 0x1234;
    give_di = 0x5678;
    give_dx = 0x9ABC;
    last_extra = 0;
    key('A', 0x1E, FALSE);
    registers("keybd_event");
    pump();
    say("a key with SI 1234 DI 5678: extra information %04X%04X", HIWORD(last_extra),
        LOWORD(last_extra), 0, 0);
    key('A', 0x1E, TRUE);
    pump();
    last_extra = 0;
    mouse_do(2, 0, 0);
    registers("mouse_event");
    pump();
    say("a button with DX 9ABC too: extra information %04X%04X", HIWORD(last_extra),
        LOWORD(last_extra), 0, 0);
    say("  outside a message %04X%04X", HIWORD(GetMessageExtraInfo()),
        LOWORD(GetMessageExtraInfo()), 0, 0);
    give_si = give_di = give_dx = 0;
    mouse_do(4, 0, 0);
    pump();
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
    "GetPriorityClipboardFormat, with text there,",
    "DlgDirSelectEx, a folder selected,",
    "DlgDirSelectComboBoxEx, a folder selected,",
    "DlgDirSelectEx, nothing selected,",
    "DlgDirSelectComboBoxEx, nothing selected,",
};

/* The same calls with a pointer whose selector isn't there. */
#define BAD MAKELP(0xFFF7, 0x10)

static void null_call(int n, BOOL bad) {
    LPSTR p = bad ? (LPSTR)BAD : NULL;
    LPCSTR item = n == 7 || n == 8 ? "[sub]" : "text";
    int result = 0, selected = n > 8 ? -1 : 0;
    HGLOBAL text;
    SendDlgItemMessage(dialog, 1, LB_ADDSTRING, 0, (LPARAM)item);
    SendDlgItemMessage(dialog, 2, CB_ADDSTRING, 0, (LPARAM)item);
    SendDlgItemMessage(dialog, 1, LB_SETCURSEL, selected, 0);
    SendDlgItemMessage(dialog, 2, CB_SETCURSEL, selected, 0);
    if (n == 0) GetClipCursor((RECT FAR *)p);
    if (n == 1) result = LoadMenuIndirect(p) != 0;
    if (n == 2 || n == 7 || n == 9) result = DlgDirSelectEx(dialog, p, 8, 1);
    if (n == 3 || n == 8 || n == 10) result = DlgDirSelectComboBoxEx(dialog, p, 8, 2);
    if (n == 4) result = GetPriorityClipboardFormat((UINT FAR *)p, 1);
    if (n == 5) result = SystemParametersInfo(48, 0, p, 0);
    if (n == 6) {
        OpenClipboard(dialog);
        EmptyClipboard();
        text = GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE | GMEM_ZEROINIT, 8);
        SetClipboardData(CF_TEXT, text);
        CloseClipboard();
        result = GetPriorityClipboardFormat((UINT FAR *)p, 1);
    }
    out = _lcreat("C:\\PRB\\NULL.TXT", 0);
    say("returns, with %d", result, 0, 0, 0);
    _lclose(out);
}

static void nulls(HINSTANCE inst) {
    char line[200], text[60];
    MSG msg;
    OFSTRUCT of;
    DWORD until;
    HFILE in;
    int k, n, bad, count = sizeof null_calls / sizeof *null_calls;
    for (k = 0; k < count + 6; k++) {
        bad = k >= count;
        OpenFile("C:\\PRB\\NULL.TXT", &of, OF_DELETE);
        wsprintf(line, "%s %c%c", (LPSTR)PROGRAM, 'a' + (bad ? k - count : k), bad ? 'b' : 'n');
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
        wsprintf(line, "%s of a %s pointer: %s", (LPSTR)null_calls[bad ? k - count : k],
                 (LPSTR)(bad ? "bad" : "null"),
                 (LPSTR)(n > 2 ? text
                         : GetModuleUsage(inst) > 1 ? "doesn't return, and the program stays"
                                                    : "ends the program"));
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
    keys = buttons = moves = 0;
    if (keybd && mouse) press();
    counts("input after a program disabled it and ended");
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

/* Three bytes between the header and the items, and a byte above 7Fh. */
static BYTE offset_[] = {
    0, 0, 3, 0, 0x55, 0x55, 0x55, 0x80, 0, 0x68, 0, 'P', 0xE9, 0,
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
    menu = LoadMenuIndirect(offset_);
    text[1] = 0;
    if (menu) GetMenuString(menu, 0, text, sizeof text, MF_BYPOSITION);
    say("LoadMenuIndirect with an offset of 3: %d, items %d, id %d, second letter %02X", menu != NULL,
        menu ? GetMenuItemCount(menu) : 0, menu ? GetMenuItemID(menu, 0) : 0, (BYTE)text[1]);
    if (menu) DestroyMenu(menu);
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

static void no_control(BOOL combo) {
    char path[80];
    int found;
    lstrcpy(path, "unchanged");
    put(combo ? "DlgDirSelectComboBoxEx of no such control" : "DlgDirSelectEx of no such control");
    found = combo ? DlgDirSelectComboBoxEx(dialog, path, 40, 99) : DlgDirSelectEx(dialog, path, 40, 99);
    say("  gives %d, writes %d", found, lstrcmp(path, "unchanged") != 0, 0, 0);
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
    say("  OEM text only %d; IsClipboardFormatAvailable: OEM text %d",
        GetPriorityClipboardFormat(formats + 2, 1), IsClipboardFormatAvailable(CF_OEMTEXT), 0, 0);
    EmptyClipboard();
    CloseClipboard();
}

/* USER32's GetClipCursor. */
static void win32_clip_cursor(void) {
    static long r[4];
    char line[200];
    DWORD proc = win32_function("GetClipCursor");
    if (!proc) return;
    ((Call1)call_32)(r, proc, 1, 1);
    wsprintf(line, "  USER32's GetClipCursor %ld %ld %ld %ld", r[0], r[1], r[2], r[3]);
    put(line);
}

/* Where the cursor goes with the clip that is set. */
static void inside(void) {
    POINT a, b, c;
    SetCursorPos(10, 10);
    GetCursorPos(&a);
    SetCursorPos(600, 400);
    GetCursorPos(&b);
    mouse_do(0x8001, 0, 0);
    GetCursorPos(&c);
    say("  SetCursorPos 10 10: %d %d; 600 400: %d %d", a.x, a.y, b.x, b.y);
    say("  the mouse to 0 0: %d %d", c.x, c.y, 0, 0);
}

static void clips(void) {
    static const long rects[][4] = {
        {20, 30, 220, 130}, {-20, -30, 220, 130}, {50, 60, 50, 60}, {200, 150, 100, 50},
        {5000, 5000, 6000, 6000}, {-100000, -100000, 100000, 100000}, {70000, 0, 70100, 100},
    };
    static long r[4];
    char line[200];
    DWORD proc = win32_function("ClipCursor");
    RECT now;
    int n, k;
    for (n = 0; n < sizeof rects / sizeof *rects; n++) {
        for (k = 0; k < 4; k++) r[k] = rects[n][k];
        if (n < 5) {
            SetRect(&now, (int)r[0], (int)r[1], (int)r[2], (int)r[3]);
            SetCursorPos(300, 200);
            ClipCursor(&now);
            wsprintf(line, "ClipCursor %ld %ld %ld %ld", r[0], r[1], r[2], r[3]);
            put(line);
            GetClipCursor(&now);
            rect("  GetClipCursor", &now);
            win32_clip_cursor();
            inside();
        }
        ClipCursor(NULL);
        if (!proc) continue;
        SetCursorPos(300, 200);
        ((Call1)call_32)(r, proc, 1, 1);
        wsprintf(line, "USER32's ClipCursor %ld %ld %ld %ld", r[0], r[1], r[2], r[3]);
        put(line);
        GetClipCursor(&now);
        rect("  GetClipCursor", &now);
        win32_clip_cursor();
        inside();
        ClipCursor(NULL);
    }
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
    clips();
}

/* A child of the window that scrolls by 10, 20. */
static void scroll_child(UINT flags) {
    HWND child = CreateWindow("User31Probe", "", WS_CHILD | WS_VISIBLE, 50, 60, 30, 30, frame,
                              NULL, (HINSTANCE)GetWindowWord(frame, GWW_HINSTANCE), NULL);
    POINT at;
    RECT r;
    int kind;
    UpdateWindow(frame);
    UpdateWindow(child);
    kind = ScrollWindowEx(frame, 10, 20, NULL, NULL, NULL, NULL, flags);
    GetWindowRect(child, &r);
    at.x = r.left;
    at.y = r.top;
    ScreenToClient(frame, &at);
    say("ScrollWindowEx, flags %d: %d, the child at %d %d", flags, kind, at.x, at.y);
    say("  invalidated %d", GetUpdateRect(frame, NULL, FALSE), 0, 0, 0);
    DestroyWindow(child);
    UpdateWindow(frame);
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
    SetRect(&update, 1, 2, 3, 4);
    ScrollWindowEx(NULL, 1, 0, NULL, NULL, NULL, &update, 0);
    rect("  update", &update);
    scroll_child(0);
    scroll_child(SW_SCROLLCHILDREN);
    scroll_child(SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE);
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

/* The probe in sections, each in a copy of the program: one that ends
   its copy leaves the others alone. */
static void section(char which, HINSTANCE inst) {
    switch (which) {
    case '1': hardware_input(); break;
    case '2': driver_events(); break;
    case '3': distances(); break;
    case '4': states(); break;
    case '5': extras(); break;
    case '6': left_disabled(); break;
    case '7': menus(); break;
    case '8': directories(inst); break;
    case '9': cursor(); break;
    case ':': scrolling(); messages(); break;
    case ';': clipboard(); break;
    case '<': no_control(FALSE); break;
    case '=': no_control(TRUE); break;
    }
}

static void sections(HINSTANCE inst) {
    char command[] = PROGRAM " 1", line[80];
    char *which = command + sizeof command - 2;
    MSG msg;
    DWORD started;
    for (; *which <= '='; ++*which) {
        wsprintf(line, "== section %d", *which - '0');
        put(line);
        _lclose(out);
        WinExec(command, SW_SHOWNOACTIVATE);
        started = GetTickCount();
        do {
            while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        } while (GetTickCount() - started < 1000 ||
                 GetModuleUsage(inst) > 1 && GetTickCount() - started < 60000);
        out = _lopen(LOG, WRITE | OF_SHARE_DENY_NONE);
        _llseek(out, 0, 2);
    }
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
    if (*line) {
        SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    } else {
        out = _lcreat(LOG, 0);
        sections(inst);
        nulls(inst);
        put("done");
        _lclose(out);
        return 0;
    }
    keybd = GetProcAddress(user, MAKEINTRESOURCE(289));
    mouse = GetProcAddress(user, MAKEINTRESOURCE(299));
    _fmemset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = frame_proc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "User31Probe";
    RegisterClass(&wc);
    if (*line >= 'a') {
        make_dialog(inst);
        null_call(*line - 'a', line[1] == 'b');
        return 0;
    }
    out = _lopen(LOG, WRITE | OF_SHARE_DENY_NONE);
    _llseek(out, 0, 2);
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
    if (GetFocus() != frame) put("no focus");
    if (*line <= '6' && !(keybd && mouse))
        put("no driver entries");
    else
        section(*line, inst);
    _lclose(out);
    DestroyWindow(dialog);
    DestroyWindow(frame);
    return 0;
}
