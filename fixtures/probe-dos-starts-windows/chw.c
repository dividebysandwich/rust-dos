/* CHW TAG MS CODE [/s] [/x COMMAND...]: the Windows 3.1 program that a DOS
 * program starts. /x starts COMMAND with WinExec. /s keeps the processor
 * for 3 s before anything else that the task does. /l0 and /l1 start
 * CHW.EXE and CHG.EXE with LoadModule, /i0 and /i1 with INT 21h AX=4B00h,
 * 0 with no environment of their own and 1 with PRBVAR=mine. */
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

static void load(const char *tag, const char *program, int own, int dos)
{
    static char block[] = "PATH=C:\\WINDOWS\0PRBVAR=mine\0";
    char name[32];
    unsigned got;
    HGLOBAL env = GlobalAlloc(GMEM_MOVEABLE | GMEM_SHARE, sizeof block);
    _fmemcpy(GlobalLock(env), block, sizeof block);
    sprintf(name, "C:\\WS\\%s.EXE", program);
    sprintf(tail + 1, " %s-%s%d-%s 0 0", tag, dos ? "i" : "l", own, program);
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
    logf_("  %s: cwd=[%s] PRBVAR=[%s] show=%d", tag, cwd, var, show);
    if (strstr(near_line, "/s")) {
        while (GetTickCount() - start < 3000)
            ;
        logf_("  %s: 3 s later", tag);
    }
    {
        static const char *kinds[] = { "/l0", "/l1", "/i0", "/i1" };
        int i;
        for (i = 0; i < 4; i++)
            if (strstr(near_line, kinds[i])) {
                load(tag, "CHW", i & 1, i > 1);
                load(tag, "CHG", i & 1, i > 1);
            }
    }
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
