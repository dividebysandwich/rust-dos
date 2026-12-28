/* SELFPAR.EXE: starts self-loading programs and logs what Windows does
 * with them to C:\PRB\SELF.TXT, the log their loaders write to as
 * well. Each line is written with the file closed after it, so the
 * lines of all the programs are in the order they ran.
 *
 * First it logs the addresses GetProcAddress gives for USER's ordinal
 * 275 and GDI's 105, 129, 130 and 131, which GeoSafari History's loader
 * asks EntryAddrProc for. Then it starts SELFP2 (BootApp returns 1),
 * SELFPE (BootApp returns 0) and SELFP16 (BootApp returns the handle of
 * the automatic data segment) with WinExec, one at a time. For each it
 * logs WinExec's answer, the program's module and tasks (TOOLHELP's
 * TaskFirst and TaskNext) and the flags, handle, owner and size of each
 * of its segments (GlobalEntryHandle), waits until the module has gone
 * or 2000 yields, and logs the segments again if it hasn't. Last, it
 * starts SELFP16 twice, with WinExec and then LoadModule, and logs the
 * segments once the first task has ended. Run as SELFSML.EXE, a copy,
 * it starts only SELFP12, whose loader gives the automatic data segment
 * no room for the stack. As SELFLIB.EXE it starts SELFI and SELFN, which
 * import from DUNZIP.DLL, a library that loads its own segments, and
 * SELFM, which imports from SELFD.DLL, one whose loader leaves its
 * blocks' owner as MyAlloc made it. It logs those libraries' segments
 * too. Last, it loads SELFD.DLL itself. As SELFRES.EXE and SELFREI.EXE
 * it starts and loads modules that import from libraries whose BootApp
 * gives 0 or 1 (README.md). As SELFSTK.EXE it starts programs with
 * other stacks and heaps, and logs those sizes in their module database.
 * (WIN.INI's run= line takes no arguments.)
 */
#include <windows.h>
#include <toolhelp.h>
#include <stdio.h>
#include <string.h>

static void log_line(const char *text)
{
    HFILE f = _lopen("C:\\PRB\\SELF.TXT", OF_WRITE);
    if (f == HFILE_ERROR)
        f = _lcreat("C:\\PRB\\SELF.TXT", 0);
    if (f == HFILE_ERROR)
        return;
    _llseek(f, 0, 2);
    _lwrite(f, text, strlen(text));
    _lwrite(f, "\r\n", 2);
    _lclose(f);
}

static char line[160];
static BOOL sizes;

static void segments(HMODULE module)
{
    WORD FAR *db = (WORD FAR *)MAKELP(module, 0);
    WORD count = db[0x1C / 2];
    BYTE FAR *table = (BYTE FAR *)MAKELP(module, db[0x22 / 2]);
    WORD n;
    if (sizes) {
        sprintf(line, "Database flags=%04X heap=%04X stack=%04X ss:sp=%04X:%04X",
                db[0x0C / 2], db[0x10 / 2], db[0x12 / 2], db[0x1A / 2],
                db[0x18 / 2]);
        log_line(line);
    }
    for (n = 1; n <= count; n++) {
        WORD FAR *e = (WORD FAR *)(table + 10 * (n - 1));
        GLOBALENTRY ge;
        BOOL found;
        memset(&ge, 0, sizeof ge);
        ge.dwSize = sizeof ge;
        found = GlobalEntryHandle(&ge, (HGLOBAL)e[4]);
        sprintf(line,
                "Segment %u flags=%04X minalloc=%04X handle=%04X found=%d"
                " owner=%04X type=%u size=%08lX locks=%u",
                n, e[2], e[3], e[4], found, (WORD)ge.hOwner, ge.wType,
                ge.dwBlockSize, ge.wcLock);
        log_line(line);
        if (found && ge.hOwner && ge.hOwner != module) {
            GLOBALENTRY oe;
            memset(&oe, 0, sizeof oe);
            oe.dwSize = sizeof oe;
            found = GlobalEntryHandle(&oe, (HGLOBAL)ge.hOwner);
            sprintf(line, "  its owner %04X found=%d type=%u owner=%04X"
                    " size=%08lX", (WORD)ge.hOwner, found, oe.wType,
                    (WORD)oe.hOwner, oe.dwBlockSize);
            log_line(line);
        }
    }
}

static void ordinal(const char *name, WORD number)
{
    FARPROC p = GetProcAddress(GetModuleHandle(name), MAKEINTRESOURCE(number));
    sprintf(line, "GetProcAddress %s #%u = %04X:%04X", name, number,
            SELECTOROF(p), OFFSETOF(p));
    log_line(line);
}

