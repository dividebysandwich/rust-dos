/* What becomes of a library's windows, classes and procedures when the
   library is freed, and as a program ends. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\LIBWIN.TXT"
#define CASES 61
/* The cases that Windows 98 SE doesn't come back from, or that leave the
   library broken for the others. Each runs alone, when the file
   C:\PRB\ONLY.TXT has its number. */
#define HANGS 34
#define WRECKS(n) ((n) == HANGS || (n) == 38 || (n) == 39 || (n) == 47 || (n) == 52 || (n) == 54 || \
                   (n) == 55)

typedef ATOM(FAR PASCAL *REGISTER)(LPCSTR, UINT);
typedef void(FAR PASCAL *WATCH)(HWND, UINT);
typedef void(FAR PASCAL *MODE)(int, LPCATCHBUF);
typedef BOOL(FAR PASCAL *INSTALL)(DWORD, DWORD, LPARAM, LPSTR, UINT);
typedef WORD(FAR PASCAL *OPEN)(DWORD, DWORD, UINT);

static HINSTANCE app, lib;
static HWND main_window;
static char line[200];
static FARPROC lib_proc, sub_proc, dialog_proc, timer_proc;
/* What the program's procedure and its hook do and log in some cases. */
static BOOL log_main, log_hook, refuse;
static HWND window_a, window_b, lib_window;
static HWND parent_w, owner_w, child_w;
static enum { NOTHING, LOOK, THROW, END, FREE, LOAD, AGAIN, PROCS, PROCS_THROW } in_destroy;
/* What the library's WEP does (libw.c). */
enum { ONLY_LOGS, SEES, FREES, DESTROYS, THROWS, ENDS, LOADS, SENDS, RELOADS, FAULTS, DIVIDES,
       FREES_V, FREES_X, LOADS_X };
/* The library that a codec's DRV_CLOSE frees, and the next codec's id. */
static HINSTANCE codec_frees;
static int codec_id;
static CATCHBUF back;
static HHOOK hook;
static void release(void);
static void procs(LPCSTR when);

/* What was written reaches the disk even if the next call never returns. */
static void flush(void);
#pragma aux flush = "mov ah, 0Dh" "int 21h" modify[ax];

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    flush();
}

/* The library and its window, as the program sees them now. */
static void look(LPCSTR when) {
    WNDCLASS c;
    HINSTANCE h = GetModuleHandle("LIBW");
    wsprintf(line, "    %s: library loaded %d, usage %d, its window %d, class LibA %d", when, h != 0,
             h ? GetModuleUsage(h) : 0, IsWindow(lib_window), GetClassInfo(lib, "LibA", &c) != 0);
    put(line);
}

static void end_task(void);
#pragma aux end_task = "mov ax, 4C00h" "int 21h" modify[ax];

LRESULT FAR PASCAL _export HookProc(int code, WPARAM w, LPARAM l) {
    if (log_hook) {
        wsprintf(line, "    hook: %d for %s", code,
                 (LPSTR)((HWND)w == lib_window ? "the library's window" : (HWND)w == main_window ? "the main window"
                                                                                               : "another"));
        put(line);
        if (refuse && code == HCBT_DESTROYWND)
            return 1;
    }
    return CallNextHookEx(hook, code, w, l);
}

/* A codec that the program installs in MSVIDEO. */
LRESULT FAR PASCAL _export Codec(DWORD id, HDRVR d, UINT m, LPARAM a, LPARAM b) {
    HINSTANCE h = codec_frees;
    if (!codec_id) {
        wsprintf(line, "    codec: %04X", m);
        put(line);
        return 1;
    }
    wsprintf(line, "    codec %ld: %04X", id, m);
    put(line);
    if (m == DRV_CLOSE && h) {
        codec_frees = 0;
        wsprintf(line, "    FreeLibrary again, LIBV's usage %d", GetModuleUsage(h));
        put(line);
        FreeLibrary(h);
        put("    back in the codec");
    }
    return m == DRV_OPEN ? codec_id++ : 1;
}

LRESULT FAR PASCAL _export AppProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    int what = in_destroy;
    if (h != main_window && main_window) {
        wsprintf(line, "    program's procedure: %04X %04X%s", m, w,
                 (LPSTR)(h == window_a ? ", window a" : h == window_b ? ", window b" : ""));
        put(line);
    } else if (log_main) {
        wsprintf(line, "    main window's procedure: %04X %04X", m, w);
        put(line);
    }
    if (m == WM_DESTROY && what != NOTHING && (h == main_window) == (what == FREE)) {
        in_destroy = NOTHING;
        look("in WM_DESTROY");
        if (what == PROCS || what == PROCS_THROW)
            procs("in WM_DESTROY");
        if (what == AGAIN) {
            put("    FreeLibrary again");
            FreeLibrary(lib);
            look("after it");
        }
        if (what == THROW || what == PROCS_THROW)
            Throw(back, 1);
        if (what == END)
            end_task();
        if (what == FREE)
            release();
        if (what == LOAD)
            LoadLibrary("C:\\PRB\\LIBW.DLL");
    }
    return DefWindowProc(h, m, w, l);
}

