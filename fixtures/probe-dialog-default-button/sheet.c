/* What Enter does on a page of a wizard and of a property sheet on Windows
 * 98 SE, for each kind of control that has the focus, and which button has
 * the default one's look when the page opens. PackageForTheWeb's setups
 * have a wizard page with a read-only rich edit control. Then the same
 * after the focus moves to another control or another page. */
#include <windows.h>
#include <commctrl.h>
#include <string.h>

#define C (WS_CHILD | WS_VISIBLE | WS_TABSTOP)
#define MULTI (C | WS_BORDER | ES_MULTILINE | ES_AUTOVSCROLL)

static const struct {
    const char *name, *cls;
    DWORD style;
} kinds[] = {
    {"push button", "BUTTON", C | BS_PUSHBUTTON},
    {"default push button", "BUTTON", C | BS_DEFPUSHBUTTON},
    {"check box", "BUTTON", C | BS_AUTOCHECKBOX},
    {"edit, one line", "EDIT", C | WS_BORDER},
    {"edit, lines", "EDIT", MULTI},
    {"edit, lines, read-only", "EDIT", MULTI | ES_READONLY},
    {"rich edit 1, one line", "RICHEDIT", C | WS_BORDER},
    {"rich edit 1, lines", "RICHEDIT", MULTI},
    {"rich edit 1, lines, read-only", "RICHEDIT", MULTI | ES_READONLY},
    {"rich edit 1, lines, read-only, ES_WANTRETURN", "RICHEDIT", MULTI | ES_READONLY | ES_WANTRETURN},
    {"rich edit 2, lines, read-only", "RichEdit20A", MULTI | ES_READONLY},
    {"static", "STATIC", WS_CHILD | WS_VISIBLE},
};

static HANDLE out;
static int kind, wizard, step, skip;

static void say(const char *fmt, ...)
{
    char b[400];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    wvsprintfA(b, fmt, a);
    va_end(a);
    lstrcatA(b, "\r\n");
    if (!skip)
        WriteFile(out, b, lstrlenA(b), &n, NULL);
}

static BOOL CALLBACK each(HWND w, LPARAM lp)
{
    char c[40], *b = (char *)lp;
    DWORD s = GetWindowLongA(w, GWL_STYLE);
    GetClassNameA(w, c, sizeof c);
    if (!lstrcmpiA(c, "Button") && (s & WS_VISIBLE) && (s & 15) == BS_DEFPUSHBUTTON)
        wsprintfA(b + lstrlenA(b), " %04X", GetDlgCtrlID(w));
    return TRUE;
}

static void look(HWND page, const char *when)
{
    char b[300], c[40];
    DWORD d = SendMessageA(page, DM_GETDEFID, 0, 0);
    DWORD s = SendMessageA(GetParent(page), DM_GETDEFID, 0, 0);
    wsprintfA(b, "  %s: focus %04X, DM_GETDEFID page %04X:%04X, sheet %04X:%04X, default look", when,
              GetFocus() ? GetDlgCtrlID(GetFocus()) : 0, HIWORD(d), LOWORD(d), HIWORD(s), LOWORD(s));
    EnumChildWindows(GetParent(page), each, (LPARAM)b);
    GetClassNameA(GetFocus(), c, sizeof c);
    if (!lstrcmpiA(c, "Edit")) {
        d = SendMessageA(GetFocus(), EM_GETSEL, 0, 0);
        wsprintfA(b + lstrlenA(b), ", selected %d to %d", LOWORD(d), HIWORD(d));
    }
    say("%s", b);
}

