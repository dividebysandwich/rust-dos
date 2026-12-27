/* What a menu's owner-drawn items get as their data (itemData of
   WM_MEASUREITEM and WM_DRAWITEM) when the menu comes from a template:
   LoadMenuIndirect and LoadMenu. README.md says how to run it. */
#include <windows.h>

/* build.sh builds this as a 16-bit program, build.cmd as a 32-bit one. */
#ifdef _WIN32
#define LOG "C:\\PRB\\MENUTP32.TXT"
#define _export
#define _loadds
static LPVOID (WINAPI *map)(DWORD);
#else
#define LOG "C:\\PRB\\MENUTPL.TXT"
#endif

static char line[400];
static HWND frame;
static HMENU popup;
static BYTE FAR *start;
static DWORD size;

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

#define END (line + lstrlen(line))

/* What `data` is: where in the template, and what is there. */
static void tell(DWORD data) {
#ifdef _WIN32
    BYTE *p = (BYTE *)data;
    if (p >= start && p < start + size) {
        wsprintf(END, "at %lu of the template, \"%ls\"", (DWORD)(p - start), p);
        return;
    }
    p = map ? (BYTE *)map(data) : NULL;
    if (HIWORD(data) && p && !IsBadReadPtr(p, 8)) {
        wsprintf(END, "a 16:16 pointer, offset %u, to %02X %02X %02X %02X", LOWORD(data), p[0], p[1], p[2], p[3]);
        return;
    }
    if (!IsBadReadPtr((void *)data, 8)) {
        p = (BYTE *)data;
        wsprintf(END, "another address, to %02X %02X %02X %02X", p[0], p[1], p[2], p[3]);
        return;
    }
#else
    BYTE FAR *p = (BYTE FAR *)data;
    if (HIWORD(data) == HIWORD((DWORD)start) && LOWORD(data) < size) {
        wsprintf(END, "at %u of the template, \"%s\"", LOWORD(data) - LOWORD((DWORD)start), (LPSTR)p);
        return;
    }
    if (HIWORD(data) && !IsBadReadPtr(p, 4)) {
        wsprintf(END, "a pointer, offset %u, to %02X %02X %02X %02X \"%s\"", LOWORD(data), p[0], p[1], p[2], p[3], (LPSTR)p);
        return;
    }
#endif
    wsprintf(END, HIWORD(data) ? "another value, low word %04X" : "%u", LOWORD(data));
}

static void item(LPCSTR message, UINT id, UINT state, DWORD data) {
    int i;
    wsprintf(line, "  %s ", message);
    for (i = 0; i < GetMenuItemCount(popup); i++)
        if (GetSubMenu(popup, i) == (HMENU)id) {
            wsprintf(END, "popup %d", i);
            break;
        }
    if (i == GetMenuItemCount(popup)) wsprintf(END, "%u", id);
    wsprintf(END, " state %X: ", state);
    tell(data);
    put();
}

/* Apart from `proc`: a 16-bit compiler loads lParam's selector as soon as it
   sees it used as a pointer, and most messages have none there. */
static void measured(MEASUREITEMSTRUCT FAR *m) {
    m->itemWidth = 80;
    m->itemHeight = 16;
    item("measure", m->itemID, 0, m->itemData);
}

static void drawn(DRAWITEMSTRUCT FAR *d) {
    item("draw", d->itemID, d->itemState, d->itemData);
    if ((HMENU)d->hwndItem != popup) lstrcpy(line, "    hwndItem isn't the menu"), put();
}

