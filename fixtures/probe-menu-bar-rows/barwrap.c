/* How Windows lays a menu bar out on several rows. README.md says how to
   run it. */
#include <windows.h>

#define LOG "C:\\PRB\\BARWRAP.TXT"
#define END (line + lstrlenA(line))

static char line[4000];
static HINSTANCE inst;
static int listening, ticks;
static HWND top_window;

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlenA(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

/* The keys pressed while the menu is open, one for each tick. */
static const char *keys;

static void press(BYTE key) {
    keybd_event(key, 0, 0, 0);
    keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
}

static BOOL CALLBACK popup(HWND w, LPARAM lp) {
    char name[20];
    RECT r, o;
    if (GetClassNameA(w, name, sizeof name) && lstrcmpA(name, "#32768") == 0 && IsWindowVisible(w)) {
        GetWindowRect(w, &r);
        GetWindowRect(top_window, &o);
        wsprintfA(END, " popup at %d,%d", r.left - o.left, r.top - o.top);
    }
    return TRUE;
}

LRESULT CALLBACK proc(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_MEASUREITEM) {
        MEASUREITEMSTRUCT *m = (MEASUREITEMSTRUCT *)lp;
        m->itemWidth = 60;
        m->itemHeight = m->itemID == 901 ? 40 : 10;
        return TRUE;
    }
    if (message == WM_MENUSELECT && listening) wsprintfA(END, " select(%d,%X)", LOWORD(wp), HIWORD(wp));
    if (message == WM_TIMER && listening) {
        char k = *keys;
        EnumWindows(popup, 0);
        put();
        if (k == 0) {
            listening = 0;
            KillTimer(w, 1);
            press(VK_ESCAPE);
            press(VK_ESCAPE);
            press(VK_ESCAPE);
            return 0;
        }
        keys++;
        wsprintfA(line, "    %c:", k);
        press(k == 'L' ? VK_LEFT : k == 'R' ? VK_RIGHT : k == 'U' ? VK_UP : k == 'D' ? VK_DOWN : k == 'E' ? VK_ESCAPE
              : k == 'H' ? VK_HOME : k == 'N' ? VK_END : VK_RETURN);
        return 0;
    }
    return DefWindowProcA(w, message, wp, lp);
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
}

/* Where the window's items and client area are. */
static void state(HWND w, HMENU menu, const char *what) {
    RECT r, c, t;
    POINT p = {0, 0};
    int i;
    drain();
    GetWindowRect(w, &r);
    GetClientRect(w, &c);
    ClientToScreen(w, &p);
    wsprintfA(line, "  %s: window %d by %d, client at %d,%d %d by %d;", what, r.right - r.left, r.bottom - r.top, p.x - r.left,
              p.y - r.top, c.right, c.bottom);
    for (i = 0; i < GetMenuItemCount(menu); i++) {
        if (GetMenuItemRect(w, menu, i, &t))
            wsprintfA(END, " %d(%d,%d %dx%d)", i, t.left - r.left, t.top - r.top, t.right - t.left, t.bottom - t.top);
        else
            wsprintfA(END, " %d(nowhere)", i);
    }
    put();
}

static HMENU sub(UINT id) {
    HMENU m = CreatePopupMenu();
    AppendMenuA(m, MF_STRING, id, "First");
    AppendMenuA(m, MF_STRING, id + 1, "Second");
    return m;
}

static HWND make(HMENU menu, DWORD style, int width, int height) {
    HWND w = CreateWindowA("BarWrap", "Bar", style, 20, 20, width, height, NULL, menu, inst, NULL);
    ShowWindow(w, SW_SHOW);
    drain();
    return w;
}

static const char *names[] = {"File", "Edit", "Search", "Window", "Longer title", "Help", "&Options", "x"};

static HMENU texts(int count) {
    HMENU m = CreateMenu();
    int i;
    for (i = 0; i < count; i++) AppendMenuA(m, MF_POPUP, (UINT)sub(100 * (i + 1)), names[i]);
    return m;
}