static BOOL CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    switch (m) {
    case WM_INITDIALOG:
        step = 0;
        SetTimer(w, 1, 500, NULL);
        return TRUE;
    case WM_COMMAND:
        if (HIWORD(wp) < 2)
            say("  page gets WM_COMMAND %04X, %d", LOWORD(wp), HIWORD(wp));
        return TRUE;
    case WM_NOTIFY:
        switch (((NMHDR *)lp)->code) {
        case PSN_WIZFINISH: say("  PSN_WIZFINISH"); break;
        case PSN_WIZNEXT: say("  PSN_WIZNEXT"); break;
        case PSN_WIZBACK: say("  PSN_WIZBACK"); break;
        case PSN_APPLY: say("  PSN_APPLY"); break;
        case PSN_SETACTIVE:
            if (wizard)
                PostMessageA(GetParent(w), PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | PSWIZB_FINISH);
            return FALSE;
        default: return FALSE;
        }
        SetWindowLongA(w, DWL_MSGRESULT, step == 1 ? 1 : 0);
        return TRUE;
    case WM_TIMER:
        if (++step == 1) {
            look(w, "open");
            keybd_event(VK_RETURN, 0, 0, 0);
            keybd_event(VK_RETURN, 0, KEYEVENTF_KEYUP, 0);
        } else {
            KillTimer(w, 1);
            look(w, "after Enter");
            PostMessageA(GetParent(w), PSM_PRESSBUTTON, PSBTN_CANCEL, 0);
        }
        return TRUE;
    }
    return FALSE;
}

/* Sheets with two pages, or two controls on one: the kinds of the controls
 * (-1 for none), and what happens before Enter: 2 and 1 show that page,
 * C clicks the second page's tab, F gives the tabs the focus, R presses
 * Right, O gives OK the focus, T presses Tab, E Enter. Those for the
 * wizard's own buttons: 0, B, N, X and D send PSM_SETWIZBUTTONS with no
 * flags, Back, Back and Next, Back and Finish, and Back and a disabled
 * Finish, b gives Back the focus, n presses Next, G disables Next's window,
 * f sends PSM_SETFINISHTEXT.
 * A and a have the next PSN_APPLY answered with 2 and 5.
 * `wizard` is 1 for a wizard whose pages each post PSM_SETWIZBUTTONS for
 * Back and Finish as they are shown, 2 for one whose pages don't, 3 for one
 * whose page 2 disables Next's window as it is shown, 5 for one whose pages
 * each send PSM_SETWIZBUTTONS for Back and Next, and 4 for a property sheet
 * whose page 2 shows page 1 as its edit control gets the focus. */
