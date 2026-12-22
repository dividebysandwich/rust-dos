/* What GetCommandLineA gives a program for the command line it was
 * started with, on Windows 98 SE. The program copies itself to
 * C:\PRB\CHILD.EXE and C:\PRB\A B\CHILD.EXE, starts the copies with
 * CreateProcessA and WinExec, and each copy logs its command line in
 * brackets, with tabs as \t. */
#include <windows.h>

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
    if (lstrcmpiA(self + lstrlenA(self) - 9, "CHILD.EXE") == 0) {
        quoted("  gives", GetCommandLineA());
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
    line("done");
    ExitProcess(0);
}
