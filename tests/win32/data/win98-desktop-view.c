/* Probe for the shell's desktop icon view on Windows 98 SE. It prints
 * only class names, shell window titles, styles and whether the icon
 * list has any items. The result is also written to C:\DESKTOP.TXT.
 *
 * With an x86 MSVC developer prompt:
 *   cl /W4 /WX /O1 /GS- /c win98-desktop-view.c
 *   link /nodefaultlib /entry:start /subsystem:windows /safeseh:no
 *     /dynamicbase:no /nxcompat:no win98-desktop-view.obj kernel32.lib
 *     user32.lib /out:DESKTOP.EXE
 * Set the PE optional header's OS and subsystem versions to 4.0 to
 * run an executable produced by current MSVC on Windows 98 SE.
 *
 * win98-desktop-view.txt is the output on booted Windows 98 SE.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>

static char out[1024];

static BOOL CALLBACK child(HWND hwnd, LPARAM unused)
{
    char cls[64];
    char parent[64];
    char title[64];
    char *tail = out + lstrlenA(out);
    DWORD style;
    (void)unused;
    GetClassNameA(hwnd, cls, sizeof cls);
    GetClassNameA(GetParent(hwnd), parent, sizeof parent);
    GetWindowTextA(hwnd, title, sizeof title);
    style = (DWORD)GetWindowLongA(hwnd, GWL_STYLE);
    wsprintfA(tail, "%s -> %s (%s), style %08lX\r\n",
              parent, cls, title, style);
    if (!lstrcmpiA(cls, "SysListView32")) {
        tail = out + lstrlenA(out);
        wsprintfA(tail, "ListView item count > 0: %d\r\n",
                  SendMessageA(hwnd, LVM_GETITEMCOUNT, 0, 0) > 0);
    }
    return lstrlenA(out) < 730;
}

void start(void)
{
    HWND progman = FindWindowA("Progman", "Program Manager");
    HANDLE file;
    DWORD written;
    wsprintfA(out, "FindWindow Progman: %d\r\n", progman != NULL);
    if (progman)
        EnumChildWindows(progman, child, 0);
    file = CreateFileA("C:\\DESKTOP.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, out, lstrlenA(out), &written, NULL);
        CloseHandle(file);
    }
    MessageBoxA(NULL, out, "Desktop probe", MB_OK);
    ExitProcess(0);
}