static const struct {
    int wizard, page1[2], page2[2];
    const char *keys;
} moves[] = {
    {0, {0, -1}, {3, -1}, "2E1E"},  {0, {0, -1}, {3, -1}, "CE"},
    {0, {0, -1}, {0, -1}, "2E1E"},  {0, {0, -1}, {1, -1}, "2E1E"},
    {0, {1, -1}, {3, -1}, "2E1E"},  {0, {3, -1}, {0, -1}, "2E1E"},
    {0, {3, -1}, {1, -1}, "2E1E"},  {0, {3, -1}, {0, -1}, "CTE"},
    {0, {0, -1}, {11, -1}, "2E"},   {0, {3, -1}, {11, -1}, "2E"},
    {0, {0, 3}, {-1, -1}, "TETE"},  {0, {1, 3}, {-1, -1}, "TETE"},
    {0, {3, 0}, {-1, -1}, "TETE"},  {0, {3, 1}, {-1, -1}, "TETE"},
    {0, {0, 0}, {-1, -1}, "TETE"},  {0, {0, 3}, {3, -1}, "T2E1E"},
    {0, {0, -1}, {3, -1}, "FRE"},   {0, {3, -1}, {0, -1}, "FRE"},
    {0, {0, -1}, {0, -1}, "FRTE"},  {0, {3, -1}, {1, -1}, "FRTE"},
    {0, {0, -1}, {3, -1}, "FCE"},   {0, {3, -1}, {0, -1}, "FCE"},
    {0, {0, -1}, {3, -1}, "O2E"},   {0, {3, -1}, {0, -1}, "O2E"},
    {0, {0, -1}, {3, -1}, "F2E"},   {0, {3, -1}, {0, -1}, "OCE"},
    {1, {0, -1}, {3, -1}, "2E1E"},  {1, {3, -1}, {0, -1}, "2E1E"},
    {1, {3, 0}, {-1, -1}, "TETE"},  {1, {1, 3}, {-1, -1}, "TETE"},
    {2, {11, -1}, {11, -1}, "0N"},  {2, {11, -1}, {11, -1}, "BN"},
    {2, {11, -1}, {11, -1}, "XBX0"}, {2, {11, -1}, {11, -1}, "DN"},
    {2, {11, -1}, {11, -1}, "bNXB0"}, {2, {3, -1}, {11, -1}, "0N"},
    {2, {11, -1}, {11, -1}, "GN"},  {2, {11, -1}, {0, -1}, "G2"},
    {2, {11, -1}, {0, -1}, "n0N"},  {3, {11, -1}, {0, -1}, "n"},
    {3, {11, -1}, {3, -1}, "n"},    {3, {11, -1}, {11, -1}, "n"},
    {0, {3, -1}, {0, -1}, "AE"},    {0, {3, -1}, {0, -1}, "aE"},
    {0, {0, -1}, {0, -1}, "AE"},    {0, {0, -1}, {0, -1}, "aE"},
    {4, {0, -1}, {3, -1}, "2E"},
    {2, {0, -1}, {3, -1}, "21"},    {2, {0, -1}, {11, -1}, "21"},
    {2, {1, -1}, {3, -1}, "0N"},    {2, {0, 3}, {3, -1}, "T0N"},
    {5, {0, -1}, {3, -1}, "21"},    {5, {3, -1}, {0, -1}, "21"},
    {5, {11, -1}, {0, -1}, "2"},
    {2, {3, 0}, {-1, -1}, "TNE"},   {2, {11, -1}, {-1, -1}, "TN"},
    {2, {11, -1}, {-1, -1}, "0f"},  {2, {0, -1}, {-1, -1}, "f"},
    {2, {3, 0}, {-1, -1}, "Tf"},    {2, {3, -1}, {-1, -1}, "f"},
    {0, {3, 0}, {3, -1}, "T2E"},    {0, {0, -1}, {-1, -1}, "NE"},
    {0, {3, -1}, {-1, -1}, "ONE"},  {0, {3, -1}, {-1, -1}, "NE"},
};
static int move, pages, answer = -1;

static BOOL is_wizard(void)
{
    return moves[move].wizard && moves[move].wizard != 4;
}

static void press(BYTE key)
{
    keybd_event(key, 0, 0, 0);
    keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
}

