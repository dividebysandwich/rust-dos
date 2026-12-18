/* dlg.c: the old-style (Windows 3.1) save dialog with a hook, as a
 * Win32 program gets it (OFN_ENABLEHOOK without OFN_EXPLORER) and, built
 * for Win16, as a Win16 program gets it; with a file name in mixed case:
 * C:\PRB\Report.DOC, in C:\PRB\SUB.
 * Dialog 1, from its hook, one step each 300 ms:
 *   1. the File name box as it opens; the folder list's selection;
 *      the colours across the selected folder's row, painted with the
 *      focus on the File name box, on the folder list, then back;
 *   2. select the folder list's first folder, LBN_SELCHANGE;
 *   3. the name back, LBN_DBLCLK on the first folder;
 *   4. the name back, CBN_SELCHANGE of the drive box;
 *   5. "Report.DOC", without a path, the focus on the folder list, its
 *      second folder selected, not the one shown (the focus written
 *      first), with the LBN_SELCHANGE an arrow key gives, IDOK, as
 *      Enter sends it;
 *   6. the name with its path back, the focus on the folder list, its
 *      second folder selected, IDOK;
 *   7. "Report.DOC" typed, the focus on the File name box, IDOK.
 * Each step writes the File name box and the folder shown after it.
 * Dialog 2: OK as it opens.
 * Dialog 3: "Report.DOC", the focus on the folder list, its first folder
 * (c:\, not the one shown) selected with no LBN_SELCHANGE, IDOK.
 * Dialog 4: as 3, with the folder shown selected and its LBN_SELCHANGE.
 * Dialog 3 or 4, if still open a step later: Cancel.
 * Before dialog 5: C:'s current folder.
 * Dialog 5: in X:\ with "X:\Report.DOC", where X: is the first drive
 * besides C: that holds a disk (A: with a floppy, or a CD); drive c:
 * picked in the drive box (CB_SETCURSEL, CBN_SELCHANGE); the box again
 * a step later; then OK.
 * Dialog 6: as 5, with "sub\Report.DOC", a relative path as The
 * Vampire's Coffin gives; then Cancel.
 * Dialog 7: as 5, an open dialog (GetOpenFileName); then, a step
 * later, the first folder selected with LBN_SELCHANGE; then Cancel.
 * Dialog 8: a pattern with a path, "C:\PRB\*.DOC", in C:\PRB\SUB; the
 * first folder selected with LBN_SELCHANGE; then Cancel.
 * Dialog 9: as 6, with the pattern "X:\*.DOC".
 * Dialog 10: as 8, with the pattern alone, "*.DOC".
 * Then what each dialog gave back: the file, its title and
 * nFileOffset.
 * With the command line "keys", one dialog: the focus on the folder
 * list with its first folder selected, then 2 minutes for keys pressed by
 * hand, with each WM_COMMAND, WM_VKEYTOITEM and WM_CHARTOITEM the
 * hook gets written as it comes; then Cancel.
 * Log: C:\PRB\DLG32.TXT (Win32) or C:\PRB\DLG16.TXT, ending with
 * "done".
 * Build: wcl386 -bt=nt -l=nt_win dlg.c comdlg32.lib -fe=dlg32.exe
 *        wcl -bt=windows -l=windows -zW dlg.c commdlg.lib -fe=dlg16.exe */
#include <windows.h>
#include <commdlg.h>
#include <string.h>
#include <direct.h>
#include <dos.h>

#ifdef __WINDOWS_386__
#error "not for Win386"
#endif
#if defined(__NT__)
#define LOG "C:\\PRB\\DLG32.TXT"
#define EXPORT
#else
#define LOG "C:\\PRB\\DLG16.TXT"
#define EXPORT _export
#endif

#define EDT1 0x480
#define LST2 0x461
#define CMB2 0x471
#define STC1 0x440

static HFILE out;
static char line[400];

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }
static int step, which, keys, open_;
static HINSTANCE instance;
static const char *start = "C:\\PRB\\Report.DOC";

