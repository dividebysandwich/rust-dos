/* What Windows 98 does to a delete, a rename or an open of the file of
   a program that is running. LOCKP.EXE copies itself to CHILDA.EXE and
   CHILDB.EXE and starts both, which wait. It then deletes, renames and
   opens CHILDA.EXE, and its own file, through KERNEL32, and runs
   DOSDEL.COM, which deletes and renames CHILDB.EXE through int 21h
   (41h, 7141h, 56h, 7156h) and writes C:\LOCK\DOS.TXT. Once the children
   have ended, it deletes their files again. The log is
   C:\LOCK\LOCK.TXT; its last line is "done". */
#include <windows.h>

/* No C library: ZeroMemory would call memset. */
static void zero(void *p, DWORD n)
{
    BYTE *b = p;
    while (n--)
        *b++ = 0;
}

static void put(const char *s)
{
    DWORD n;
    HANDLE out = CreateFileA("C:\\LOCK\\LOCK.TXT", GENERIC_WRITE, 0, NULL,
                             OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

static void result(const char *what, BOOL ok)
{
    char line[200];
    DWORD err = GetLastError();
    wsprintfA(line, "%s = %d, error %lu\r\n", what, ok, ok ? 0 : err);
    put(line);
}

static PROCESS_INFORMATION start_child(const char *exe)
{
    char cmd[MAX_PATH + 16];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    BOOL ok;
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(&pi, sizeof pi);
    wsprintfA(cmd, "%s child", exe);
    ok = CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
    result(exe, ok);
    return pi;
}

static void open_file(const char *what, const char *name, DWORD access,
                      DWORD share)
{
    char line[200];
    HANDLE h;
    SetLastError(0);
    h = CreateFileA(name, access, share, NULL, OPEN_EXISTING, 0, NULL);
    wsprintfA(line, "%s = %s, error %lu\r\n", what,
              h == INVALID_HANDLE_VALUE ? "fails" : "opens",
              h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    put(line);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
}

/* Appends DOSDEL.COM's log to this one. */
static void dos_log(void)
{
    char buf[1024];
    DWORD n = 0;
    HANDLE in = CreateFileA("C:\\LOCK\\DOS.TXT", GENERIC_READ,
                            FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (in == INVALID_HANDLE_VALUE) {
        put("DOS.TXT missing\r\n");
        return;
    }
    ReadFile(in, buf, sizeof buf - 1, &n, NULL);
    CloseHandle(in);
    buf[n] = 0;
    put(buf);
}

static BOOL exists(const char *name)
{
    return GetFileAttributesA(name) != 0xFFFFFFFF;
}

void start(void)
{
    char self[MAX_PATH], line[300];
    PROCESS_INFORMATION a, b, dos;
    STARTUPINFOA si;
    BOOL ok;
    const char *cmd = GetCommandLineA();
    int i;

    /* A child waits a minute, or until it is ended. */
    for (i = 0; cmd[i]; i++)
        if (cmd[i] == 'c' && cmd[i + 1] == 'h' && cmd[i + 2] == 'i' &&
            cmd[i + 3] == 'l' && cmd[i + 4] == 'd' && cmd[i + 5] == 0) {
            Sleep(60000);
            ExitProcess(0);
        }

    DeleteFileA("C:\\LOCK\\LOCK.TXT");
    DeleteFileA("C:\\LOCK\\DOS.TXT");
    GetModuleFileNameA(NULL, self, sizeof self);
    wsprintfA(line, "self %s\r\n", self);
    put(line);
    result("CopyFile CHILDA", CopyFileA(self, "C:\\LOCK\\CHILDA.EXE", FALSE));
    result("CopyFile CHILDB", CopyFileA(self, "C:\\LOCK\\CHILDB.EXE", FALSE));
    a = start_child("C:\\LOCK\\CHILDA.EXE");
    b = start_child("C:\\LOCK\\CHILDB.EXE");
    Sleep(3000);

    /* The running child's file through KERNEL32. */
    open_file("open CHILDA read, share read", "C:\\LOCK\\CHILDA.EXE",
              GENERIC_READ, FILE_SHARE_READ);
    open_file("open CHILDA read, share read+write", "C:\\LOCK\\CHILDA.EXE",
              GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE);
    open_file("open CHILDA write, share read+write", "C:\\LOCK\\CHILDA.EXE",
              GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE);
    SetLastError(0);
    result("MoveFile CHILDA to CHILDA2",
           MoveFileA("C:\\LOCK\\CHILDA.EXE", "C:\\LOCK\\CHILDA2.EXE"));
    wsprintfA(line, "  CHILDA there %d, CHILDA2 there %d\r\n",
              exists("C:\\LOCK\\CHILDA.EXE"), exists("C:\\LOCK\\CHILDA2.EXE"));
    put(line);
    if (exists("C:\\LOCK\\CHILDA2.EXE"))
        MoveFileA("C:\\LOCK\\CHILDA2.EXE", "C:\\LOCK\\CHILDA.EXE");
    SetLastError(0);
    result("DeleteFile CHILDA", DeleteFileA("C:\\LOCK\\CHILDA.EXE"));
    wsprintfA(line, "  CHILDA there %d\r\n", exists("C:\\LOCK\\CHILDA.EXE"));
    put(line);

    /* Its own file. */
    SetLastError(0);
    result("DeleteFile self", DeleteFileA(self));

    /* The other running child's file through int 21h, from DOS. */
    zero(&si, sizeof si);
    si.cb = sizeof si;
    ok = CreateProcessA(NULL, "C:\\LOCK\\DOSDEL.COM", NULL, NULL, FALSE, 0,
                        NULL, "C:\\LOCK", &si, &dos);
    result("DOSDEL.COM", ok);
    if (ok)
        WaitForSingleObject(dos.hProcess, 30000);
    Sleep(2000);
    dos_log();
    wsprintfA(line, "  CHILDB there %d, CHILDB2 there %d\r\n",
              exists("C:\\LOCK\\CHILDB.EXE"), exists("C:\\LOCK\\CHILDB2.EXE"));
    put(line);

    /* The children ended: their files go. */
    TerminateProcess(a.hProcess, 0);
    TerminateProcess(b.hProcess, 0);
    WaitForSingleObject(a.hProcess, 10000);
    WaitForSingleObject(b.hProcess, 10000);
    Sleep(1000);
    SetLastError(0);
    result("after the end, DeleteFile CHILDA",
           DeleteFileA("C:\\LOCK\\CHILDA.EXE"));
    SetLastError(0);
    result("after the end, DeleteFile CHILDB",
           DeleteFileA("C:\\LOCK\\CHILDB.EXE"));
    put("done\r\n");
    ExitProcess(0);
}