static BOOL CALLBACK move_proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    HWND sheet = GetParent(w), tab;
    int page = GetWindowLongA(w, DWL_USER);
    char key[2] = {0, 0};
    RECT r;
    switch (m) {
    case WM_INITDIALOG:
        page = ((PROPSHEETPAGEA *)lp)->lParam;
        SetWindowLongA(w, DWL_USER, page);
        if (page == 1) {
            step = 0;
            SetTimer(w, 1, 400, NULL);
        }
        return TRUE;
    case WM_COMMAND:
        if (HIWORD(wp) < 2)
            say("  page %d gets WM_COMMAND %04X, %d", page, LOWORD(wp), HIWORD(wp));
        if (moves[move].wizard == 4 && page == 2 && HIWORD(wp) == EN_SETFOCUS)
            SendMessageA(sheet, PSM_SETCURSEL, 0, 0);
        return TRUE;
    case WM_NOTIFY:
        switch (((NMHDR *)lp)->code) {
        case PSN_WIZFINISH: say("  PSN_WIZFINISH to %d", page); break;
        case PSN_WIZNEXT: say("  PSN_WIZNEXT to %d", page); break;
        case PSN_WIZBACK: say("  PSN_WIZBACK to %d", page); break;
        case PSN_APPLY: say("  PSN_APPLY to %d", page); break;
        case PSN_SETACTIVE:
            if (moves[move].wizard == 1)
                PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | PSWIZB_FINISH);
            if (moves[move].wizard == 5)
                SendMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | PSWIZB_NEXT);
            if (moves[move].wizard == 3 && page == 2)
                EnableWindow(GetDlgItem(sheet, 0x3024), FALSE);
            return FALSE;
        default: return FALSE;
        }
        SetWindowLongA(w, DWL_MSGRESULT, moves[move].keys[step] || answer != -1 ? answer : 0);
        if (moves[move].wizard > 1 && ((NMHDR *)lp)->code == PSN_WIZNEXT)
            SetWindowLongA(w, DWL_MSGRESULT, 0);
        answer = -1;
        return TRUE;
    case WM_TIMER:
        if (step == 0)
            strcpy(key, " ");
        else
            key[0] = moves[move].keys[step - 1];
        look((HWND)SendMessageA(sheet, PSM_GETCURRENTPAGEHWND, 0, 0), step ? key : "open");
        key[0] = moves[move].keys[step];
        if (key[0])
            step++;
        switch (key[0]) {
        case 'E': press(VK_RETURN); break;
        case 'T': press(VK_TAB); break;
        case 'R': press(VK_RIGHT); break;
        case 'F': SetFocus((HWND)SendMessageA(sheet, PSM_GETTABCONTROL, 0, 0)); break;
        case 'O': SetFocus(GetDlgItem(sheet, IDOK)); break;
        case '0': PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, 0); break;
        case 'B': PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK); break;
        case 'N': PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | PSWIZB_NEXT); break;
        case 'X': PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | PSWIZB_FINISH); break;
        case 'D': PostMessageA(sheet, PSM_SETWIZBUTTONS, 0, PSWIZB_BACK | 8); break;
        case 'f': PostMessageA(sheet, PSM_SETFINISHTEXTA, 0, (LPARAM)"Done"); break;
        case 'b': SetFocus(GetDlgItem(sheet, 0x3023)); break;
        case 'n': PostMessageA(sheet, PSM_PRESSBUTTON, PSBTN_NEXT, 0); break;
        case 'G': EnableWindow(GetDlgItem(sheet, 0x3024), FALSE); break;
        case 'A': answer = 2; break;
        case 'a': answer = 5; break;
        case '1':
        case '2': PostMessageA(sheet, PSM_SETCURSEL, key[0] - '1', 0); break;
        case 'C':
            tab = (HWND)SendMessageA(sheet, PSM_GETTABCONTROL, 0, 0);
            SendMessageA(tab, TCM_GETITEMRECT, 1, (LPARAM)&r);
            PostMessageA(tab, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(r.left + 5, r.top + 5));
            PostMessageA(tab, WM_LBUTTONUP, 0, MAKELPARAM(r.left + 5, r.top + 5));
            break;
        default:
            KillTimer(w, 1);
            PostMessageA(sheet, PSM_PRESSBUTTON, PSBTN_CANCEL, 0);
        }
        return TRUE;
    }
    return FALSE;
}

static WORD *text(WORD *p, const char *s)
{
    while ((*p++ = (BYTE)*s++) != 0)
        ;
    return p;
}

static void run(void)
{
    static DWORD mem[256];
    DLGTEMPLATE *t = (DLGTEMPLATE *)mem;
    DLGITEMTEMPLATE *c;
    WORD *p = (WORD *)(t + 1);
    PROPSHEETPAGEA page;
    PROPSHEETHEADERA head;
    memset(mem, 0, sizeof mem);
    t->style = WS_CHILD | WS_DISABLED | WS_CAPTION;
    t->cx = 180;
    t->cy = 100;
    t->cdit = 1;
    *p++ = 0;
    *p++ = 0;
    p = text(p, "page");
    p = (WORD *)(((DWORD)p + 3) & ~3);
    c = (DLGITEMTEMPLATE *)p;
    c->style = kinds[kind].style;
    c->x = c->y = 10;
    c->cx = 100;
    c->cy = 40;
    c->id = 0x55;
    p = text((WORD *)(c + 1), kinds[kind].cls);
    p = text(p, "x");
    *p++ = 0;
    memset(&page, 0, sizeof page);
    page.dwSize = sizeof page;
    page.dwFlags = PSP_DLGINDIRECT;
    page.hInstance = GetModuleHandleA(NULL);
    page.pResource = t;
    page.pfnDlgProc = (DLGPROC)proc;
    memset(&head, 0, sizeof head);
    head.dwSize = 40; /* the first version of the structure */
    head.dwFlags = PSH_PROPSHEETPAGE | (wizard ? PSH_WIZARD : 0);
    head.hInstance = page.hInstance;
    head.pszCaption = "sheet";
    head.nPages = 1;
    head.ppsp = &page;
    say("%s, %s", wizard ? "wizard" : "property sheet", kinds[kind].name);
    PropertySheetA(&head);
}

