/* GDTDEEP.EXE: GetDriveTypeA on relative paths from a folder two levels
   deep, on doubled separators inside a path and on ".." after a folder
   that isn't there; with GetFullPathNameA, GetDiskFreeSpaceA and
   GetVolumeInformationA of the same strings, and the current directory
   that SetCurrentDirectoryA("D:") gives. Each line gives the string, the
   full path, the drive type and its last error, then whether the two
   other calls succeed and their last errors (each set to 1234 first).
   Writes C:\PRB\GDTDEEP.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE out;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(out, 0, 0, FILE_END);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

static const char *const paths[] = {
    ".", "..", "C:..", "..\\..", "C:..\\..", "..\\..\\..",
    "C:\\WINDOWS\\SYSTEM\\..", "C:\\WINDOWS\\SYSTEM\\..\\..",
    "C:\\WINDOWS\\\\..", "C:\\WINDOWS\\..\\\\", "..\\\\", "C:\\\\\\",
    "C:\\NOSUCH\\..", "C:\\NOSUCH\\..\\..", "C:", "C:.", "C:\\", "D:",
};

static void ask(const char *dir)
{
    static char full[MAX_PATH], cur[MAX_PATH], name[64];
    char *part;
    DWORD a, b, c, d, serial, len, flags;
    unsigned i;
    UINT r;
    BOOL ok = SetCurrentDirectoryA(dir);
    GetCurrentDirectoryA(sizeof cur, cur);
    put("cd \"%s\" %d: current directory \"%s\"\r\n", dir, ok, cur);
    for (i = 0; i < sizeof paths / sizeof paths[0]; i++) {
        DWORD e1, e2, e3;
        BOOL free_ok, vol_ok;
        full[0] = 0;
        GetFullPathNameA(paths[i], sizeof full, full, &part);
        SetLastError(1234);
        r = GetDriveTypeA(paths[i]);
        e1 = GetLastError();
        SetLastError(1234);
        free_ok = GetDiskFreeSpaceA(paths[i], &a, &b, &c, &d);
        e2 = GetLastError();
        SetLastError(1234);
        vol_ok = GetVolumeInformationA(paths[i], name, sizeof name, &serial, &len, &flags, 0, 0);
        e3 = GetLastError();
        put("  \"%s\" full \"%s\": type %u err %u, free %d err %u, volume %d err %u\r\n",
            paths[i], full, r, e1, free_ok, e2, vol_ok, e3);
    }
}

void start(void)
{
    static char cur[MAX_PATH];
    BOOL ok;
    out = CreateFileA("C:\\PRB\\GDTDEEP.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("GetVersion %08X\r\n", GetVersion());
    ask("C:\\WINDOWS\\SYSTEM");
    ask("C:\\PRB");
    ask("C:\\");
    /* Another drive's letter alone, after a folder there. */
    SetCurrentDirectoryA("D:\\DXSETUP");
    SetCurrentDirectoryA("C:\\WINDOWS");
    ok = SetCurrentDirectoryA("D:");
    GetCurrentDirectoryA(sizeof cur, cur);
    put("D:\\DXSETUP, C:\\WINDOWS, then cd \"D:\" %d: current directory \"%s\"\r\n", ok, cur);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
