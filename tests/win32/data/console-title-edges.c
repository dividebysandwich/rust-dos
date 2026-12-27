#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const DWORD streams[] = {
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE
};

static void append(const char *line)
{
    DWORD written;
    HANDLE log = CreateFileA("C:\\TITLE\\EDGE.TXT", GENERIC_WRITE,
                            FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                            OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        SetFilePointer(log, 0, NULL, FILE_END);
        WriteFile(log, line, (DWORD)strlen(line), &written, NULL);
        CloseHandle(log);
    }
}

static void result(const char *label, DWORD value)
{
    DWORD error = GetLastError();
    char line[120];
    sprintf(line, "%s: %lu %lu\r\n", label, value, error);
    append(line);
}

static void check_title(const char *label)
{
    unsigned char title[384];
    char line[160];
    char *out;
    DWORD length, error;
    unsigned i;

    memset(title, '.', sizeof(title));
    SetLastError(4660);
    length = GetConsoleTitleA((char *)title, sizeof(title));
    error = GetLastError();
    out = line + sprintf(line, "%s title: %lu %lu", label, length, error);
    for (i = 0; i <= length && i < 22; i++)
        out += sprintf(out, " %02x", title[i]);
    if (length >= 22 && length < sizeof(title))
        out += sprintf(out, " ... %02x %02x", title[length - 1], title[length]);
    strcpy(out, "\r\n");
    append(line);
}

static void check_handles(const char *label, const HANDLE *parent)
{
    char line[176], *out = line + sprintf(line, "%s std:", label);
    unsigned i;

    for (i = 0; i < sizeof(streams) / sizeof(*streams); i++) {
        DWORD mode;
        HANDLE actual = GetStdHandle(streams[i]);
        BOOL console = GetConsoleMode(actual, &mode);
        DWORD kind = GetFileType(actual);
        BOOL old_console = parent && GetConsoleMode(parent[i], &mode);
        DWORD old_kind = parent ? GetFileType(parent[i]) : 0;
        out += sprintf(out, " [%d %lu %d %d %lu %d]",
                       actual != INVALID_HANDLE_VALUE && actual != NULL,
                       kind, console != 0, parent && actual == parent[i],
                       old_kind, old_console != 0);
    }
    strcpy(out, "\r\n");
    append(line);
}

static void check_module(const char *label)
{
    char path[260], line[360];
    if (strstr(label, "mixed") == NULL)
        return;
    if (GetModuleFileNameA(NULL, path, sizeof(path)) == 0)
        return;
    sprintf(line, "%s module: %s\r\n", label, path);
    append(line);
}

#ifndef CONSOLE
static void child(const char *label, const char *path, DWORD flags,
                  BOOL inherit, char *given, const HANDLE *std_handles,
                  BOOL detach_parent)
{
    STARTUPINFOA startup;
    PROCESS_INFORMATION process;
    char command[360];
    HANDLE parent[3];
    unsigned i;
    DWORD exit_code;

    memset(&startup, 0, sizeof(startup));
    startup.cb = sizeof(startup);
    startup.lpTitle = given;
    for (i = 0; i < 3; i++)
        parent[i] = GetStdHandle(streams[i]);
    if (std_handles) {
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdInput = std_handles[0];
        startup.hStdOutput = std_handles[1];
        startup.hStdError = std_handles[2];
    }
    sprintf(command, "\"%s\" %s %lu %lu %lu", path, label,
            (DWORD)parent[0], (DWORD)parent[1], (DWORD)parent[2]);
    SetLastError(4660);
    if (!CreateProcessA(path, command, NULL, NULL, inherit, flags,
                        NULL, "C:\\TITLE", &startup, &process)) {
        result(label, 0);
        return;
    }
    if (detach_parent) {
        SetLastError(4660);
        result("parent detach with peer held", FreeConsole());
        check_title("parent after leaving peer");
        ResumeThread(process.hThread);
    }
    WaitForSingleObject(process.hProcess, INFINITE);
    GetExitCodeProcess(process.hProcess, &exit_code);
    if (exit_code)
        result(label, exit_code);
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
}

static void matrix(const char *prefix, const HANDLE *explicit_handles)
{
    static const char *const labels[] = {"default", "new", "detached"};
    static const DWORD flags[] = {0, CREATE_NEW_CONSOLE, DETACHED_PROCESS};
    unsigned i;
    BOOL inherit;
    char label[80];

    for (i = 0; i < 3; i++) {
        for (inherit = FALSE; inherit <= TRUE; inherit++) {
            sprintf(label, "%s-%s-%d", prefix, labels[i], inherit != 0);
            child(label, "C:\\TITLE\\CHILD.EXE", flags[i], inherit,
                  NULL, explicit_handles, FALSE);
        }
    }
}

