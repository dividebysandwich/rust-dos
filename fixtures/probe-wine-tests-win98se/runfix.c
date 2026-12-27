/* runfix: run C:\WT\TEST.EXE in C:\WT with its output in C:\WT\OUT.TXT,
 * then add "done". WIN.INI's run= line takes no arguments (each word is a
 * program), so everything is fixed here. For running Wine's conformance
 * test programs on Windows 98 SE (C2). The program's console is hidden. */
#include <windows.h>

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void put(HANDLE f, const char *s)
{
    DWORD n;
    SetFilePointer(f, 0, NULL, FILE_END);
    WriteFile(f, s, lstrlenA(s), &n, NULL);
}

void start(void)
{
    SECURITY_ATTRIBUTES sa = {sizeof(sa), NULL, TRUE};
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char line[128];
    char cmd[] = "C:\\WT\\TEST.EXE";
    HANDLE f;
    DWORD code = 0;

    f = CreateFileA("C:\\WT\\OUT.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, &sa,
                    CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (f == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
    si.wShowWindow = SW_HIDE;
    si.hStdOutput = f;
    si.hStdError = f;
    if (!CreateProcessA(NULL, cmd, NULL, NULL, TRUE, CREATE_NEW_CONSOLE, NULL, "C:\\WT", &si,
                        &pi)) {
        wsprintfA(line, "\r\nrunfix: CreateProcess failed %lu\r\ndone\r\n", GetLastError());
        put(f, line);
        CloseHandle(f);
        ExitProcess(1);
    }
    if (WaitForSingleObject(pi.hProcess, 15 * 60 * 1000) != WAIT_OBJECT_0) {
        TerminateProcess(pi.hProcess, 255);
        put(f, "\r\nrunfix: timed out\r\n");
    }
    GetExitCodeProcess(pi.hProcess, &code);
    wsprintfA(line, "\r\nrunfix: exit %lu\r\ndone\r\n", code);
    put(f, line);
    CloseHandle(f);
    ExitProcess(0);
}
