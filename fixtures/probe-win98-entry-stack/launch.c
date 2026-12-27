#include <windows.h>

// Each child writes its own stack distance before exiting. Keep the
// parent log separate so that a partial run never looks complete.
static HANDLE log_file;

static void append(char *text) {
    DWORD count = lstrlenA(text), written;
    if (!WriteFile(log_file, text, count, &written, NULL) || written != count)
        ExitProcess(1);
    FlushFileBuffers(log_file);
}

static void launch(char *label, char *line, DWORD flags) {
    static STARTUPINFOA startup;
    PROCESS_INFORMATION process;
    char command[128], text[128];
    DWORD size, code, i;
    HANDLE child;
    startup.cb = sizeof(startup);
    append(label);
    append(": ");
    DeleteFileA("C:\\ENTRY.TXT");
    lstrcpyA(command, line);
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, flags, NULL,
                        "C:\\", &startup, &process))
        ExitProcess(2);
    if ((flags & CREATE_SUSPENDED) && ResumeThread(process.hThread) == (DWORD)-1)
        ExitProcess(3);
    if (WaitForSingleObject(process.hProcess, 30000) != WAIT_OBJECT_0 ||
        !GetExitCodeProcess(process.hProcess, &code) || code != 0)
        ExitProcess(4);
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    // COMMAND.COM may finish before a GUI child.
    for (i = 0; i < 200; ++i) {
        child = CreateFileA("C:\\ENTRY.TXT", GENERIC_READ, 0, NULL,
                            OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
        if (child != INVALID_HANDLE_VALUE) break;
        Sleep(50);
    }
    if (child == INVALID_HANDLE_VALUE ||
        !ReadFile(child, text, sizeof(text) - 1, &size, NULL) || !size)
        ExitProcess(5);
    CloseHandle(child);
    text[size] = 0;
    for (i = 0; i < size && text[i] != '\r'; ++i) {}
    if (lstrcmpA(text + i, "\r\ndone\r\n")) ExitProcess(6);
    text[i] = 0;
    append(text);
    append("\r\n");
}

void start(void) {
    log_file = CreateFileA("C:\\RUNS.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE) ExitProcess(1);
    launch("GUI", "C:\\GUI.EXE", 0);
    launch("GUI 64K reserve", "C:\\SMALL.EXE", 0);
    launch("GUI 16K commit", "C:\\COMMIT.EXE", 0);
    launch("GUI suspended then resumed", "C:\\GUI.EXE", CREATE_SUSPENDED);
    launch("console inherited", "C:\\CONS.EXE", 0);
    launch("console new", "C:\\CONS.EXE", CREATE_NEW_CONSOLE);
    launch("console detached", "C:\\CONS.EXE", DETACHED_PROCESS);
    launch("console suspended then resumed", "C:\\CONS.EXE", CREATE_SUSPENDED);
    launch("DOS prompt GUI", "C:\\COMMAND.COM /C C:\\GUI.EXE", 0);
    launch("DOS prompt console", "C:\\COMMAND.COM /C C:\\CONS.EXE", 0);
    append("complete\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
