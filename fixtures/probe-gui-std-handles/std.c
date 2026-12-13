/* What GetStdHandle gives a program on Windows 98 SE, by who started it.
   The shell (WIN.INI's run= line) starts STD.EXE, which logs its own
   handles and MSVCRT.DLL's descriptors, then starts, one at a time:
   itself as a GUI child ("child"); STDC.EXE, this file built as a
   console program, as a console child ("gui-parent"); W16.EXE, a Win16
   program that starts STD.EXE ("win16"); itself to call SetStdHandle
   with NULL ("setnull"); and itself to call AllocConsole ("alloc"),
   which then starts children of its own. Last it starts GO.BAT in a DOS
   box, which runs STD.EXE with its output redirected ("redir") and then
   plainly ("dos"). The "dos" run writes "done" and shuts Windows down.
   Every run appends to C:\STD\STD.TXT. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void log_line(const char *line)
{
    DWORD written;
    int tries;
    for (tries = 0; tries < 100; tries++) {
        HANDLE file = CreateFileA("C:\\STD\\STD.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                                  FILE_ATTRIBUTE_NORMAL, NULL);
        if (file != INVALID_HANDLE_VALUE) {
            SetFilePointer(file, 0, NULL, FILE_END);
            WriteFile(file, line, lstrlenA(line), &written, NULL);
            CloseHandle(file);
            return;
        }
        Sleep(100);
    }
}

/* The last word of the command line after the program's name, or "".
   A DOS box leaves a space at the end of it. */
static const char *argument(void)
{
    static char word[64];
    const char *cmd = GetCommandLineA();
    const char *arg = "";
    const char *p;
    int n = 0;
    for (p = cmd; *p; p++)
        if (p[0] == ' ' && p[1] && p[1] != ' ')
            arg = p + 1;
    while (arg[n] && arg[n] != ' ' && n < 63) {
        word[n] = arg[n];
        n++;
    }
    word[n] = 0;
    return word;
}

/* GetStdHandle's three results and errors, without GetFileType. */
static char *log_std(char *out, const char *when)
{
    static const DWORD which[3] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    DWORD i;
    out += wsprintfA(out, "  %s:", when);
    for (i = 0; i < 3; i++) {
        HANDLE h;
        DWORD error;
        SetLastError(0);
        h = GetStdHandle(which[i]);
        error = GetLastError();
        out += wsprintfA(out, " %08lx (error %lu)", (DWORD)h, error);
    }
    return out + wsprintfA(out, "\r\n");
}

static char *alloc_console(char *out, const char *what)
{
    BOOL ok;
    DWORD error;
    SetLastError(0);
    ok = AllocConsole();
    error = GetLastError();
    return out + wsprintfA(out, "  %s: AllocConsole() = %d, error %lu\r\n", what, ok, error);
}

static char *free_console(char *out)
{
    BOOL ok;
    DWORD error;
    SetLastError(0);
    ok = FreeConsole();
    error = GetLastError();
    return out + wsprintfA(out, "  FreeConsole() = %d, error %lu\r\n", ok, error);
}

static char *log_handles(char *out, const char *who)
{
    static const DWORD which[3] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    STARTUPINFOA si;
    DWORD i;
    GetStartupInfoA(&si);
    out += wsprintfA(out, "%s: flags %lx, hStdInput %08lx, hStdOutput %08lx, hStdError %08lx\r\n",
                     who, si.dwFlags, (DWORD)si.hStdInput, (DWORD)si.hStdOutput,
                     (DWORD)si.hStdError);
    for (i = 0; i < 3; i++) {
        HANDLE h;
        DWORD error, type;
        SetLastError(0);
        h = GetStdHandle(which[i]);
        /* The error before any other call. */
        error = GetLastError();
        type = GetFileType(h);
        out += wsprintfA(out, "  GetStdHandle(%ld) = %08lx, error %lu, GetFileType %lu\r\n",
                         (long)which[i], (DWORD)h, error, type);
    }
    return out;
}

#ifdef CONSOLE

void entry(void)
{
    char line[1024];
    char *out = line;
    out += wsprintfA(out, "console ");
    out = log_handles(out, argument());
    /* A console program has a console: AllocConsole, then FreeConsole. */
    out = alloc_console(out, "console program");
    out = free_console(out);
    out = log_std(out, "after FreeConsole");
    alloc_console(out, "after FreeConsole");
    log_line(line);
    ExitProcess(0);
}

#else

