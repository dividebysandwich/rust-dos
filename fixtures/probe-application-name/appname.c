/* Where Windows 98 SE looks for the program that CreateProcessA's
 * lpApplicationName names, against one that the command line names.
 *
 * WinExec, ShellExecuteExA, FindExecutableA and MSVCRT.DLL's _spawnv and
 * _spawnvp get the same names. The program makes the folders that the
 * README lists, each with copies of itself that log the path they were
 * started from. */
#include <windows.h>
#include <shellapi.h>

static const char file[] = "C:\\APPNAME.TXT";
static char self[MAX_PATH];

static void batch(const char *to);

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
        OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static void create(const char *app, const char *command, const char *directory)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char buf[400], cmd[300];
    DWORD i;
    SetLastError(0);
    for (i = 0; i < sizeof(si); ++i)
        ((volatile char *)&si)[i] = 0;
    si.cb = sizeof(si);
    if (command)
        lstrcpyA(cmd, command);
    wsprintfA(buf, "program %s, line %s, directory %s", app ? app : "NULL",
        command ? command : "NULL", directory ? directory : "NULL");
    line(buf);
    SetLastError(0);
    if (!CreateProcessA(app, command ? cmd : NULL, NULL, NULL, FALSE, 0, NULL, directory, &si,
            &pi)) {
        wsprintfA(buf, "  fails, error %u", GetLastError());
        line(buf);
        return;
    }
    WaitForSingleObject(pi.hProcess, 10000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

typedef int(__cdecl *spawnv_t)(int, const char *, char **);
typedef int *(__cdecl *errno_t_)(void);
static spawnv_t spawnv_, spawnvp_;
static errno_t_ errno_;

/* The same name through MSVCRT.DLL's _spawnv and _spawnvp, waiting. */
static void crt(const char *name)
{
    char buf[300];
    char *argv[3];
    int i, r;
    argv[0] = "argv0";
    argv[1] = "arg1";
    argv[2] = NULL;
    for (i = 0; i < 2; ++i) {
        wsprintfA(buf, "%s %s", i ? "_spawnvp" : "_spawnv", name);
        line(buf);
        *errno_() = 0;
        r = (i ? spawnvp_ : spawnv_)(0, name, argv);
        wsprintfA(buf, "  gives %d, errno %d", r, *errno_());
        line(buf);
    }
}

/* WinExec and ShellExecuteExA of the same name. */
static void others(const char *name)
{
    SHELLEXECUTEINFOA info;
    char buf[300];
    DWORD i;
    UINT r;
    wsprintfA(buf, "WinExec %s", name);
    line(buf);
    r = WinExec(name, SW_SHOWNORMAL);
    Sleep(1500);
    if (r < 32) {
        wsprintfA(buf, "  gives %u", r);
        line(buf);
    }
    for (i = 0; i < sizeof(info); ++i)
        ((volatile char *)&info)[i] = 0;
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS;
    info.lpFile = name;
    info.nShow = SW_SHOWNORMAL;
    wsprintfA(buf, "ShellExecuteExA %s", name);
    line(buf);
    SetLastError(0);
    if (!ShellExecuteExA(&info)) {
        wsprintfA(buf, "  fails, error %u", GetLastError());
        line(buf);
        return;
    }
    if (info.hProcess) {
        WaitForSingleObject(info.hProcess, 10000);
        CloseHandle(info.hProcess);
    } else {
        Sleep(1500);
    }
}

static void other_calls(void)
{
    line("-- WinExec and ShellExecuteExA");
    others("BOTH.EXE");
    others("BOTH");
    others("INRUN.EXE");
    others("INRUN");
    others("INCUR.EXE");
    others("INCUR");
    others("INPATH.EXE");
    others("INWIN.EXE");
    others("INSYS.EXE");
    others("SUB\\INSUB.EXE");
    others("RUNSUB\\INRUN.EXE");
}

/* ShellExecuteExA with lpDirectory, and FindExecutableA. */
static void in_directory(const char *name, const char *directory)
{
    SHELLEXECUTEINFOA info;
    char buf[300];
    DWORD i;
    for (i = 0; i < sizeof(info); ++i)
        ((volatile char *)&info)[i] = 0;
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS;
    info.lpFile = name;
    info.lpDirectory = directory;
    info.nShow = SW_SHOWNORMAL;
    wsprintfA(buf, "ShellExecuteExA %s, directory %s", name, directory);
    line(buf);
    SetLastError(0);
    if (!ShellExecuteExA(&info)) {
        wsprintfA(buf, "  fails, error %u", GetLastError());
        line(buf);
    } else if (info.hProcess) {
        WaitForSingleObject(info.hProcess, 10000);
        CloseHandle(info.hProcess);
    }
}

static void find(const char *name, const char *directory)
{
    char buf[700], found[MAX_PATH];
    UINT r;
    found[0] = 0;
    r = (UINT)FindExecutableA(name, directory, found);
    wsprintfA(buf, "FindExecutableA %s, directory %s: %s [%s]", name,
        directory ? directory : "NULL", r > 32 ? "found" : "fails", found);
    line(buf);
    if (r <= 32) {
        wsprintfA(buf, "  gives %u", r);
        line(buf);
    }
}

static void more_calls(void)
{
    line("-- ShellExecuteExA with lpDirectory");
    in_directory("BOTH.EXE", "C:\\APN\\OTHER");
    in_directory("DIR.EXE", "C:\\APN\\OTHER");
    in_directory("DIR", "C:\\APN\\OTHER");
    in_directory("INCUR.EXE", "C:\\APN\\OTHER");
    in_directory("INRUN.EXE", "C:\\APN\\OTHER");
    in_directory("INWIN.EXE", "C:\\APN\\OTHER");
    line("-- FindExecutableA");
    find("BOTH.EXE", NULL);
    find("BOTH", NULL);
    find("INRUN.EXE", NULL);
    find("INCUR.EXE", NULL);
    find("INPATH.EXE", NULL);
    find("INWIN.EXE", NULL);
    find("INSYS.EXE", NULL);
    find("BOTH.EXE", "C:\\APN\\OTHER");
    find("INCUR.EXE", "C:\\APN\\OTHER");
    find("INRUN.EXE", "C:\\APN\\OTHER");
    line("-- CreateProcessA: a batch file with a line, a folder that isn't there");
    create("BAT.BAT", "BAT.BAT a b", NULL);
    create("BAT.BAT", "argv0 a b", NULL);
    create("NOFOLDER\\X.EXE", NULL, NULL);
    create("Z:\\X.EXE", NULL, NULL);
    line("-- the order of the other folders");
    others("SYSWIN.EXE");
    others("WINPATH.EXE");
    others("CURSYS.EXE");
    crt("SYSWIN.EXE");
    crt("WINPATH.EXE");
}

static void crt_calls(void)
{
    HMODULE dll = LoadLibraryA("MSVCRT.DLL");
    spawnv_ = (spawnv_t)GetProcAddress(dll, "_spawnv");
    spawnvp_ = (spawnv_t)GetProcAddress(dll, "_spawnvp");
    errno_ = (errno_t_)GetProcAddress(dll, "_errno");
    line("-- MSVCRT.DLL");
    if (!spawnv_ || !spawnvp_ || !errno_) {
        line("functions missing");
        return;
    }
    crt("BOTH.EXE");
    crt("BOTH");
    crt("INRUN.EXE");
    crt("INRUN");
    crt("INCUR.EXE");
    crt("INCUR");
    crt("INPATH.EXE");
    crt("INPATH");
    crt("INWIN.EXE");
    crt("INSYS.EXE");
    crt("SUB\\INSUB.EXE");
    crt("SUB\\INSUB");
    crt(".\\INCUR");
    crt("C:\\APN\\CUR\\INCUR");
    crt("BAT");
    crt("BAT.BAT");
    crt("TWO");
    crt("PLAIN");
    crt("SUB");
    crt("NOTHERE");
}

static void copy(const char *to)
{
    if (!CopyFileA(self, to, FALSE)) {
        char buf[300];
        wsprintfA(buf, "copy to %s fails, error %u", to, GetLastError());
        line(buf);
    }
}

/* One name, given both ways. */
static void both(const char *name)
{
    create(name, NULL, NULL);
    create(name, "line of its own", NULL);
    create(NULL, name, NULL);
}

static void calls(void)
{
    static char path[2048];
    lstrcpyA(path, "C:\\APN\\INPATH;");
    GetEnvironmentVariableA("PATH", path + lstrlenA(path), 1500);
    SetEnvironmentVariableA("PATH", path);
    SetCurrentDirectoryA("C:\\APN\\CUR");
    line("-- in the program's directory and the current one");
    both("BOTH.EXE");
    both("BOTH");
    line("-- in the program's directory only");
    both("INRUN.EXE");
    both("INRUN");
    line("-- in the current directory only");
    both("INCUR.EXE");
    both("INCUR");
    both(".\\INCUR.EXE");
    both(".\\INCUR");
    line("-- on PATH, in the Windows directory, in the system directory");
    both("INPATH.EXE");
    both("INWIN.EXE");
    both("INSYS.EXE");
    line("-- relative paths: under the current directory, under the program's");
    both("SUB\\INSUB.EXE");
    both("SUB\\INSUB");
    both("..\\CUR\\INCUR.EXE");
    both("RUNSUB\\INRUN.EXE");
    line("-- full paths, a path without a drive, a drive without a path");
    both("C:\\APN\\CUR\\INCUR.EXE");
    both("C:\\APN\\CUR\\INCUR");
    both("\\APN\\CUR\\INCUR.EXE");
    both("C:INCUR.EXE");
    both("C:INRUN.EXE");
    line("-- a name without an extension that is there, one with another");
    both("PLAIN");
    both("PLAIN.");
    both("OTHER.XYZ");
    line("-- quotes, a blank in front, a blank at the end, a folder, nothing");
    both("\"INCUR.EXE\"");
    both(" INCUR.EXE");
    both("INCUR.EXE ");
    both("SUB");
    create("", NULL, NULL);
    create("", "INCUR.EXE", NULL);
    line("-- lpCurrentDirectory: C:\\APN\\OTHER has DIR.EXE and BOTH.EXE");
    create("DIR.EXE", NULL, "C:\\APN\\OTHER");
    create(NULL, "DIR.EXE", "C:\\APN\\OTHER");
    create("BOTH.EXE", NULL, "C:\\APN\\OTHER");
    create(NULL, "BOTH.EXE", "C:\\APN\\OTHER");
    line("-- a batch file");
    create("BAT.BAT", NULL, NULL);
    create("INRUN.BAT", NULL, NULL);
}

static void batch(const char *to)
{
    char text[200];
    DWORD n;
    HANDLE h = CreateFileA(to, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(text, "@echo   runs %s %%1 %%2>>%s\r\n", to, file);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    CloseHandle(h);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int show)
{
    char buf[400], dir[MAX_PATH], cur[MAX_PATH];
    const char *name;
    GetModuleFileNameA(NULL, self, sizeof(self));
    for (name = self; *name; ++name)
        ;
    while (name > self && name[-1] != '\\')
        --name;
    if (!lstrcmpiA(name, "CALLS.EXE")) {
        calls();
        crt_calls();
        other_calls();
        more_calls();
        line("done");
        ExitProcess(0);
    }
    if (lstrcmpiA(name, "PRB.EXE")) {
        GetCurrentDirectoryA(sizeof(cur), cur);
        wsprintfA(buf, "  runs %s, line [%s], in %s", self, GetCommandLineA(), cur);
        line(buf);
        ExitProcess(0);
    }
    CreateDirectoryA("C:\\APN", NULL);
    CreateDirectoryA("C:\\APN\\RUN", NULL);
    CreateDirectoryA("C:\\APN\\RUN\\RUNSUB", NULL);
    CreateDirectoryA("C:\\APN\\CUR", NULL);
    CreateDirectoryA("C:\\APN\\CUR\\SUB", NULL);
    CreateDirectoryA("C:\\APN\\OTHER", NULL);
    CreateDirectoryA("C:\\APN\\INPATH", NULL);
    copy("C:\\APN\\RUN\\CALLS.EXE");
    copy("C:\\APN\\RUN\\BOTH.EXE");
    copy("C:\\APN\\RUN\\INRUN.EXE");
    copy("C:\\APN\\RUN\\RUNSUB\\INRUN.EXE");
    copy("C:\\APN\\CUR\\BOTH.EXE");
    copy("C:\\APN\\CUR\\INCUR.EXE");
    copy("C:\\APN\\CUR\\PLAIN");
    copy("C:\\APN\\CUR\\TWO.COM");
    copy("C:\\APN\\CUR\\TWO.EXE");
    batch("C:\\APN\\CUR\\TWO.BAT");
    copy("C:\\APN\\CUR\\OTHER.XYZ");
    copy("C:\\APN\\CUR\\SUB\\INSUB.EXE");
    copy("C:\\APN\\OTHER\\BOTH.EXE");
    copy("C:\\APN\\OTHER\\DIR.EXE");
    copy("C:\\APN\\INPATH\\INPATH.EXE");
    GetWindowsDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\INWIN.EXE"));
    GetSystemDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\INSYS.EXE"));
    copy("C:\\APN\\CUR\\CURSYS.EXE");
    copy("C:\\APN\\INPATH\\WINPATH.EXE");
    GetWindowsDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\SYSWIN.EXE"));
    GetWindowsDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\WINPATH.EXE"));
    GetSystemDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\SYSWIN.EXE"));
    GetSystemDirectoryA(dir, sizeof(dir));
    copy(lstrcatA(dir, "\\CURSYS.EXE"));
    batch("C:\\APN\\CUR\\BAT.BAT");
    batch("C:\\APN\\RUN\\INRUN.BAT");
    WinExec("C:\\APN\\RUN\\CALLS.EXE", SW_SHOWNORMAL);
    return 0;
}
