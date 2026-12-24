/* What a property sheet does with a null text: PSM_SETFINISHTEXT and
 * PSM_SETTITLE. Each case runs in a process of its own, and writes a line
 * to C:\NULLTEXT.TXT before the message and one after it. */
#include <windows.h>
#include <prsht.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef PSH_WIZARDHASFINISH
#define PSH_WIZARDHASFINISH 0x10
#endif
#ifndef PSH_PROPTITLE
#define PSH_PROPTITLE 1
#endif

static const struct { const char *name; DWORD flags; UINT message; WPARAM wp; LPARAM lp; } cases[] = {
    { "PSM_SETFINISHTEXT, a text", PSH_WIZARD, PSM_SETFINISHTEXTA, 0, (LPARAM)"Done" },
    { "PSM_SETFINISHTEXT, an empty text", PSH_WIZARD, PSM_SETFINISHTEXTA, 0, (LPARAM)"" },
    { "PSM_SETFINISHTEXT, null", PSH_WIZARD, PSM_SETFINISHTEXTA, 0, 0 },
    { "PSM_SETFINISHTEXT, null, PSH_WIZARDHASFINISH", PSH_WIZARD | PSH_WIZARDHASFINISH, PSM_SETFINISHTEXTA, 0, 0 },
    { "PSM_SETFINISHTEXT, a text, PSH_WIZARDHASFINISH", PSH_WIZARD | PSH_WIZARDHASFINISH, PSM_SETFINISHTEXTA, 0, (LPARAM)"Done" },
    { "PSM_SETFINISHTEXT, 00000010", PSH_WIZARD, PSM_SETFINISHTEXTA, 0, 0x10 },
    { "PSM_SETFINISHTEXT, 7FFF0000", PSH_WIZARD, PSM_SETFINISHTEXTA, 0, 0x7FFF0000 },
    { "PSM_SETTITLE, a text", 0, PSM_SETTITLEA, 0, (LPARAM)"New" },
    { "PSM_SETTITLE, null", 0, PSM_SETTITLEA, 0, 0 },
    { "PSM_SETTITLE, null, PSH_PROPTITLE", 0, PSM_SETTITLEA, PSH_PROPTITLE, 0 },
    { "PSM_SETTITLE, 00000010 (no such string)", 0, PSM_SETTITLEA, 0, 0x10 },
    { "PSM_SETTITLE, 7FFF0000", 0, PSM_SETTITLEA, 0, 0x7FFF0000 },
    { "PSM_SETTITLE, a text, PSH_PROPTITLE", 0, PSM_SETTITLEA, PSH_PROPTITLE, (LPARAM)"New" },
    { "PSM_SETTITLE, an empty text, PSH_PROPTITLE", 0, PSM_SETTITLEA, PSH_PROPTITLE, (LPARAM)"" },
    { "PSM_SETTITLE, 00000010 (no such string), PSH_PROPTITLE", 0, PSM_SETTITLEA, PSH_PROPTITLE, 0x10 },
    { "PSM_SETTITLE, 7FFF0000, PSH_PROPTITLE", 0, PSM_SETTITLEA, PSH_PROPTITLE, 0x7FFF0000 },
    { "PSM_SETTITLE, a text, a wizard", PSH_WIZARD, PSM_SETTITLEA, 0, (LPARAM)"New" },
    { "PSM_SETTITLE, null, a wizard", PSH_WIZARD, PSM_SETTITLEA, 0, 0 },
    { "PSM_SETTITLE, 00000010 (no such string), a wizard", PSH_WIZARD, PSM_SETTITLEA, 0, 0x10 },
    { "PSM_SETTITLE, 7FFF0000, a wizard", PSH_WIZARD, PSM_SETTITLEA, 0, 0x7FFF0000 },
};
#define CASES (sizeof cases / sizeof cases[0])

static void say(const char *s)
{
    FILE *f = fopen("C:\\NULLTEXT.TXT", "a");
    if (f) {
        fprintf(f, "%s\n", s);
        fclose(f);
    }
}

