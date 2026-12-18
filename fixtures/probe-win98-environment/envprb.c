/* ENVPRB.EXE: the environment Windows 98 SE gives a Win32 program
   (#4189: FIFA 2001's setup builds regsvr32's path from getenv("WINDIR")).
   Logs every string of GetEnvironmentStringsA's block, then what
   GetEnvironmentVariableA returns for windir and winbootdir in two
   cases. Writes C:\ENVPRB\ENVPRB.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1100];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void variable(const char *name)
{
    char value[512];
    DWORD n;
    SetLastError(0);
    n = GetEnvironmentVariableA(name, value, sizeof value);
    if (n == 0 || n >= sizeof value)
        put("GetEnvironmentVariableA(%s) = %u, error %u\r\n", name, n, GetLastError());
    else
        put("GetEnvironmentVariableA(%s) = %u \"%s\"\r\n", name, n, value);
}

void start(void)
{
    char *block, *s;
    CreateDirectoryA("C:\\ENVPRB", 0);
    log = CreateFileA("C:\\ENVPRB\\ENVPRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("environment block:\r\n");
    block = GetEnvironmentStrings();
    for (s = block; *s; s += lstrlenA(s) + 1)
        put("  [%s]\r\n", s);
    FreeEnvironmentStringsA(block);
    variable("windir");
    variable("WINDIR");
    variable("winbootdir");
    variable("WINBOOTDIR");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
