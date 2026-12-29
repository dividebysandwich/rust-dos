/* Report the original Win16 game's window, module, and ToolHelp tasks. */
#include <windows.h>
#include <toolhelp.h>

static void put(HFILE log, LPSTR text)
{
    _lwrite(log, text, lstrlen(text));
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE previous, LPSTR command, int show)
{
    HFILE log = _lopen("C:\\QWATCH.TXT", OF_WRITE);
    HWND window = FindWindow(NULL, "BrickBuster");
    HMODULE module = GetModuleHandle("BUSTER");
    TASKENTRY task;
    char line[160];
    int matches = 0;
    BOOL found;

    if (log == HFILE_ERROR)
        log = _lcreat("C:\\QWATCH.TXT", 0);
    if (log == HFILE_ERROR)
        return 2;
    _llseek(log, 0, 2);
    wsprintf(line, "%s window=%u module=%u usage=%u\r\n",
             command,
             (UINT)window, (UINT)module, module ? GetModuleUsage(module) : 0);
    put(log, line);
    task.dwSize = sizeof(task);
    for (found = TaskFirst(&task); found; found = TaskNext(&task)) {
        if (lstrcmpi(task.szModule, "BUSTER") == 0) {
            wsprintf(line, "  task=%u module=%u name=%s\r\n", (UINT)task.hTask,
                     (UINT)task.hModule, (LPSTR)task.szModule);
            put(log, line);
            ++matches;
        }
    }
    wsprintf(line, "  matched tasks=%d\r\n", matches);
    put(log, line);
    _lclose(log);
    return 0;
}
