/* Win16 MessageBox: what its DWL_DLGPROC procedure does when a program
 * calls it directly. Each case opens a message box; a timer callback
 * finds it, calls the procedure with the case's messages, logs each
 * return and whether the box is still a visible window, and ends the
 * box with EndDialog(box, 42) if it is still open. The log is
 * C:\MBCMD\MBCMD16.TXT. Build: build.sh. */
#include <windows.h>
#include <stdio.h>

#define MSGS 4

struct call {
    UINT msg;
    WPARAM wp;
    WORD lo; /* 1: the OK button's handle */
    WORD hi;
};

struct test {
    const char *name;
    UINT style;
    int count;
    struct call calls[MSGS];
};

static struct test tests[] = {
    {"colors", MB_OKCANCEL, 4,
     {{WM_CTLCOLOR, 1, 1, CTLCOLOR_BTN},
      {WM_CTLCOLOR, 1, 0, CTLCOLOR_DLG},
      {WM_CTLCOLOR, 1, 0, CTLCOLOR_STATIC},
      {WM_CTLCOLOR, 1, 0, CTLCOLOR_MSGBOX}}},
    {"okcancel-idok", MB_OKCANCEL, 1, {{WM_COMMAND, IDOK, 0, 0}}},
    {"okcancel-idok-click", MB_OKCANCEL, 1,
     {{WM_COMMAND, IDOK, 1, BN_CLICKED}}},
    {"okcancel-idcancel", MB_OKCANCEL, 1, {{WM_COMMAND, IDCANCEL, 0, 0}}},
    {"okcancel-idno", MB_OKCANCEL, 1, {{WM_COMMAND, IDNO, 0, 0}}},
    {"okcancel-id1234", MB_OKCANCEL, 1, {{WM_COMMAND, 1234, 0, 0}}},
    {"ok-idcancel", MB_OK, 1, {{WM_COMMAND, IDCANCEL, 0, 0}}},
    {"yesno-idcancel", MB_YESNO, 1, {{WM_COMMAND, IDCANCEL, 0, 0}}},
    {"yesno-idyes", MB_YESNO, 1, {{WM_COMMAND, IDYES, 0, 0}}},
};

static FILE *f;
static int current;
static char caption[32];

void CALLBACK _export check(HWND window, UINT msg, UINT id, DWORD ticks)
{
    struct test *t = &tests[current];
    HWND box = FindWindow("#32770", caption);
    DLGPROC proc;
    int i;
    if (!box)
        return;
    KillTimer(NULL, id);
    proc = (DLGPROC)GetWindowLong(box, DWL_DLGPROC);
    fprintf(f, "%s: proc=%d", t->name, proc != NULL);
    for (i = 0; proc && i < t->count; i++) {
        struct call *c = &t->calls[i];
        HWND ok = GetDlgItem(box, IDOK);
        HDC dc = NULL;
        WORD lo = c->lo ? (WORD)ok : 0;
        WPARAM wp = c->wp;
        BOOL r;
        if (c->msg == WM_CTLCOLOR) {
            dc = GetDC(box);
            wp = (WPARAM)dc;
            lo = c->lo ? (WORD)ok : (WORD)box;
        }
        r = proc(box, c->msg, wp, MAKELONG(lo, c->hi));
        if (dc)
            ReleaseDC(box, dc);
        fprintf(f, " ret%d=%04X window%d=%d visible%d=%d", i, (UINT)r, i,
                !!IsWindow(box), i, IsWindow(box) && IsWindowVisible(box));
    }
    if (IsWindow(box) && IsWindowVisible(box)) {
        EndDialog(box, 42);
        fprintf(f, " enddialog42");
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    TIMERPROC timer = (TIMERPROC)MakeProcInstance((FARPROC)check, inst);
    int n = sizeof tests / sizeof tests[0];
    f = fopen("C:\\MBCMD\\MBCMD16.TXT", "w");
    if (!f)
        return 1;
    for (current = 0; current < n; current++) {
        int result;
        sprintf(caption, "MBCMD %d", current);
        SetTimer(NULL, 0, 500, timer);
        result = MessageBox(NULL, "Test", caption,
                            tests[current].style | MB_ICONQUESTION);
        fprintf(f, " result=%d\n", result);
        fflush(f);
    }
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
