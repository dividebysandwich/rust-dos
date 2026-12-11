/* GDTPATH.EXE: what GetDriveTypeA answers for strings that aren't a
   drive's root directory: a folder, a file, a path that isn't there,
   forward slashes, a relative path, an empty string and NULL, and the
   roots of drives that aren't there. Each line gives the string, the
   answer and the last error (set to 1234 before each call). Writes
   C:\PRB\GDTPATH.TXT. Built without the C runtime (build.cmd). */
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
    "C:\\",
    "C:",
    "C:/",
    "c:\\",
    "C:\\WINDOWS",
    "C:\\WINDOWS\\",
    "C:\\WINDOWS\\NOTEPAD.EXE",
    "C:\\PRB\\GDTPATH.EXE",
    "C:\\NOSUCH\\FILE.EXE",
    "C:\\NOSUCH\\",
    "C:/WINDOWS/NOTEPAD.EXE",
    "C:WINDOWS",
    "C:\\\\",
    "D:\\",
    "D:\\SETUP.EXE",
    "D:\\NOSUCH\\FILE.EXE",
    "A:\\",
    "B:\\",
    "E:\\",
    "F:\\",
    "X:\\",
    "Z:\\",
    "Z:\\FILE.EXE",
    "\\",
    "/",
    "\\WINDOWS",
    "/WINDOWS",
    "./WINDOWS",
    "?",
    "1",
    "1\\WINDOWS",
    "?:\\",
    "@:\\",
    "[:\\",
    "1:",
    "1:X",
    " ",
    " C:\\",
    "WINDOWS",
    "NOTEPAD.EXE",
    ".",
    "",
    "1:\\",
    "\\\\.\\C:",
};

void start(void)
{
    char cur[MAX_PATH];
    unsigned i;
    UINT r;
    log = CreateFileA("C:\\PRB\\GDTPATH.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("GetVersion %08X\r\n", GetVersion());
    GetCurrentDirectoryA(sizeof cur, cur);
    put("current directory \"%s\"\r\n", cur);
    for (i = 0; i < sizeof paths / sizeof paths[0]; i++) {
        SetLastError(1234);
        r = GetDriveTypeA(paths[i]);
        put("\"%s\" %u err %u\r\n", paths[i], r, GetLastError());
    }
    SetLastError(1234);
    r = GetDriveTypeA(0);
    put("NULL %u err %u\r\n", r, GetLastError());
    SetCurrentDirectoryA("C:\\WINDOWS");
    SetLastError(1234);
    r = GetDriveTypeA("SYSTEM");
    put("in C:\\WINDOWS: \"SYSTEM\" %u err %u\r\n", r, GetLastError());
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
