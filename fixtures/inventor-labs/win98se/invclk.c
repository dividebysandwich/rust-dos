/* Starts InventorLabs, clicks through a route and logs the windows that
   are open after each click: the light bulb, Circuits and the gears, or as
   INVDIARY.EXE the light bulb, the diary and the gears. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
static FILE *out;
static int ox, oy;
static BOOL CALLBACK child(HWND w, LPARAM p) {
    char t[200];
    t[0] = 0;
    SendMessageTimeout(w, WM_GETTEXT, sizeof t, (LPARAM)t, SMTO_ABORTIFHUNG, 500, 0);
    if (t[0]) fprintf(out, "      \"%s\"\n", t);
    return TRUE;
}
static BOOL CALLBACK top(HWND w, LPARAM p) {
    char t[200], c[80];
    if (!IsWindowVisible(w)) return TRUE;
    GetClassName(w, c, sizeof c);
    t[0] = 0;
    GetWindowText(w, t, sizeof t);
    if (!t[0] || !lstrcmp(c, "Progman")) return TRUE;
    fprintf(out, "    %s \"%s\"\n", c, t);
    if (!lstrcmp(c, "#32770")) EnumChildWindows(w, child, 0);
    return TRUE;
}
static void note(const char *what) {
    fprintf(out, "%s\n", what);
    EnumWindows(top, 0);
    fflush(out);
}
static void click(const char *what, int x, int y, int wait) {
    int sw = GetSystemMetrics(SM_CXSCREEN), sh = GetSystemMetrics(SM_CYSCREEN);
    mouse_event(MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE, (x + ox) * 65535 / (sw - 1), (y + oy) * 65535 / (sh - 1), 0, 0);
    Sleep(300);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(150);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    Sleep(wait);
    note(what);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR cmd, int show) {
    OSVERSIONINFO v;
    char self[MAX_PATH];
    int i, diary, sw = GetSystemMetrics(SM_CXSCREEN), sh = GetSystemMetrics(SM_CYSCREEN);
    out = fopen("C:\\INVCLK.LOG", "w");
    GetModuleFileName(0, self, sizeof self);
    diary = strstr(strupr(self), "DIARY") != 0;
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionEx(&v);
    fprintf(out, "Windows %lu.%lu.%lu%s, %dx%d\n", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber & 0xFFFF, v.szCSDVersion, sw, sh);
    ox = (sw - 640) / 2; oy = (sh - 480) / 2;
    Sleep(15000);
    SetCurrentDirectory("C:\\INVENTOR");
    fprintf(out, "WinExec %u\n", WinExec("C:\\INVENTOR\\INVENT.EXE", SW_SHOWNORMAL));
    Sleep(60000);
    note("started");
    for (i = 0; i < 5; ++i) click("a click in the opening", 240, 180, 8000);
    click("Edison's lab", 312, 461, 60000);
    click("the light bulb", 85, 266, 20000);
    if (diary) click("the diary", 555, 461, 15000);
    click("the gears", 424, 460, 15000);
    if (!diary) {
        click("Circuits", 536, 145, 15000);
        click("the gears again", 424, 460, 15000);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
