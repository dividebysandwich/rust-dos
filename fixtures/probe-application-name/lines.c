/* What appname.c leaves out: a batch file as lpApplicationName with other
 * command lines, _spawnl with a name whose file is a .BAT or .CMD, and
 * ShellExecuteExA with a directory that isn't there. */
#include <windows.h>
#include <shellapi.h>

static const char out[] = "C:\\OUT.TXT";
static HANDLE lines;

static void say(const char *t)
{
    DWORD n;
    WriteFile(lines, t, lstrlen(t), &n, 0);
    WriteFile(lines, "\r\n", 2, &n, 0);
    FlushFileBuffers(lines);
}

static void put(const char *name, const char *text)
{
    DWORD n;
    HANDLE h = CreateFile(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(h, text, lstrlen(text), &n, 0);
    CloseHandle(h);
}

/* What the started file wrote, after its end or 10 seconds. */
static void result(const char *what, long r, HANDLE process)
{
    char t[600], got[300] = "nothing";
    DWORD n = 0;
    HANDLE h;
    int i;
    if (process) WaitForSingleObject(process, 10000);
    for (i = 0; i < 40; i++) {
        h = CreateFile(out, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0);
        if (h != INVALID_HANDLE_VALUE) {
            ReadFile(h, got, sizeof got - 1, &n, 0);
            CloseHandle(h);
            if (n) break;
        }
        if (r > 0 && r < 33 && !process) break;
        Sleep(100);
    }
    if (n) got[n] = 0;
    while (n && (got[n - 1] == '\r' || got[n - 1] == '\n')) got[--n] = 0;
    wsprintf(t, "%s %ld, ran: %s", what, r, got);
    say(t);
    DeleteFile(out);
}

static void create(const char *app, const char *line)
{
    STARTUPINFO s;
    PROCESS_INFORMATION p;
    char copy[100], what[200];
    long r = 0;
    memset(&s, 0, sizeof s);
    s.cb = sizeof s;
    p.hProcess = 0;
    if (line) lstrcpy(copy, line);
    if (!CreateProcess(app, line ? copy : 0, 0, 0, FALSE, 0, 0, 0, &s, &p)) r = GetLastError();
    wsprintf(what, "CreateProcessA %s, %s%s%s: error", app, line ? "\"" : "", line ? line : "null", line ? "\"" : "");
    result(what, r, r ? 0 : p.hProcess);
}

static void shell(const char *file, const char *directory)
{
    SHELLEXECUTEINFO s;
    char what[200];
    memset(&s, 0, sizeof s);
    s.cbSize = sizeof s;
    s.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    s.lpFile = file;
    s.lpDirectory = directory;
    s.nShow = SW_SHOWNORMAL;
    ShellExecuteEx(&s);
    wsprintf(what, "ShellExecuteExA %s in %s: hInstApp", file, directory);
    result(what, (long)s.hInstApp, s.hProcess);
}

typedef int (*spawnl_t)(int, const char *, const char *, const char *, void *);

static void spawn(spawnl_t f, const char *name, const char *argv0)
{
    char what[200];
    int r = f(1, name, argv0, "a", 0); /* _P_NOWAIT */
    wsprintf(what, "_spawnl %s, argv[0] %s: %s", name, argv0, r == -1 ? "failed" : "started");
    result(what, r == -1 ? 2 : 0, 0);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR l, int show)
{
    char self[MAX_PATH], t[600], cwd[MAX_PATH];
    spawnl_t f;
    GetModuleFileName(0, self, sizeof self);
    if (lstrcmpi(self, "C:\\PRB.EXE")) {
        GetCurrentDirectory(sizeof cwd, cwd);
        wsprintf(t, "%s, line %s|, directory %s", self, GetCommandLine(), cwd);
        put(out, t);
        return 0;
    }
    lines = CreateFile("C:\\MORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CreateDirectory("C:\\CUR", 0);
    CopyFile(self, "C:\\CUR\\INCUR.EXE", FALSE);
    CopyFile(self, "C:\\WINDOWS\\INWIN.EXE", FALSE);
    put("C:\\CUR\\BAT.BAT", "@echo BAT.BAT 0=%0 1=%1 >C:\\OUT.TXT\r\n");
    put("C:\\CUR\\ONLY.BAT", "@echo ONLY.BAT 0=%0 1=%1 >C:\\OUT.TXT\r\n");
    put("C:\\CUR\\COMM.CMD", "@echo COMM.CMD 0=%0 1=%1 >C:\\OUT.TXT\r\n");
    SetCurrentDirectory("C:\\CUR");
    DeleteFile(out);
    create("BAT.BAT", "BAT.BAT a");
    create("BAT.BAT", "BAT a");
    create("BAT.BAT", "ONLY a");
    create("BAT.BAT", "NONE a");
    create("BAT.BAT", "NONE.BAT a");
    create("BAT.BAT", "");
    create("BAT.BAT", "  ");
    create("BAT.BAT", 0);
    shell("INCUR.EXE", "C:\\NONE");
    shell("INWIN.EXE", "C:\\NONE");
    shell("INCUR.EXE", "C:\\WINDOWS");
    f = (spawnl_t)GetProcAddress(LoadLibrary("MSVCRT.DLL"), "_spawnl");
    create("BAT.BAT", "ONLY.BAT a");
    spawn(f, "INCUR", "INCUR");
    spawn(f, "ONLY", "ONLY");
    spawn(f, "ONLY", "ONLY.BAT");
    spawn(f, "ONLY.BAT", "ONLY.BAT");
    spawn(f, "COMM", "COMM");
    spawn(f, "COMM", "COMM.CMD");
    spawn(f, "COMM.CMD", "COMM.CMD");
    say("done");
    return 0;
}
