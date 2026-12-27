/* LIBW.DLL of LIBWIN.EXE: classes, windows and procedures that are left
   behind when the library is freed. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\LIBWIN.TXT"

HINSTANCE lib;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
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

/* The procedure an application's window is subclassed with. */
LRESULT FAR PASCAL _export SubProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    told("library's subclass", m, w);
    if (m == WM_USER + 5)
        return 1234;
    return DefWindowProc(h, m, w, l);
}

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
    return 1;
}

int FAR PASCAL _export WEP(int how) {
    put("    library's WEP");
    return 1;
}
