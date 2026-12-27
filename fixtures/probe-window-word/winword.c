/* What a Win16 program's GetWindowWord and SetWindowWord do with each
   negative index. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\WINWORD.TXT"
/* The 16-bit header has the ID as a word only. */
#define GWL_ID GWW_ID
#define END (line + lstrlen(line))

static char line[1000];
static HINSTANCE inst;
static int listening;

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

LRESULT CALLBACK _export _loadds proc(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (listening) wsprintf(END, " <%X %X>", message, message == 0x7C || message == 0x7D ? wp : 0);
    return DefWindowProc(w, message, wp, lp);
}

LRESULT CALLBACK _export _loadds other(HWND w, UINT message, WPARAM wp, LPARAM lp) {
    if (listening) lstrcat(line, " <other>");
    return DefWindowProc(w, message, wp, lp);
}

static HWND first, second, with_menu;

/* A handle by its name, since its number differs from system to system. */
static LPCSTR name(HWND w) {
    return w == NULL ? "none" : w == first ? "first" : w == second ? "second" : w == GetDesktopWindow() ? "desktop" : "another";
}

static void state(HWND w) {
    LONG p;
    listening = 0;
    p = GetWindowLong(w, GWL_WNDPROC);
    wsprintf(END, " style %lX ex %lX id %lX", GetWindowLong(w, GWL_STYLE), GetWindowLong(w, GWL_EXSTYLE),
             w == with_menu ? 0L : GetWindowLong(w, GWL_ID));
    wsprintf(END, " parent %s procedure %s instance %s", name(GetParent(w)),
             (LPSTR)(p == (LONG)proc ? "same" : p == (LONG)other ? "other" : "changed"), (LPSTR)(GetWindowWord(w, GWW_HINSTANCE) == (WORD)inst ? "same" : "changed"));
}

static HWND make(int kind) {
    if (kind == 0) return CreateWindow("Word", "child", 0x50C00123L, 5, 5, 50, 50, first, (HMENU)0x1234, inst, NULL);
    if (kind == 3) {
        HMENU m = CreateMenu();
        AppendMenu(m, MF_STRING, 1, "One");
        return CreateWindow("Word", "menu", 0x00CF0123L, 5, 5, 50, 50, NULL, m, inst, NULL);
    }
    if (kind == 1) return CreateWindow("Word", "owned", 0x80C00123L, 5, 5, 50, 50, first, NULL, inst, NULL);
    return CreateWindowEx(8, "Word", "alone", 0x00CF0123L, 5, 5, 50, 50, NULL, NULL, inst, NULL);
}

/* The word at the index, in words that are the same on every system. */
static void word(HWND w, int index, WORD v) {
    LONG p = (LONG)proc;
    if (index == GWW_HINSTANCE) wsprintf(END, "%s", (LPSTR)(v == (WORD)inst ? "the instance" : "not the instance"));
    else if (index == GWW_HWNDPARENT) wsprintf(END, "%s", name((HWND)v));
    else if (index == -4 && v == LOWORD(p)) lstrcat(line, "the procedure's offset");
    else if (index == GWW_ID && v && w == with_menu) lstrcat(line, (HMENU)v == GetMenu(w) ? "the menu" : "not the menu");
    else if (index == -2 && v == HIWORD(p)) lstrcat(line, "the procedure's selector");
    else wsprintf(END, "%X", v);
}

static void set(int kind, int index, WORD v, LPCSTR what) {
    HWND w = make(kind);
    WORD old;
    with_menu = kind == 3 ? w : NULL;
    listening = 0;
    wsprintf(line, "  set %d to %s:", index, what);
    listening = 1;
    old = SetWindowWord(w, index, v);
    listening = 0;
    lstrcat(line, " gave ");
    word(w, index, old);
    lstrcat(line, ", now ");
    word(w, index, GetWindowWord(w, index));
    lstrcat(line, ";");
    state(w);
    put();
    SetWindowLong(w, GWL_WNDPROC, (LONG)proc);
    DestroyWindow(w);
}

static HMENU before, given;

static LPCSTR menu_name(HMENU m) {
    return m == NULL ? "0" : m == before ? "its menu" : m == given ? "the other menu" : (WORD)m == 0x77 ? "77" : "another";
}

/* GWW_ID and GWL_ID of a window with a menu, a child's too. */
static void menu_ids(LPCSTR what, int kind, int wide, int value) {
    HWND w = make(kind);
    LONG old;
    with_menu = NULL;
    before = GetMenu(w);
    given = CreateMenu();
    AppendMenu(given, MF_STRING, 2, "Two");
    if (value == 1) value = (int)given;
    wsprintf(line, "  %s: GetMenu %s, word %s, long %s;", what, (LPSTR)menu_name(before),
             (LPSTR)menu_name((HMENU)GetWindowWord(w, GWW_ID)), (LPSTR)menu_name((HMENU)LOWORD(GetWindowLong(w, GWL_ID))));
    if (wide) old = SetWindowLong(w, GWL_ID, (LONG)(WORD)value);
    else old = SetWindowWord(w, GWW_ID, (WORD)value);
    wsprintf(END, " set to %s gave %s, high word %X;", (LPSTR)menu_name((HMENU)value), (LPSTR)menu_name((HMENU)LOWORD(old)), HIWORD(old));
    wsprintf(END, " now GetMenu %s, word %s, long %s; its menu is one %d", (LPSTR)menu_name(GetMenu(w)),
             (LPSTR)menu_name((HMENU)GetWindowWord(w, GWW_ID)), (LPSTR)menu_name((HMENU)LOWORD(GetWindowLong(w, GWL_ID))),
             IsMenu(before) != 0);
    put();
    DestroyWindow(w);
    wsprintf(line, "    destroyed: its menu is one %d, the other %d", IsMenu(before) != 0, IsMenu(given) != 0);
    put();
}