static void widths(HWND w, HMENU m, int height) {
    static const int list[] = {400, 330, 280, 250, 220, 180, 150, 130, 110, 60, 400};
    char what[40];
    int i;
    for (i = 0; i < sizeof list / sizeof list[0]; i++) {
        SetWindowPos(w, 0, 0, 0, list[i], height, SWP_NOMOVE | SWP_NOZORDER);
        wsprintfA(what, "%d wide", list[i]);
        state(w, m, what);
    }
}

/* The hit-test code every 4 pixels down the window at x, and the colour there. */
static void column(HWND w, int x, const char *what) {
    RECT r;
    HDC dc;
    int y, last = -99;
    COLORREF c, old = 0xFF000000;
    GetWindowRect(w, &r);
    wsprintfA(line, "  %s, hit tests down x=%d:", what, x);
    for (y = 0; y < r.bottom - r.top; y++) {
        int hit = SendMessageA(w, WM_NCHITTEST, 0, MAKELONG(r.left + x, r.top + y));
        if (hit != last) wsprintfA(END, " %d:%d", y, hit);
        last = hit;
    }
    put();
    wsprintfA(line, "  %s, colours down x=%d:", what, x);
    dc = GetWindowDC(w);
    for (y = 0; y < r.bottom - r.top && y < 120; y++) {
        c = GetPixel(dc, x, y);
        if (c != old) wsprintfA(END, " %d:%lX", y, c);
        old = c;
    }
    ReleaseDC(w, dc);
    put();
}

static void track(HWND w, WPARAM command, LPARAM key, const char *list) {
    wsprintfA(line, "  keys %s:", list);
    keys = list;
    top_window = w;
    SetForegroundWindow(w);
    drain();
    listening = 1;
    SetTimer(w, 1, 300, NULL);
    SendMessageA(w, WM_SYSCOMMAND, command, key);
    listening = 0;
    KillTimer(w, 1);
    line[0] = 0;
    drain();
}

/* The items of a bar's template, one of them with MF_BITMAP and a text. */
static WORD bitmap_text[] = {0, 0, 0, 80, 'O', 'n', 'e', 0, MF_BITMAP, 81, 'T', 'w', 'o', 0,
                             0, 82, 'T', 'h', 'r', 'e', 'e', 0, MF_END, 83, 'F', 'o', 'u', 'r', 0};

static HWND client;

LRESULT CALLBACK frame(HWND w, UINT message, WPARAM wp, LPARAM lp) { return DefFrameProcA(w, client, message, wp, lp); }

/* What an item's bitmap is, and its ID. */
static void bitmap_of(HMENU m, int i) {
    MENUITEMINFOA info;
    info.cbSize = sizeof info;
    info.fMask = MIIM_BITMAP | MIIM_ID | MIIM_FTYPE;
    info.hbmpItem = NULL;
    info.fType = info.wID = 0;
    wsprintfA(line, "  item %d: read %d, type %X, id %X, bitmap %d", i, GetMenuItemInfoA(m, i, TRUE, &info) != 0, info.fType,
              i ? info.wID : 0, (UINT_PTR)info.hbmpItem < 16 ? (int)(UINT_PTR)info.hbmpItem : -1);
    put();
}

/* Where the colours change from left to right, from x to end, in the row y. */
static void across(HWND w, int x, int end, int y) {
    HDC dc;
    COLORREF last = CLR_INVALID, now;
    UpdateWindow(w);
    dc = GetWindowDC(w);
    wsprintfA(line, "  colours across y=%d:", y);
    for (; x < end; x++) {
        now = GetPixel(dc, x, y);
        if (now != last) wsprintfA(END, " %d:%X", x, now);
        last = now;
    }
    ReleaseDC(w, dc);
    put();
}

