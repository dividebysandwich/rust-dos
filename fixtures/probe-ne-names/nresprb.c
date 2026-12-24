/* Load the variants that cut.py makes of nresdll.dll, look their
 * exports up, and start programs that import from them. See README.md. */
#include <windows.h>
#include <shellapi.h>
#include <string.h>

#define FOLDER "C:\\PRB\\"

typedef int (FAR PASCAL *Export)(void);

static HFILE out;

static void put(LPCSTR text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

/* Fill free memory with 55h, which makes a 0 by chance after a table
 * less likely. Whether Windows reads the table into it isn't known. */
static void fill(void) {
    static HGLOBAL blocks[300];
    int n;
    for (n = 0; n < 300; n++) {
        blocks[n] = GlobalAlloc(GMEM_FIXED, 32 << n % 3);
        if (blocks[n]) _fmemset(MAKELP(blocks[n], 0), 0x55, 32 << n % 3);
    }
    for (n = 0; n < 300; n++)
        if (blocks[n]) GlobalFree(blocks[n]);
}

static int gives(HINSTANCE lib, LPCSTR name) {
    Export f = (Export)GetProcAddress(lib, name);
    return f ? f() : 0;
}

static void look(LPCSTR what, LPCSTR file) {
    char line[200];
    HINSTANCE lib;
    fill();
    lib = LoadLibrary(file);
    if ((UINT)lib < 32) {
        wsprintf(line, "%s: LoadLibrary fails with %u", what, (UINT)lib);
        put(line);
        return;
    }
    wsprintf(line, "%s: loads; NONRES gives %d, ordinal 2 %d, RESIDENT %d; JUNK %s", what,
             gives(lib, "NONRES"), gives(lib, MAKEINTRESOURCE(2)), gives(lib, "RESIDENT"),
             (LPSTR)(GetProcAddress(lib, "JUNK") ? "found" : "not found"));
    put(line);
    FreeLibrary(lib);
}

static void copy(LPCSTR from, LPCSTR to) {
    static char block[4096];
    HFILE in = _lopen(from, READ), file = _lcreat(to, 0);
    int n;
    while ((n = _lread(in, block, sizeof block)) > 0) _lwrite(file, block, n);
    _lclose(in);
    _lclose(file);
}

/* Start a program with that DLL as its NRESDLL.DLL. */
static void start(LPCSTR what, LPCSTR program, LPCSTR dll) {
    char line[200], text[120];
    OFSTRUCT of;
    MSG msg;
    DWORD until;
    UINT result;
    HFILE in;
    int n = 0;
    copy(dll, FOLDER "NRESDLL.DLL");
    OpenFile(FOLDER "NRESIMP.TXT", &of, OF_DELETE);
    fill();
    result = WinExec(program, SW_SHOWNOACTIVATE);
    until = GetTickCount() + 5000;
    while (GetTickCount() < until)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    in = _lopen(FOLDER "NRESIMP.TXT", READ);
    if (in != HFILE_ERROR) {
        n = _lread(in, text, sizeof text - 1);
        _lclose(in);
    }
    text[n] = 0;
    if (result < 32) wsprintf(line, "%s: WinExec fails with %u", what, result);
    else wsprintf(line, "%s: %s", what, (LPSTR)(n ? text : "writes nothing"));
    put(line);
}

/* Run the Win32 half, nres32.c, and take its lines over. */
static void win32(void) {
    static char block[2048];
    MSG msg;
    DWORD until = GetTickCount() + 30000;
    HFILE in;
    int n;
    WinExec(FOLDER "NRES32.EXE", SW_SHOWNOACTIVATE);
    while (GetTickCount() < until)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
    in = _lopen(FOLDER "NRES32.TXT", READ);
    if (in == HFILE_ERROR) {
        put("the Win32 half wrote nothing");
        return;
    }
    while ((n = _lread(in, block, sizeof block)) > 0) _lwrite(out, block, n);
    _lclose(in);
}

static void icons(HINSTANCE instance, LPCSTR what, LPCSTR file) {
    char line[200];
    HICON icon = ExtractIcon(instance, file, 0);
    wsprintf(line, "%s: ExtractIcon counts %u, the first %s", what,
             (UINT)ExtractIcon(instance, file, (UINT)-1),
             (LPSTR)((UINT)icon > 1 ? "is there" : "isn't there"));
    put(line);
    if ((UINT)icon > 1) DestroyIcon(icon);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR line, int show) {
    (void)previous, (void)line, (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    out = _lcreat(FOLDER "NRESPRB.TXT", 0);
    look("whole table", FOLDER "WHOLE.DLL");
    look("whole table with another name", FOLDER "BOTH.DLL");
    look("no empty name, a zero after the table", FOLDER "ZERO.DLL");
    look("no empty name, another name after the table", FOLDER "JUNK.DLL");
    look("cut in the last ordinal", FOLDER "ORDINAL.DLL");
    look("cut before the last ordinal", FOLDER "NOORD.DLL");
    look("cut in the last name", FOLDER "NAME.DLL");
    look("no empty name, at the end of the file", FOLDER "FILEEND.DLL");
    look("32 bytes, a description alone", FOLDER "DESC32.DLL");
    look("32 bytes, no empty name", FOLDER "FULL32.DLL");
    look("32 bytes, cut in the last ordinal", FOLDER "ORD32.DLL");
    look("the size runs 1 byte past the file", FOLDER "PASTONE.DLL");
    look("the empty name is there, the size runs past the file", FOLDER "WHOLPAST.DLL");
    look("the size runs 40 bytes past the file", FOLDER "PASTEND.DLL");
    look("the table starts past the file", FOLDER "OFFEND.DLL");
    look("two names, cut in the second", FOLDER "TWONAME.DLL");
    look("two names, cut before the second's ordinal", FOLDER "TWOORD.DLL");
    look("two names, the size runs 1 byte past the file", FOLDER "TWOPAST.DLL");
    start("import by ordinal, whole table", FOLDER "IMPORD.EXE", FOLDER "WHOLE.DLL");
    start("import by ordinal, cut before the last ordinal", FOLDER "IMPORD.EXE",
          FOLDER "NOORD.DLL");
    start("import by ordinal, the size runs past the file", FOLDER "IMPORD.EXE",
          FOLDER "PASTEND.DLL");
    start("import by ordinal, the table starts past the file", FOLDER "IMPORD.EXE",
          FOLDER "OFFEND.DLL");
    start("import by name, whole table", FOLDER "IMPNAME.EXE", FOLDER "WHOLE.DLL");
    start("import by name, 32 bytes, no empty name", FOLDER "IMPNAME.EXE", FOLDER "FULL32.DLL");
    start("import by name, cut before the last ordinal", FOLDER "IMPNAME.EXE",
          FOLDER "NOORD.DLL");
    start("import by name, the size runs past the file", FOLDER "IMPNAME.EXE",
          FOLDER "PASTEND.DLL");
    start("import by name, the table starts past the file", FOLDER "IMPNAME.EXE",
          FOLDER "OFFEND.DLL");
    start("a program with no empty name", FOLDER "IMPCUT.EXE", FOLDER "WHOLE.DLL");
    start("a program whose size runs past the file", FOLDER "IMPPAST.EXE", FOLDER "WHOLE.DLL");
    start("a program whose table starts past the file", FOLDER "IMPOFF.EXE", FOLDER "WHOLE.DLL");
    start("from COMMAND.COM, a whole table", "COMMAND.COM /C " FOLDER "IMPORD.EXE",
          FOLDER "WHOLE.DLL");
    start("from COMMAND.COM, no empty name", "COMMAND.COM /C " FOLDER "IMPCUT.EXE",
          FOLDER "WHOLE.DLL");
    start("from COMMAND.COM, the size runs past the file", "COMMAND.COM /C " FOLDER "IMPPAST.EXE",
          FOLDER "WHOLE.DLL");
    start("from COMMAND.COM, the table starts past the file", "COMMAND.COM /C " FOLDER "IMPOFF.EXE",
          FOLDER "WHOLE.DLL");
    icons(instance, "a program with a whole table", FOLDER "IMPORD.EXE");
    icons(instance, "a program with no empty name", FOLDER "IMPCUT.EXE");
    icons(instance, "a program whose size runs past the file", FOLDER "IMPPAST.EXE");
    icons(instance, "a program whose table starts past the file", FOLDER "IMPOFF.EXE");
    icons(instance, "a DLL with a whole table", FOLDER "WHOLE.DLL");
    icons(instance, "a DLL with no empty name", FOLDER "FULL32.DLL");
    icons(instance, "a DLL whose size runs past the file", FOLDER "PASTEND.DLL");
    icons(instance, "a DLL whose table starts past the file", FOLDER "OFFEND.DLL");
    win32();
    put("done");
    _lclose(out);
    return 0;
}