/* The template of a page with the controls of the kinds in `k`. */
static DLGTEMPLATE *template(DWORD *mem, const int *k, int id)
{
    DLGTEMPLATE *t = (DLGTEMPLATE *)mem;
    WORD *p = (WORD *)(t + 1);
    int i;
    t->style = WS_CHILD | WS_DISABLED | WS_CAPTION;
    t->cx = 180;
    t->cy = 100;
    *p++ = 0;
    *p++ = 0;
    p = text(p, "page");
    for (i = 0; i < 2 && k[i] >= 0; i++) {
        DLGITEMTEMPLATE *c = (DLGITEMTEMPLATE *)(((DWORD)p + 3) & ~3);
        c->style = kinds[k[i]].style;
        c->x = 10;
        c->y = 10 + 45 * i;
        c->cx = 100;
        c->cy = 40;
        c->id = id + i;
        p = text((WORD *)(c + 1), kinds[k[i]].cls);
        p = text(p, "x");
        *p++ = 0;
        t->cdit++;
    }
    return t;
}

static void run_move(void)
{
    static DWORD mem[2][256];
    PROPSHEETPAGEA page[2];
    PROPSHEETHEADERA head;
    const int *k[2];
    char b[200];
    int i, j;
    k[0] = moves[move].page1;
    k[1] = moves[move].page2;
    memset(mem, 0, sizeof mem);
    memset(page, 0, sizeof page);
    strcpy(b, is_wizard() ? "wizard" : "property sheet");
    for (pages = i = 0; i < 2 && k[i][0] >= 0; i++, pages++) {
        page[i].dwSize = sizeof page[i];
        page[i].dwFlags = PSP_DLGINDIRECT;
        page[i].hInstance = GetModuleHandleA(NULL);
        page[i].pResource = template(mem[i], k[i], 0x55 + 16 * i);
        page[i].pfnDlgProc = (DLGPROC)move_proc;
        page[i].lParam = i + 1;
        strcat(b, i ? "; page 2:" : "; page 1:");
        for (j = 0; j < 2 && k[i][j] >= 0; j++) {
            strcat(b, j ? " and " : " ");
            strcat(b, kinds[k[i][j]].name);
        }
    }
    memset(&head, 0, sizeof head);
    head.dwSize = 40;
    head.dwFlags = PSH_PROPSHEETPAGE | (is_wizard() ? PSH_WIZARD : 0);
    head.hInstance = page[0].hInstance;
    head.pszCaption = "sheet";
    head.nPages = pages;
    head.ppsp = page;
    answer = -1;
    switch (moves[move].wizard) {
    case 3: strcat(b, "; page 2 disables Next"); break;
    case 4: strcat(b, "; page 2 shows page 1"); break;
    case 5: strcat(b, "; the buttons are set by a sent message"); break;
    }
    say("%s; %s", b, moves[move].keys);
    PropertySheetA(&head);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    (void)a, (void)b, (void)c, (void)d;
    out = CreateFileA("C:\\SHEET.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitCommonControls();
    LoadLibraryA("RICHED32.DLL");
    LoadLibraryA("RICHED20.DLL");
    Sleep(1500);
    skip = 1;
    run();
    skip = 0;
    for (wizard = 1; wizard >= 0; wizard--)
        for (kind = 0; kind < (int)(sizeof kinds / sizeof *kinds); kind++)
            run();
    for (move = 0; move < (int)(sizeof moves / sizeof *moves); move++)
        run_move();
    say("done");
    CloseHandle(out);
    return 0;
}
