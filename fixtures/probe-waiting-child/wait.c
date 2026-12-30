#include <windows.h>
#include <stdio.h>
#include <string.h>

static HANDLE start(const char *arg)
{
    char line[128];
    STARTUPINFO si = { sizeof(si) };
    PROCESS_INFORMATION pi;
    if (*arg == '\\')
        wsprintf(line, "C:%s", arg);
    else
        wsprintf(line, "C:\\WAIT.EXE %s", arg);
    if (!CreateProcess(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL,
                       &si, &pi))
        ExitProcess(1);
    CloseHandle(pi.hThread);
    return pi.hProcess;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR arg, int show)
{
    HANDLE ready = CreateEvent(NULL, TRUE, FALSE, "ChildReady");
    HANDLE stop = CreateEvent(NULL, TRUE, FALSE, "StopChild");
    HANDLE parent;
    HWND tray, button;
    FILE *f;
    DWORD status;

    if (!strcmp(arg, "child") || !strcmp(arg, "hidden")) {
        if (!strcmp(arg, "hidden"))
            CreateWindow("STATIC", "Hidden", WS_POPUP, 0, 0, 1, 1,
                         NULL, NULL, inst, NULL);
        SetEvent(ready);
        WaitForSingleObject(stop, 1800000);
        return 0;
    }
    if (!strcmp(arg, "launch") || !strcmp(arg, "control")) {
        CloseHandle(start(!strcmp(arg, "launch") ? "child" : "hidden"));
        return WaitForSingleObject(ready, 5000) == WAIT_OBJECT_0 ? 37 : 1;
    }

    /* Observe from a separate process. Only the child holds StopChild
       once the launcher exits and this handle closes. */
    parent = start("launch");
    if (WaitForSingleObject(parent, 10000) != WAIT_OBJECT_0)
        return 1;
    GetExitCodeProcess(parent, &status);
    CloseHandle(parent);
    CloseHandle(stop);
    Sleep(2000);
    stop = OpenEvent(EVENT_MODIFY_STATE, FALSE, "StopChild");
    tray = FindWindow("Shell_TrayWnd", NULL);
    button = FindWindowEx(tray, NULL, "Button", NULL);
    f = fopen("C:\\WAIT.TXT", "w");
    if (!f)
        return 1;
    fprintf(f, "launcher status %lu\n", status);
    fprintf(f, "child event still open %d\n", stop != NULL);
    fprintf(f, "taskbar visible %d\n", !!IsWindowVisible(tray));
    fprintf(f, "Start visible and enabled %d\n",
            tray && IsWindowVisible(button) && IsWindowEnabled(button));
    SetEvent(stop);
    if (GetFileAttributes("C:\\WINDOWS\\SYSTEM\\QTTASK.EXE") != 0xffffffff) {
        HANDLE qt = start("\\WINDOWS\\SYSTEM\\QTTASK.EXE");
        fprintf(f, "registry notification export %d\n",
                GetProcAddress(LoadLibrary("ADVAPI32.DLL"),
                               "RegNotifyChangeKeyValue") != NULL);
        fprintf(f, "QuickTime helper running after 5 s %d\n",
                WaitForSingleObject(qt, 5000) == WAIT_TIMEOUT);
        fprintf(f, "Start still visible and enabled %d\n",
                tray && IsWindowVisible(button) && IsWindowEnabled(button));
    }
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