/* Windows' own bitmaps on a bar, by their numbers. */
static void own_bitmaps(void) {
    int n;
    wsprintfA(line, "Windows' own bitmaps, SM_CXMENUSIZE %d, SM_CYMENUSIZE %d, SM_CXSIZE %d", GetSystemMetrics(SM_CXMENUSIZE),
              GetSystemMetrics(SM_CYMENUSIZE), GetSystemMetrics(SM_CXSIZE));
    put();
    for (n = 1; n <= 11; n++) {
        HMENU m = CreateMenu();
        HWND w;
        RECT a, b;
        MENUITEMINFOA info;
        int appended, inserted;
        if (n == 4) {
            DestroyMenu(m);
            continue;
        }
        info.cbSize = sizeof info;
        info.fMask = MIIM_TYPE | MIIM_ID;
        info.fType = MFT_BITMAP;
        info.wID = 2;
        info.dwTypeData = (LPSTR)(UINT_PTR)n;
        info.cch = 0;
        AppendMenuA(m, MF_STRING, 1, "One");
        appended = AppendMenuA(m, MF_BITMAP, 2, (LPCSTR)(UINT_PTR)n);
        if (appended) DeleteMenu(m, 1, MF_BYPOSITION);
        inserted = InsertMenuItemA(m, 1, TRUE, &info);
        AppendMenuA(m, MF_STRING, 3, "Two");
        w = CreateWindowA("BarWrap", "Bar", WS_OVERLAPPEDWINDOW, 20, 20, 400, 200, NULL, m, inst, NULL);
        ShowWindow(w, SW_SHOW);
        GetMenuItemRect(w, m, 1, &a);
        GetMenuItemRect(w, m, 2, &b);
        wsprintfA(line, "  %d: AppendMenu %d, InsertMenuItem %d, %d items; %d wide, %d high, the next one starts %d after it", n, appended != 0,
                  inserted != 0, GetMenuItemCount(m), a.right - a.left, a.bottom - a.top, b.left - a.right);
        put();
        across(w, a.left - 20, a.right - 20, 32);
        DestroyWindow(w);
    }
}

/* A frame with a maximized MDI child, whose icon and buttons are on the bar. */
static void mdi(void) {
    HMENU m = texts(8);
    HWND w, child;
    WNDCLASSA c;
    CLIENTCREATESTRUCT create;
    MDICREATESTRUCTA made;
    int i;
    lstrcpyA(line, "a frame with a maximized MDI child");
    put();
    GetClassInfoA(inst, "BarWrap", &c);
    c.lpfnWndProc = frame;
    c.lpszClassName = "BarFrame";
    RegisterClassA(&c);
    c.lpfnWndProc = DefMDIChildProcA;
    c.lpszClassName = "BarChild";
    RegisterClassA(&c);
    w = CreateWindowA("BarFrame", "Bar", WS_OVERLAPPEDWINDOW, 20, 20, 400, 200, NULL, m, inst, NULL);
    create.hWindowMenu = NULL;
    create.idFirstChild = 5000;
    client = CreateWindowA("MDICLIENT", "", WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 10, 10, w, (HMENU)1, inst, &create);
    ShowWindow(w, SW_SHOW);
    made.szClass = "BarChild";
    made.szTitle = "Child";
    made.hOwner = inst;
    made.x = made.y = 0;
    made.cx = made.cy = 100;
    made.style = 0;
    made.lParam = 0;
    child = (HWND)SendMessageA(client, WM_MDICREATE, 0, (LPARAM)&made);
    state(w, m, "the child isn't maximized");
    SendMessageA(client, WM_MDIMAXIMIZE, (WPARAM)child, 0);
    state(w, m, "maximized");
    for (i = 0; i < GetMenuItemCount(m); i++) wsprintfA(END, " %X", GetMenuState(m, i, MF_BYPOSITION) & 0xFFFF);
    wsprintfA(END, " are the items' states");
    put();
    for (i = 0; i < GetMenuItemCount(m); i++)
        if (i == 0 || i > 8) bitmap_of(m, i);
    across(w, 4, 24, 32);
    widths(w, m, 200);
    SendMessageA(client, WM_MDIRESTORE, (WPARAM)child, 0);
    state(w, m, "the child restored");
    DestroyWindow(w);
    client = NULL;
}

