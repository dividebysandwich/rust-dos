#include <windows.h>
#include <stdio.h>
#include <string.h>

static void append(const char *line)
{
    DWORD written;
    HANDLE log = CreateFileA("C:\\TITLE\\SHARE2.TXT", GENERIC_WRITE,
                            FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                            OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        SetFilePointer(log, 0, NULL, FILE_END);
        WriteFile(log, line, (DWORD)strlen(line), &written, NULL);
        CloseHandle(log);
    }
}

static void check(const char *label)
{
    char title[127], line[220];
    DWORD length, error;

    memset(title, 0, sizeof(title));
    SetLastError(4660);
    length = GetConsoleTitleA(title, sizeof(title) - 1);
    error = GetLastError();
    sprintf(line, "%s title: %lu %lu [%s]\r\n", label, length, error, title);
    append(line);
}

static void result(const char *label, DWORD value)
{
    DWORD error = GetLastError();
    char line[120];
    sprintf(line, "%s: %lu %lu\r\n", label, value, error);
    append(line);
}

#ifndef CONSOLE
static void child(const char *label, const char *image, DWORD flags,
                  char *given, HANDLE redirected)
{
    STARTUPINFOA startup;
    PROCESS_INFORMATION process;
    char command[120], line[120];
    DWORD exit_code;

    sprintf(command, "C:\\TITLE\\%s %s", image, label);
    memset(&startup, 0, sizeof(startup));
    startup.cb = sizeof(startup);
    startup.lpTitle = given;
    if (redirected != INVALID_HANDLE_VALUE) {
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdInput = redirected;
        startup.hStdOutput = redirected;
        startup.hStdError = redirected;
    }
    SetLastError(4660);
    if (!CreateProcessA(NULL, command, NULL, NULL, TRUE, flags,
                        NULL, "C:\\TITLE", &startup, &process)) {
        result(label, 0);
        return;
    }
    if (flags & CREATE_SUSPENDED) {
        check("parent while child suspended");
        ResumeThread(process.hThread);
    }
    WaitForSingleObject(process.hProcess, INFINITE);
    GetExitCodeProcess(process.hProcess, &exit_code);
    sprintf(line, "%s child exit: %lu\r\n", label, exit_code);
    append(line);
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HANDLE null_handle;
    SECURITY_ATTRIBUTES security;
    int i;

    (void)instance;
    (void)previous;
    (void)show;
    if (*cmd) {
        HANDLE old_stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        DWORD mode;

        check(cmd);
        SetLastError(4660);
        result("GUI detached free", FreeConsole());
        result("GUI stdout after free equals previous",
               GetStdHandle(STD_OUTPUT_HANDLE) == old_stdout);
        SetLastError(4660);
        result("GUI alloc", AllocConsole());
        result("GUI stdout after alloc equals previous",
               GetStdHandle(STD_OUTPUT_HANDLE) == old_stdout);
        result("GUI stdout after alloc is console",
               GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mode));
        check("GUI after alloc");
        return 0;
    }
    check("parent initial");
    SetLastError(4660);
    result("parent alloc", AllocConsole());
    SetLastError(4660);
    result("parent set", SetConsoleTitleA("ParentTitle"));
    check("parent after set");
    child("default", "CHILD.EXE", 0, NULL, INVALID_HANDLE_VALUE);
    check("parent after default");
    child("suspended", "CHILD.EXE", CREATE_SUSPENDED,
          "InheritedStartup", INVALID_HANDLE_VALUE);
    check("parent after suspended");
    child("new", "CHILD.EXE", CREATE_NEW_CONSOLE, NULL, INVALID_HANDLE_VALUE);
    check("parent after new");
    child("detach", "CHILD.EXE", DETACHED_PROCESS, NULL, INVALID_HANDLE_VALUE);
    check("parent after detach");
    child("both", "CHILD.EXE", DETACHED_PROCESS | CREATE_NEW_CONSOLE,
          NULL, INVALID_HANDLE_VALUE);
    security.nLength = sizeof(security);
    security.lpSecurityDescriptor = NULL;
    security.bInheritHandle = TRUE;
    null_handle = CreateFileA("NUL", GENERIC_READ | GENERIC_WRITE,
                             FILE_SHARE_READ | FILE_SHARE_WRITE, &security,
                             OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    for (i = 0; i < 3; i++)
        SetStdHandle((DWORD)(STD_INPUT_HANDLE - i), null_handle);
    check("parent stdout replaced");
    SetLastError(4660);
    result("redirected attached alloc", AllocConsole());
    result("parent free", FreeConsole());
    result("parent stdout after free equals redirect",
           GetStdHandle(STD_OUTPUT_HANDLE) == null_handle);
    child("no-parent-console", "CHILD.EXE", 0, NULL, INVALID_HANDLE_VALUE);
    child("startup-title", "CHILD.EXE", CREATE_NEW_CONSOLE,
          "StartupTitle", INVALID_HANDLE_VALUE);
    child("redirected-gui", "SHARE2.EXE", 0, NULL, null_handle);
    child("new-console-gui", "SHARE2.EXE", CREATE_NEW_CONSOLE,
          "GuiStartup", INVALID_HANDLE_VALUE);
    CloseHandle(null_handle);
    append("done\r\n");
    return 0;
}
#else
int main(int argc, char **argv)
{
    const char *label = argc > 1 ? argv[1] : "child";
    char title[80];

    check(label);
    sprintf(title, "title-%s", label);
    SetLastError(4660);
    result("child set", SetConsoleTitleA(title));
    return 0;
}
#endif