static char *log_msvcrt(char *out)
{
    /* What MSVCRT.DLL makes of them when it loads: each descriptor's
       handle and flags (__pioinfo's first block, 36 bytes an entry in
       MSVCRT.DLL 6), and a write to descriptor 1. */
    HMODULE crt = LoadLibraryA("MSVCRT.DLL");
    long (__cdecl *osf)(int) = (void *)GetProcAddress(crt, "_get_osfhandle");
    int (__cdecl *wr)(int, const void *, unsigned) = (void *)GetProcAddress(crt, "_write");
    int *(__cdecl *err)(void) = (void *)GetProcAddress(crt, "_errno");
    unsigned char **pio = (void *)GetProcAddress(crt, "__pioinfo");
    int fd;
    out += wsprintfA(out, "  MSVCRT %08lx\r\n", (DWORD)crt);
    for (fd = 0; crt && osf && pio && fd < 3; fd++) {
        long h = osf(fd);
        out += wsprintfA(out, "  fd %d: _get_osfhandle %08lx, osfhnd %08lx, osfile %02x\r\n", fd,
                         (DWORD)h, *(DWORD *)(pio[0] + 36 * fd), pio[0][36 * fd + 4]);
    }
    if (wr && err) {
        int r = wr(1, "x", 1);
        int e = *err();
        out += wsprintfA(out, "  _write(1) = %d, errno %d\r\n", r, e);
    }
    return out;
}

/* Start a program and wait up to 20 s for it to end. */
static char *start(char *out, const char *cmd, STARTUPINFOA *si, BOOL inherit)
{
    PROCESS_INFORMATION pi;
    char buf[MAX_PATH];
    BOOL ok;
    DWORD error;
    lstrcpyA(buf, cmd);
    SetLastError(0);
    ok = CreateProcessA(NULL, buf, NULL, NULL, inherit, 0, NULL, NULL, si, &pi);
    error = GetLastError();
    out += wsprintfA(out, "  CreateProcessA(\"%s\", flags %lx, inherit %d) = %d, error %lu\r\n",
                     cmd, si->dwFlags, inherit, ok, error);
    if (ok) {
        WaitForSingleObject(pi.hProcess, 20000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    return out;
}

static void alloc_run(void)
{
    char line[2048];
    char *out = line;
    STARTUPINFOA si;
    out += wsprintfA(out, "alloc:\r\n");
    out = alloc_console(out, "first");
    out = alloc_console(out, "second, with a console");
    log_handles(out, "alloc, after AllocConsole");
    log_line(line);
    out = line;
    /* A GUI child of a parent that has standard handles, without
       STARTF_USESTDHANDLES. */
    ZeroMemory(&si, sizeof si);
    si.cb = sizeof si;
    out = start(out, "C:\\STD\\STD.EXE after-alloc", &si, FALSE);
    /* With STARTF_USESTDHANDLES and handles that aren't open: NULL,
       INVALID_HANDLE_VALUE and a number no handle has. */
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = NULL;
    si.hStdOutput = INVALID_HANDLE_VALUE;
    si.hStdError = (HANDLE)0x1234;
    out = start(out, "C:\\STD\\STD.EXE flag-bad", &si, TRUE);
    out = free_console(out);
    out = log_std(out, "after FreeConsole");
    alloc_console(out, "after FreeConsole");
    log_line(line);
    log_handles(line, "alloc, after the second AllocConsole");
    log_line(line);
}

static void setnull_run(void)
{
    char line[1024];
    char *out = line;
    BOOL ok;
    DWORD error;
    HANDLE h;
    SetLastError(0);
    ok = SetStdHandle(STD_OUTPUT_HANDLE, NULL);
    error = GetLastError();
    out += wsprintfA(out, "setnull: SetStdHandle(-11, NULL) = %d, error %lu\r\n", ok, error);
    SetLastError(0);
    h = GetStdHandle(STD_OUTPUT_HANDLE);
    error = GetLastError();
    out += wsprintfA(out, "  GetStdHandle(-11) = %08lx, error %lu\r\n", (DWORD)h, error);
    alloc_console(out, "with output set to NULL");
    log_line(line);
}

void entry(void)
{
    char line[2048];
    char *out = line;
    const char *arg = argument();
    STARTUPINFOA si;
    if (!lstrcmpA(arg, "alloc")) {
        alloc_run();
        ExitProcess(0);
    }
    if (!lstrcmpA(arg, "setnull")) {
        setnull_run();
        ExitProcess(0);
    }
    if (!lstrcmpA(arg, "dos"))
        Sleep(5000); /* The "redir" run ends first. */
    out = log_handles(out, *arg ? arg : "shell");
    if (!*arg || !lstrcmpA(arg, "dos") || !lstrcmpA(arg, "redir"))
        log_msvcrt(out);
    log_line(line);
    if (!*arg) {
        out = line;
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        out = start(out, "C:\\STD\\STD.EXE child", &si, FALSE);
        out = start(out, "C:\\STD\\STDC.EXE gui-parent", &si, FALSE);
        out += wsprintfA(out, "  WinExec(W16.EXE) = %u\r\n",
                         WinExec("C:\\STD\\W16.EXE", SW_SHOWNORMAL));
        log_line(line);
        Sleep(5000);
        out = line;
        out = start(out, "C:\\STD\\STD.EXE setnull", &si, FALSE);
        start(out, "C:\\STD\\STD.EXE alloc", &si, FALSE);
        log_line(line);
        WinExec("C:\\STD\\GO.BAT", SW_SHOWNORMAL);
        ExitProcess(0);
    }
    if (!lstrcmpA(arg, "dos")) {
        log_line("done\r\n");
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    }
    ExitProcess(0);
}

#endif