/* A bar with a bitmap of each height, and the colours down it. */
static void bitmaps(void) {
    static const int high[] = {8, 16, 17, 18, 19, 24, 30};
    char what[40];
    int i;
    lstrcpyA(line, "black bitmaps 50 wide on the second row");
    put();
    for (i = 0; i < sizeof high / sizeof high[0]; i++) {
        HMENU m = texts(1);
        HBITMAP b = CreateBitmap(50, high[i], 1, 1, NULL);
        HDC dc = CreateCompatibleDC(NULL);
        HWND w;
        HGDIOBJ old = SelectObject(dc, b);
        PatBlt(dc, 0, 0, 50, high[i], BLACKNESS);
        SelectObject(dc, old);
        DeleteDC(dc);
        AppendMenuA(m, MF_BITMAP | MF_MENUBREAK, 90, (LPCSTR)b);
        w = make(m, WS_OVERLAPPEDWINDOW, 200, 200);
        wsprintfA(what, "%d high", high[i]);
        state(w, m, what);
        column(w, 20, what);
        DestroyWindow(w);
        DeleteObject(b);
    }
}

static void run(void) {
    HMENU m;
    HWND w;
    HBITMAP bitmap;
    RECT r;

    wsprintfA(line, "SM_CYMENU %d", GetSystemMetrics(SM_CYMENU));
    put();

    lstrcpyA(line, "texts");
    put();
    m = texts(8);
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    SetWindowPos(w, 0, 0, 0, 180, 200, SWP_NOMOVE | SWP_NOZORDER);
    drain();
    column(w, 8, "180 wide");
    column(w, 170, "180 wide");
    GetClientRect(w, &r);
    AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, TRUE);
    wsprintfA(line, "  AdjustWindowRect of its client area: %d,%d %d by %d", r.left, r.top, r.right - r.left, r.bottom - r.top);
    put();
    track(w, SC_KEYMENU, 0, "RRRRRRRRR");
    track(w, SC_KEYMENU, 0, "LLL");
    track(w, SC_KEYMENU, 0, "RRDRREHNU");
    track(w, SC_KEYMENU, 'o', "DRLE");
    SetWindowPos(w, 0, 0, 0, 180, 60, SWP_NOMOVE | SWP_NOZORDER);
    state(w, m, "60 high");
    SetWindowPos(w, 0, 0, 0, 180, 200, SWP_NOMOVE | SWP_NOZORDER);
    DeleteMenu(m, 7, MF_BYPOSITION);
    DeleteMenu(m, 6, MF_BYPOSITION);
    DeleteMenu(m, 5, MF_BYPOSITION);
    state(w, m, "three deleted");
    DrawMenuBar(w);
    state(w, m, "DrawMenuBar");
    AppendMenuA(m, MF_STRING, 50, "Appended item");
    state(w, m, "one appended");
    DrawMenuBar(w);
    state(w, m, "DrawMenuBar");
    ModifyMenuA(m, 0, MF_BYPOSITION | MF_STRING, 51, "A much longer first");
    DrawMenuBar(w);
    state(w, m, "first made longer");
    SetMenu(w, NULL);
    state(w, m, "SetMenu(NULL)");
    SetMenu(w, m);
    state(w, m, "SetMenu");
    DestroyWindow(w);

    lstrcpyA(line, "MF_MENUBREAK on the third, MF_MENUBARBREAK on the fifth");
    put();
    m = texts(3);
    ModifyMenuA(m, 2, MF_BYPOSITION | MF_STRING | MF_MENUBREAK, 60, "Break");
    AppendMenuA(m, MF_STRING, 61, "Four");
    AppendMenuA(m, MF_STRING | MF_MENUBARBREAK, 62, "Bar break");
    AppendMenuA(m, MF_STRING, 63, "Six");
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    column(w, 8, "400 wide");
    track(w, SC_KEYMENU, 0, "RRRRRR");
    DestroyWindow(w);

    lstrcpyA(line, "MF_RIGHTJUSTIFY on the sixth of seven");
    put();
    m = texts(5);
    AppendMenuA(m, MF_STRING | MF_RIGHTJUSTIFY, 70, "Right");
    AppendMenuA(m, MF_STRING, 71, "After");
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    DestroyWindow(w);

    lstrcpyA(line, "MF_RIGHTJUSTIFY on the second of four");
    put();
    m = texts(1);
    AppendMenuA(m, MF_STRING | MF_RIGHTJUSTIFY, 72, "Right");
    AppendMenuA(m, MF_STRING, 73, "After it");
    AppendMenuA(m, MF_STRING, 74, "Last of all");
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    DestroyWindow(w);

    lstrcpyA(line, "a help item by \\b");
    put();
    m = texts(3);
    AppendMenuA(m, MF_STRING, 75, "\bHelp");
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    DestroyWindow(w);

    lstrcpyA(line, "owner-drawn 60 by 10 and 40, a separator, a bitmap of 50 by 30");
    put();
    m = CreateMenu();
    bitmap = CreateBitmap(50, 30, 1, 1, NULL);
    AppendMenuA(m, MF_OWNERDRAW, 900, NULL);
    AppendMenuA(m, MF_OWNERDRAW, 901, NULL);
    AppendMenuA(m, MF_SEPARATOR, 0, NULL);
    AppendMenuA(m, MF_STRING, 76, "Text");
    AppendMenuA(m, MF_BITMAP, 77, (LPCSTR)bitmap);
    AppendMenuA(m, MF_STRING, 78, "After");
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    widths(w, m, 200);
    SetWindowPos(w, 0, 0, 0, 150, 200, SWP_NOMOVE | SWP_NOZORDER);
    drain();
    column(w, 8, "150 wide");
    DestroyWindow(w);

    lstrcpyA(line, "a popup window with WS_BORDER");
    put();
    m = texts(8);
    w = make(m, WS_POPUP | WS_BORDER, 180, 200);
    widths(w, m, 200);
    DestroyWindow(w);

    lstrcpyA(line, "maximized after 180 wide, and minimized");
    put();
    m = texts(8);
    w = make(m, WS_OVERLAPPEDWINDOW, 180, 200);
    ShowWindow(w, SW_MAXIMIZE);
    state(w, m, "maximized");
    ShowWindow(w, SW_RESTORE);
    state(w, m, "restored");
    ShowWindow(w, SW_MINIMIZE);
    ShowWindow(w, SW_RESTORE);
    state(w, m, "minimized and restored");
    DestroyWindow(w);

    lstrcpyA(line, "a template whose second item has MF_BITMAP and a text");
    put();
    m = LoadMenuIndirectA((LPCVOID)bitmap_text);
    w = make(m, WS_OVERLAPPEDWINDOW, 400, 200);
    wsprintfA(line, "  its state is %X", GetMenuState(m, 1, MF_BYPOSITION));
    put();
    widths(w, m, 200);
    DestroyWindow(w);
    bitmaps();
    mdi();
    own_bitmaps();
}

void start(void) {
    WNDCLASSA c;
    inst = GetModuleHandleA(NULL);
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = LoadCursorA(NULL, (LPCSTR)IDC_ARROW);
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszMenuName = NULL;
    c.lpszClassName = "BarWrap";
    RegisterClassA(&c);
    run();
    lstrcpyA(line, "done");
    put();
    ExitProcess(0);
}
