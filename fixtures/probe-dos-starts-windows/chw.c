/* CHW TAG MS CODE [/s] [/x COMMAND...]: the Windows 3.1 program that a DOS
 * program starts. /x starts COMMAND with WinExec. /s keeps the processor
 * for 3 s before anything else that the task does. /l0 and /l1 start
 * CHW.EXE and CHG.EXE with LoadModule, /i0 and /i1 with INT 21h AX=4B00h,
 * 0 with no environment of their own and 1 with PRBVAR=mine. With /t the
 * programs run for 4 s. /+KE:PROGRAM:TAIL starts another PROGRAM of C:\WS,
 * a _ in TAIL being a blank: K is l for LoadModule, i for INT 21h and w
 * for WinExec, and E is 0, 1, 2 for the selector of a block that has been
 * freed, or 3 for a block with no variables. /w logs windir and the
 * number of variables. For a Windows 3.1 program it
 * logs the PRBVAR of the environment that its PDB has. */
#include <windows.h>
#include <direct.h>
#include <dos.h>
#include <fcntl.h>
#include <io.h>
#include <share.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void logf_(const char *format, ...)
{
    char line[512];
    va_list args;
    int h = -1, i;
    unsigned n;
    va_start(args, format);
    n = vsprintf(line, format, args);
    va_end(args);
    strcpy(line + n, "\r\n");
    for (i = 0; i < 2000 && h < 0; i++)
        if (_dos_open("C:\\WS\\WS.TXT", O_RDWR | SH_DENYNO, &h))
            h = -1;
    if (h < 0)
        return;
    lseek(h, 0, SEEK_END);
    _dos_write(h, line, n + 2, &n);
    _dos_close(h);
}

/* LoadModule's block, which AX=4B00h takes too. */
static struct {
    unsigned env;
    char far *tail;
    unsigned far *show;
    void far *reserved;
} params;
static unsigned show_state[2] = { 2, 1 };
static char tail[64];
static int long_runs;

static void load(const char *tag, const char *program, int own, int dos)
{
    static char block[] = "PATH=C:\\WINDOWS\0PRBVAR=mine\0";
    char name[32];
    unsigned got;
    HGLOBAL env = GlobalAlloc(GMEM_MOVEABLE | GMEM_SHARE, sizeof block);
    _fmemcpy(GlobalLock(env), block, sizeof block);
    sprintf(name, "C:\\WS\\%s.EXE", program);
    sprintf(tail + 1, " %s-%s%d-%s %d 0", tag, dos ? "i" : "l", own, program,
            long_runs ? 4000 : 0);
    tail[0] = (char)strlen(tail + 1);
    strcat(tail + 1, "\r");
    params.env = own ? HIWORD(GlobalLock(env)) : 0;
    params.tail = tail;
    params.show = show_state;
    if (dos) {
        union REGS r;
        struct SREGS s;
        char far *path = name;
        void far *p = &params;
        segread(&s);
        r.x.ax = 0x4B00;
        r.x.dx = FP_OFF(path);
        s.ds = FP_SEG(path);
        r.x.bx = FP_OFF(p);
        s.es = FP_SEG(p);
        intdosx(&r, &r, &s);
        got = r.x.cflag ? r.x.ax : 33;
    } else {
        got = (unsigned)LoadModule(name, &params);
    }
    logf_("  %s: %s of %s gives %s", tag, dos ? "4B00h" : "LoadModule",
          program, got > 32 ? "over 32" : "an error");
}

/* PRBVAR in the environment of the task of `instance`, by its PDB. */
static void task_environment(const char *tag, HINSTANCE instance)
{
    struct {
        DWORD size;
        HTASK task, parent;
        HINSTANCE instance;
        char rest[54];
    } entry;
    typedef BOOL (FAR PASCAL *WALK)(void far *);
    HINSTANCE lib = GetModuleHandle("TOOLHELP");
    WALK first, next;
    BOOL ok;
    if (!lib)
        lib = LoadLibrary("TOOLHELP.DLL");
    first = (WALK)GetProcAddress(lib, "TaskFirst");
    next = (WALK)GetProcAddress(lib, "TaskNext");
    entry.size = 40;
    for (ok = first(&entry); ok; ok = next(&entry))
        if (entry.instance == instance) {
            unsigned pdb = *(unsigned far *)MK_FP(entry.task, 0x60);
            unsigned block = *(unsigned far *)MK_FP(pdb, 0x2C);
            char far *env = MK_FP(block, 0);
            char var[64] = "";
            for (; *env; env += _fstrlen(env) + 1)
                if (!_fstrncmp(env, "PRBVAR=", 7))
                    _fstrcpy(var, env + 7);
            logf_("  %s: its task's PRBVAR=[%s]", tag, var);
            return;
        }
    logf_("  %s: no task has its instance", tag);
}