LRESULT CALLBACK _export _loadds proc(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_MEASUREITEM) {
        measured((MEASUREITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    if (message == WM_DRAWITEM) {
        drawn((DRAWITEMSTRUCT FAR *)lp);
        return TRUE;
    }
    if (message == WM_INITMENUPOPUP) wsprintf(line, "  opens %d", LOWORD(lp)), put();
    return DefWindowProc(w, message, wp, lp);
}

static void show(HMENU menu, int from) {
    int i;
    POINT at;
    MSG m;
    popup = menu;
    for (i = 0; i < GetMenuItemCount(menu); i++) {
        char text[40];
        int n;
        text[0] = 0;
        n = GetMenuString(menu, i, text, 40, MF_BYPOSITION);
        wsprintf(line, "  item %d: id %d, state %04X, text %d \"%s\"", i,
                 GetSubMenu(menu, i) ? -2 : (int)(short)GetMenuItemID(menu, i),
                 GetSubMenu(menu, i) ? GetMenuState(menu, i, MF_BYPOSITION) & 0xFF : GetMenuState(menu, i, MF_BYPOSITION), n, (LPSTR)text);
        put();
    }
    at.x = from;
    at.y = 40;
    PostMessage(frame, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
    PostMessage(frame, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
    TrackPopupMenu(menu, TPM_LEFTALIGN, at.x, at.y, 0, frame, NULL);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&m);
}

static void all(LPCSTR how, HMENU menu) {
    HMENU top;
    int i;
    if (!menu) {
        wsprintf(line, "%s: no menu", how);
        put();
        return;
    }
    top = GetSubMenu(menu, 0);
    wsprintf(line, "%s: %d on the bar, %d in the popup", how, GetMenuItemCount(menu), top ? GetMenuItemCount(top) : -1);
    put();
    show(top, 40);
    for (i = 0; i < GetMenuItemCount(top); i++)
        if (GetSubMenu(top, i)) {
            wsprintf(line, " the popup in it");
            put();
            show(GetSubMenu(top, i), 200);
        }
    DestroyMenu(menu);
}

BOOL CALLBACK _export _loadds dialog(HWND w, UINT message, WPARAM wp, LPARAM lp) { return FALSE; }

/* The menu of a window and of a dialog, given by its name in the window
   class and in the dialog template. */
static void windows(HINSTANCE inst, LPCSTR what, LPCSTR name) {
    static BYTE template[80];
    WNDCLASS c;
    HWND w;
    HMENU menu;
    char how[60];
    int i, at;
    GetClassInfo(inst, "MenuTpl", &c);
    c.hInstance = inst;
    c.lpszMenuName = name;
    c.lpszClassName = name;
    RegisterClass(&c);
    w = CreateWindow(name, "", WS_OVERLAPPEDWINDOW, 0, 0, 200, 100, NULL, NULL, inst, NULL);
    menu = GetMenu(w);
    SetMenu(w, NULL);
    wsprintf(how, "%s, the class's menu", what);
    all(how, menu);
    DestroyWindow(w);

    *(DWORD *)template = WS_POPUP | WS_CAPTION;
#ifdef _WIN32
    /* After the style: dwExtendedStyle, cdit and the place, 14 bytes. */
    at = 18;
    template[14] = 50;
    template[16] = 30;
    for (i = 0; i < 8; i++) template[at + 2 * i] = i < lstrlen(name) ? name[i] : 0;
    w = CreateDialogIndirect(inst, (LPCDLGTEMPLATE)template, frame, (DLGPROC)dialog);
#else
    /* After the style: a byte of cdit and the place. */
    at = 13;
    template[9] = 50;
    template[11] = 30;
    for (i = 0; i < 8; i++) template[at + i] = i < lstrlen(name) ? name[i] : 0;
    w = CreateDialogIndirect(inst, (void FAR *)template, frame, (DLGPROC)dialog);
#endif
    wsprintf(how, "%s, the dialog's menu", what);
    menu = w ? GetMenu(w) : NULL;
    if (w) SetMenu(w, NULL);
    all(how, menu);
    if (w) DestroyWindow(w);
}

static void with(HINSTANCE inst, LPCSTR what, LPCSTR name) {
    HRSRC r;
    HGLOBAL loaded, copy;
    BYTE FAR *from;
    DWORD i;
    char how[60];
    /* Before this program loads the resource itself, which could keep it. */
    start = NULL;
    size = 0;
    wsprintf(how, "%s, LoadMenu alone", what);
    all(how, LoadMenu(inst, name));
    r = FindResource(inst, name, RT_MENU);
    size = SizeofResource(inst, r);
    loaded = LoadResource(inst, r);
    from = (BYTE FAR *)LockResource(loaded);
    copy = GlobalAlloc(GMEM_MOVEABLE, size);
    start = (BYTE FAR *)GlobalLock(copy);
    for (i = 0; i < size; i++) start[i] = from[i];
    wsprintf(how, "%s, LoadMenuIndirect", what);
    all(how, LoadMenuIndirect(start));
    GlobalUnlock(copy);
    GlobalFree(copy);
    start = from;
    wsprintf(how, "%s, LoadMenu", what);
    all(how, LoadMenu(inst, name));
    windows(inst, what, name);
}

static int run(HINSTANCE inst) {
    WNDCLASS c;
    MSG m;
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = (WNDPROC)proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = LoadCursor(NULL, IDC_ARROW);
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszMenuName = NULL;
    c.lpszClassName = "MenuTpl";
    RegisterClass(&c);
    SetCursorPos(600, 440);
    frame = CreateWindow("MenuTpl", "Menu templates", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 10, 400, 300, NULL, NULL, inst, NULL);
    UpdateWindow(frame);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&m);
    with(inst, "MENU", "OLD");
    with(inst, "MENUEX", "EX");
    lstrcpy(line, "done");
    put();
    return 0;
}

#ifdef _WIN32
void start32(void) {
    /* MapSL, which Windows 98 exports by its ordinal and name. */
    map = (LPVOID(WINAPI *)(DWORD))GetProcAddress(GetModuleHandle("KERNEL32.DLL"), "MapSL");
    ExitProcess(run(GetModuleHandle(NULL)));
}
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) { return run(inst); }
#endif
