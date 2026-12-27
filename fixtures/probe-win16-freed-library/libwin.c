/* What becomes of a library's windows, classes and procedures when the
   library is freed, and as a program ends. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\LIBWIN.TXT"
#define CASES 14

typedef ATOM(FAR PASCAL *REGISTER)(LPCSTR, UINT);

static HINSTANCE app, lib;
static HWND main_window;
static char line[200];
static FARPROC lib_proc, sub_proc, dialog_proc, timer_proc;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

LRESULT FAR PASCAL _export AppProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (h != main_window && main_window) {
        wsprintf(line, "    program's procedure: %04X %04X", m, w);
        put(line);
    }
    return DefWindowProc(h, m, w, l);
}

static ATOM reg(LPCSTR name, WNDPROC proc) {
    WNDCLASS c;
    c.style = 0;
    c.lpfnWndProc = proc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = app;
    c.hIcon = 0;
    c.hCursor = 0;
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    c.lpszMenuName = NULL;
    c.lpszClassName = name;
    return RegisterClass(&c);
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
static HWND dialog(void) {
    HGLOBAL g = GlobalAlloc(GHND, 64);
    LPBYTE p = (LPBYTE)GlobalLock(g);
    HWND h;
    *(DWORD FAR *)p = WS_POPUP | WS_CAPTION;
    *(int FAR *)(p + 9) = 100;
    *(int FAR *)(p + 11) = 50;
    h = CreateDialogIndirect(app, p, main_window, (DLGPROC)dialog_proc);
    GlobalUnlock(g);
    return h;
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
    }
    put("  the case's end");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    int n = 0;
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
    for (n = 1; n <= CASES; n++) {
        HINSTANCE h;
        DWORD end;
        char c[60];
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
        while ((h = GetModuleHandle("LIBW")) != 0) {
            put("  freed by the next program");
            FreeLibrary(h);
        }
    }
    put("done");
    return 0;
}
