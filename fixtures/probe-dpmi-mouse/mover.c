/* MOVER.EXE: starts C:\PRB\DPMOUSE.EXE with its own arguments, and moves
 * the mouse and clicks over the DOS box's window until the program has
 * ended. DPMOUSE.EXE's event handler needs real mouse events. */
#include <windows.h>

static char line[300];
static HWND box;

static BOOL CALLBACK find(HWND w, LPARAM unused)
{
    char name[16];
    if (GetClassNameA(w, name, sizeof name) && !lstrcmpiA(name, "tty") && IsWindowVisible(w)) {
        box = w;
        return FALSE;
    }
    return TRUE;
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE prev, LPSTR args, int show)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    RECT r;
    int i;

    ZeroMemory(&si, sizeof si);
    si.cb = sizeof si;
    wsprintfA(line, "C:\\PRB\\DPMOUSE.EXE %s", args);
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
        return 1;
    for (i = 0; i < 600 && WaitForSingleObject(pi.hProcess, 200) == WAIT_TIMEOUT; ++i) {
        box = NULL;
        EnumWindows(find, 0);
        if (!box)
            continue;
        SetForegroundWindow(box);
        GetWindowRect(box, &r);
        SetCursorPos((r.left + r.right) / 2 + (i % 8) * 4, (r.top + r.bottom) / 2);
        mouse_event(MOUSEEVENTF_MOVE, i & 1 ? 3 : -3, 2, 0, 0);
        Sleep(50);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        Sleep(50);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
    return 0;
}