static void load_other(const char *tag, char *what)
{
    static char mine[] = "PATH=C:\\WINDOWS\0PRBVAR=mine\0";
    char kind = what[0], own = what[1], name[64], *rest, *p;
    unsigned got;
    DWORD from;
    HGLOBAL env = GlobalAlloc(GMEM_MOVEABLE | GMEM_SHARE | GMEM_ZEROINIT, 64);
    if (own != '3')
        _fmemcpy(GlobalLock(env), mine, sizeof mine);
    params.env = own == '0' ? 0 : HIWORD(GlobalLock(env));
    if (own == '2') {
        while (GlobalUnlock(env))
            ;
        GlobalFree(env);
    }
    rest = strchr(what + 3, ':');
    *rest++ = 0;
    if ((p = strchr(rest, ' ')) != 0)
        *p = 0;
    for (p = rest; *p; p++)
        if (*p == '_')
            *p = ' ';
    sprintf(name, "C:\\WS\\%s", what + 3);
    sprintf(tail + 1, " %s", rest);
    tail[0] = (char)strlen(tail + 1);
    strcat(tail + 1, "\r");
    params.tail = tail;
    params.show = show_state;
    from = GetTickCount();
    if (kind == 'w') {
        strcat(name, tail + 1);
        *strchr(name, '\r') = 0;
        got = WinExec(name, SW_SHOWNORMAL);
    } else if (kind == 'i') {
        union REGS r;
        struct SREGS s;
        char far *path = name;
        void far *at = &params;
        segread(&s);
        r.x.ax = 0x4B00;
        r.x.dx = FP_OFF(path);
        s.ds = FP_SEG(path);
        r.x.bx = FP_OFF(at);
        s.es = FP_SEG(at);
        intdosx(&r, &r, &s);
        got = r.x.ax;
        logf_("  %s: carry=%d", tag, r.x.cflag != 0);
    } else {
        got = (unsigned)LoadModule(name, &params);
    }
    from = GetTickCount() - from;
    if (got > 32)
        logf_("  %s: %c%c of %s gives over 32 after %s", tag, kind, own,
              what + 3, from < 1500 ? "less than 1.5 s" :
              from < 3500 ? "1.5 to 3.5 s" : from < 7000 ? "3.5 to 7 s" :
              from < 9000 ? "7 to 9 s" : from < 12000 ? "9 to 12 s" :
              "more than 12 s");
    else
        logf_("  %s: %c%c of %s gives %u", tag, kind, own, what + 3, got);
    if (got > 32 && !strncmp(what + 3, "SELF", 4))
        task_environment(tag, (HINSTANCE)got);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    char tag[32] = "", cwd[128], module[128], var[64] = "";
    unsigned ms = 0, code = 0;
    DWORD start = GetTickCount();
    char near_line[128];
    LPSTR env = GetDOSEnvironment();
    MSG m;
    char *x;

    _fstrcpy(near_line, line);
    sscanf(near_line, "%31s %u %u", tag, &ms, &code);
    getcwd(cwd, sizeof cwd);
    GetModuleFileName(inst, module, sizeof module);
    for (; *env; env += _fstrlen(env) + 1)
        if (!_fstrncmp(env, "PRBVAR=", 7))
            _fstrcpy(var, env + 7);
    logf_("win16 %s starts: line=[%s] module=[%s]", tag, near_line, module);
    if (strstr(near_line, " /w")) {
        char windir[64] = "";
        int count = 0;
        env = GetDOSEnvironment();
        for (; *env; env += _fstrlen(env) + 1, count++)
            if (!_fstrncmp(env, "windir=", 7))
                _fstrcpy(windir, env + 7);
        logf_("  %s: windir=[%s], %s", tag, windir,
              count ? "some variables" : "no variables");
    }
    logf_("  %s: cwd=[%s] PRBVAR=[%s] show=%d", tag, cwd, var, show);
    if (strstr(near_line, "/s")) {
        while (GetTickCount() - start < 3000)
            ;
        logf_("  %s: 3 s later", tag);
    }
    {
        static const char *kinds[] = { "/l0", "/l1", "/i0", "/i1" };
        int i;
        long_runs = strstr(near_line, "/t") != 0;
        for (i = 0; i < 4; i++)
            if (strstr(near_line, kinds[i])) {
                load(tag, "CHW", i & 1, i > 1);
                load(tag, "CHG", i & 1, i > 1);
            }
    }
    if ((x = strstr(near_line, "/+")) != 0)
        load_other(tag, x + 2);
    x = strstr(near_line, "/x ");
    if (x) {
        unsigned got = WinExec(x + 3, SW_SHOWNORMAL);
        logf_("  %s: WinExec gives %s", tag, got > 32 ? "over 32" : "an error");
    }
    while (GetTickCount() - start < ms)
        if (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
        else
            Yield();
    logf_("win16 %s ends with %X", tag, code);
    return code;
}
