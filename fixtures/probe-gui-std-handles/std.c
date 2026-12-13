/* What GetStdHandle gives a GUI program on Windows 98 SE, started by the
   shell (WIN.INI's run= line) and then from a DOS box (GO.BAT, which it
   starts). Appends to C:\STD\STD.TXT; the run from the DOS box writes
   "done" and shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void log_line(const char *line)
{
    DWORD written;
    HANDLE file = CreateFileA("C:\\STD\\STD.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, line, lstrlenA(line), &written, NULL);
        CloseHandle(file);
    }
}

void entry(void)
{
    char line[512];
    char *out = line;
    const char *cmd = GetCommandLineA();
    int dos = 0;
    const char *p;
    STARTUPINFOA si;
    DWORD i;
    static const DWORD which[3] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    for (p = cmd; *p; p++)
        if (p[0] == ' ' && p[1] == 'd' && p[2] == 'o' && p[3] == 's')
            dos = 1;
    GetStartupInfoA(&si);
    out += wsprintfA(out, "%s: flags %lx, hStdInput %08lx, hStdOutput %08lx, hStdError %08lx\r\n",
                     dos ? "dos box" : "shell", si.dwFlags, (DWORD)si.hStdInput,
                     (DWORD)si.hStdOutput, (DWORD)si.hStdError);
    for (i = 0; i < 3; i++) {
        HANDLE h;
        SetLastError(0);
        h = GetStdHandle(which[i]);
        out += wsprintfA(out, "  GetStdHandle(%ld) = %08lx, error %lu, GetFileType %lu\r\n",
                         (long)which[i], (DWORD)h, GetLastError(), GetFileType(h));
    }
    {
        /* What MSVCRT.DLL makes of them when it loads: each descriptor's
           handle and flags (__pioinfo's first block, 36 bytes an
           entry in MSVCRT.DLL 6), and a write to descriptor 1. */
        HMODULE crt = LoadLibraryA("MSVCRT.DLL");
        long (__cdecl *osf)(int) = (void *)GetProcAddress(crt, "_get_osfhandle");
        int (__cdecl *wr)(int, const void *, unsigned) = (void *)GetProcAddress(crt, "_write");
        int *(__cdecl *err)(void) = (void *)GetProcAddress(crt, "_errno");
        unsigned char **pio = (void *)GetProcAddress(crt, "__pioinfo");
        int fd, r;
        out += wsprintfA(out, "  MSVCRT %08lx\r\n", (DWORD)crt);
        for (fd = 0; crt && osf && pio && fd < 3; fd++)
            out += wsprintfA(out, "  fd %d: _get_osfhandle %08lx, osfhnd %08lx, osfile %02x\r\n", fd,
                             (DWORD)osf(fd), *(DWORD *)(pio[0] + 36 * fd), pio[0][36 * fd + 4]);
        if (wr && err) {
            r = wr(1, "x", 1);
            out += wsprintfA(out, "  _write(1) = %d, errno %d\r\n", r, *err());
        }
    }
    log_line(line);
    if (!dos) {
        WinExec("C:\\STD\\GO.BAT", SW_SHOWNORMAL);
        ExitProcess(0);
    }
    log_line("done\r\n");
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
