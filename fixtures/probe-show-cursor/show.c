#include <windows.h>

static HANDLE log_file;

static void line(const char *label, int value)
{
    char text[96];
    DWORD written;
    int length = wsprintfA(text, "%s %d\r\n", label, value);
    WriteFile(log_file, text, length, &written, NULL);
}

static void visibility(const char *label)
{
    CURSORINFO info;
    info.cbSize = sizeof(info);
    line(label, GetCursorInfo(&info) ? (int)info.flags : -1);
}

static DWORD WINAPI worker(LPVOID arg)
{
    (void)arg;
    line("worker hide", ShowCursor(FALSE));
    line("worker hide again", ShowCursor(FALSE));
    visibility("visibility from worker");
    return 0;
}

void WINAPI entry(void)
{
    static STARTUPINFOA startup = { sizeof(startup) };
    static PROCESS_INFORMATION child;
    char command[] = "C:\\PRB\\SHOW.EXE child";
    HANDLE thread;
    HWND parent;
    DWORD tid;
    const char *args = GetCommandLineA();

    while (*args && *args != ' ' && *args != '\t')
        ++args;
    while (*args == ' ' || *args == '\t')
        ++args;
    if (lstrcmpiA(args, "child") == 0) {
        int first = ShowCursor(FALSE);
        int second = ShowCursor(FALSE);
        ExitProcess(MAKELONG(first, second));
    }

    log_file = CreateFileA("C:\\PRB\\SHOW.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    line("version", (int)GetVersion());

    parent = CreateWindowExA(0, "STATIC", "ShowCursor probe",
                             WS_POPUP | WS_VISIBLE, 0, 0, 320, 240,
                             NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetForegroundWindow(parent);
    SetCursorPos(100, 100);
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    line("parent foreground", GetForegroundWindow() == parent);
    visibility("parent start visibility");
    line("parent show", ShowCursor(TRUE));

    thread = CreateThread(NULL, 0, worker, NULL, 0, &tid);
    if (!thread || WaitForSingleObject(thread, 10000) != WAIT_OBJECT_0)
        ExitProcess(2);
    CloseHandle(thread);
    line("parent hide after worker exit", ShowCursor(FALSE));

    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL,
                        &startup, &child)
        || WaitForSingleObject(child.hProcess, 10000) != WAIT_OBJECT_0)
        ExitProcess(3);
    {
        DWORD result;
        if (!GetExitCodeProcess(child.hProcess, &result))
            ExitProcess(4);
        line("child hide", (short)LOWORD(result));
        line("child hide again", (short)HIWORD(result));
    }
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    visibility("parent visibility after child exit");
    line("parent hide after child exit", ShowCursor(FALSE));
    visibility("parent visibility below zero");
    line("parent show back to zero", ShowCursor(TRUE));
    visibility("parent visibility at zero");
    {
        DWORD written;
        WriteFile(log_file, "done\r\n", 6, &written, NULL);
    }
    CloseHandle(log_file);
    ExitProcess(0);
}