static void run(const char *name, int how, int wait)
{
    char path[40];
    UINT result;
    HMODULE module;
    TASKENTRY te;
    int i;

    sprintf(path, "C:\\PRB\\%s.EXE", name);
    sprintf(line, "Parent %s %s starts", how ? "LoadModule" : "WinExec", name);
    log_line(line);
    if (how) {
        WORD show[2];
        struct {
            WORD env;
            LPSTR cmd;
            LPVOID show;
            DWORD reserved;
        } params;
        show[0] = 2;
        show[1] = SW_SHOWNORMAL;
        params.env = 0;
        params.cmd = "";
        params.show = show;
        params.reserved = 0;
        result = (UINT)LoadModule(path, &params);
    } else {
        result = WinExec(path, SW_SHOWNORMAL);
    }
    sprintf(line, "Parent %s %s = %04X", how ? "LoadModule" : "WinExec", name,
            result);
    log_line(line);

    module = GetModuleHandle(name);
    sprintf(line, "Parent module=%04X", (WORD)module);
    log_line(line);
    if (module) {
        memset(&te, 0, sizeof te);
        te.dwSize = sizeof te;
        if (TaskFirst(&te)) {
            do {
                if (te.hModule == module) {
                    sprintf(line, "Task %04X instance=%04X ss:sp=%04X:%04X"
                            " stacktop=%04X stackbottom=%04X",
                            (WORD)te.hTask, (WORD)te.hInst, te.wSS, te.wSP,
                            te.wStackTop, te.wStackBottom);
                    log_line(line);
                    if (sizes) {
                        WORD FAR *ds = (WORD FAR *)MAKELP(te.hInst, 0);
                        sprintf(line, "Local heap at %04X, stack %04X %04X %04X",
                                ds[3], ds[5], ds[6], ds[7]);
                        log_line(line);
                    }
                }
            } while (TaskNext(&te));
        }
        segments(module);
    }
    for (i = 0; i < 4; i++) {
        static const char *libraries[] = {"DUNZIP", "SELFD", "SELFL2",
                                          "SELFLE"};
        module = GetModuleHandle(libraries[i]);
        if (module) {
            sprintf(line, "%s.DLL:", libraries[i]);
            log_line(line);
            segments(module);
        }
    }

    if (!wait)
        return;
    /* Wait for the program to end: it yields 100 times, then exits. */
    for (i = 0; i < 2000 && GetModuleHandle(name); i++)
        Yield();
    module = GetModuleHandle(name);
    sprintf(line, "Parent after %d yields: module=%04X", i, (WORD)module);
    log_line(line);
    if (module)
        segments(module);
}

/* Load the library `name` and log its segments. */
static void library(const char *name, const char *type)
{
    char path[40];
    HINSTANCE h;

    sprintf(path, "C:\\PRB\\%s.%s", name, type);
    h = LoadLibrary(path);
    sprintf(line, "Parent LoadLibrary %s = %04X, module=%04X", name, (WORD)h,
            (WORD)GetModuleHandle(name));
    log_line(line);
    if (h >= HINSTANCE_ERROR)
        segments(GetModuleHandle(name));
}

/* The tasks of the module `module`. */
static int tasks_of(HMODULE module)
{
    TASKENTRY te;
    int n = 0;
    memset(&te, 0, sizeof te);
    te.dwSize = sizeof te;
    if (TaskFirst(&te)) {
        do {
            if (te.hModule == module)
                n++;
        } while (TaskNext(&te));
    }
    return n;
}

/* Two tasks of the program `name`: the first ends while the second
 * still runs, and the module's segments are logged then. The second
 * task is left running: on Windows 98 it faults once the first has
 * ended, as its code segment went with the first task. */
static void two(const char *name)
{
    HMODULE module;
    int i;

    run(name, 0, 0);
    run(name, 1, 0);
    module = GetModuleHandle(name);
    for (i = 0; i < 2000 && module && tasks_of(module) > 1; i++)
        Yield();
    module = GetModuleHandle(name);
    sprintf(line, "Parent after %d yields: module=%04X tasks=%d", i,
            (WORD)module, module ? tasks_of(module) : 0);
    log_line(line);
    if (module)
        segments(module);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char path[128];

    sprintf(line, "Parent task=%04X instance=%04X version=%08lX",
            (WORD)GetCurrentTask(), (WORD)inst, GetVersion());
    log_line(line);
    ordinal("USER", 275);
    ordinal("GDI", 105);
    ordinal("GDI", 129);
    ordinal("GDI", 130);
    ordinal("GDI", 131);

    GetModuleFileName(inst, path, sizeof path);
    if (strstr(path, "SELFSML") != NULL) {
        run("SELFP12", 0, 1);
    } else if (strstr(path, "SELFLIB") != NULL) {
        run("SELFI", 0, 1);
        run("SELFN", 0, 1);
        run("SELFM", 0, 1);
        library("SELFD", "DLL");
    } else if (strstr(path, "SELFRES") != NULL) {
        run("SELFO", 0, 1);
        library("SELFL2", "DLL");
        library("SELFLE", "DLL");
        library("SELFLF", "DLL");
        run("SELFM2", 0, 1);
        run("SELFME", 0, 1);
    } else if (strstr(path, "SELFSTK") != NULL) {
        sizes = TRUE;
        run("SELFP16", 0, 1);
        run("SELFT1", 0, 1);
        run("SELFT2", 0, 1);
        run("SELFT3", 0, 1);
        run("SELFT4", 0, 1);
        library("SELFT5", "DLL");
        run("SELFN1", 0, 1);
        run("SELFN2", 0, 1);
        run("SELFT6", 0, 1);
        run("SELFN3", 0, 1);
        run("SELFN4", 0, 1);
        run("SELFN5", 0, 1);
        run("SELFN6", 0, 1);
        run("SELFN7", 0, 1);
        run("SELFN8", 0, 1);
        run("SELFN9", 0, 1);
        run("SELFNB", 0, 1);
        run("SELFNC", 0, 1);
        run("SELFND", 0, 1);
        library("SELFN3", "EXE");
        library("SELFN5", "EXE");
        /* It faults on Windows 98, and the box that says so stops every
         * 16-bit program: it comes last. */
        run("SELFNA", 0, 1);
    } else if (strstr(path, "SELFREI") != NULL) {
        run("SELFM2", 0, 1);
        library("SELFDE", "DLL");
        run("SELFOE", 0, 1);
        library("SELFD2", "DLL");
    } else {
        run("SELFP2", 0, 1);
        run("SELFPE", 0, 1);
        run("SELFP16", 0, 1);
        two("SELFP16");
    }
    log_line("done");
    return 0;
}
