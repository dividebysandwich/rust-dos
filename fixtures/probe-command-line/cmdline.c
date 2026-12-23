/* What GetCommandLineA gives a program for the command line it was
 * started with, on Windows 98 SE. The program copies itself to
 * C:\PRB\CHILD.EXE and C:\PRB\A B\CHILD.EXE, starts the copies with
 * CreateProcessA and WinExec, and each copy logs its command line in
 * brackets, with tabs as \t. The last cases have a program C:\PRB\A.EXE,
 * whose name is the start of C:\PRB\A B\CHILD.EXE, relative names with no
 * command line, and ShellExecuteExA of a file whose registered command
 * starts with a blank. A thread cancels the dialog that Windows shows
 * for that even with SEE_MASK_FLAG_NO_UI. */
#include <windows.h>
#include <shellapi.h>

static const char file[] = "C:\\PRB\\CMDLINE.TXT";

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

static void quoted(const char *what, const char *text)
{
    char buf[600];
    char *out = buf + lstrlenA(lstrcpyA(buf, what));
    *out++ = ' ';
    if (!text) {
        lstrcpyA(out, "NULL");
        line(buf);
        return;
    }
    *out++ = '[';
    for (; *text; ++text) {
        if (*text == '\t') {
            *out++ = '\\';
            *out++ = 't';
        } else {
            *out++ = *text;
        }
    }
    *out++ = ']';
    *out = 0;
    line(buf);
}

