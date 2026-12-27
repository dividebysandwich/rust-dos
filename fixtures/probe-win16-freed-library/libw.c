/* LIBW.DLL of LIBWIN.EXE: classes, windows and procedures that are left
   behind when the library is freed. The same source is LIBX.DLL, which
   imports LIBW.DLL (IMPORTS), LIBV.DLL, which imports MSVIDEO (VIDEO),
   LIBY.DLL, which imports LIBW.DLL and LIBV.DLL (IMPORTS and BOTH), and
   LIBF.DLL, whose LibMain fails (FAILS). README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\LIBWIN.TXT"

#if defined(BOTH)
#define NAME "LIBY"
#elif defined(IMPORTS)
#define NAME "LIBX"
#elif defined(VIDEO)
#define NAME "LIBV"
#elif defined(FAILS)
#define NAME "LIBF"
#else
#define NAME "LIBW"
#endif

HINSTANCE lib;
static HWND watched;
/* What the WEP does after its line in the log. The program has the same
   list. */
enum { ONLY_LOGS, SEES, FREES, DESTROYS, THROWS, ENDS, LOADS, SENDS, RELOADS, FAULTS, DIVIDES,
       FREES_V, FREES_X, LOADS_X };
static int mode;
static LPCATCHBUF thrown;

#ifdef IMPORTS
LRESULT FAR PASCAL SubProc(HWND, UINT, WPARAM, LPARAM);
int FAR PASCAL LibPing(void);
#define OTHER SubProc
#ifdef BOTH
int FAR PASCAL VideoPing(void);
int FAR PASCAL _export LibBoth(void) {
    return VideoPing();
}
#endif
#elif defined(VIDEO)
DWORD FAR PASCAL VideoForWindowsVersion(void);
#define OTHER VideoForWindowsVersion
#endif
#ifdef OTHER
FARPROC FAR PASCAL _export LibImport(void) {
    return (FARPROC)OTHER;
}
#endif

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

static void told(LPCSTR who, UINT m, WPARAM w) {
    char line[80];
    wsprintf(line, "    %s: %04X %04X", who, m, w);
    put(line);
}

LRESULT FAR PASCAL _export LibProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    told("library's procedure", m, w);
    if (m == WM_USER + 5)
        return 1234;
    return DefWindowProc(h, m, w, l);
}

static void end_task(void);
/* A selector that isn't there, and a division by 0. */
static void bad_selector(void);
#pragma aux bad_selector = "mov ax, 0FFF8h" "mov es, ax" modify[ax es];
static void divide(void);
#pragma aux divide = "xor cx, cx" "div cx" modify[ax cx dx];
#pragma aux end_task = "mov ax, 4C00h" "int 21h" modify[ax];

#ifndef IMPORTS
/* What a library that imports this one calls in its WEP. */
int FAR PASCAL _export LibPing(void) {
    put("    " NAME " is called");
    return 77;
}
#endif
#ifdef VIDEO
int FAR PASCAL _export VideoPing(void) {
    return 78;
}
#endif

/* What the WEP does. */
void FAR PASCAL _export LibMode(int what, LPCATCHBUF buffer) {
    mode = what;
    thrown = buffer;
}

/* The window that the WEP looks at. */
void FAR PASCAL _export LibWatch(HWND h, UINT unused) {
    watched = h;
}

#ifndef IMPORTS
/* The procedure an application's window is subclassed with. */
LRESULT FAR PASCAL _export SubProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    told("library's subclass", m, w);
    if (m == WM_USER + 5)
        return 1234;
    return DefWindowProc(h, m, w, l);
}
#endif

BOOL FAR PASCAL _export LibDialog(HWND h, UINT m, WPARAM w, LPARAM l) {
    told("library's dialog procedure", m, w);
    return FALSE;
}

void FAR PASCAL _export LibTimer(HWND h, UINT m, UINT id, DWORD t) {
    put("    library's timer procedure");
}

