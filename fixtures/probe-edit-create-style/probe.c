/* Compare an EDIT's line layout with its window style and the style
 * passed in CREATESTRUCT. The thread-local hook sees only our children.
 */
#include <windows.h>
#include <stdio.h>

static FILE *logfile;
static int mode;
static DWORD mask;
static WNDPROC edit;
static HHOOK hook;

static void styles(HWND w, const char *name, CREATESTRUCTA *cs)
{
    if (mode >= 3) {
        fprintf(logfile, "%s live %04lx requested %04lx\n", name,
                GetWindowLongA(w, GWL_STYLE) & mask, cs->style & mask);
        return;
    }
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
        if (mode == 1 || (mode >= 4 && !(mode & 1)))
            ct->lpcs->style ^= mask;
        if (mode == 2 || mode == 3 || (mode >= 4 && (mode & 1)))
            SetWindowLongA(w, GWL_STYLE,
                           GetWindowLongA(w, GWL_STYLE) ^ mask);
    }
    return CallNextHookEx(hook, code, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc = {0};
    HWND parent, w;
    int multi, i;
    char line[64];
    logfile = fopen("C:\\PROBE.TXT", "w");
    if (!logfile) return 1;
    parent = CreateWindowA("STATIC", "", WS_POPUP, 0, 0, 300, 240,
                           NULL, NULL, inst, NULL);
    if (!parent) return 2;
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = inst;
    wc.lpszClassName = "StyleProbe";
    if (!RegisterClassA(&wc)) return 5;
    for (mode = 0; mode < 14; mode++) {
        mask = mode >= 10 ? WS_HSCROLL :
               mode >= 8 ? ES_RIGHT : mode >= 6 ? ES_CENTER :
               mode == 3 ? 0xffff :
               mode >= 4 ? ES_AUTOHSCROLL : ES_MULTILINE;
        for (multi = 0; multi <= 1; multi++) {
            fprintf(logfile, "mode %d multi %d\n", mode, multi);
            hook = SetWindowsHookExA(WH_CBT, setup, NULL, GetCurrentThreadId());
            if (!hook) return 3;
            if (mode == 3) {
                w = CreateWindowA("StyleProbe", "",
                    WS_CHILD | (multi ? 0xa55a : 0x5aa5),
                    0, 0, 120, 80, parent, (HMENU)100, inst, NULL);
            } else if (mode >= 4) {
                w = CreateWindowA("EDIT", "",
                    WS_CHILD | WS_VISIBLE | (mode < 12 ? ES_MULTILINE : 0) |
                    (mode >= 6 && mode < 10 ? ES_AUTOHSCROLL : 0) |
                    (multi ? mask : 0),
                    0, 0, 100, 100, parent, (HMENU)100, inst, NULL);
            } else {
                w = CreateWindowExA(WS_EX_CLIENTEDGE, "EDIT", "",
                    WS_CHILD | WS_TABSTOP | WS_VISIBLE | ES_READONLY |
                    ES_AUTOVSCROLL | (multi ? ES_MULTILINE : 0),
                    0, 0, 252, 100, parent, (HMENU)100, inst, NULL);
            }
            UnhookWindowsHookEx(hook);
            if (!w) return 4;
            if (mode >= 3) {
                fprintf(logfile, "after %04lx\n",
                        GetWindowLongA(w, GWL_STYLE) & mask);
                if (mode >= 4 && mode < 12) {
                    SetWindowTextA(w, "a long line of words to wrap inside "
                                      "a narrow edit with room for rows");
                    fprintf(logfile, "wrapped %d\n",
                            SendMessageA(w, EM_GETLINECOUNT, 0, 0) > 1);
                }
                DestroyWindow(w);
                continue;
            }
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