static ATOM reg_for(LPCSTR name, WNDPROC proc, HINSTANCE inst, UINT style) {
    WNDCLASS c;
    c.style = style;
    c.lpfnWndProc = proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = 0;
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    c.lpszMenuName = NULL;
    c.lpszClassName = name;
    return RegisterClass(&c);
}

static ATOM reg(LPCSTR name, WNDPROC proc) {
    return reg_for(name, proc, app, 0);
}

static LPCSTR proc_name(FARPROC p) {
    HINSTANCE user = GetModuleHandle("USER");
    if (p == lib_proc)
        return "the library's";
    if (p == sub_proc)
        return "the library's subclass";
    if (p == (FARPROC)AppProc)
        return "the program's";
    if (p == GetProcAddress(user, "DefWindowProc"))
        return "DefWindowProc";
    if (p == GetProcAddress(user, "DefDlgProc"))
        return "DefDlgProc";
    return "another";
}

/* The procedures of the program's windows that the library subclassed. */
static void procs(LPCSTR when) {
    static HWND *const all[] = {&parent_w, &owner_w, &child_w};
    static const LPCSTR names[] = {"parent", "owner", "child"};
    int i;
    for (i = 0; i < 3; i++) {
        BOOL there = IsWindow(*all[i]);
        wsprintf(line, "    %s: the %s's procedure is %s", when, names[i],
                 there ? proc_name((FARPROC)GetWindowLong(*all[i], GWL_WNDPROC)) : (LPCSTR)"gone with it");
        put(line);
    }
}

static LPCSTR instance_name(HINSTANCE h) {
    return h == lib ? "the library" : h == app ? "the program" : h ? "another" : "0";
}

static void state(LPCSTR when, HWND h) {
    char name[40];
    FARPROC p, c;
    if (!IsWindow(h)) {
        wsprintf(line, "  %s: no window", when);
        put(line);
        return;
    }
    name[0] = 0;
    GetClassName(h, name, sizeof(name));
    p = (FARPROC)GetWindowLong(h, GWL_WNDPROC);
    c = (FARPROC)GetClassLong(h, GCL_WNDPROC);
    wsprintf(line, "  %s: a window of class \"%s\", procedure %s (bad %d), class procedure %s", when,
             (LPSTR)name, proc_name(p), IsBadCodePtr(p), proc_name(c));
    put(line);
    wsprintf(line, "    instance %s, class instance %s, parent %d, visible %d",
             instance_name((HINSTANCE)GetWindowWord(h, GWW_HINSTANCE)),
             instance_name((HINSTANCE)GetClassWord(h, GCW_HMODULE)), GetParent(h) != 0, IsWindowVisible(h));
    put(line);
}

static void class_state(LPCSTR when, LPCSTR name) {
    WNDCLASS c;
    BOOL by_lib = GetClassInfo(lib, name, &c), by_app = GetClassInfo(app, name, &c);
    wsprintf(line, "  %s: GetClassInfo of \"%s\": the library's %d, the program's %d", when, name, by_lib != 0,
             by_app != 0);
    put(line);
}

static void load(void) {
    lib = LoadLibrary("C:\\PRB\\LIBW.DLL");
    lib_proc = GetProcAddress(lib, "LibProc");
    sub_proc = GetProcAddress(lib, "SubProc");
    dialog_proc = GetProcAddress(lib, "LibDialog");
    timer_proc = GetProcAddress(lib, "LibTimer");
    if (lib >= HINSTANCE_ERROR) {
        wsprintf(line, "  loaded, module %04X", lib);
        put(line);
    }
}

static void lib_class(LPCSTR name, UINT style) {
    REGISTER r = (REGISTER)GetProcAddress(lib, "LibRegister");
    wsprintf(line, "  library registers \"%s\": %d", name, r(name, style) != 0);
    put(line);
}

static void pump(DWORD ms) {
    DWORD end = GetTickCount() + ms;
    MSG m;
    while (GetTickCount() < end)
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
}

static void release(void) {
    put("  FreeLibrary");
    FreeLibrary(lib);
    wsprintf(line, "  freed: library loaded %d", GetModuleHandle("LIBW") != 0);
    put(line);
}