static void check_console_handle(const char *label, HANDLE handle)
{
    DWORD mode;
    SetLastError(4660);
    result(label, GetConsoleMode(handle, &mode));
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static char mixed[] = "C:\\TITLE\\mIx.Ed.Name.ExE";
    static char mixed_gui[] = "C:\\TITLE\\gUi.Ed.Name.ExE";
    static char encoded[] = {(char)0xe9, (char)0x82, 'X', 0};
    static char long_title[302];
    char alias[260];
    SECURITY_ATTRIBUTES security;
    HANDLE parent[3], redirected[3], pipe_write, opened, duplicate;
    unsigned i;

    (void)instance;
    (void)previous;
    (void)show;
    if (*cmd) {
        char label[80];
        sscanf(cmd, "%79s", label);
        check_module(label);
        SetLastError(4660);
        result("gui alloc", AllocConsole());
        check_title(label);
        SetConsoleTitleA("Changed");
        SetLastError(4660);
        result("gui free", FreeConsole());
        SetLastError(4660);
        result("gui realloc", AllocConsole());
        check_title("gui after realloc");
        FreeConsole();
        return 0;
    }

    AllocConsole();
    check_handles("parent attached", NULL);
    result("GetACP", GetACP());
    result("GetOEMCP", GetOEMCP());
    result("GetConsoleCP", GetConsoleCP());
    result("GetConsoleOutputCP", GetConsoleOutputCP());
    SetConsoleTitleA(encoded);
    check_title("encoded set");
    SetLastError(4660);
    result("SetConsoleCP 850", SetConsoleCP(850));
    SetLastError(4660);
    result("SetConsoleOutputCP 850", SetConsoleOutputCP(850));
    check_title("after code page calls");

    CopyFileA("C:\\TITLE\\CHILD.EXE", "C:\\TITLE\\mIxEd.ExE", FALSE);
    child("mixed-simple", "C:\\TITLE\\mIxEd.ExE", CREATE_NEW_CONSOLE,
          FALSE, NULL, NULL, FALSE);
    CopyFileA("C:\\TITLE\\CHILD.EXE", mixed, FALSE);
    child("mixed-long", mixed, CREATE_NEW_CONSOLE, FALSE, NULL, NULL, FALSE);
    if (GetShortPathNameA(mixed, alias, sizeof(alias)))
        child("mixed-alias", alias, CREATE_NEW_CONSOLE, FALSE, NULL, NULL,
              FALSE);
    CopyFileA("C:\\TITLE\\EDGE.EXE", mixed_gui, FALSE);
    child("mixed-gui", mixed_gui, 0, FALSE, NULL, NULL, FALSE);
    if (GetShortPathNameA(mixed_gui, alias, sizeof(alias)))
        child("mixed-gui-alias", alias, 0, FALSE, NULL, NULL, FALSE);

    child("encoded-start", "C:\\TITLE\\CHILD.EXE", CREATE_NEW_CONSOLE,
          FALSE, encoded, NULL, FALSE);
    child("empty-start", "C:\\TITLE\\CHILD.EXE", CREATE_NEW_CONSOLE,
          FALSE, "", NULL, FALSE);
    memset(long_title, 'L', sizeof(long_title) - 1);
    long_title[258] = 'Z';
    child("long-start", "C:\\TITLE\\CHILD.EXE", CREATE_NEW_CONSOLE,
          FALSE, long_title, NULL, FALSE);
    child("long-inherited", "C:\\TITLE\\CHILD.EXE", 0,
          FALSE, long_title, NULL, FALSE);
    child("gui-long", "C:\\TITLE\\EDGE.EXE", 0, FALSE, long_title, NULL, FALSE);
    child("gui-startup", "C:\\TITLE\\EDGE.EXE", 0, FALSE, encoded, NULL, FALSE);
    child("gui-empty", "C:\\TITLE\\EDGE.EXE", 0, FALSE, "", NULL, FALSE);

    security.nLength = sizeof(security);
    security.lpSecurityDescriptor = NULL;
    security.bInheritHandle = TRUE;
    for (i = 0; i < 3; i++)
        parent[i] = GetStdHandle(streams[i]);
    matrix("console", NULL);
    matrix("explicit-console", parent);
    redirected[0] = INVALID_HANDLE_VALUE;
    pipe_write = INVALID_HANDLE_VALUE;
    result("CreatePipe", CreatePipe(&redirected[0], &pipe_write, &security, 0));
    redirected[1] = CreateFileA("C:\\TITLE\\REDIR.TXT", GENERIC_WRITE,
                                FILE_SHARE_READ, &security, CREATE_ALWAYS,
                                FILE_ATTRIBUTE_NORMAL, NULL);
    redirected[2] = CreateFileA("NUL", GENERIC_READ | GENERIC_WRITE,
                                FILE_SHARE_READ | FILE_SHARE_WRITE, &security,
                                OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    for (i = 0; i < 3; i++)
        SetStdHandle(streams[i], redirected[i]);
    check_handles("parent redirected", redirected);
    matrix("redirect", NULL);
    matrix("explicit-redirect", redirected);

    opened = CreateFileA("CONOUT$", GENERIC_READ | GENERIC_WRITE,
                         FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                         OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    check_console_handle("separate CONOUT before free", opened);
    duplicate = INVALID_HANDLE_VALUE;
    result("DuplicateHandle", DuplicateHandle(GetCurrentProcess(), parent[1],
           GetCurrentProcess(), &duplicate, 0, FALSE, DUPLICATE_SAME_ACCESS));
    check_console_handle("duplicate before free", duplicate);
    child("peer", "C:\\TITLE\\CHILD.EXE", CREATE_SUSPENDED, FALSE,
          NULL, NULL, TRUE);
    check_console_handle("old console before redirect after free", parent[1]);
    check_console_handle("separate CONOUT after free", opened);
    check_console_handle("duplicate after free", duplicate);
    check_handles("parent after free", redirected);
    if (pipe_write != INVALID_HANDLE_VALUE)
        CloseHandle(pipe_write);
    append("done\r\n");
    return 0;
}
#else
int main(int argc, char **argv)
{
    HANDLE parent[3];
    int i;

    if (argc != 5) {
        result("unexpected child argc", argc);
        return 2;
    }
    for (i = 0; i < 3; i++)
        parent[i] = (HANDLE)strtoul(argv[i + 2], NULL, 10);
    check_module(argv[1]);
    check_title(argv[1]);
    check_handles(argv[1], parent);
    if (!strcmp(argv[1], "mixed-simple")) {
        SetLastError(4660);
        result("console free", FreeConsole());
        SetLastError(4660);
        result("console realloc", AllocConsole());
        check_title("console after realloc");
    }
    return 0;
}
#endif
