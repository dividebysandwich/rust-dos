/* Where a menu puts the text after a tab and after 08h (\a in a resource
   script's MENUITEM): the columns with text in each item of some popup
   menus and of a menu bar. README.md says how to run it. */
#include <windows.h>

#define TAB "\t"
#define RIGHT "\b"
#define DIRECTORY "C:\\PRB\\"
/* build.sh builds this as a 16-bit program, build.cmd as a 32-bit one. */
#ifdef _WIN32
#define LOG "MENUTX32.TXT"
#define _export
#else
#define LOG "MENUTEXT.TXT"
#endif

static HFILE out;
static HWND frame;
static int count;
static BOOL measured;

static void put(LPCSTR line) {
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
}

/* The columns of [left, right) by [top, bottom) on the screen that have a
   pixel of `color`, from `left`, as runs with less than 6 empty ones in
   them. */
static void columns(LPCSTR name, int left, int top, int right, int bottom, COLORREF color) {
    char line[200];
    HDC dc = GetDC(NULL);
    int x, y, first = -1, last = 0;
    lstrcpy(line, name);
    for (x = left; x <= right + 6; x++) {
        BOOL hit = FALSE;
        for (y = top; y < bottom && x < right && !hit; y++) hit = GetPixel(dc, x, y) == color;
        if (hit) {
            if (first < 0) first = x;
            last = x;
        } else if (first >= 0 && x - last >= 6) {
            wsprintf(line + lstrlen(line), " %d-%d", first - left, last - left);
            first = -1;
        }
    }
    ReleaseDC(NULL, dc);
    put(line);
}

static void measure(HWND menu) {
    RECT r;
    char name[40];
    int i, height;
    GetWindowRect(menu, &r);
    wsprintf(name, "  window %d by %d", r.right - r.left, r.bottom - r.top);
    put(name);
    height = (r.bottom - r.top - 6) / count;
    for (i = 0; i < count; i++) {
        wsprintf(name, "  item %d:", i);
        columns(name, r.left, r.top + 3 + i * height, r.right - 3, r.top + 3 + (i + 1) * height,
                GetSysColor(COLOR_MENUTEXT));
    }
}