static void show(HWND dlg, const char *what)
{
    static char name[300], dir[300], text[400];
    GetDlgItemText(dlg, EDT1, name, sizeof name);
    GetDlgItemText(dlg, STC1, dir, sizeof dir);
    lstrcpy(text, what);
    wsprintf(line, "%s: name=[%s] dir=[%s] lst2.sel=%ld focus.lst2=%d\r\n", (LPSTR)text,
             (LPSTR)name, (LPSTR)dir, (long)SendDlgItemMessage(dlg, LST2, LB_GETCURSEL, 0, 0),
             GetFocus() == GetDlgItem(dlg, LST2));
    put(line);
}

static void command(HWND dlg, int id, int code)
{
#if defined(__NT__)
    SendMessage(dlg, WM_COMMAND, MAKEWPARAM(id, code), (LPARAM)GetDlgItem(dlg, id));
#else
    SendMessage(dlg, WM_COMMAND, id, MAKELPARAM(GetDlgItem(dlg, id), code));
#endif
}

#ifndef LB_GETITEMRECT
#define LB_GETITEMRECT (WM_USER + 25)
#endif

/* The colours across the folder list's selected item, painted with the
 * focus where it is: 0 for black, 1 for white, 2 for the highlight,
 * another colour as it is. */
static void paint(HWND dlg, const char *what)
{
    HWND list = GetDlgItem(dlg, LST2);
    RECT r;
    HDC dc;
    int x, i = 0;
    static char text[200];
    long sel = (long)SendMessage(list, LB_GETCURSEL, 0, 0);
    COLORREF hl = GetSysColor(COLOR_HIGHLIGHT);
    SendMessage(list, LB_GETITEMRECT, (WPARAM)sel, (LPARAM)(LPRECT)&r);
    InvalidateRect(list, NULL, TRUE);
    UpdateWindow(list);
    dc = GetDC(list);
    i = wsprintf(text, "%s: item %ld (%d,%d)-(%d,%d)", (LPSTR)what, sel, r.left, r.top,
                 r.right, r.bottom);
    for (x = r.left + 2; x < r.right; x += 8) {
        COLORREF c = GetPixel(dc, x, (r.top + r.bottom) / 2);
        if (c == RGB(0, 0, 0)) i += wsprintf(text + i, " 0");
        else if (c == RGB(255, 255, 255)) i += wsprintf(text + i, " 1");
        else if (c == hl) i += wsprintf(text + i, " 2");
        else i += wsprintf(text + i, " %06lX", (DWORD)c);
        if (i > 180) break;
    }
    ReleaseDC(list, dc);
    lstrcat(text, "\r\n");
    put(text);
}

