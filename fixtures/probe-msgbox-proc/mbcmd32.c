/* Win32 MessageBoxA: what the box's DWL_DLGPROC procedure does when a
 * program calls it directly. Each case opens a message box; a timer
 * callback finds it, calls the procedure with the case's messages,
 * logs each return and whether the box is still a visible window, and
 * ends the box with EndDialog(box, 42) if it is still open. The log is
 * C:\MBCMD\MBCMD32.TXT, flushed before each call so a fault shows
 * where it stopped. Each return is logged whole, in hex: on Windows 98
 * its high word isn't always 0. Build: build.sh. */
#include <windows.h>
#include <stdio.h>

#define MSGS 3

struct call {
    UINT msg;
    WPARAM wp;
    int child; /* lParam: 1 the OK button's handle, 2 the box's */
};

struct test {
    const char *name;
    UINT style;
    int count;
    struct call calls[MSGS];
};

static struct test tests[] = {
    {"colors", MB_OKCANCEL, 3,
     {{WM_CTLCOLORBTN, 0, 1},
      {WM_CTLCOLORDLG, 0, 2},
      {WM_CTLCOLORSTATIC, 0, 2}}},
    {"okcancel-idok", MB_OKCANCEL, 1, {{WM_COMMAND, IDOK, 0}}},
    {"okcancel-idok-click", MB_OKCANCEL, 1,
     {{WM_COMMAND, MAKEWPARAM(IDOK, BN_CLICKED), 1}}},
    {"okcancel-idcancel", MB_OKCANCEL, 1, {{WM_COMMAND, IDCANCEL, 0}}},
    {"okcancel-idno", MB_OKCANCEL, 1, {{WM_COMMAND, IDNO, 0}}},
    {"okcancel-id1234", MB_OKCANCEL, 1, {{WM_COMMAND, 1234, 0}}},
    {"ok-idcancel", MB_OK, 1, {{WM_COMMAND, IDCANCEL, 0}}},
    {"yesno-idcancel", MB_YESNO, 1, {{WM_COMMAND, IDCANCEL, 0}}},
    {"yesno-idyes", MB_YESNO, 1, {{WM_COMMAND, IDYES, 0}}},
};

static FILE *f;
static int current;
static char caption[32];

static void CALLBACK check(HWND window, UINT msg, UINT_PTR id, DWORD ticks)
{
    struct test *t = &tests[current];
    HWND box = FindWindowA("#32770", caption);
    DLGPROC proc;
    int i;
    if (!box)
        return;
    KillTimer(NULL, id);
    proc = (DLGPROC)GetWindowLongA(box, DWL_DLGPROC);
    fprintf(f, "%s: proc=%d", t->name, proc != NULL);
    fflush(f);
    for (i = 0; proc && i < t->count; i++) {
        struct call *c = &t->calls[i];
        HWND ok = GetDlgItem(box, IDOK);
        HDC dc = NULL;
        LPARAM lp = c->child == 1 ? (LPARAM)ok : c->child == 2 ? (LPARAM)box : 0;
        WPARAM wp = c->wp;
        LRESULT r;
        if (c->msg != WM_COMMAND) {
            dc = GetDC(box);
            wp = (WPARAM)dc;
        }
        r = proc(box, c->msg, wp, lp);
        if (dc)
            ReleaseDC(box, dc);
        fprintf(f, " ret%d=%08lX window%d=%d visible%d=%d", i, (DWORD)r, i,
                !!IsWindow(box), i, IsWindow(box) && IsWindowVisible(box));
        fflush(f);
    }
    if (IsWindow(box) && IsWindowVisible(box)) {
        EndDialog(box, 42);
        fprintf(f, " enddialog42");
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int n = sizeof tests / sizeof tests[0];
    CreateDirectoryA("C:\\MBCMD", NULL);
    f = fopen("C:\\MBCMD\\MBCMD32.TXT", "w");
    if (!f)
        return 1;
    for (current = 0; current < n; current++) {
        int result;
        sprintf(caption, "MBCMD32 %d", current);
        SetTimer(NULL, 0, 500, check);
        result = MessageBoxA(NULL, "Test", caption,
                             tests[current].style | MB_ICONQUESTION);
        fprintf(f, " result=%d\n", result);
        fflush(f);
    }
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
