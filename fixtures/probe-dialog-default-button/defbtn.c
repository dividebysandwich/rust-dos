/* Which push button is the default one when a dialog opens, and what a key
 * does then, on Windows 98 SE.
 *
 * Each case makes a dialog from a template in memory. It logs the
 * WM_GETDLGCODE, BM_SETSTYLE and WM_SETFOCUS that the controls get while
 * it opens, then the look of each push button, the focus and DM_GETDEFID,
 * then sends the key and logs the WM_COMMAND it makes. Edit and rich edit
 * controls show which keys they leave to the dialog. */
#include <windows.h>
#include <string.h>

#define C (WS_CHILD | WS_VISIBLE | WS_TABSTOP)
#define PUSH (C | BS_PUSHBUTTON)
#define DEF (C | BS_DEFPUSHBUTTON)
#define OWNER (C | BS_OWNERDRAW)
#define CHECK (C | BS_AUTOCHECKBOX)
#define TEXTBOX (C | WS_BORDER)
#define MULTI (TEXTBOX | ES_MULTILINE | ES_AUTOVSCROLL)
#define B "BUTTON"
#define E "EDIT"
#define R1 "RICHEDIT"
#define R2 "RichEdit20A"

typedef struct {
    const char *cls;
    DWORD style;
    int id;
} CTL;
typedef struct {
    const char *name;
    CTL c[4];
    int no;       /* WM_INITDIALOG returns FALSE */
    int focus;    /* a control that WM_INITDIALOG gives the focus */
    int next;     /* or WM_NEXTDLGCTL to it */
    int setdef;   /* DM_SETDEFID in WM_INITDIALOG */
    int hidden;   /* the dialog has no WS_VISIBLE, WM_INITDIALOG shows it */
    int modeless;
    int vk;       /* 0: Enter */
} CASE;

static const CASE cases[] = {
    {"two push buttons", {{B, PUSH, 6}, {B, PUSH, 7}}},
    {"two push buttons, FALSE", {{B, PUSH, 6}, {B, PUSH, 7}}, 1},
    {"two push buttons, SetFocus to the second, FALSE", {{B, PUSH, 6}, {B, PUSH, 7}}, 1, 7},
    {"two push buttons, SetFocus to the second, TRUE", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 7},
    {"two push buttons, WM_NEXTDLGCTL to the second, FALSE", {{B, PUSH, 6}, {B, PUSH, 7}}, 1, 0, 7},
    {"two push buttons, WM_NEXTDLGCTL to the second, TRUE", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 7},
    {"two push buttons, DM_SETDEFID of the second", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 7},
    {"two push buttons, not visible", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 1},
    {"two push buttons, modeless", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 1},
    {"push button and default push button", {{B, PUSH, 6}, {B, DEF, 7}}},
    {"push button and default push button, FALSE", {{B, PUSH, 6}, {B, DEF, 7}}, 1},
    {"push button and default push button, SetFocus to the first, FALSE", {{B, PUSH, 6}, {B, DEF, 7}}, 1, 6},
    {"default push button and push button", {{B, DEF, 6}, {B, PUSH, 7}}},
    {"default push button and push button, SetFocus to the second, FALSE", {{B, DEF, 6}, {B, PUSH, 7}}, 1, 7},
    {"push button and IDOK", {{B, PUSH, 6}, {B, PUSH, IDOK}}},
    {"edit and two push buttons", {{E, TEXTBOX, 5}, {B, PUSH, 6}, {B, PUSH, 7}}},
    {"edit, push button and default push button", {{E, TEXTBOX, 5}, {B, PUSH, 6}, {B, DEF, 7}}},
    {"check box and two push buttons", {{B, CHECK, 5}, {B, PUSH, 6}, {B, PUSH, 7}}},
    {"owner-drawn button and push button", {{B, OWNER, 6}, {B, PUSH, 7}}},
    {"owner-drawn button and default push button", {{B, OWNER, 6}, {B, DEF, 7}}},
    {"disabled push button and push button", {{B, PUSH | WS_DISABLED, 6}, {B, PUSH, 7}}},
    {"static and push button without a tab stop", {{"STATIC", WS_CHILD | WS_VISIBLE, 5}, {B, PUSH & ~WS_TABSTOP, 6}}},
#define KEYS(n, cls, style) \
    {n ", Enter", {{cls, style, 5}, {B, PUSH, 6}, {B, DEF, 7}}}, \
    {n ", Esc", {{cls, style, 5}, {B, PUSH, 6}, {B, DEF, 7}}, 0, 0, 0, 0, 0, 0, VK_ESCAPE}, \
    {n ", Tab", {{cls, style, 5}, {B, PUSH, 6}, {B, DEF, 7}}, 0, 0, 0, 0, 0, 0, VK_TAB}
    KEYS("edit, one line", E, TEXTBOX),
    KEYS("edit, lines", E, MULTI),
    KEYS("edit, lines, read-only", E, MULTI | ES_READONLY),
    KEYS("edit, lines, ES_WANTRETURN", E, MULTI | ES_WANTRETURN),
    KEYS("rich edit 1, one line", R1, TEXTBOX),
    KEYS("rich edit 1, lines", R1, MULTI),
    KEYS("rich edit 1, lines, read-only", R1, MULTI | ES_READONLY),
    KEYS("rich edit 1, lines, ES_WANTRETURN", R1, MULTI | ES_WANTRETURN),
    KEYS("rich edit 1, lines, read-only, ES_WANTRETURN", R1, MULTI | ES_READONLY | ES_WANTRETURN),
    KEYS("rich edit 2, lines", R2, MULTI),
    KEYS("rich edit 2, lines, read-only", R2, MULTI | ES_READONLY),
    KEYS("rich edit 2, lines, ES_WANTRETURN", R2, MULTI | ES_WANTRETURN),
};