static HWND make(LPCSTR name, DWORD style, HWND parent, HINSTANCE inst) {
    return CreateWindow(name, "w", style, 10, 10, 60, 40, parent, 0, inst, NULL);
}

static void after(HWND h) {
    LRESULT r;
    if (!IsWindow(h))
        return;
    put("  SendMessage");
    r = SendMessage(h, WM_USER + 5, 0, 0);
    wsprintf(line, "  answer %ld; DestroyWindow", r);
    put(line);
    wsprintf(line, "  gave %d", DestroyWindow(h));
    put(line);
    state("destroyed", h);
}

/* A dialog template without controls. */
static HWND dialog_of(HINSTANCE inst, FARPROC proc) {
    HGLOBAL g = GlobalAlloc(GHND, 64);
    LPBYTE p = (LPBYTE)GlobalLock(g);
    HWND h;
    *(DWORD FAR *)p = WS_POPUP | WS_CAPTION;
    *(int FAR *)(p + 9) = 100;
    *(int FAR *)(p + 11) = 50;
    h = CreateDialogIndirect(inst, p, main_window, (DLGPROC)proc);
    GlobalUnlock(g);
    return h;
}

static HWND dialog(void) {
    return dialog_of(app, dialog_proc);
}

BOOL FAR PASCAL _export AppDialog(HWND h, UINT m, WPARAM w, LPARAM l) {
    return FALSE;
}

/* A window of the library's, which its WEP and the log name. */
static HWND lib_made(DWORD style, HWND parent) {
    lib_class("LibA", 0);
    lib_window = make("LibA", style, parent, lib);
    ((WATCH)GetProcAddress(lib, "LibWatch"))(lib_window, 0);
    return lib_window;
}

static void mode_of(HINSTANCE of, int what) {
    ((MODE)GetProcAddress(of, "LibMode"))(what, back);
}

/* A control that the library subclassed, before and after. */
static void control(LPCSTR name) {
    CLIENTCREATESTRUCT client;
    char text[20];
    HWND h;
    FARPROC own, now;
    if (!GetModuleHandle("LIBW"))
        load();
    client.hWindowMenu = 0;
    client.idFirstChild = 100;
    h = CreateWindow(name, "w", WS_CHILD, 10, 10, 60, 40, main_window, 0, app, (LPVOID)&client);
    if (!h) {
        wsprintf(line, "  no window of class \"%s\"", name);
        put(line);
        return;
    }
    own = (FARPROC)GetWindowLong(h, GWL_WNDPROC);
    SetWindowLong(h, GWL_WNDPROC, (LONG)sub_proc);
    release();
    state("freed", h);
    if (!IsWindow(h))
        return;
    now = (FARPROC)GetWindowLong(h, GWL_WNDPROC);
    SetWindowText(h, "changed");
    text[0] = 0;
    GetWindowText(h, text, sizeof(text));
    wsprintf(line, "  procedure its own %d, text \"%s\", WM_GETDLGCODE %lX", now == own, (LPSTR)text,
             SendMessage(h, WM_GETDLGCODE, 0, 0));
    put(line);
    DestroyWindow(h);
}

