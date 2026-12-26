/* Which push button is the default one when a dialog opens, and what a key
 * does then, on Windows 98 SE.
 *
 * Each case makes a dialog from a template in memory. It logs the
 * WM_GETDLGCODE, BM_SETSTYLE and WM_SETFOCUS that the controls get while
 * it opens, then the look of each push button, the focus and DM_GETDEFID,
 * then sends the key and logs the WM_COMMAND it makes. Edit and rich edit
 * controls show which keys they leave to the dialog. The dialog's own
 * DM_GETDEFID and DM_SETDEFID are logged too. In the last cases a dialog
 * has a child dialog with buttons 16 and 17. */
#include <windows.h>
#include <string.h>

#define C (WS_CHILD | WS_VISIBLE | WS_TABSTOP)
#define PUSH (C | BS_PUSHBUTTON)
#define DEF (C | BS_DEFPUSHBUTTON)
#define OWNER (C | BS_OWNERDRAW)
#define CHECK (C | BS_AUTOCHECKBOX)
#define TEXTBOX (C | WS_BORDER)
#define MULTI (TEXTBOX | ES_MULTILINE | ES_AUTOVSCROLL)
#define LIST (C | CBS_DROPDOWNLIST)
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
    int move;     /* the first button's WM_SETFOCUS: 1 SetFocus, 2 WM_NEXTDLGCTL to the second */
    int look;     /* WM_INITDIALOG gives this button BS_DEFPUSHBUTTON */
    int child;    /* the last two controls are in a child dialog: 1 plain, 2 with DS_CONTROL */
    int childno;  /* the child's WM_INITDIALOG returns FALSE */
    int late;     /* the child is made once the dialog is open */
    int control;  /* the dialog itself has DS_CONTROL */
    int cover;    /* WM_INITDIALOG hides this control */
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
#define PD {{B, PUSH, 6}, {B, DEF, 7}}
    {"push button and default push button, WM_NEXTDLGCTL to the first, TRUE", PD, 0, 0, 6},
    {"push button and default push button, WM_NEXTDLGCTL to the first, FALSE", PD, 1, 0, 6},
    {"push button given the look and default push button", PD, 0, 0, 0, 0, 0, 0, 0, 0, 6},
    {"push button given the look and default push button, FALSE", PD, 1, 0, 0, 0, 0, 0, 0, 0, 6},
    {"push button and push button given the look", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 0, 7},
    {"two push buttons, WM_SETFOCUS of the first calls SetFocus", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 1},
    {"two push buttons, WM_SETFOCUS of the first sends WM_NEXTDLGCTL", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 2},
    {"push button and default push button, WM_SETFOCUS of the first calls SetFocus", PD, 0, 0, 0, 0, 0, 0, 0, 1},
#define CH(a, b, c) {{B, PUSH, 6}, {B, a, 7}, {B, b, 16}, {B, c, 17}}
#define CHILD(n, no, kind, childno, late) \
    {"child dialog with push buttons" n, CH(DEF, PUSH, PUSH), no, 0, 0, 0, 0, 0, 0, 0, 0, kind, childno, late}, \
    {"child dialog with a default push button" n, CH(DEF, PUSH, DEF), no, 0, 0, 0, 0, 0, 0, 0, 0, kind, childno, late}
    CHILD("", 0, 1, 0, 0),
    CHILD(", FALSE", 1, 1, 0, 0),
    CHILD(", the child's FALSE", 0, 1, 1, 0),
    CHILD(", made late", 0, 1, 0, 1),
    CHILD(", DS_CONTROL", 0, 2, 0, 0),
    CHILD(", DS_CONTROL, FALSE", 1, 2, 0, 0),
    CHILD(", DS_CONTROL, made late", 0, 2, 0, 1),