ATOM FAR PASCAL _export LibRegister(LPCSTR name, UINT style) {
    WNDCLASS c;
    c.style = style;
    c.lpfnWndProc = LibProc;
    c.cbClsExtra = c.cbWndExtra = 0;
    c.hInstance = lib;
    c.hIcon = 0;
    c.hCursor = 0;
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    c.lpszMenuName = NULL;
    c.lpszClassName = name;
    return RegisterClass(&c);
}

int FAR PASCAL LibMain(HINSTANCE h, WORD ds, WORD heap, LPSTR cmd) {
    lib = h;
#ifdef FAILS
    put("    " NAME "'s LibMain fails");
    return 0;
#else
    return 1;
#endif
}

int FAR PASCAL _export WEP(int how) {
    char line[100];
    HINSTANCE h = GetModuleHandle(NAME);
    wsprintf(line, "    " NAME "'s WEP: %04X, loaded %d, usage %d, window %d", how, h != 0, h ? GetModuleUsage(h) : 0,
             watched ? IsWindow(watched) : -1);
    put(line);
    how = mode;
    mode = ONLY_LOGS;
    switch (how) {
    case SEES: {
        static const LPCSTR names[] = {"LIBW", "LIBX"};
        int i;
        for (i = 0; i < 2; i++) {
            h = GetModuleHandle(names[i]);
            wsprintf(line, "      it sees %s loaded %d, usage %d", names[i], h != 0, h ? GetModuleUsage(h) : 0);
            put(line);
        }
#ifdef IMPORTS
        wsprintf(line, "      LIBW answers %d", LibPing());
        put(line);
#endif
        break;
    }
    case FREES:
        put("      it calls FreeLibrary for itself");
        FreeLibrary(lib);
        h = GetModuleHandle(NAME);
        wsprintf(line, "      back in the WEP, loaded %d, usage %d", h != 0, h ? GetModuleUsage(h) : 0);
        put(line);
        break;
    case DESTROYS: {
        BOOL gone;
        put("      it destroys its window");
        gone = DestroyWindow(watched);
        wsprintf(line, "      DestroyWindow gave %d, UnregisterClass %d", gone, UnregisterClass("LibA", lib));
        put(line);
        break;
    }
    case THROWS:
        put("      it throws");
        Throw(thrown, 1);
    case ENDS:
        put("      it ends the task");
        end_task();
    case LOADS:
        h = LoadLibrary("C:\\PRB\\LIBW.DLL");
        wsprintf(line, "      LoadLibrary: the same %d, usage %d", h == lib, h >= HINSTANCE_ERROR ? GetModuleUsage(h) : 0);
        put(line);
        break;
    case RELOADS:
        put("      it loads itself and calls FreeLibrary");
        FreeLibrary(LoadLibrary("C:\\PRB\\LIBW.DLL"));
        put("      back in the WEP");
        break;
    case FAULTS:
        put("      it loads a bad selector");
        bad_selector();
        put("      it goes on");
        break;
    case DIVIDES:
        put("      it divides by 0");
        divide();
        put("      it goes on");
        break;
    case FREES_V:
    case FREES_X:
        wsprintf(line, "      it frees %s", (LPSTR)(how == FREES_V ? "LIBV" : "LIBX"));
        put(line);
        FreeLibrary(GetModuleHandle(how == FREES_V ? "LIBV" : "LIBX"));
        put("      back in the WEP");
        break;
    case LOADS_X:
        LoadLibrary("C:\\PRB\\LIBX.DLL");
        put("      it loaded LIBX");
        break;
    case SENDS:
        wsprintf(line, "      its window answers %ld", SendMessage(watched, WM_USER + 5, 0, 0));
        put(line);
        wsprintf(line, "      the subclassed parent answers %ld", SendMessage(GetParent(watched), WM_USER + 5, 0, 0));
        put(line);
        break;
    }
    return 1;
}