static void run(int n) {
    HWND h, k;
    MSG m;
    switch (n) {
    case 1:
        put("1 a hidden window of the library's class and instance");
        lib_class("LibA", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        state("made", h);
        release();
        state("freed", h);
        class_state("freed", "LibA");
        after(h);
        class_state("destroyed", "LibA");
        break;
    case 2:
        put("2 the same, a visible child of the program's window, with focus, a timer and a posted message");
        lib_class("LibA", 0);
        h = make("LibA", WS_CHILD | WS_VISIBLE, main_window, lib);
        SetFocus(h);
        SetTimer(h, 7, 60, NULL);
        PostMessage(h, WM_USER + 6, 0, 0);
        state("made", h);
        release();
        state("freed", h);
        wsprintf(line, "  focus on it %d, on the parent %d", GetFocus() == h, GetFocus() == main_window);
        put(line);
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            if (m.hwnd != main_window) {
                wsprintf(line, "  queue: %04X, for the window %d", m.message, m.hwnd == h);
                put(line);
            }
            DispatchMessage(&m);
        }
        pump(300);
        after(h);
        break;
    case 3:
        put("3 a window of the library's global class, with the program's instance");
        lib_class("LibG", CS_GLOBALCLASS);
        h = make("LibG", WS_POPUP, 0, app);
        state("made", h);
        release();
        state("freed", h);
        class_state("freed", "LibG");
        after(h);
        break;
    case 4:
        put("4 a window of the program's class, with the library's instance");
        h = make("AppA", WS_POPUP, 0, lib);
        state("made", h);
        release();
        state("freed", h);
        after(h);
        break;
    case 5:
        put("5 the program's window, subclassed by the library");
        h = make("AppA", WS_POPUP, 0, app);
        SetWindowLong(h, GWL_WNDPROC, (LONG)sub_proc);
        state("made", h);
        release();
        state("freed", h);
        after(h);
        break;
    case 6:
        put("6 the program's class with the library's procedure");
        wsprintf(line, "  registered %d", reg("AppL", (WNDPROC)lib_proc) != 0);
        put(line);
        h = make("AppL", WS_POPUP, 0, app);
        state("made", h);
        release();
        state("freed", h);
        class_state("freed", "AppL");
        after(h);
        break;
    case 7:
        put("7 a dialog of the program with the library's dialog procedure");
        h = dialog();
        state("made", h);
        wsprintf(line, "  DWL_DLGPROC the library's %d", (FARPROC)GetWindowLong(h, DWL_DLGPROC) == dialog_proc);
        put(line);
        release();
        state("freed", h);
        if (IsWindow(h)) {
            wsprintf(line, "  DWL_DLGPROC the library's %d, 0 %d", (FARPROC)GetWindowLong(h, DWL_DLGPROC) == dialog_proc,
                     GetWindowLong(h, DWL_DLGPROC) == 0);
            put(line);
        }
        after(h);
        break;
    case 8:
        put("8 a timer with the library's procedure");
        wsprintf(line, "  SetTimer %d", SetTimer(0, 0, 60, (TIMERPROC)timer_proc) != 0);
        put(line);
        pump(200);
        release();
        pump(300);
        put("  pumped");
        break;
    case 9:
        put("9 the library's class again, after it was freed with a window and loaded again");
        lib_class("LibA", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        release();
        load();
        state("loaded again", h);
        lib_class("LibA", 0);
        k = make("LibA", WS_POPUP, 0, lib);
        state("the new window", k);
        after(k);
        release();
        state("the first window", h);
        break;
    case 10:
        put("10 a child of the library's window, of the program's class");
        lib_class("LibA", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        k = make("AppA", WS_CHILD, h, app);
        release();
        state("freed", h);
        state("child", k);
        after(k);
        break;
    case 11:
        put("11 loaded twice, freed once");
        LoadLibrary("C:\\PRB\\LIBW.DLL");
        lib_class("LibA", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        release();
        state("freed", h);
        after(h);
        release();
        break;
    case 12:
        put("12 the program ends with the library loaded, one of its windows and a window of its own");
        lib_class("LibA", 0);
        make("LibA", WS_POPUP, 0, lib);
        make("AppA", WS_POPUP, 0, app);
        break;
    case 13:
        put("13 the program ends after FreeLibrary, with the library's window left");
        lib_class("LibA", 0);
        make("LibA", WS_POPUP, 0, lib);
        release();
        break;
    case 14:
        put("14 the program destroys its main window and ends, with the library's window left");
        lib_class("LibA", 0);
        make("LibA", WS_POPUP, 0, lib);
        release();
        ShowWindow(main_window, SW_SHOW);
        pump(100);
        DestroyWindow(main_window);
        pump(100);
        break;
    case 15:
        put("15 a class with the library's instance and the program's procedure");
        wsprintf(line, "  registered %d", reg_for("AppI", AppProc, lib, 0) != 0);
        put(line);
        h = make("AppI", WS_POPUP, 0, lib);
        state("made", h);
        release();
        state("freed", h);
        class_state("freed", "AppI");
        after(h);
        break;
    case 16:
        put("16 the library's window, subclassed by the program");
        h = lib_made(WS_POPUP, 0);
        SetWindowLong(h, GWL_WNDPROC, (LONG)AppProc);
        release();
        state("freed", h);
        after(h);
        break;
    case 17:
        put("17 controls, subclassed by the library");
        control("EDIT");
        control("LISTBOX");
        control("COMBOBOX");
        break;
    case 18:
        put("18 the other controls");
        control("BUTTON");
        control("STATIC");
        control("SCROLLBAR");
        break;
    case 19:
        put("19 the program's dialog, its window procedure the library's");
        h = dialog_of(app, (FARPROC)AppDialog);
        wsprintf(line, "  DWL_DLGPROC the program's %d", (FARPROC)GetWindowLong(h, DWL_DLGPROC) == (FARPROC)AppDialog);
        put(line);
        SetWindowLong(h, GWL_WNDPROC, (LONG)sub_proc);
        wsprintf(line, "  subclassed: %d", (FARPROC)GetWindowLong(h, DWL_DLGPROC) == (FARPROC)AppDialog);
        put(line);
        release();
        state("freed", h);
        if (IsWindow(h)) {
            wsprintf(line, "  DWL_DLGPROC the program's %d, 0 %d", (FARPROC)GetWindowLong(h, DWL_DLGPROC) == (FARPROC)AppDialog,
                     GetWindowLong(h, DWL_DLGPROC) == 0);
            put(line);
            DestroyWindow(h);
        }
        break;
    case 20:
        put("20 a STATIC with the library's instance");
        h = make("STATIC", WS_CHILD, main_window, lib);
        state("made", h);
        release();
        state("freed", h);
        break;
    case 21:
        put("21 a dialog with the library's instance and the program's procedure");
        h = dialog_of(lib, (FARPROC)AppDialog);
        state("made", h);
        release();
        state("freed", h);
        break;
    case 22:
        put("22 a window of the program's global class, with the library's instance");
        wsprintf(line, "  registered %d", reg_for("AppG", AppProc, app, CS_GLOBALCLASS) != 0);
        put(line);
        h = make("AppG", WS_POPUP, 0, lib);
        state("made", h);
        release();
        state("freed", h);
        break;
    case 23:
        put("23 a child of the main window, with the main window's messages");
        ShowWindow(main_window, SW_SHOW);
        window_a = make("AppA", WS_CHILD | WS_VISIBLE, main_window, app);
        h = lib_made(WS_CHILD | WS_VISIBLE, window_a);
        SetFocus(h);
        pump(100);
        log_main = TRUE;
        release();
        wsprintf(line, "  focus on window a %d, on the main window %d, none %d", GetFocus() == window_a,
                 GetFocus() == main_window, GetFocus() == 0);
        put(line);
        pump(100);
        break;
    case 24:
    case HANGS:
        put(n == 24 ? "24 an active popup that the main window owns, with a hook"
                    : "34 the same, and the hook refuses HCBT_DESTROYWND");
        ShowWindow(main_window, SW_SHOW);
        h = lib_made(WS_POPUP | WS_VISIBLE, main_window);
        SetActiveWindow(h);
        pump(100);
        hook = SetWindowsHookEx(WH_CBT, (HOOKPROC)HookProc, app, GetCurrentTask());
        log_main = log_hook = TRUE;
        refuse = n == HANGS;
        release();
        log_hook = FALSE;
        state("freed", h);
        wsprintf(line, "  the main window active %d", GetActiveWindow() == main_window);
        put(line);
        UnhookWindowsHookEx(hook);
        break;
    case 25:
        put("25 a popup of the program's, owned by the library's window");
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_POPUP, h, app);
        release();
        state("freed", window_a);
        if (IsWindow(window_a)) {
            wsprintf(line, "  owner %d", GetWindow(window_a, GW_OWNER) != 0);
            put(line);
            DestroyWindow(window_a);
        }
        break;
    case 26:
    case 27:
    case 28:
    case 29:
        put(n == 26   ? "26 what the child's WM_DESTROY sees"
            : n == 27 ? "27 Throw in the child's WM_DESTROY"
            : n == 28 ? "28 the task ends in the child's WM_DESTROY"
                      : "29 the library is loaded again in the child's WM_DESTROY");
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_CHILD, h, app);
        window_b = make("AppA", WS_CHILD, h, app);
        in_destroy = n == 26 ? LOOK : n == 27 ? THROW : n == 28 ? END : LOAD;
        if (Catch(back) == 0)
            release();
        else
            put("  thrown");
        look("then");
        wsprintf(line, "    window a %d, window b %d", IsWindow(window_a), IsWindow(window_b));
        put(line);
        break;
    case 30:
        put("30 FreeLibrary in the main window's WM_DESTROY");
        lib_made(WS_CHILD, main_window);
        window_a = make("AppA", WS_CHILD, lib_window, app);
        in_destroy = FREE;
        log_main = TRUE;
        wsprintf(line, "  DestroyWindow gave %d", DestroyWindow(main_window));
        put(line);
        break;
    case 31:
        put("31 a library that imports this one, each with a window");
        k = 0;
        FreeLibrary(lib);
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBX.DLL");
            REGISTER r = (REGISTER)GetProcAddress(other, "LibRegister");
            lib = GetModuleHandle("LIBW");
            r("LibX", 0);
            k = make("LibX", WS_POPUP, 0, other);
            window_a = make("AppA", WS_CHILD, k, app);
            h = lib_made(WS_POPUP, 0);
            window_b = make("AppA", WS_CHILD, h, app);
            put("  FreeLibrary of the first");
            FreeLibrary(other);
        }
        look("then");
        break;
    case 32:
        put("32 a library that takes MSVIDEO along, with a codec open");
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBV.DLL"), video = GetModuleHandle("MSVIDEO");
            INSTALL install = (INSTALL)GetProcAddress(video, MAKEINTRESOURCE(201));
            OPEN open = (OPEN)GetProcAddress(video, MAKEINTRESOURCE(203));
            REGISTER r = (REGISTER)GetProcAddress(other, "LibRegister");
            wsprintf(line, "  loaded %d, MSVIDEO's usage %d", other >= HINSTANCE_ERROR, GetModuleUsage(video));
            put(line);
            r("LibX", 0);
            k = make("LibX", WS_POPUP, 0, other);
            window_a = make("AppA", WS_CHILD, k, app);
            wsprintf(line, "  installed %d", install(0x63646976, 0x62727067, (LPARAM)Codec, NULL, 1));
            put(line);
            wsprintf(line, "  open %d", open(0x63646976, 0x62727067, 1) != 0);
            put(line);
            put("  FreeLibrary");
            FreeLibrary(other);
            wsprintf(line, "  MSVIDEO loaded %d", GetModuleHandle("MSVIDEO") != 0);
            put(line);
        }
        break;
    case 33:
        put("33 a library whose LibMain fails, and a program that imports the library");
        {
            HINSTANCE bad = LoadLibrary("C:\\PRB\\LIBF.DLL");
            wsprintf(line, "  LoadLibrary %s", (LPSTR)(bad < HINSTANCE_ERROR ? "failed" : "gave a handle"));
            put(line);
            FreeLibrary(lib);
            put("  LIBST starts");
            bad = WinExec("C:\\PRB\\LIBST.EXE", SW_SHOWNOACTIVATE);
            wsprintf(line, "  WinExec %d", bad >= HINSTANCE_ERROR);
            put(line);
            pump(1500);
            wsprintf(line, "  LIBST running %d, library loaded %d", GetModuleHandle("LIBST") != 0,
                     GetModuleHandle("LIBW") != 0);
            put(line);
        }
        break;
    case 35:
    case 37:
    case 38:
    case 39:
    case 40:
        put(n == 35   ? "35 the WEP calls FreeLibrary for its library"
            : n == 37 ? "37 the WEP destroys the library's window"
            : n == 38 ? "38 the WEP throws"
            : n == 39 ? "39 the WEP ends the task"
                      : "40 the WEP loads the library again");
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_CHILD, h, app);
        mode_of(lib, n == 35 ? FREES : n == 37 ? DESTROYS : n == 38 ? THROWS : n == 39 ? ENDS : LOADS);
        if (Catch(back) == 0)
            release();
        else
            put("  thrown");
        look("then");
        if (n == 38) {
            wsprintf(line, "    window a %d", IsWindow(window_a));
            put(line);
            release();
            look("after another FreeLibrary");
        }
        break;
    case 36:
        put("36 FreeLibrary again in the child's WM_DESTROY");
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_CHILD, h, app);
        in_destroy = AGAIN;
        release();
        look("then");
        break;
    case 41:
        put("41 the WEP sends messages to its window and to a parent that it subclassed");
        parent_w = make("AppA", WS_POPUP, 0, app);
        SetWindowLong(parent_w, GWL_WNDPROC, (LONG)sub_proc);
        lib_made(WS_CHILD, parent_w);
        mode_of(lib, SENDS);
        release();
        break;
    case 42:
    case 47:
        put(n == 42 ? "42 a library that imports this one, and what each WEP sees"
                    : "47 the same, and Throw in a message of the imported one's window");
        FreeLibrary(lib);
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBX.DLL");
            lib = GetModuleHandle("LIBW");
            h = lib_made(WS_POPUP, 0);
            window_a = make("AppA", WS_CHILD, h, app);
            mode_of(other, SEES);
            mode_of(lib, SEES);
            if (n == 47)
                in_destroy = THROW;
            put("  FreeLibrary of the first");
            if (Catch(back) == 0)
                FreeLibrary(other);
            else
                put("  thrown");
            look("then");
            other = GetModuleHandle("LIBX");
            wsprintf(line, "  LIBX loaded %d, usage %d", other != 0, other ? GetModuleUsage(other) : 0);
            put(line);
            if (other) {
                put("  FreeLibrary of the first");
                FreeLibrary(other);
                look("then");
                wsprintf(line, "  LIBX loaded %d", GetModuleHandle("LIBX") != 0);
                put(line);
            }
        }
        break;
    case 43:
    case 44:
        put(n == 43 ? "43 a parent, an owner and a child that the library subclassed, in a child's WM_DESTROY"
                    : "44 the same, and Throw there");
        parent_w = make("AppA", WS_POPUP, 0, app);
        owner_w = make("AppA", WS_POPUP, 0, app);
        SetWindowLong(parent_w, GWL_WNDPROC, (LONG)sub_proc);
        SetWindowLong(owner_w, GWL_WNDPROC, (LONG)sub_proc);
        h = lib_made(WS_CHILD, parent_w);
        make("LibA", WS_POPUP, owner_w, lib);
        child_w = make("AppA", WS_CHILD, h, app);
        SetWindowLong(child_w, GWL_WNDPROC, (LONG)sub_proc);
        window_a = make("AppA", WS_CHILD, h, app);
        in_destroy = n == 43 ? PROCS : PROCS_THROW;
        if (Catch(back) == 0)
            release();
        else
            put("  thrown");
        look("then");
        procs("then");
        break;
    case 45:
        put("45 three windows of two classes, each with a child");
        lib_class("LibB", 0);
        lib_class("LibA", 0);
        h = make("LibB", WS_POPUP, 0, lib);
        window_a = make("AppA", WS_CHILD, h, app);
        h = make("LibA", WS_POPUP, 0, lib);
        window_b = make("AppA", WS_CHILD, h, app);
        h = make("LibB", WS_POPUP, 0, lib);
        make("AppA", WS_CHILD, h, app);
        release();
        break;
    case 46:
        put("46 a library that imports two");
        FreeLibrary(lib);
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBY.DLL");
            wsprintf(line, "  loaded %d", other >= HINSTANCE_ERROR);
            put(line);
            put("  FreeLibrary");
            FreeLibrary(other);
        }
        break;
    case 48:
        put("48 more classes, subclassed by the library");
        control("MDICLIENT");
        control("ComboLBox");
        {
            HINSTANCE common = LoadLibrary("COMMCTRL.DLL");
            FARPROC init = common >= HINSTANCE_ERROR ? GetProcAddress(common, "InitCommonControls") : NULL;
            if (init)
                (*(void(FAR PASCAL *)(void))init)();
            control("msctls_statusbar");
            control("msctls_trackbar");
        }
        break;
    case 49:
    case 50:
        put(n == 49 ? "49 MSVIDEO goes with two codecs open" : "50 the same, and a codec's DRV_CLOSE frees it again");
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBV.DLL"), video = GetModuleHandle("MSVIDEO");
            INSTALL install = (INSTALL)GetProcAddress(video, MAKEINTRESOURCE(201));
            OPEN open = (OPEN)GetProcAddress(video, MAKEINTRESOURCE(203));
            codec_id = 1;
            install(0x63646976, 0x62727067, (LPARAM)Codec, NULL, 1);
            open(0x63646976, 0x62727067, 1);
            wsprintf(line, "  open %d", open(0x63646976, 0x62727067, 1) != 0);
            put(line);
            if (n == 50)
                codec_frees = other;
            put("  FreeLibrary");
            FreeLibrary(other);
            wsprintf(line, "  MSVIDEO loaded %d", GetModuleHandle("MSVIDEO") != 0);
            put(line);
        }
        break;
    case 51:
    case 52:
    case 54:
    case 55:
        put(n == 51   ? "51 the WEP loads its library and frees it"
            : n == 52 ? "52 the WEP throws, and the library is loaded and freed again"
            : n == 54 ? "54 the WEP loads a bad selector, with the default error mode"
                      : "55 the WEP divides by 0, with the default error mode");
        if (n > 53)
            SetErrorMode(0);
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_CHILD, h, app);
        mode_of(lib, n == 51 ? RELOADS : n == 52 ? THROWS : n == 54 ? FAULTS : DIVIDES);
        if (Catch(back) == 0)
            release();
        else
            put("  thrown");
        look("then");
        if (n == 52) {
            LoadLibrary("C:\\PRB\\LIBW.DLL");
            look("loaded");
            release();
            look("then");
        }
        break;
    case 53:
        put("53 Throw in the child's WM_DESTROY, and the program frees the library again");
        h = lib_made(WS_POPUP, 0);
        window_a = make("AppA", WS_CHILD, h, app);
        window_b = make("AppA", WS_CHILD, h, app);
        in_destroy = THROW;
        if (Catch(back) == 0)
            release();
        else
            put("  thrown");
        look("then");
        release();
        look("then");
        break;
    case 56:
        put("56 the WEP frees another library, each with a window");
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBV.DLL");
            REGISTER r = (REGISTER)GetProcAddress(other, "LibRegister");
            r("LibX", 0);
            k = make("LibX", WS_POPUP, 0, other);
            window_b = make("AppA", WS_CHILD, k, app);
            h = lib_made(WS_POPUP, 0);
            window_a = make("AppA", WS_CHILD, h, app);
            mode_of(lib, FREES_V);
            release();
            wsprintf(line, "  LIBV loaded %d", GetModuleHandle("LIBV") != 0);
            put(line);
        }
        break;
    case 57:
        put("57 two windows of a class, the older one on top, and two children");
        lib_class("LibA", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        window_a = make("AppA", WS_CHILD, h, app);
        k = make("LibA", WS_POPUP, 0, lib);
        window_b = make("AppA", WS_CHILD, k, app);
        SetWindowPos(h, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        release();
        load();
        lib_class("LibA", 0);
        h = make("LibA", WS_CHILD, main_window, lib);
        window_a = make("AppA", WS_CHILD, h, app);
        k = make("LibA", WS_CHILD, main_window, lib);
        window_b = make("AppA", WS_CHILD, k, app);
        put("  the children, a's made first");
        release();
        break;
    case 58:
        put("58 windows of two classes, LibA registered first");
        lib_class("LibA", 0);
        lib_class("LibB", 0);
        h = make("LibA", WS_POPUP, 0, lib);
        window_a = make("AppA", WS_CHILD, h, app);
        h = make("LibB", WS_POPUP, 0, lib);
        window_b = make("AppA", WS_CHILD, h, app);
        h = make("LibA", WS_POPUP, 0, lib);
        make("AppA", WS_CHILD, h, app);
        release();
        break;
    case 59:
        put("59 a library that imports LIBV and LIBW in that order, LIBW loaded first");
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBY.DLL");
            FreeLibrary(lib);
            put("  FreeLibrary");
            FreeLibrary(other);
        }
        break;
    case 60:
    case 61:
        put(n == 60 ? "60 a WEP loads its library again, which imports one that the program holds"
                    : "61 the imported library's WEP frees the one that imports it");
        {
            HINSTANCE other = LoadLibrary("C:\\PRB\\LIBX.DLL");
            if (n == 60)
                mode_of(other, LOADS_X);
            else {
                FreeLibrary(lib);
                mode_of(lib, FREES_X);
            }
            put("  FreeLibrary of the first");
            FreeLibrary(other);
            look("then");
            wsprintf(line, "  LIBX loaded %d", GetModuleHandle("LIBX") != 0);
            put(line);
        }
        break;
    }
    log_main = log_hook = FALSE;
    put("  the case's end");
}