/* The low word of the extended style, by kind and frame. */
static void edges(void) {
    static LONG kinds[] = {WS_CHILD, WS_POPUP, WS_POPUP | WS_CHILD, WS_OVERLAPPED};
    static LONG frames[] = {0, WS_BORDER, WS_DLGFRAME, WS_CAPTION, WS_THICKFRAME, WS_BORDER | WS_THICKFRAME,
                            WS_CAPTION | WS_THICKFRAME};
    static LONG asked[] = {0, WS_EX_DLGMODALFRAME, 0x100, 0x200, 0x20000};
    int k, f, e;
    HWND w;
    wsprintf(line, "marked for Windows %X", LOWORD(GetProcAddress(GetModuleHandle("KERNEL"), "GetExpWinVer")
             ? ((DWORD(FAR PASCAL *)(HINSTANCE))GetProcAddress(GetModuleHandle("KERNEL"), "GetExpWinVer"))(inst) : 0));
    put();
    for (k = 0; k < 4; k++)
        for (f = 0; f < 7; f++) {
            wsprintf(line, "  style %lX:", kinds[k] | frames[f]);
            for (e = 0; e < 5; e++) {
                w = CreateWindowEx(asked[e], "Word", "edge", kinds[k] | frames[f], 5, 5, 50, 50, k == 3 ? NULL : first,
                                   NULL, inst, NULL);
                wsprintf(END, " ex %lX gives %lX", asked[e], GetWindowLong(w, GWL_EXSTYLE));
                if (e == 0) {
                    SetWindowLong(w, GWL_STYLE, GetWindowLong(w, GWL_STYLE) | WS_THICKFRAME);
                    wsprintf(END, " (thick later %lX)", GetWindowLong(w, GWL_EXSTYLE));
                }
                DestroyWindow(w);
            }
            put();
        }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show) {
    static LPCSTR kinds[] = {"child", "owned popup", "overlapped", "overlapped with a menu"};
    WNDCLASS c;
    HWND w;
    int kind, i;
    inst = instance;
    _lclose(_lcreat(LOG, 0));
    c.style = 0;
    c.lpfnWndProc = (WNDPROC)proc;
    c.cbClsExtra = 0;
    c.cbWndExtra = 4;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = LoadCursor(NULL, IDC_ARROW);
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszMenuName = NULL;
    c.lpszClassName = "Word";
    RegisterClass(&c);
    first = CreateWindow("Word", "first", WS_OVERLAPPEDWINDOW, 0, 0, 200, 200, NULL, NULL, inst, NULL);
    second = CreateWindow("Word", "second", WS_OVERLAPPEDWINDOW, 0, 0, 200, 200, NULL, NULL, inst, NULL);
    for (kind = 0; kind < 4; kind++) {
        w = make(kind);
        with_menu = kind == 3 ? w : NULL;
        wsprintf(line, "%s:", kinds[kind]);
        state(w);
        put();
        for (i = -2; i >= -24; i -= 2) {
            wsprintf(line, "  get %d: ", i);
            word(w, i, GetWindowWord(w, i));
            put();
        }
        DestroyWindow(w);
        set(kind, GWL_STYLE, 0x0511, "511");
        set(kind, GWL_STYLE + 2, kind == 0 ? 0x4080 : 0x8080, "the kind and WS_BORDER's half");
        set(kind, GWL_EXSTYLE, 0x0024, "24");
        set(kind, GWL_EXSTYLE + 2, 0, "0");
        set(kind, GWL_EXSTYLE + 2, 0x0004, "4");
        set(kind, GWL_ID, 0x0077, "77");
        set(kind, GWL_ID + 2, 0x0055, "55");
        set(kind, GWW_HWNDPARENT, (WORD)second, "second");
        set(kind, GWW_HINSTANCE, (WORD)inst, "the instance");
        set(kind, GWL_WNDPROC, LOWORD((LONG)other), "another's offset");
        set(kind, GWL_WNDPROC + 2, HIWORD((LONG)other), "its selector");
        set(kind, GWL_WNDPROC + 2, HIWORD((LONG)GetProcAddress(GetModuleHandle("USER"), "DefWindowProc")), "USER's selector");
        set(kind, 0, 0x99, "99");
        set(kind, 4, 0x99, "99, past the extra words");
    }
    for (i = 0; i < 2; i++) {
        lstrcpy(line, i ? "SetWindowLong(GWL_ID) of a window with a menu" : "SetWindowWord(GWW_ID) of a window with a menu");
        put();
        menu_ids("77", 3, i, 0x77);
        menu_ids("0", 3, i, 0);
        menu_ids("another menu", 3, i, 1);
        menu_ids("another menu, of a window without one", 2, i, 1);
        menu_ids("77, of a window without one", 2, i, 0x77);
    }
    edges();
    lstrcpy(line, "done");
    put();
    return 0;
}
