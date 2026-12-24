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

/* A line of a copy (one), written so that it stays if the copy ends. */
static void keep(LPCSTR text) {
    HFILE file = _lopen(FOLDER "NRESONE.TXT", WRITE | OF_SHARE_DENY_NONE);
    _llseek(file, 0, 2);
    _lwrite(file, text, lstrlen(text));
    _lwrite(file, "\r\n", 2);
    _lclose(file);
}

/* Load a library that writes when its entries run. */
static void entry(LPCSTR what, LPCSTR file) {
    char line[200];
    HINSTANCE lib;
    keep(what);
    fill();
    lib = LoadLibrary(file);
    if ((UINT)lib < 32) {
        wsprintf(line, "  LoadLibrary fails with %u", (UINT)lib);
        keep(line);
        return;
    }
    keep("  LoadLibrary returns a module");
    keep(GetProcAddress(lib, "DllEntryPoint") ? "  GetProcAddress finds DllEntryPoint"
                                               : "  GetProcAddress doesn't find DllEntryPoint");
    FreeLibrary(lib);
    keep("  freed");
}

typedef LONG (FAR PASCAL *Load)(LPCSTR, void FAR *FAR *);
typedef LONG (FAR PASCAL *Initialize)(void FAR *);
typedef UINT (FAR CDECL *Method)(void FAR *);
typedef void (FAR PASCAL *Uninitialize)(void);

/* The type library in a file, with the 16-bit LoadTypeLib. */
static void typelib(LPCSTR what, LPCSTR file) {
    HINSTANCE compobj = LoadLibrary("COMPOBJ.DLL"), typelib = LoadLibrary("TYPELIB.DLL");
    Initialize initialize = (Initialize)GetProcAddress(compobj, "CoInitialize");
    Load load = (Load)GetProcAddress(typelib, "LoadTypeLib");
    char line[200];
    void FAR *lib = NULL;
    LONG result;
    if (!initialize || !load) {
        keep("no LoadTypeLib");
        return;
    }
    initialize(NULL);
    fill();
    result = load(file, &lib);
    wsprintf(line, "LoadTypeLib, %s: %08lX", what, result);
    keep(line);
    if (lib) {
        Method FAR *methods = *(Method FAR *FAR *)lib;
        wsprintf(line, "  it has %u types", methods[3](lib));
        keep(line);
        methods[2](lib);
    }
    ((Uninitialize)GetProcAddress(compobj, "CoUninitialize"))();
    FreeLibrary(typelib);
    FreeLibrary(compobj);
}

/* The cases that run in a copy of the program each, started with the
 * case's letter: one that ends its copy leaves the others alone. */
static void one(char which) {
    switch (which) {
    case 'a': entry("3.10, whole table", FOLDER "TWHOLE.DLL"); break;
    case 'b': entry("4.0, whole table", FOLDER "EWHOLE.DLL"); break;
    case 'c': entry("4.0, cut before DllEntryPoint's ordinal", FOLDER "ENOORD.DLL"); break;
    case 'd': entry("4.0, the size runs past the file", FOLDER "EPAST.DLL"); break;
    case 'e': typelib("a type library's own file", FOLDER "NRESNEW.TLB"); break;
    case 'f': typelib("in a DLL with a whole table", FOLDER "TWHOLE.DLL"); break;
    case 'g': typelib("in a DLL cut before the last ordinal", FOLDER "TNOORD.DLL"); break;
    case 'h': typelib("in a DLL whose size runs past the file", FOLDER "TPAST.DLL"); break;
    case 'i': typelib("in a DLL without one", FOLDER "WHOLE.DLL"); break;
    case 'j': entry("4.0, DllEntryPoint a resident name", FOLDER "RESIDENT.DLL"); break;
    }
}

static void copies(void) {
    char command[] = FOLDER "NRESPRB.EXE a", block[400];
    char *which = command + sizeof command - 2;
    MSG msg;
    DWORD until;
    OFSTRUCT of;
    HFILE in;
    int n;
    for (; *which <= 'j'; ++*which) {
        OpenFile(FOLDER "NRESONE.TXT", &of, OF_DELETE);
        WinExec(command, SW_SHOWNOACTIVATE);
        until = GetTickCount() + 4000;
        while (GetTickCount() < until)
            while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        in = _lopen(FOLDER "NRESONE.TXT", READ);
        n = in == HFILE_ERROR ? 0 : _lread(in, block, sizeof block);
        if (in != HFILE_ERROR) _lclose(in);
        if (n >= 6 && !_fmemcmp(block + n - 6, "end.\r\n", 6)) {
            _lwrite(out, block, n - 6);
        } else {
            if (n) _lwrite(out, block, n);
            put("  the program ended there");
        }
    }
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
    (void)previous, (void)show;
    if (*line) {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX | SEM_NOGPFAULTERRORBOX);
        _lclose(_lcreat(FOLDER "NRESONE.TXT", 0));
        one(line[0] == ' ' ? line[1] : line[0]);
        keep("end.");
        return 0;
    }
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
    copies();
    put("done");
    _lclose(out);
    return 0;
}