UINT CALLBACK EXPORT hook(HWND dlg, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_INITDIALOG) {
        SetTimer(dlg, 1, 300, NULL);
        return TRUE;
    }
    if (keys && (msg == WM_COMMAND || msg == WM_VKEYTOITEM || msg == WM_CHARTOITEM)) {
        wsprintf(line, "msg=%04X wp=%04X lp=%08lX", msg, wp, (DWORD)lp);
        show(dlg, line);
        return FALSE;
    }
    if (msg != WM_TIMER) return FALSE;
    step++;
    if (keys) {
        if (step == 1) {
            SetFocus(GetDlgItem(dlg, LST2));
            SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
            show(dlg, "ready for keys");
        } else if (step == 400) {
            KillTimer(dlg, 1);
            show(dlg, "end");
            command(dlg, IDCANCEL, BN_CLICKED);
        }
        return TRUE;
    }
    if (which == 2) {
        show(dlg, "dialog 2 opens");
        KillTimer(dlg, 1);
        SetFocus(GetDlgItem(dlg, EDT1));
        command(dlg, IDOK, BN_CLICKED);
        return TRUE;
    }
    if (which == 3 || which == 4) {
        if (step == 1) {
            show(dlg, which == 3 ? "dialog 3 opens" : "dialog 4 opens");
            SetDlgItemText(dlg, EDT1, "Report.DOC");
            SetFocus(GetDlgItem(dlg, LST2));
            if (which == 3) {
                SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
                show(dlg, "name alone, focus in folder list, another folder, no LBN_SELCHANGE");
            } else {
                SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 2, 0);
                command(dlg, LST2, LBN_SELCHANGE);
                show(dlg, "name alone, focus in folder list, folder shown, LBN_SELCHANGE");
            }
            command(dlg, IDOK, BN_CLICKED);
            show(dlg, "after IDOK");
        } else {
            KillTimer(dlg, 1);
            show(dlg, "still open, Cancel");
            command(dlg, IDCANCEL, BN_CLICKED);
        }
        return TRUE;
    }
    if ((which >= 5 && which <= 7) || which == 9) {
        if (step == 1) {
            long c;
            wsprintf(line, "dialog %d opens", which);
            show(dlg, line);
            c = (long)SendDlgItemMessage(dlg, CMB2, CB_FINDSTRING, (WPARAM)-1,
                                         (LPARAM)(LPSTR)"c:");
            SendDlgItemMessage(dlg, CMB2, CB_SETCURSEL, (WPARAM)c, 0);
            command(dlg, CMB2, CBN_SELCHANGE);
            wsprintf(line, "drive box item %ld, CBN_SELCHANGE", c);
            show(dlg, line);
        } else if (step == 2) {
            show(dlg, "a step later");
        } else if (step == 3 && which == 7) {
            SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
            command(dlg, LST2, LBN_SELCHANGE);
            show(dlg, "LBN_SELCHANGE first folder");
        } else {
            KillTimer(dlg, 1);
            SetFocus(GetDlgItem(dlg, EDT1));
            command(dlg, which == 5 ? IDOK : IDCANCEL, BN_CLICKED);
        }
        return TRUE;
    }
    if (which == 8 || which == 10) {
        if (step == 1) {
            wsprintf(line, "dialog %d opens", which);
            show(dlg, line);
            SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
            command(dlg, LST2, LBN_SELCHANGE);
            show(dlg, "LBN_SELCHANGE first folder");
        } else {
            KillTimer(dlg, 1);
            command(dlg, IDCANCEL, BN_CLICKED);
        }
        return TRUE;
    }
    switch (step) {
    case 1:
        show(dlg, "opens");
        SetFocus(GetDlgItem(dlg, EDT1));
        paint(dlg, "focus in File name");
        SetFocus(GetDlgItem(dlg, LST2));
        paint(dlg, "focus in folder list");
        SetFocus(GetDlgItem(dlg, EDT1));
        paint(dlg, "focus in File name again");
        break;
    case 2:
        SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
        command(dlg, LST2, LBN_SELCHANGE);
        show(dlg, "LBN_SELCHANGE first folder");
        break;
    case 3:
        SetDlgItemText(dlg, EDT1, start);
        SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 0, 0);
        command(dlg, LST2, LBN_DBLCLK);
        show(dlg, "LBN_DBLCLK first folder");
        break;
    case 4:
        SetDlgItemText(dlg, EDT1, start);
        SetFocus(GetDlgItem(dlg, EDT1));
        command(dlg, CMB2, CBN_SELCHANGE);
        show(dlg, "CBN_SELCHANGE drive");
        break;
    case 5:
        SetDlgItemText(dlg, EDT1, "Report.DOC");
        SetFocus(GetDlgItem(dlg, LST2));
        SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 1, 0);
        command(dlg, LST2, LBN_SELCHANGE);
        show(dlg, "name alone, focus in folder list, another folder, before IDOK");
        command(dlg, IDOK, BN_CLICKED);
        show(dlg, "IDOK with focus in folder list, name alone");
        break;
    case 6:
        SetDlgItemText(dlg, EDT1, start);
        SetFocus(GetDlgItem(dlg, LST2));
        SendDlgItemMessage(dlg, LST2, LB_SETCURSEL, 1, 0);
        show(dlg, "path, focus in folder list, another folder, before IDOK");
        command(dlg, IDOK, BN_CLICKED);
        show(dlg, "IDOK with focus in folder list, path");
        break;
    case 7:
        KillTimer(dlg, 1);
        SetDlgItemText(dlg, EDT1, "Report.DOC");
        SetFocus(GetDlgItem(dlg, EDT1));
        show(dlg, "before OK");
        command(dlg, IDOK, BN_CLICKED);
        break;
    }
    return TRUE;
}