/* Free the library that a case left. */
static void clean(LPCSTR name) {
    HINSTANCE h;
    int tries;
    for (tries = 0; tries < 3 && (h = GetModuleHandle(name)) != 0; tries++) {
        wsprintf(line, "  %s, usage %d, freed by the next program", name, GetModuleUsage(h));
        put(line);
        FreeLibrary(h);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    int n = 0, only = 0;
    HFILE marker;
    app = inst;
    while (*cmd >= '0' && *cmd <= '9')
        n = n * 10 + *cmd++ - '0';
    if (n) {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        reg("AppMain", AppProc);
        reg("AppA", AppProc);
        load();
        main_window = make("AppMain", WS_OVERLAPPEDWINDOW, 0, app);
        if (lib < HINSTANCE_ERROR)
            put("no library");
        else
            run(n);
        return 0;
    }
    _lclose(_lcreat(LOG, 0));
    marker = _lopen("C:\\PRB\\ONLY.TXT", OF_READ);
    if (marker != HFILE_ERROR) {
        char digits[2];
        _lread(marker, digits, 2);
        _lclose(marker);
        only = (digits[0] - '0') * 10 + digits[1] - '0';
    }
    for (n = 1; n <= CASES; n++) {
        HINSTANCE h;
        DWORD end;
        char c[60];
        if (only ? n != only : WRECKS(n))
            continue;
        wsprintf(c, "C:\\PRB\\LIBWIN.EXE %d", n);
        h = WinExec(c, SW_SHOWNOACTIVATE);
        if (h < HINSTANCE_ERROR) {
            wsprintf(line, "%d didn't start: %d", n, h);
            put(line);
            continue;
        }
        /* Each case is an instance of this program: it counts one use. */
        end = GetTickCount() + 15000;
        while (GetModuleUsage(app) > 1 && GetTickCount() < end)
            pump(50);
        wsprintf(line, "%d ended: %d, library loaded %d", n, GetModuleUsage(app) == 1, GetModuleHandle("LIBW") != 0);
        put(line);
        /* What a case that faulted has left. */
        clean("LIBX");
        clean("LIBW");
    }
    put("done");
    return 0;
}