static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    char b[80];
    sprintf(b, "  fault %08lX", e->ExceptionRecord->ExceptionCode);
    say(b);
    ExitProcess(3);
    return EXCEPTION_EXECUTE_HANDLER;
}

static BOOL CALLBACK page_proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return m == WM_INITDIALOG;
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
}

static void look(HWND sheet, const char *when)
{
    char b[400], title[100] = "", text[100] = "";
    HWND finish = GetDlgItem(sheet, 0x3025), next = GetDlgItem(sheet, 0x3024), focus = GetFocus();
    HWND back = GetDlgItem(sheet, 0x3023);
    GetWindowTextA(sheet, title, sizeof title);
    if (finish)
        GetWindowTextA(finish, text, sizeof text);
    sprintf(b, "  %s: title [%s], Finish [%s] shown %d enabled %d, Next shown %d, Back shown %d, default %04X, focus %04X", when, title, text,
            finish ? !!(GetWindowLongA(finish, GWL_STYLE) & WS_VISIBLE) : -1, finish ? !!IsWindowEnabled(finish) : -1,
            next ? !!(GetWindowLongA(next, GWL_STYLE) & WS_VISIBLE) : -1,
            back ? !!(GetWindowLongA(back, GWL_STYLE) & WS_VISIBLE) : -1,
            (unsigned)LOWORD(SendMessageA(sheet, DM_GETDEFID, 0, 0)), focus ? GetDlgCtrlID(focus) & 0xFFFF : 0);
    say(b);
}

static void run(int n)
{
    static DWORD mem[64];
    DLGTEMPLATE *t = (DLGTEMPLATE *)mem;
    PROPSHEETPAGEA page;
    PROPSHEETHEADERA head;
    HWND sheet;
    char b[80];
    LRESULT r;
    t->style = WS_CHILD | WS_DISABLED | WS_CAPTION;
    t->cx = 180;
    t->cy = 100;
    memset(&page, 0, sizeof page);
    page.dwSize = sizeof page;
    page.dwFlags = PSP_DLGINDIRECT | PSP_USETITLE;
    page.hInstance = GetModuleHandleA(NULL);
    page.pResource = t;
    page.pszTitle = "Page";
    page.pfnDlgProc = (DLGPROC)page_proc;
    memset(&head, 0, sizeof head);
    head.dwSize = sizeof head;
    head.dwFlags = PSH_PROPSHEETPAGE | PSH_MODELESS | cases[n].flags;
    head.hInstance = page.hInstance;
    head.pszCaption = "Sheet";
    head.nPages = 1;
    head.ppsp = &page;
    sheet = (HWND)PropertySheetA(&head);
    SetForegroundWindow(sheet);
    pump(500);
    look(sheet, "before");
    r = SendMessageA(sheet, cases[n].message, cases[n].wp, cases[n].lp);
    pump(300);
    sprintf(b, "  returned %08lX", (DWORD)r);
    say(b);
    look(sheet, "after");
    DestroyWindow(sheet);
}

int main(int argc, char **argv)
{
    char command[300], self[260];
    int i;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (argc > 1) {
        SetUnhandledExceptionFilter(fault);
        run(atoi(argv[1]));
        return 0;
    }
    /* So that each sheet can come to the front. */
    SystemParametersInfoA(0x2001 /* SPI_SETFOREGROUNDLOCKTIMEOUT */, 0, 0, 0);
    GetModuleFileNameA(NULL, self, sizeof self);
    for (i = 0; i < CASES; i++) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        DWORD code = 0;
        char b[80];
        say(cases[i].name);
        sprintf(command, "\"%s\" %d", self, i);
        memset(&si, 0, sizeof si);
        si.cb = sizeof si;
        if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            say("  not started");
            continue;
        }
        if (WaitForSingleObject(pi.hProcess, 15000) != WAIT_OBJECT_0) {
            say("  still running, ended");
            TerminateProcess(pi.hProcess, 9);
            WaitForSingleObject(pi.hProcess, 5000);
        }
        GetExitCodeProcess(pi.hProcess, &code);
        sprintf(b, "  exit code %lu", code);
        say(b);
    }
    say("done");
    return 0;
}
