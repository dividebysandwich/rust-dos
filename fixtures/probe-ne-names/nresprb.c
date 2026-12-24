/* Load the variants that cut.py makes of nresdll.dll and look their
 * exports up by name. See README.md. */
#include <windows.h>

static HFILE out;

static void put(LPCSTR text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

static void look(LPCSTR what, LPCSTR file) {
    char line[200];
    int (FAR PASCAL *f)(void);
    HINSTANCE lib = LoadLibrary(file);
    if ((UINT)lib < 32) {
        wsprintf(line, "%s: LoadLibrary fails with %u", what, (UINT)lib);
        put(line);
        return;
    }
    f = (int (FAR PASCAL *)(void))GetProcAddress(lib, "NONRES");
    wsprintf(line, "%s: loads; NONRES %s, gives %d; JUNK %s", what,
             (LPCSTR)(f ? "found" : "not found"), f ? f() : 0,
             (LPCSTR)(GetProcAddress(lib, "JUNK") ? "found" : "not found"));
    put(line);
    FreeLibrary(lib);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR line, int show) {
    (void)instance, (void)previous, (void)line, (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    out = _lcreat("C:\\PRB\\NRESPRB.TXT", 0);
    look("whole table", "C:\\PRB\\WHOLE.DLL");
    look("whole table with another name", "C:\\PRB\\BOTH.DLL");
    look("no empty name, a zero after the table", "C:\\PRB\\ZERO.DLL");
    look("no empty name, another name after the table", "C:\\PRB\\JUNK.DLL");
    look("cut in the last ordinal", "C:\\PRB\\ORDINAL.DLL");
    look("cut before the last ordinal", "C:\\PRB\\NOORD.DLL");
    look("cut in the last name", "C:\\PRB\\NAME.DLL");
    look("no empty name, at the end of the file", "C:\\PRB\\FILEEND.DLL");
    look("the size runs past the file", "C:\\PRB\\PASTEND.DLL");
    look("the table starts past the file", "C:\\PRB\\OFFEND.DLL");
    put("done");
    _lclose(out);
    return 0;
}
