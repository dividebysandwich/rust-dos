/* SAVE.EXE: the controls of the file dialogs: each one's id, class, text,
   place, and whether it shows. Logs C:\SAVE.LOG. */
#include <windows.h>
#include <commdlg.h>
static HFILE out;
static void say(const char *s) { _lwrite(out, s, lstrlen(s)); }
static BOOL CALLBACK child(HWND w, LPARAM dlg)
{
    char s[80], c[40], line[250];
    RECT r;
    HDC dc;
    SIZE z = {0, 0};
    HFONT f;
    if (GetParent(w) != (HWND)dlg) return TRUE;
    GetWindowText(w, s, 80);
    GetClassName(w, c, 40);
    GetWindowRect(w, &r);
    MapWindowPoints(0, (HWND)dlg, (POINT *)&r, 2);
    dc = GetDC(w);
    f = (HFONT)SelectObject(dc, (HFONT)SendMessage(w, WM_GETFONT, 0, 0));
    GetTextExtentPoint32(dc, s, lstrlen(s), &z);
    SelectObject(dc, f);
    ReleaseDC(w, dc);
    wsprintf(line, "  %d %s \"%s\" at %d,%d size %d,%d visible %d style %08lX text %d,%d\r\n", GetDlgCtrlID(w), c, s,
             r.left, r.top, r.right - r.left, r.bottom - r.top, IsWindowVisible(w), GetWindowLong(w, GWL_STYLE), z.cx, z.cy);
    say(line);
    return TRUE;
}
static VOID CALLBACK tick(HWND w, UINT m, UINT id, DWORD t)
{
    HWND d = FindWindow("#32770", "probe");
    if (!d) return;
    KillTimer(0, id);
    EnumChildWindows(d, child, (LPARAM)d);
    PostMessage(d, WM_COMMAND, IDCANCEL, 0);
}
static void run(int save, DWORD flags, const char *name)
{
    OPENFILENAME o = {0};
    char file[260] = "";
    say(name);
    o.lStructSize = sizeof o;
    o.lpstrFilter = "Text (*.txt)\0*.txt\0";
    o.lpstrFile = file;
    o.nMaxFile = 260;
    o.lpstrTitle = "probe";
    o.lpstrInitialDir = "C:\\";
    o.Flags = flags;
    SetTimer(0, 0, 1500, (TIMERPROC)tick);
    if (save) GetSaveFileName(&o); else GetOpenFileName(&o);
}
int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR a, int s)
{
    out = _lcreat("C:\\SAVE.LOG", 0);
    run(0, OFN_EXPLORER, "open\r\n");
    run(1, OFN_EXPLORER, "save\r\n");
    run(1, OFN_EXPLORER | OFN_HIDEREADONLY, "save, OFN_HIDEREADONLY\r\n");
    run(0, 0, "open, old\r\n");
    run(1, 0, "save, old\r\n");
    say("done\r\n");
    _lclose(out);
    return 0;
}
