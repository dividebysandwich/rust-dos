/* GDTLET.EXE: what GetDriveTypeA answers for a drive letter and a colon
   with no backslash ("D:"), on each drive, with the current directory in
   the root and in a folder of the current drive and of the CD's drive.
   Each line gives the current directory, the string, the answer and the
   last error (set to 1234 before each call). Writes C:\PRB\GDTLET.TXT.
   Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static const char *const paths[] = {
    "A:", "C:", "c:", "D:", "d:", "E:", "Z:", "C:\\", "D:\\", "D:.", "C:.",
};

static void ask(const char *dir)
{
    char cur[MAX_PATH];
    unsigned i;
    UINT r;
    BOOL ok = SetCurrentDirectoryA(dir);
    GetCurrentDirectoryA(sizeof cur, cur);
    put("cd \"%s\" %d: current directory \"%s\"\r\n", dir, ok, cur);
    for (i = 0; i < sizeof paths / sizeof paths[0]; i++) {
        SetLastError(1234);
        r = GetDriveTypeA(paths[i]);
        put("  \"%s\" %u err %u\r\n", paths[i], r, GetLastError());
    }
}

void start(void)
{
    log = CreateFileA("C:\\PRB\\GDTLET.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("GetVersion %08X\r\n", GetVersion());
    ask("C:\\PRB");
    ask("C:\\");
    ask("D:\\");
    ask("D:\\DXSETUP");
    ask("C:\\WINDOWS");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
