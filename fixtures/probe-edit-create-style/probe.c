/* Compare an EDIT's line layout with its window style and the style
 * passed in CREATESTRUCT. The thread-local hook sees only our edits.
 */
#include <windows.h>
#include <stdio.h>

static FILE *logfile;
static int mode;
static WNDPROC edit;
static HHOOK hook;

static void styles(HWND w, const char *name, CREATESTRUCTA *cs)
{
    fprintf(logfile, "%s window %d request %d\n", name,
            !!(GetWindowLongA(w, GWL_STYLE) & ES_MULTILINE),
            !!(cs->style & ES_MULTILINE));
}

static LRESULT CALLBACK observe(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_NCCREATE || msg == WM_CREATE)
        styles(w, msg == WM_NCCREATE ? "nc" : "create", (CREATESTRUCTA *)lp);
    return CallWindowProcA(edit, w, msg, wp, lp);
}

static LRESULT CALLBACK setup(int code, WPARAM wp, LPARAM lp)
{
    if (code == HCBT_CREATEWND) {
        CBT_CREATEWNDA *ct = (CBT_CREATEWNDA *)lp;
        HWND w = (HWND)wp;
        styles(w, "cbt", ct->lpcs);
        edit = (WNDPROC)SetWindowLongA(w, GWL_WNDPROC, (LONG)observe);
        if (mode == 1)
            ct->lpcs->style ^= ES_MULTILINE;
        if (mode == 2)
            SetWindowLongA(w, GWL_STYLE,
                           GetWindowLongA(w, GWL_STYLE) ^ ES_MULTILINE);
    }
    return CallNextHookEx(hook, code, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HWND parent, w;
    int multi, i;
    char line[64];
    logfile = fopen("C:\\PROBE.TXT", "w");
    if (!logfile) return 1;
    parent = CreateWindowA("STATIC", "", WS_POPUP, 0, 0, 300, 240,
                           NULL, NULL, inst, NULL);
    if (!parent) return 2;
    for (mode = 0; mode < 3; mode++) {
        for (multi = 0; multi <= 1; multi++) {
            fprintf(logfile, "mode %d multi %d\n", mode, multi);
            hook = SetWindowsHookExA(WH_CBT, setup, NULL, GetCurrentThreadId());
            if (!hook) return 3;
            w = CreateWindowExA(WS_EX_CLIENTEDGE, "EDIT", "",
                    WS_CHILD | WS_TABSTOP | WS_VISIBLE | ES_READONLY |
                    ES_AUTOVSCROLL | (multi ? ES_MULTILINE : 0),
                    0, 0, 252, 100, parent, (HMENU)100, inst, NULL);
            UnhookWindowsHookEx(hook);
            if (!w) return 4;
            SetWindowTextA(w, "north\r\nsouth");
            fprintf(logfile, "after %d lines %ld\n",
                    !!(GetWindowLongA(w, GWL_STYLE) & ES_MULTILINE),
                    SendMessageA(w, EM_GETLINECOUNT, 0, 0));
            for (i = 0; i < 3; i++) {
                LRESULT n;
                *(WORD *)line = sizeof(line);
                n = SendMessageA(w, EM_GETLINE, i, (LPARAM)line);
                fprintf(logfile, "line %d length %ld initial %d\n", i, n,
                        n ? line[0] : 0);
            }
            DestroyWindow(w);
        }
    }
    DestroyWindow(parent);
    fprintf(logfile, "done\n");
    fclose(logfile);
    return 0;
}