LRESULT CALLBACK _export frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    HWND menu;
    if (msg == WM_TIMER && !measured) {
        menu = FindWindow("#32768", NULL);
        if (menu && IsWindowVisible(menu)) {
            measured = TRUE;
            measure(menu);
        } else
            put("  no menu's window");
        /* Escape closes the menu: the menu's loop reads it. */
        PostMessage(hwnd, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        PostMessage(hwnd, WM_KEYUP, VK_ESCAPE, 0xC0010001L);
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

/* An item's string, with 08h as ^, and its state. */
static void stored(HMENU menu, int id) {
    char text[60], line[100], *c;
    int n = GetMenuString(menu, id, text, sizeof text, MF_BYCOMMAND);
    for (c = text; *c; c++)
        if (*c == 8) *c = '^';
        else if (*c == 9) *c = '>';
    wsprintf(line, "  item %d: %d characters, '%s', state %04X", id, n, (LPSTR)text,
             GetMenuState(menu, id, MF_BYCOMMAND));
    put(line);
}

static void popup(LPCSTR name, LPCSTR a, LPCSTR b, LPCSTR c) {
    HMENU menu = CreatePopupMenu();
    MSG msg;
    int tries;
    put(name);
    AppendMenu(menu, MF_STRING, 101, a);
    AppendMenu(menu, MF_STRING, 102, b);
    AppendMenu(menu, MF_STRING, 103, c);
    count = 3;
    measured = FALSE;
    /* A menu that closes before the timer fires is shown again. */
    for (tries = 0; tries < 5 && !measured; tries++) {
        SetTimer(frame, 1, 700, NULL);
        TrackPopupMenu(menu, 0, 40, 200, 0, frame, NULL);
        KillTimer(frame, 1);
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    }
    if (!measured) put("  not measured");
    stored(menu, 101);
    DestroyMenu(menu);
}

static void show_bar(LPCSTR name, HMENU menu) {
    HMENU old = GetMenu(frame);
    RECT r;
    POINT origin;
    MSG msg;
    int height = GetSystemMetrics(SM_CYMENU);
    SetMenu(frame, menu);
    if (old) DestroyMenu(old);
    DrawMenuBar(frame);
    UpdateWindow(frame);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    GetClientRect(frame, &r);
    origin.x = origin.y = 0;
    ClientToScreen(frame, &origin);
    put(name);
    columns("  bar:", origin.x, origin.y - height, origin.x + r.right, origin.y - 1,
            GetSysColor(COLOR_MENUTEXT));
    stored(menu, 202);
    stored(menu, 203);
}

static void bar(LPCSTR name, LPCSTR a, LPCSTR b, LPCSTR c, UINT flags) {
    HMENU menu = CreateMenu();
    AppendMenu(menu, MF_STRING, 201, a);
    AppendMenu(menu, MF_STRING, 202, b);
    AppendMenu(menu, MF_STRING | flags, 203, c);
    show_bar(name, menu);
}

/* The last item opens a menu, as a Help menu does. */
static void submenu_bar(LPCSTR name, BOOL insert) {
    HMENU menu = CreateMenu(), help = CreatePopupMenu();
    AppendMenu(help, MF_STRING, 301, "About");
    if (insert) InsertMenu(menu, 0, MF_BYPOSITION | MF_POPUP, (UINT)help, RIGHT "Help");
    else AppendMenu(menu, MF_STRING, 201, "File");
    if (insert) InsertMenu(menu, 0, MF_BYPOSITION | MF_STRING, 202, "Edit");
    else AppendMenu(menu, MF_STRING, 202, "Edit");
    if (insert) InsertMenu(menu, 0, MF_BYPOSITION | MF_STRING, 201, "File");
    else AppendMenu(menu, MF_POPUP, (UINT)help, RIGHT "Help");
    show_bar(name, menu);
}

/* A bar of LoadMenuIndirect, as a resource's menu is made. Its strings are
   of 16-bit characters in a 32-bit template. */
static void word(BYTE **at, WORD value) {
    *(*at)++ = LOBYTE(value);
    *(*at)++ = HIBYTE(value);
}

static void template_item(BYTE **at, WORD flags, WORD id, const char *text) {
    word(at, flags);
    word(at, id);
    do {
#ifdef _WIN32
        word(at, *text);
#else
        *(*at)++ = *text;
#endif
    } while (*text++);
}

static void template_bar(LPCSTR name, const char *b, const char *c) {
    static WORD buffer[100];
    BYTE *at = (BYTE *)buffer;
    word(&at, 0);
    word(&at, 0);
    template_item(&at, 0, 201, "File");
    template_item(&at, 0, 202, b);
    template_item(&at, MF_END, 203, c);
    show_bar(name, LoadMenuIndirect((const void FAR *)buffer));
}

static BOOL templates(void) {
#ifndef _WIN32
    HFILE f = _lopen(DIRECTORY "TEMPLATE", 0);
    if (f == HFILE_ERROR) return FALSE;
    _lclose(f);
#endif
    return TRUE;
}

static void template_submenu(LPCSTR name) {
    static WORD buffer[100];
    BYTE *at = (BYTE *)buffer;
    const char *c = RIGHT "Help";
    word(&at, 0);
    word(&at, 0);
    template_item(&at, 0, 201, "File");
    template_item(&at, 0, 202, "Edit");
    /* A popup's entry has no id; its items follow. */
    word(&at, MF_POPUP | MF_END);
    do {
#ifdef _WIN32
        word(&at, *c);
#else
        *at++ = *c;
#endif
    } while (*c++);
    template_item(&at, MF_END, 301, "About");
    show_bar(name, LoadMenuIndirect((const void FAR *)buffer));
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show) {
    static WNDCLASS wc;
    char text[60];
    (void)prev; (void)line; (void)show;
    out = _lcreat(DIRECTORY LOG, 0);
    wc.lpfnWndProc = frame_proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "MenuTextProbe";
    RegisterClass(&wc);
    frame = CreateWindow("MenuTextProbe", "", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 500, 150,
                         NULL, NULL, inst, NULL);
    /* The pointer away from the menus: an item under it is selected. */
    SetCursorPos(630, 470);
    wsprintf(text, "SM_CYMENU %d, SM_CXMENUCHECK %d", GetSystemMetrics(SM_CYMENU),
             LOWORD(GetMenuCheckMarkDimensions()));
    put(text);
    popup("tabs", "Pause" TAB "F3", "New Game" TAB "F2", "Exit" TAB "Alt+X");
    popup("neither", "Pause", "New Game", "Exit");
    popup("08h", "Pause" RIGHT "F3", "New Game" RIGHT "F2", "Exit" RIGHT "Alt+X");
    popup("08h, a longer item without", "Pause" RIGHT "F3", "New Game, a longer text", "Exit" RIGHT "Alt+X");
    popup("a tab, 08h and a longer item", "Pause" TAB "F3", "New Game, a longer text", "Exit" RIGHT "Alt+X");
    popup("a tab and 08h", "Pause" TAB "Ctrl+Shift+F3", "New Game" RIGHT "F2", "Exit");
    popup("a tab and 08h in one item", "Pause" TAB "F3" RIGHT "x", "New Game" RIGHT "F2" TAB "y", "Exit");
    popup("08h first", RIGHT "F3", "New Game, a longer text", TAB "F3");
    popup("08h first and a tab", RIGHT "X" TAB "F3", "New Game", "Exit");
    bar("bar without", "File", "Edit", "Help", 0);
    bar("bar, 08h first in the last", "File", "Edit", RIGHT "Help", 0);
    bar("bar, 08h first in the second", "File", RIGHT "Edit", "Help", 0);
    bar("bar, 08h inside", "File", "Edit" RIGHT "x", "Help", 0);
    bar("bar, a tab inside", "File", "Edit" TAB "x", "Help", 0);
    /* MF_HELP, 4000h, which Windows 95 calls MFT_RIGHTJUSTIFY. */
    bar("bar, MF_HELP on the last", "File", "Edit", "Help", 0x4000);
    submenu_bar("bar, 08h first in the last, a submenu", FALSE);
    submenu_bar("bar of InsertMenu, 08h first in the last, a submenu", TRUE);
    /* rust-dos has no 16-bit LoadMenuIndirect: the 16-bit program makes
       these bars only if it finds the file. */
    if (templates()) {
        template_bar("a template's bar", "Edit", "Help");
        template_bar("a template's bar, 08h first in the last", "Edit", RIGHT "Help");
        template_bar("a template's bar, 08h first in the second", RIGHT "Edit", "Help");
        template_submenu("a template's bar, 08h first in the last, a submenu");
    }
    put("done");
    _lclose(out);
    return 0;
}

#ifdef _WIN32
void start(void) {
    ExitProcess(WinMain(GetModuleHandle(NULL), NULL, NULL, 0));
}
#endif
