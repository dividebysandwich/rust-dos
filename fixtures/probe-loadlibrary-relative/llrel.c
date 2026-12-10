/* LLREL.EXE: where Windows 98 SE's LoadLibraryA looks for a DLL named
   by a relative path with a folder in it, such as "SUB\PD1.DLL" (the
   mTropolis player's "mPlugins\Basic.x32"). Run as C:\PRB\LLREL.EXE with
   the copies of LLDLL.DLL that README.md lists; writes C:\PRB\LLREL.TXT.
   Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* Loads `name` with the current directory `cwd`, and logs whether it
   loaded, the error, and the module's file name. Returns the handle.
   Every copy of LLDLL.DLL wants the same base, so each module is freed
   before the next one is loaded. */
static HMODULE try_load(const char *label, const char *cwd, const char *name)
{
    char path[MAX_PATH];
    HMODULE h;
    DWORD err;
    SetCurrentDirectoryA(cwd);
    SetLastError(0);
    h = LoadLibraryA(name);
    err = GetLastError();
    path[0] = 0;
    if (h)
        GetModuleFileNameA(h, path, sizeof path);
    put("%s: cwd=%s LoadLibraryA(\"%s\") %s error=%lu file=%s\r\n", label, cwd,
        name, h ? "loaded" : "failed", err, path);
    return h;
}

static void free_it(HMODULE h)
{
    if (h)
        FreeLibrary(h);
}

void start(void)
{
    HMODULE a, b;
    log = CreateFileA("C:\\PRB\\LLREL.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("version %08lX\r\n", GetVersion());

    /* Only in the program's folder: C:\PRB\SUB\PD1.DLL. */
    a = try_load("A", "C:\\", "SUB\\PD1.DLL");
    /* The same name again: the same module, or another load. */
    b = try_load("B", "C:\\", "SUB\\PD1.DLL");
    put("B same module as A: %s\r\n", a && a == b ? "yes" : "no");
    if (b)
        FreeLibrary(b);
    if (a)
        FreeLibrary(a);
    /* Explicitly relative to the current directory: C:\PRB\SUB\PD2.DLL
       exists, C:\SUB\PD2.DLL doesn't. */
    free_it(try_load("C", "C:\\", ".\\SUB\\PD2.DLL"));
    /* Relative to the current directory: C:\PRB\SUB\PD3.DLL. */
    free_it(try_load("D", "C:\\", "PRB\\SUB\\PD3.DLL"));
    /* Only in the Windows folder: C:\WINDOWS\PSUB\PD4.DLL. */
    free_it(try_load("E", "C:\\", "PSUB\\PD4.DLL"));
    /* Only in the system folder: C:\WINDOWS\SYSTEM\PSUB\PD5.DLL. */
    free_it(try_load("F", "C:\\", "PSUB\\PD5.DLL"));
    /* In the program's folder and the current one: C:\PRB\SUB\PD6.DLL
       and C:\TOP\SUB\PD6.DLL, with C:\TOP current. */
    free_it(try_load("G", "C:\\TOP", "SUB\\PD6.DLL"));
    /* Nowhere. */
    free_it(try_load("H", "C:\\", "SUB\\NONE.DLL"));
    /* A folder that isn't there anywhere. */
    free_it(try_load("I", "C:\\", "NODIR\\PD1.DLL"));
    /* Forward slash. */
    free_it(try_load("J", "C:\\", "SUB/PD7.DLL"));
    /* No extension: C:\PRB\SUB\PD8.DLL. */
    free_it(try_load("K", "C:\\", "SUB\\PD8"));
    /* In the current, the Windows and the system folders:
       C:\TOP\PSUB\PD9.DLL, C:\WINDOWS\PSUB\PD9.DLL and
       C:\WINDOWS\SYSTEM\PSUB\PD9.DLL, with C:\TOP current. */
    free_it(try_load("L", "C:\\TOP", "PSUB\\PD9.DLL"));
    /* In the Windows and the system folders: C:\WINDOWS\QSUB\PDA.DLL
       and C:\WINDOWS\SYSTEM\QSUB\PDA.DLL. */
    free_it(try_load("M", "C:\\", "QSUB\\PDA.DLL"));
    /* Starting with "..": C:\WINDOWS\SUB2\PDC.DLL alone, which the
       system folder's parent has, with C:\TOP current. */
    free_it(try_load("N", "C:\\TOP", "..\\SUB2\\PDC.DLL"));

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
