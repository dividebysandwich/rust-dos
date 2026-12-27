/* LIBST.EXE of LIBWIN.EXE: a program that imports LIBW.DLL and ends with a
   window of the library's and one of its own left. */
#include <windows.h>

ATOM FAR PASCAL LibRegister(LPCSTR name, UINT style);
void FAR PASCAL LibWatch(HWND h, UINT unused);

static void put(LPCSTR text) {
    HFILE out = _lopen("C:\\PRB\\LIBWIN.TXT", OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HWND h;
    LibRegister("LibS", CS_GLOBALCLASS);
    h = CreateWindow("LibS", "w", WS_POPUP, 10, 10, 60, 40, 0, 0, inst, NULL);
    LibWatch(h, 0);
    put("    LIBST ends");
    return 0;
}