/* The focus goes into the child: the dialog's own buttons have no tab stop. */
#define INSIDE(b, c) {{B, PUSH & ~WS_TABSTOP, 6}, {B, DEF & ~WS_TABSTOP, 7}, {B, b, 16}, {B, c, 17}}
#define FIRST(n, no, childno) \
    {"focus in the child, push buttons" n, INSIDE(PUSH, PUSH), no, 0, 0, 0, 0, 0, 0, 0, 0, 2, childno}, \
    {"focus in the child, default push button first" n, INSIDE(DEF, PUSH), no, 0, 0, 0, 0, 0, 0, 0, 0, 2, childno}, \
    {"focus in the child, default push button second" n, INSIDE(PUSH, DEF), no, 0, 0, 0, 0, 0, 0, 0, 0, 2, childno}
    FIRST("", 0, 0),
    FIRST(", FALSE", 1, 0),
    FIRST(", the child's FALSE", 0, 1),
    {"two push buttons, the dialog has DS_CONTROL", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1},
    {"push button and default push button, the dialog has DS_CONTROL", PD, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1},
    {"two push buttons, the dialog has DS_CONTROL and is modeless", {{B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1},
    {"list that WM_INITDIALOG hides and two push buttons", {{"COMBOBOX", LIST, 5}, {B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5},
    {"list that WM_INITDIALOG hides and two push buttons, FALSE", {{"COMBOBOX", LIST, 5}, {B, PUSH, 6}, {B, PUSH, 7}}, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5},
    {"list that WM_INITDIALOG hides, push button and default push button", {{"COMBOBOX", LIST, 5}, {B, PUSH, 6}, {B, DEF, 7}}, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5},
    {"push button that WM_INITDIALOG hides and two push buttons", {{B, PUSH, 5}, {B, PUSH, 6}, {B, PUSH, 7}}, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5},
};

static HANDLE out;
static const CASE *now;
static HWND ctl[4];
static WNDPROC old[4];
static HWND dialog, child;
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
    return w ? w == dialog ? -2 : w == child ? -3 : GetDlgCtrlID(w) : -1;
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
    if (logging && m == WM_SETFOCUS && w == ctl[0] && now->move == 1)
        SetFocus(ctl[1]);
    if (logging && m == WM_SETFOCUS && w == ctl[0] && now->move == 2)
        SendMessageA(dialog, WM_NEXTDLGCTL, (WPARAM)ctl[1], TRUE);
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

static DLGTEMPLATE *make(DWORD *mem, const CASE *k, int from, int to, DWORD style);

/* Keep the controls from..to-1, which are in the dialog `w`. */
static void watch(HWND w, int from, int to)
{
    int i;
    for (i = from; i < to; i++) {
        ctl[i] = now->c[i].cls ? GetDlgItem(w, now->c[i].id) : NULL;
        if (ctl[i])
            old[i] = (WNDPROC)SetWindowLongA(ctl[i], GWL_WNDPROC, (LONG)sub);
    }
}

static BOOL CALLBACK child_proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_INITDIALOG) {
        child = w;
        watch(w, 2, 4);
        say("  the child's WM_INITDIALOG with %d, returns %d", id_of((HWND)wp), !now->childno);
        return !now->childno;
    }
    if (logging && (m == DM_GETDEFID || m == DM_SETDEFID))
        say("  the child gets %s", m == DM_GETDEFID ? "DM_GETDEFID" : "DM_SETDEFID");
    if (logging && m == WM_COMMAND && (HIWORD(wp) == 0 || HIWORD(wp) == 1))
        say("  the child's WM_COMMAND %d, %d from %d", LOWORD(wp), HIWORD(wp), lp ? id_of((HWND)lp) : 0);
    return m == WM_COMMAND;
}

static void make_child(HWND w)
{
    static DWORD mem[256];
    DWORD style = WS_CHILD | WS_VISIBLE | (now->child == 2 ? DS_CONTROL : 0);
    DLGTEMPLATE *t = make(mem, now, 2, 4, style);
    t->y = 48;
    CreateDialogIndirectParamA(GetModuleHandleA(NULL), t, w, child_proc, 0);
}

static BOOL CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    (void)lp;
    switch (m) {
    case WM_INITDIALOG:
        dialog = w;
        watch(w, 0, now->child ? 2 : 4);
        say("  WM_INITDIALOG with %d", id_of((HWND)wp));
        logging = 1;
        if (now->hidden)
            ShowWindow(w, SW_SHOW);
        if (now->cover)
            ShowWindow(GetDlgItem(w, now->cover), SW_HIDE);
        if (now->setdef)
            SendMessageA(w, DM_SETDEFID, now->setdef, 0);
        if (now->focus)
            SetFocus(GetDlgItem(w, now->focus));
        if (now->next)
            SendMessageA(w, WM_NEXTDLGCTL, (WPARAM)GetDlgItem(w, now->next), TRUE);
        if (now->look)
            SendMessageA(GetDlgItem(w, now->look), BM_SETSTYLE, BS_DEFPUSHBUTTON, TRUE);
        if (now->child && !now->late)
            make_child(w);
        say("  returns %d", !now->no);
        SetTimer(w, now->late ? 3 : 1, 400, NULL);
        return !now->no;
    case WM_TIMER:
        KillTimer(w, wp);
        if (wp == 3) {
            say("  the child is made");
            make_child(w);
            SetTimer(w, 1, 400, NULL);
        } else if (wp == 1) {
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
    case DM_GETDEFID:
    case DM_SETDEFID:
        if (logging)
            say("  the dialog gets %s", m == DM_GETDEFID ? "DM_GETDEFID" : "DM_SETDEFID");
        return FALSE;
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

/* The template of a dialog with the controls from..to-1 of `k`. */
static DLGTEMPLATE *make(DWORD *mem, const CASE *k, int from, int to, DWORD style)
{
    DLGTEMPLATE *t = (DLGTEMPLATE *)mem;
    WORD *p = (WORD *)(t + 1);
    int i;
    memset(mem, 0, 256 * sizeof *mem);
    t->style = style;
    t->x = 20;
    t->y = 20;
    t->cx = 160;
    t->cy = (short)(style & WS_CHILD ? 46 : 100);
    *p++ = 0;
    *p++ = 0;
    p = text(p, "defbtn");
    for (i = from; i < to && k->c[i].cls; i++) {
        DLGITEMTEMPLATE *c;
        p = (WORD *)(((DWORD)p + 3) & ~3);
        c = (DLGITEMTEMPLATE *)p;
        c->style = k->c[i].style;
        c->x = 10;
        c->y = (short)(5 + (i - from) * 22);
        c->cx = 100;
        c->cy = 18;
        c->id = (WORD)k->c[i].id;
        p = text((WORD *)(c + 1), k->c[i].cls);
        p = text(p, k->c[i].cls[0] == 'B' ? "b" : "");
        *p++ = 0;
    }
    t->cdit = (WORD)(i - from);
    return t;
}

static void run(const CASE *k)
{
    static DWORD mem[256];
    DLGTEMPLATE *t;
    now = k;
    over = logging = 0;
    dialog = child = NULL;
    memset(ctl, 0, sizeof ctl);
    t = make(mem, k, 0, k->child ? 2 : 4,
             WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | (k->hidden ? 0 : WS_VISIBLE) | (k->control ? DS_CONTROL : 0));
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
    Sleep(8000);
    /* Unlogged: Windows' own desktop takes the focus from the first
     * windows while it starts. */
    skip = 1;
    for (i = 0; i < 4; i++)
        run(&cases[0]);
    skip = 0;
    for (i = 0; i < (int)(sizeof cases / sizeof *cases); i++)
        run(&cases[i]);
    say("done");
    CloseHandle(out);
    return 0;
}
