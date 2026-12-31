/* CHW TAG MS CODE [/x COMMAND...]: the Windows 3.1 program that a DOS
 * program starts. /x starts COMMAND with WinExec. */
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
