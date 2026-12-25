/* What appname.c leaves out: a batch file or DOS program as
 * lpApplicationName with other command lines, _spawnl with a name whose
 * file is a .BAT or .CMD, the _exec functions and _spawnlp, also with a
 * PATH that lacks the Windows directory, and ShellExecuteExA with a
 * directory that isn't there and with documents. */
#include <windows.h>
#include <shellapi.h>
#include <string.h>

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
    /* A DOS program writes the length byte of its command tail first. */
    if (n && got[0] < 32) {
        char tail[300];
        lstrcpy(tail, got + 1);
        wsprintf(got, "DOS program, tail of %d: \"%s\"", got[0], tail);
    }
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
    wsprintf(what, "ShellExecuteExA %s in %s: hInstApp", file, directory ? directory : "none");
    result(what, (long)s.hInstApp, s.hProcess);
}

typedef int (__cdecl *spawnl_t)(int, const char *, const char *, const char *, void *);

typedef int *(__cdecl *errno_t)(void);
typedef int (__cdecl *execl_t)(const char *, const char *, const char *, void *);
typedef int (__cdecl *execv_t)(const char *, const char *const *);

static int error_of(HMODULE crt)
{
    return *((errno_t)GetProcAddress(crt, "_errno"))();
}

static void spawn(HMODULE crt, const char *name, const char *argv0)
{
    char what[200];
    int r = ((spawnl_t)GetProcAddress(crt, "_spawnl"))(1, name, argv0, "a", 0); /* _P_NOWAIT */
    wsprintf(what, "_spawnl %s, argv[0] %s: %s, errno", name, argv0, r == -1 ? "fails" : "starts");
    result(what, r == -1 ? error_of(crt) : 0, 0);
}

/* C:\OWN\CALLER.EXE, whose command line is "CALLER function name". */
static void caller(char *line)
{
    HMODULE crt = LoadLibrary("MSVCRT.DLL");
    char *function = strchr(line, ' ') + 1, *name = strchr(function, ' ') + 1, t[100];
    const char *args[3];
    FARPROC f;
    int r;
    name[-1] = 0;
    args[0] = name;
    args[1] = "a";
    args[2] = 0;
    f = GetProcAddress(crt, function);
    if (function[1] == 's') r = ((spawnl_t)f)(1, name, name, "a", 0);
    else if (strchr(function, 'v')) r = ((execv_t)f)(name, args);
    else r = ((execl_t)f)(name, name, "a", 0);
    if (r != -1) return;
    wsprintf(t, "fails, errno %d", error_of(crt));
    put(out, t);
}

static void call(const char *function, const char *name)
{
    char line[100], what[100];
    STARTUPINFO s;
    PROCESS_INFORMATION p;
    memset(&s, 0, sizeof s);
    s.cb = sizeof s;
    wsprintf(line, "CALLER %s %s", function, name);
    if (!CreateProcess("C:\\OWN\\CALLER.EXE", line, 0, 0, FALSE, 0, 0, 0, &s, &p)) return;
    wsprintf(what, "%s %s:", function, name);
    result(what, 0, p.hProcess);
}

