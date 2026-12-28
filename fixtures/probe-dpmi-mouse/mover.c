/* MOVER.EXE: starts C:\PRB\DPMOUSE.EXE as a 16-bit client, then as a
 * 32-bit one, and moves the mouse and clicks over the DOS box's window
 * until each has ended. The event handlers need real mouse events. */
#include <windows.h>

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

/* Run the program and move the mouse until it has ended. */
static void run(char *line)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    RECT r;
    int i;

    ZeroMemory(&si, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
        return;
    for (i = 0; i < 400 && WaitForSingleObject(pi.hProcess, 200) == WAIT_TIMEOUT; ++i) {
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
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE prev, LPSTR args, int show)
{
    char first[] = "C:\\PRB\\DPMOUSE.EXE";
    char second[] = "C:\\PRB\\DPMOUSE.EXE 32";

    run(first);
    run(second);
    return 0;
}
