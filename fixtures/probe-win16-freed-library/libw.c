/* LIBW.DLL of LIBWIN.EXE: classes, windows and procedures that are left
   behind when the library is freed. The same source is LIBX.DLL, which
   imports LIBW.DLL (IMPORTS), LIBV.DLL, which imports MSVIDEO (VIDEO), and
   LIBF.DLL, whose LibMain fails (FAILS). README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\LIBWIN.TXT"

#if defined(IMPORTS)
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

#ifdef IMPORTS
LRESULT FAR PASCAL SubProc(HWND, UINT, WPARAM, LPARAM);
#define OTHER SubProc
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
    return 1;
}
