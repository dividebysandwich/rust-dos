/* Observe Brickbuster's task after the normal system-menu Close. */
#include <direct.h>
#include <windows.h>
#include <toolhelp.h>

#define GAME_DIR "C:\\BRICK"
#define LOG_PATH "C:\\BXQUIT.TXT"

static void put(LPSTR text)
{
    HFILE log = _lopen(LOG_PATH, OF_WRITE);
    if (log == HFILE_ERROR)
        log = _lcreat(LOG_PATH, 0);
    if (log == HFILE_ERROR)
        return;
    _llseek(log, 0, 2);
    _lwrite(log, text, lstrlen(text));
    _lclose(log);
}

static void record(LPSTR step, HWND window, HTASK task, HMODULE module)
{
    TASKENTRY entry;
    BOOL found;
    char line[150];

    entry.dwSize = sizeof(entry);
    found = TaskFindHandle(&entry, task);
    wsprintf(line, "%s window=%u task=%u same_module=%u module_usage=%u\r\n",
             step, (UINT)IsWindow(window), (UINT)found,
             (UINT)(found && entry.hModule == module),
             module ? GetModuleUsage(module) : 0);
    put(line);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE previous, LPSTR cmd, int show)
{
    HWND window = NULL;
    HTASK task;
    HMODULE module;
    DWORD start;
    UINT launched;

    put("started\r\n");
    if (_chdir(GAME_DIR) != 0) {
        put("failed to set game directory\r\n");
        return 2;
    }
    launched = WinExec("BUSTER.EXE", SW_SHOWNORMAL);
    if (launched < 32) {
        put("WinExec failed\r\n");
        return 3;
    }
    put("launched\r\n");
    start = GetTickCount();
    do {
        Yield();
        window = FindWindow(NULL, "BrickBuster");
    } while (!window && GetTickCount() - start < 12000);
    if (!window) {
        put("game window missing\r\n");
        return 4;
    }
    task = GetWindowTask(window);
    module = GetModuleHandle("BUSTER");
    record("before", window, task, module);
    if (!PostMessage(window, WM_SYSCOMMAND, SC_CLOSE, 0)) {
        put("could not post system-menu Close\r\n");
        return 5;
    }
    start = GetTickCount();
    do {
        Yield();
    } while (IsWindow(window) && GetTickCount() - start < 10000);
    if (IsWindow(window)) {
        put("window remained open\r\n");
        return 6;
    }
    record("after", window, task, module);
    start = GetTickCount();
    while (GetTickCount() - start < 2500)
        Yield();
    record("later", window, task, module);
    put("done\r\n");
    return 0;
}
