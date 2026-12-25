/* The main cases of defbtn.c in a 16-bit program: which button looks like
 * the default one when a dialog opens, and which WM_COMMAND Enter makes.
 * Writes C:\DEF16.TXT. */
#include <windows.h>
#include <string.h>

#define C (WS_CHILD | WS_VISIBLE | WS_TABSTOP)
#define BUTTON 0x80
#define EDIT 0x81

typedef struct {
    char *name;
    struct {
        BYTE cls;
        DWORD style;
        int id;
    } c[3];
    int no;    /* WM_INITDIALOG returns FALSE */
    int focus; /* a control that WM_INITDIALOG gives the focus */
} CASE;

static CASE cases[] = {
    {"two push buttons", {{BUTTON, C, 6}, {BUTTON, C, 7}}},
    {"two push buttons, FALSE", {{BUTTON, C, 6}, {BUTTON, C, 7}}, 1},
    {"two push buttons, SetFocus to the second, FALSE", {{BUTTON, C, 6}, {BUTTON, C, 7}}, 1, 7},
    {"push button and default push button", {{BUTTON, C, 6}, {BUTTON, C | 1, 7}}},
    {"push button and default push button, FALSE", {{BUTTON, C, 6}, {BUTTON, C | 1, 7}}, 1},
    {"push button and default push button, SetFocus to the default one, FALSE", {{BUTTON, C, 6}, {BUTTON, C | 1, 7}}, 1, 7},
    {"default push button and push button", {{BUTTON, C | 1, 6}, {BUTTON, C, 7}}},
    {"push button and IDCANCEL as the default", {{BUTTON, C, 6}, {BUTTON, C | 1, IDCANCEL}}},
    {"edit, push button and default push button", {{EDIT, C | WS_BORDER, 5}, {BUTTON, C, 6}, {BUTTON, C | 1, 7}}},
    {"check box and two push buttons", {{BUTTON, C | BS_AUTOCHECKBOX, 5}, {BUTTON, C, 6}, {BUTTON, C, 7}}},
    {"owner-drawn button and default push button", {{BUTTON, C | BS_OWNERDRAW, 6}, {BUTTON, C | 1, 7}}},
};

static HFILE out;
static CASE *now;
static int logging;

static void say(char *s)
{
    _lwrite(out, s, lstrlen(s));
    _lwrite(out, "\r\n", 2);
}

BOOL CALLBACK _export proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    char b[160];
    int i;
    DWORD d;
    (void)lp;
    switch (m) {
    case WM_INITDIALOG:
        logging = 0;
        if (now->focus)
            SetFocus(GetDlgItem(w, now->focus));
        SetTimer(w, 1, 400, NULL);
        return !now->no;
    case WM_TIMER:
        KillTimer(w, wp);
        if (wp == 1) {
            d = SendMessage(w, DM_GETDEFID, 0, 0);
            wsprintf(b, "  open: focus %d, DM_GETDEFID %04X:%d, buttons", GetDlgCtrlID(GetFocus()), HIWORD(d), LOWORD(d));
            for (i = 0; i < 3 && now->c[i].cls; i++)
                if (now->c[i].cls == BUTTON)
                    wsprintf(b + lstrlen(b), " %d:%d", now->c[i].id, (int)(GetWindowLong(GetDlgItem(w, now->c[i].id), GWL_STYLE) & 15));
            say(b);
            logging = 1;
            PostMessage(GetFocus(), WM_KEYDOWN, VK_RETURN, 1);
            SetTimer(w, 2, 400, NULL);
        } else
            EndDialog(w, 0);
        return TRUE;
    case WM_COMMAND:
        if (logging && HIWORD(lp) == 0) {
            wsprintf(b, "  WM_COMMAND %d", wp);
            say(b);
        }
        return TRUE;
    }
    return FALSE;
}

static void run(HINSTANCE inst, CASE *k)
{
    HGLOBAL g = GlobalAlloc(GHND, 512);
    BYTE FAR *p = GlobalLock(g);
    BYTE FAR *count;
    int i;
    now = k;
    *((DWORD FAR *)p)++ = WS_POPUP | WS_CAPTION | WS_VISIBLE | DS_MODALFRAME;
    count = p++;
    *((int FAR *)p)++ = 20;
    *((int FAR *)p)++ = 20;
    *((int FAR *)p)++ = 160;
    *((int FAR *)p)++ = 100;
    p += 3; /* no menu, class or title */
    for (i = 0; i < 3 && k->c[i].cls; i++) {
        *((int FAR *)p)++ = 10;
        *((int FAR *)p)++ = 5 + 22 * i;
        *((int FAR *)p)++ = 100;
        *((int FAR *)p)++ = 18;
        *((int FAR *)p)++ = k->c[i].id;
        *((DWORD FAR *)p)++ = k->c[i].style;
        *p++ = k->c[i].cls;
        p += 2; /* no text or data */
    }
    *count = (BYTE)i;
    GlobalUnlock(g);
    if (DialogBoxIndirect(inst, g, NULL, (DLGPROC)MakeProcInstance((FARPROC)proc, inst)) == -1)
        say("  no dialog");
    GlobalFree(g);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    int i;
    DWORD t = GetTickCount();
    (void)prev, (void)cmd, (void)show;
    out = OpenFile("C:\\DEF16.TXT", &of, OF_CREATE | OF_WRITE);
    while (GetTickCount() - t < 1500)
        Yield();
    for (i = 0; i <= sizeof cases / sizeof *cases; i++) {
        /* The first case once before the others: Windows' own desktop takes
         * the focus from the first window while it starts. */
        CASE *k = &cases[i ? i - 1 : 0];
        say(i ? k->name : "first window");
        run(inst, k);
    }
    say("done");
    _lclose(out);
    return 0;
}
