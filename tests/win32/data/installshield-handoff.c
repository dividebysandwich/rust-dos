#include <windows.h>

static void record(HANDLE file, const char *line)
{
    DWORD written;
    WriteFile(file, line, lstrlenA(line), &written, NULL);
    WriteFile(file, "\r\n", 2, &written, NULL);
    FlushFileBuffers(file);
}

void start(void)
{
    static STARTUPINFOA startup = { sizeof(startup) };
    PROCESS_INFORMATION process;
    char source[] = "D:\\Lucas Learning Folder\\The Gungan Frontier";
    char setup[MAX_PATH];
    char command[MAX_PATH];
    char temporary[MAX_PATH];
    char ini[MAX_PATH];
    HANDLE result = CreateFileA("C:\\HANDOFF.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                                NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    unsigned tick;
    BOOL found = FALSE;
    if (result == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    GetTempPathA(MAX_PATH, temporary);
    lstrcpyA(ini, temporary);
    lstrcatA(ini, "_INS0432.INI");
    lstrcpyA(setup, source);
    lstrcatA(setup, "\\SETUP.EXE");
    lstrcpyA(command, "\"");
    lstrcatA(command, setup);
    lstrcatA(command, "\"");
    if (!CreateProcessA(setup, command, NULL, NULL, FALSE, 0, NULL, source,
                        &startup, &process)) {
        record(result, "CreateProcessA failed");
        ExitProcess(2);
    }
    record(result, "CreateProcessA accepted the long CD path");
    for (tick = 0; tick < 2000; ++tick) {
        HANDLE file;
        if (!found && (file = CreateFileA(ini, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                          NULL, OPEN_EXISTING, 0, NULL)) != INVALID_HANDLE_VALUE) {
            char buffer[1024];
            DWORD size;
            if (ReadFile(file, buffer, sizeof(buffer) - 1, &size, NULL) && size) {
                buffer[size] = '\0';
                record(result, buffer);
                found = TRUE;
            }
            CloseHandle(file);
        }
        if (FindWindowA(NULL, "The Gungan Frontier Setup")) {
            record(result, "The Gungan Frontier Setup window opened");
            break;
        }
        Sleep(10);
    }
    if (!found)
        record(result, "No engine INI was captured");
    if (tick == 2000)
        record(result, "Setup window did not open during the probe");
    CloseHandle(result);
    ExitProcess(0);
}