static HANDLE out;
static const CASE *now;
static HWND ctl[4];
static WNDPROC old[4];
static HWND dialog;
static int logging, over, skip;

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

static int id_of(HWND w)
{
    return w ? w == dialog ? -2 : GetDlgCtrlID(w) : -1;
}

static LRESULT CALLBACK sub(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    int i;
    LRESULT r;
    WPARAM key = 0;
    for (i = 0; i < 3 && ctl[i] != w; i++)
        ;
    if (m == WM_GETDLGCODE && lp)
        key = ((MSG *)lp)->wParam;
    r = CallWindowProcA(old[i], w, m, wp, lp);
    if (logging && m == WM_GETDLGCODE)
        say("  %d gets WM_GETDLGCODE %s%02X = %04X", id_of(w), lp ? "with key " : "", key, r);
    else if (logging && m == BM_SETSTYLE && (now->c[i].cls[0] == 'B'))
        say("  %d gets BM_SETSTYLE %X, %d", id_of(w), wp, lp);
    else if (logging && m == WM_SETFOCUS)
        say("  %d gets the focus", id_of(w));
    return r;
}

static void look(void)
{
    char b[200];
    int i;
    DWORD d = SendMessageA(dialog, DM_GETDEFID, 0, 0);
    wsprintfA(b, "  open: focus %d, DM_GETDEFID %04X:%d, buttons", id_of(GetFocus()), HIWORD(d), LOWORD(d));
    for (i = 0; i < 4 && ctl[i]; i++)
        if (now->c[i].cls[0] == 'B')
            wsprintfA(b + lstrlenA(b), " %d:%X", now->c[i].id, GetWindowLongA(ctl[i], GWL_STYLE) & 15);
    say("%s", b);
}