static void document(const char *extension, const char *command)
{
    HKEY k;
    RegCreateKey(HKEY_CLASSES_ROOT, extension, &k);
    RegSetValue(k, 0, REG_SZ, "apnfile", 7);
    RegCloseKey(k);
    RegCreateKey(HKEY_CLASSES_ROOT, "apnfile\\shell\\open\\command", &k);
    RegSetValue(k, 0, REG_SZ, command, lstrlen(command));
    RegCloseKey(k);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR l, int show)
{
    char self[MAX_PATH], t[600], cwd[MAX_PATH];
    static const char *const functions[] = {"_spawnl", "_spawnlp", "_execl", "_execlp", "_execv", "_execvp"};
    /* Writes its command tail, with the length byte, to C:\OUT.TXT. */
    static const char dos[] = "\xB4\x3C\x33\xC9\xBA\x1D\x01\xCD\x21\x8B\xD8\x8A\x0E\x80\x00\x32\xED\x41\xBA\x80\x00\xB4\x40\xCD\x21\xB4\x4C\xCD\x21" "C:\\OUT.TXT";
    HMODULE crt;
    DWORD n;
    HANDLE h;
    GetModuleFileName(0, self, sizeof self);
    if (!lstrcmpi(self, "C:\\OWN\\CALLER.EXE")) {
        caller(GetCommandLine());
        return 0;
    }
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
    put("C:\\PRBBAT.BAT", "@echo PRBBAT.BAT 0=%0 1=%1 >C:\\OUT.TXT\r\n");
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
    create("BAT.BAT", "ONLY.BAT a");
    create("BAT.BAT", " ONLY.BAT a");
    create("BAT.BAT", "\"C:\\CUR\\ONLY.BAT\" a");
    create("BAT.BAT", "INCUR a");
    create("BAT.BAT", "INCUR.EXE a");
    create("BAT.BAT", "PRBBAT.BAT a");
    crt = LoadLibrary("MSVCRT.DLL");
    CopyFile(self, "C:\\CUR\\BOTH.EXE", FALSE);
    put("C:\\CUR\\BOTH.BAT", "@echo BOTH.BAT 0=%0 1=%1 >C:\\OUT.TXT\r\n");
    spawn(crt, "INCUR", "INCUR");
    spawn(crt, "C:INCUR.EXE", "INCUR");
    spawn(crt, "BOTH", "BOTH.BAT");
    spawn(crt, "ONLY", "ONLY");
    spawn(crt, "ONLY", "ONLY.BAT");
    spawn(crt, "ONLY.BAT", "ONLY.BAT");
    spawn(crt, "COMM", "COMM.CMD");
    spawn(crt, "COMM.CMD", "COMM.CMD");

    h = CreateFile("C:\\CUR\\DOSC.COM", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(h, dos, sizeof dos, &n, 0);
    CloseHandle(h);
    create("DOSC.COM", "DOSC.COM a");
    create("DOSC.COM", "DOSC a");
    create("DOSC.COM", "argv0 a");
    create("DOSC.COM", 0);
    spawn(crt, "DOSC.COM", "argv0");
    shell("DOSC.COM", "C:\\CUR");

    CreateDirectory("C:\\OWN", 0);
    CreateDirectory("C:\\INPATH", 0);
    CopyFile(self, "C:\\OWN\\CALLER.EXE", FALSE);
    CopyFile(self, "C:\\OWN\\INOWN.EXE", FALSE);
    CopyFile(self, "C:\\INPATH\\ONPATH.EXE", FALSE);
    SetEnvironmentVariable("PATH", "C:\\INPATH");
    for (n = 0; n < 6; n++) {
        call(functions[n], "INOWN.EXE");
        call(functions[n], "INCUR.EXE");
        call(functions[n], "INWIN.EXE");
        call(functions[n], "ONPATH.EXE");
    }

    CreateDirectory("C:\\CUR\\SUB", 0);
    SetCurrentDirectory("C:\\CUR\\SUB");
    shell("INWIN.EXE", "C:\\NONE");
    shell("INWIN.EXE", "C:\\CUR\\NONE\\X");
    shell("INWIN.EXE", "Q:\\NONE");
    SetCurrentDirectory("C:\\CUR");
    document(".APN", "C:\\CUR\\INCUR.EXE %1");
    put("C:\\OWN.APN", "x");
    put("C:\\CUR\\HERE.APN", "x");
    put("C:\\WINDOWS\\WIN.APN", "x");
    put("C:\\INPATH\\PATH.APN", "x");
    shell("OWN.APN", 0);
    shell("HERE.APN", 0);
    shell("WIN.APN", 0);
    shell("PATH.APN", 0);
    shell("HERE.APN", "C:\\WINDOWS");
    shell("NONE.APN", 0);
    say("done");
    return 0;
}