static void dialog(int n, const char *dir, const char *name)
{
    OPENFILENAME ofn;
    char file[300], title[300];
    BOOL r;
    lstrcpy(file, name);
    title[0] = 0;
    which = n;
    memset(&ofn, 0, sizeof ofn);
    ofn.lStructSize = sizeof ofn;
    ofn.lpstrFilter = "All files\0*.*\0";
    ofn.lpstrFile = file;
    ofn.nMaxFile = sizeof file;
    ofn.lpstrFileTitle = title;
    ofn.nMaxFileTitle = sizeof title;
    ofn.lpstrInitialDir = dir;
    ofn.Flags = OFN_ENABLEHOOK | OFN_HIDEREADONLY;
#if defined(__NT__)
    ofn.lpfnHook = hook;
#else
    ofn.lpfnHook = (UINT (CALLBACK *)(HWND, UINT, WPARAM, LPARAM))
        MakeProcInstance((FARPROC)hook, instance);
#endif
    step = 0;
    r = open_ ? GetOpenFileName(&ofn) : GetSaveFileName(&ofn);
    wsprintf(line, "dialog %d returned %d file=[%s] title=[%s] offset=%d error=%lX\r\n",
             n, r, (LPSTR)file, (LPSTR)title, (int)ofn.nFileOffset,
             (DWORD)CommDlgExtendedError());
    put(line);
}

/* The first drive besides C: that holds a disk: its root and
 * "X:\Report.DOC". */
static void other(char *root, char *named)
{
    struct diskfree_t free_;
    unsigned drive;
    char line[40];
    SetErrorMode(SEM_FAILCRITICALERRORS);
    for (drive = 1; drive <= 26; drive++) {
        if (drive != 3 && _getdiskfree(drive, &free_) == 0) break;
    }
    lstrcpy(root, "A:\\");
    root[0] = (char)('A' + drive - 1);
    lstrcpy(named, root);
    lstrcat(named, "Report.DOC");
    wsprintf(line, "the other drive: %s\r\n", (LPSTR)root);
    put(line);
}

#if defined(__NT__)
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_)
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_)
#endif
{
    OFSTRUCT of;
    char root[8], named[20];
    instance = inst;
    mkdir("C:\\PRB");
    mkdir("C:\\PRB\\SUB");
    out = OpenFile(LOG, &of, OF_CREATE | OF_WRITE);
    keys = lstrcmpi(cmd, "keys") == 0;
    dialog(1, "C:\\PRB\\SUB", start);
    if (keys) {
        put("done\r\n");
        _lclose(out);
        return 0;
    }
    dialog(2, "C:\\PRB\\SUB", start);
    dialog(3, "C:\\PRB\\SUB", start);
    dialog(4, "C:\\PRB\\SUB", start);
    other(root, named);
    {
        char cwd[200];
        if (!_getdcwd(3, cwd, sizeof cwd)) lstrcpy(cwd, "(none)");
        wsprintf(line, "C:'s current folder: %s\r\n", (LPSTR)cwd);
        put(line);
    }
    dialog(5, root, named);
    dialog(6, root, "sub\\Report.DOC");
    open_ = 1;
    dialog(7, root, named);
    open_ = 0;
    dialog(8, "C:\\PRB\\SUB", "C:\\PRB\\*.DOC");
    {
        char pattern[20];
        wsprintf(pattern, "%s*.DOC", (LPSTR)root);
        dialog(9, root, pattern);
    }
    dialog(10, "C:\\PRB\\SUB", "*.DOC");
    put("done\r\n");
    _lclose(out);
    return 0;
}