static BOOL CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    int i;
    (void)lp;
    switch (m) {
    case WM_INITDIALOG:
        dialog = w;
        for (i = 0; i < 4; i++) {
            ctl[i] = now->c[i].cls ? GetDlgItem(w, now->c[i].id) : NULL;
            if (ctl[i])
                old[i] = (WNDPROC)SetWindowLongA(ctl[i], GWL_WNDPROC, (LONG)sub);
        }
        say("  WM_INITDIALOG with %d", id_of((HWND)wp));
        logging = 1;
        if (now->hidden)
            ShowWindow(w, SW_SHOW);
        if (now->setdef)
            SendMessageA(w, DM_SETDEFID, now->setdef, 0);
        if (now->focus)
            SetFocus(GetDlgItem(w, now->focus));
        if (now->next)
            SendMessageA(w, WM_NEXTDLGCTL, (WPARAM)GetDlgItem(w, now->next), TRUE);
        say("  returns %d", !now->no);
        SetTimer(w, 1, 400, NULL);
        return !now->no;
    case WM_TIMER:
        KillTimer(w, wp);
        if (wp == 1) {
            logging = 0;
            look();
            logging = 1;
            keybd_event((BYTE)(now->vk ? now->vk : VK_RETURN), 0, 0, 0);
            keybd_event((BYTE)(now->vk ? now->vk : VK_RETURN), 0, KEYEVENTF_KEYUP, 0);
            SetTimer(w, 2, 400, NULL);
        } else {
            logging = 0;
            say("  after the key: focus %d, text %d", id_of(GetFocus()), GetWindowTextLengthA(ctl[0]));
            over = 1;
            if (!now->modeless)
                EndDialog(w, 0);
        }
        return TRUE;
    case WM_COMMAND:
        if (logging && (HIWORD(wp) == 0 || HIWORD(wp) == 1))
            say("  WM_COMMAND %d, %d from %d", LOWORD(wp), HIWORD(wp), lp ? id_of((HWND)lp) : 0);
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

static void run(const CASE *k)
{
    static DWORD mem[512];
    DLGTEMPLATE *t = (DLGTEMPLATE *)mem;
    WORD *p = (WORD *)(t + 1);
    int i;
    now = k;
    over = logging = 0;
    dialog = NULL;
    memset(ctl, 0, sizeof ctl);
    memset(mem, 0, sizeof mem);
    t->style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | (k->hidden ? 0 : WS_VISIBLE);
    t->x = 20;
    t->y = 20;
    t->cx = 160;
    t->cy = 100;
    *p++ = 0;
    *p++ = 0;
    p = text(p, "defbtn");
    for (i = 0; i < 4 && k->c[i].cls; i++) {
        DLGITEMTEMPLATE *c;
        p = (WORD *)(((DWORD)p + 3) & ~3);
        c = (DLGITEMTEMPLATE *)p;
        c->style = k->c[i].style;
        c->x = 10;
        c->y = (short)(5 + i * 22);
        c->cx = 100;
        c->cy = 18;
        c->id = (WORD)k->c[i].id;
        p = text((WORD *)(c + 1), k->c[i].cls);
        p = text(p, k->c[i].cls[0] == 'B' ? "b" : "");
        *p++ = 0;
    }
    t->cdit = (WORD)i;
    say("%s", k->name);
    if (k->modeless) {
        MSG m;
        HWND w = CreateDialogIndirectParamA(GetModuleHandleA(NULL), t, NULL, proc, 0);
        while (w && !over && GetMessageA(&m, NULL, 0, 0) > 0)
            if (!IsDialogMessageA(w, &m)) {
                TranslateMessage(&m);
                DispatchMessageA(&m);
            }
        DestroyWindow(w);
    } else if (DialogBoxIndirectParamA(GetModuleHandleA(NULL), t, NULL, proc, 0) == -1)
        say("  no dialog");
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    int i;
    (void)a, (void)b, (void)c, (void)d;
    out = CreateFileA("C:\\DEFBTN.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    LoadLibraryA("RICHED32.DLL");
    LoadLibraryA("RICHED20.DLL");
    Sleep(1500);
    /* Once unlogged: Windows' own desktop takes the focus from the first
     * window while it starts. */
    skip = 1;
    run(&cases[0]);
    skip = 0;
    for (i = 0; i < (int)(sizeof cases / sizeof *cases); i++)
        run(&cases[i]);
    say("done");
    CloseHandle(out);
    return 0;
}
