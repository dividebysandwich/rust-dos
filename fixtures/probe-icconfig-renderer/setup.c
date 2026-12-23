/* Answers the dialogs that Windows 98 shows for the new graphics card and
 * its monitor, the question about a restart included: once a second, the
 * first enabled Next, Finish, OK or Yes button of such a dialog. Started
 * from RunServices, before those dialogs show. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
static BOOL CALLBACK button(HWND w, LPARAM a)
{
    static const char *const names[] = {"&Next >", "Next >", "Finish", "&Finish", "OK", "&OK", "&Yes", "Yes"};
    char t[64]; int i;
    if (!IsWindowVisible(w) || !IsWindowEnabled(w)) return TRUE;
    GetClassNameA(w, t, 64);
    if (lstrcmpiA(t, "Button")) return TRUE;
    GetWindowTextA(w, t, 64);
    for (i = 0; i < 8; i++)
        if (!lstrcmpiA(t, names[i])) { PostMessageA(w, BM_CLICK, 0, 0); *(int *)a = 1; return FALSE; }
    return TRUE;
}
static BOOL CALLBACK top(HWND w, LPARAM a)
{
    char t[64]; int hit = 0;
    if (!IsWindowVisible(w)) return TRUE;
    GetWindowTextA(w, t, 64);
    if (!lstrcmpiA(t, "Add New Hardware Wizard") || !lstrcmpiA(t, "System Settings Change") ||
        !lstrcmpiA(t, "New Hardware Found"))
        EnumChildWindows(w, button, (LPARAM)&hit);
    return !hit;
}
void start(void)
{
    typedef DWORD (WINAPI *Register)(DWORD, DWORD);
    Register r = (Register)GetProcAddress(GetModuleHandleA("KERNEL32"), "RegisterServiceProcess");
    if (r) r(0, 1);
    for (;;) { Sleep(1000); EnumWindows(top, 0); }
}
