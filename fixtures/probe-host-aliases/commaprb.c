/* What Windows 98 SE makes of long names with characters that a short
   name can't have (, + ; = [ ]), and what its COMMAND.COM does with
   such a path, quoted and not, in DIR, CD and a program's name. */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char buf[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(log, buf, n, &n, 0);
}

static void name(const char *dir, const char *leaf, BOOL folder)
{
    char path[MAX_PATH], shortp[MAX_PATH];
    WIN32_FIND_DATAA fd;
    HANDLE h;
    DWORD n;
    wsprintfA(path, "%s\\%s", dir, leaf);
    if (folder) {
        CreateDirectoryA(path, 0);
    } else {
        h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
        CloseHandle(h);
    }
    shortp[0] = 0;
    n = GetShortPathNameA(path, shortp, sizeof shortp);
    h = FindFirstFileA(path, &fd);
    put("\"%s\": GetShortPathNameA %u \"%s\", cAlternateFileName \"%s\"\r\n", leaf, n, shortp,
        h != INVALID_HANDLE_VALUE ? fd.cAlternateFileName : "(not found)");
    if (h != INVALID_HANDLE_VALUE)
        FindClose(h);
}

/* Run `line` in COMMAND.COM, its output into C:\PRB\OUT.TXT, and log
   that file. */
static void shell(const char *line)
{
    char cmd[512];
    static char out[4096];
    static STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HANDLE f;
    DWORD n = 0;
    DeleteFileA("C:\\PRB\\OUT.TXT");
    wsprintfA(cmd, "C:\\COMMAND.COM /C %s > C:\\PRB\\OUT.TXT", line);
    si.cb = sizeof si;
    if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, "C:\\PRB", &si, &pi)) {
        put("CreateProcess failed %u: %s\r\n", GetLastError(), line);
        return;
    }
    WaitForSingleObject(pi.hProcess, 30000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    f = CreateFileA("C:\\PRB\\OUT.TXT", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, out, sizeof out - 1, &n, 0);
        CloseHandle(f);
    }
    out[n] = 0;
    put(">> %s\r\n%s\r\n", line, out);
}

/* Run `line` and then CD from a batch file. */
static void batch(const char *line)
{
    char text[512];
    HANDLE f;
    DWORD n;
    n = wsprintfA(text, "@ECHO OFF\r\n%s\r\nCD\r\nCD C:\\PRB\r\n", line);
    f = CreateFileA("C:\\PRB\\CDT.BAT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, text, n, &n, 0);
    CloseHandle(f);
    put("batch: %s\r\n", line);
    shell("C:\\PRB\\CDT.BAT");
}

void start(void)
{
    static const char *const folders[] = {"Square Soft, Inc", "x, y", "a,b", "c+d", "e;f",
                                          "g=h", "i[j]", ",lead"};
    static const char *const files[] = {"a,b.txt", "Note, two.doc", "q.t,x"};
    int i;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\COMMAPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    CreateDirectoryA("C:\\PRB\\N", 0);
    for (i = 0; i < sizeof folders / sizeof *folders; i++)
        name("C:\\PRB\\N", folders[i], TRUE);
    for (i = 0; i < sizeof files / sizeof *files; i++)
        name("C:\\PRB\\N", files[i], FALSE);
    CreateDirectoryA("C:\\PRB\\N\\Square Soft, Inc\\Game Dir", 0);
    CopyFileA("C:\\PRB\\HELLO.EXE", "C:\\PRB\\N\\Square Soft, Inc\\Game Dir\\HELLO.EXE", FALSE);

    shell("DIR /B C:\\PRB\\N");
    shell("DIR \"C:\\PRB\\N\\Square Soft, Inc\"");
    shell("DIR C:\\PRB\\N\\Square Soft, Inc");
    batch("CD \"C:\\PRB\\N\\Square Soft, Inc\\Game Dir\"");
    batch("CD C:\\PRB\\N\\Square Soft, Inc\\Game Dir");
    shell("\"C:\\PRB\\N\\Square Soft, Inc\\Game Dir\\HELLO.EXE\" one, two");
    shell("C:\\PRB\\N\\SQUARE~1\\GAMEDI~1\\HELLO.EXE one,two;three=four");
    shell("ECHO a,b;c=d");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
