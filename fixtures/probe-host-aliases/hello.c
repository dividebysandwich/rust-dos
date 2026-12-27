#include <windows.h>
void start(void)
{
    char *c = GetCommandLineA();
    DWORD n;
    HANDLE o = GetStdHandle(STD_OUTPUT_HANDLE);
    WriteFile(o, "command line: [", 15, &n, 0);
    WriteFile(o, c, lstrlenA(c), &n, 0);
    WriteFile(o, "]\r\n", 3, &n, 0);
    ExitProcess(0);
}