static void create(const char *app, const char *command)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char buf[300];
    DWORD i;
    for (i = 0; i < sizeof(si); ++i)
        ((volatile char *)&si)[i] = 0;
    si.cb = sizeof(si);
    if (app)
        quoted("CreateProcessA, program", app);
    quoted("CreateProcessA", command);
    if (command)
        lstrcpyA(buf, command);
    if (!CreateProcessA(app, command ? buf : NULL, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        wsprintfA(buf, "  fails, error %u", GetLastError());
        line(buf);
        return;
    }
    WaitForSingleObject(pi.hProcess, 10000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

static void exec(const char *command)
{
    HANDLE ended = CreateEventA(NULL, FALSE, FALSE, "CmdLineProbeEnded");
    char buf[64];
    UINT r;
    quoted("WinExec", command);
    r = WinExec(command, SW_SHOWNORMAL);
    if (r <= 31) {
        wsprintfA(buf, "  fails, %u", r);
        line(buf);
    } else {
        WaitForSingleObject(ended, 10000);
    }
    CloseHandle(ended);
}

/* Cancels and logs a dialog that says a program wasn't found. */
static DWORD WINAPI cancel(void *unused)
{
    int i;
    for (i = 0; i < 100; ++i) {
        HWND dialog = FindWindowA(NULL, "Program Not Found");
        if (dialog) {
            line("  a dialog: Program Not Found");
            PostMessageA(dialog, WM_COMMAND, IDCANCEL, 0);
            return 0;
        }
        Sleep(100);
    }
    return 0;
}

/* Open C:\PRB\X.PRX with `command` registered for its type. */
static void open_with(const char *command)
{
    HANDLE ended = CreateEventA(NULL, FALSE, FALSE, "CmdLineProbeEnded");
    SHELLEXECUTEINFOA info;
    char buf[64];
    HANDLE thread;
    DWORD i;
    BOOL ok;
    RegSetValueA(HKEY_CLASSES_ROOT, ".prx", REG_SZ, "PrxProbe", 8);
    RegSetValueA(HKEY_CLASSES_ROOT, "PrxProbe\\shell\\open\\command", REG_SZ, command,
        lstrlenA(command));
    quoted("ShellExecuteExA, command", command);
    for (i = 0; i < sizeof(info); ++i)
        ((volatile char *)&info)[i] = 0;
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_FLAG_NO_UI;
    info.lpVerb = "open";
    info.lpFile = "C:\\PRB\\X.PRX";
    info.nShow = SW_SHOWNORMAL;
    thread = CreateThread(NULL, 0, cancel, NULL, 0, &i);
    SetLastError(1234);
    ok = ShellExecuteExA(&info);
    if (!ok) {
        wsprintfA(buf, "  fails, %d, error %u", (int)info.hInstApp, GetLastError());
        line(buf);
    } else if (WaitForSingleObject(ended, 10000)) {
        line("  nothing started in 10 s");
    }
    TerminateThread(thread, 0);
    CloseHandle(thread);
    CloseHandle(ended);
}

/* A batch file that logs its arguments. */
static void batch(void)
{
    static const char text[] = "@echo   B.BAT gets [%1] [%2]>>C:\\PRB\\CMDLINE.TXT\r\n";
    DWORD n;
    HANDLE h = CreateFileA("C:\\PRB\\B.BAT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(h, text, sizeof(text) - 1, &n, NULL);
    CloseHandle(h);
}

void start(void)
{
    static const char *const lines[] = {
        "CHILD -a b",
        " CHILD -a b",
        "   CHILD   -a  b  ",
        "\tCHILD -a b",
        " \t CHILD.EXE\t-a b",
        "child.exe -a b",
        " C:\\PRB\\CHILD.EXE -a b",
        "\"C:\\PRB\\CHILD.EXE\" -a b",
        " \"C:\\PRB\\CHILD.EXE\" -a b",
        "\t\"CHILD\"  -a b",
        "C:\\PRB\\A B\\CHILD.EXE -a b",
        "  C:\\PRB\\A B\\CHILD.EXE  -a b ",
        " \"C:\\PRB\\A B\\CHILD\" -a b",
        " CHILD",
        "CHILD ",
    };
    char self[MAX_PATH];
    HANDLE ended;
    int i;
    lstrcpyA(self, "");
    GetModuleFileNameA(NULL, self, sizeof(self));
    if (lstrcmpiA(self + lstrlenA(self) - 9, "CHILD.EXE") == 0
        || lstrcmpiA(self + lstrlenA(self) - 6, "\\A.EXE") == 0) {
        quoted(self[lstrlenA(self) - 5] == 'A' || self[lstrlenA(self) - 5] == 'a'
                ? "  gives A.EXE"
                : "  gives",
            GetCommandLineA());
        ended = OpenEventA(EVENT_MODIFY_STATE, FALSE, "CmdLineProbeEnded");
        if (ended)
            SetEvent(ended);
        ExitProcess(0);
    }
    CreateDirectoryA("C:\\PRB\\A B", NULL);
    CopyFileA(self, "C:\\PRB\\CHILD.EXE", FALSE);
    CopyFileA(self, "C:\\PRB\\A B\\CHILD.EXE", FALSE);
    SetCurrentDirectoryA("C:\\PRB");
    for (i = 0; i < sizeof(lines) / sizeof(lines[0]); ++i)
        create(NULL, lines[i]);
    for (i = 0; i < sizeof(lines) / sizeof(lines[0]); ++i)
        exec(lines[i]);
    create("C:\\PRB\\CHILD.EXE", " x -a b ");
    create("C:\\PRB\\CHILD.EXE", "\t-a b");
    create("C:\\PRB\\CHILD.EXE", "");
    create("C:\\PRB\\CHILD.EXE", " ");
    create("C:\\PRB\\CHILD.EXE", NULL);
    create("C:\\PRB\\A B\\CHILD.EXE", " x -a b");
    create("C:\\PRB\\A B\\CHILD.EXE", NULL);
    create("CHILD.EXE", NULL);
    create("A B\\CHILD.EXE", NULL);
    CopyFileA(self, "C:\\PRB\\A.EXE", FALSE);
    create(NULL, "C:\\PRB\\A B\\CHILD.EXE -a b");
    create(NULL, " C:\\PRB\\A B\\CHILD.EXE -a b");
    exec("C:\\PRB\\A B\\CHILD.EXE -a b");
    exec(" C:\\PRB\\A B\\CHILD.EXE -a b");
    CopyFileA(self, "C:\\PRB\\X.PRX", FALSE);
    open_with("\"C:\\PRB\\CHILD.EXE\" \"%1\"");
    open_with(" \"C:\\PRB\\CHILD.EXE\" \"%1\"");
    open_with(" C:\\PRB\\CHILD.EXE %1");
    open_with(" C:\\PRB\\A B\\CHILD.EXE %1");
    create(NULL, "");
    create(NULL, "  ");
    exec("  ");
    exec("");
    create(NULL, "CHILD\"x\" -a b");
    create(NULL, " CHILD\"x\" -a b");
    batch();
    create(NULL, "C:\\PRB\\B.BAT a b");
    create(NULL, " C:\\PRB\\B.BAT a b");
    exec(" C:\\PRB\\B.BAT a b");
    line("done");
    ExitProcess(0);
}
