/* DLGACT.EXE: whether a modeless child dialog made in a hidden top-level
   window activates that window, on Windows 98 SE (Spearhead's mission
   editor reads GetActiveWindow after making two MFC dialog bars, whose
   controls have no WS_TABSTOP, in its hidden frame). Writes
   C:\DLGACT\DLGACT.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static HWND main_wnd, dlg;
static int init_result;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

/* Which window `w` is, of those the probe knows. */
static const char *name(HWND w)
{
    static char buf[32];
    if (w == 0)
        return "0";
    if (w == main_wnd)
        return "main";
    if (dlg && w == dlg)
        return "dialog";
    if (dlg && GetParent(w) == dlg) {
        wsprintfA(buf, "control %d", GetDlgCtrlID(w));
        return buf;
    }
    return "other";
}

static void state(const char *when)
{
    put("  %s: active %s,", when, name(GetActiveWindow()));
    put(" focus %s,", name(GetFocus()));
    put(" foreground %s\r\n", name(GetForegroundWindow()));
}

static LRESULT CALLBACK main_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

static BOOL CALLBACK dlg_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_INITDIALOG) {
        put("  WM_INITDIALOG: wParam %s\r\n", name((HWND)w));
        return init_result;
    }
    return FALSE;
}

/* A DLGITEMTEMPLATE at `p` of the predefined class `cls`. */
static WORD *item(WORD *p, DWORD style, WORD id, WORD cls, const char *text)
{
    DLGITEMTEMPLATE *it;
    p = (WORD *)(((ULONG_PTR)p + 3) & ~3);
    it = (DLGITEMTEMPLATE *)p;
    it->style = style;
    it->dwExtendedStyle = 0;
    it->x = 4;
    it->y = 4 + (id - 100) * 12;
    it->cx = 60;
    it->cy = 10;
    it->id = id;
    p = (WORD *)(it + 1);
    *p++ = 0xFFFF;
    *p++ = cls;
    while (*text)
        *p++ = *text++;
    *p++ = 0;
    *p++ = 0;
    return p;
}

static DWORD tmpl[256];

/* The dialog's template: a button with `ctl_style` added and a static
   control, neither with WS_TABSTOP unless `ctl_style` has it. */

static DLGTEMPLATE *make(DWORD dlg_style, DWORD ctl_style)
{
    DLGTEMPLATE *t = (DLGTEMPLATE *)tmpl;
    WORD *p;
    t->style = dlg_style;
    t->dwExtendedStyle = 0;
    t->cdit = 2;
    t->x = 0;
    t->y = 0;
    t->cx = 200;
    t->cy = 40;
    p = (WORD *)(t + 1);
    *p++ = 0; /* no menu */
    *p++ = 0; /* the dialog class */
    *p++ = 0; /* no title */
    p = item(p, WS_CHILD | WS_VISIBLE | ctl_style, 100, 0x0080, "One");
    p = item(p, WS_CHILD | WS_VISIBLE | WS_GROUP, 101, 0x0082, "Two");
    return t;
}

static void test(const char *what, DWORD dlg_style, DWORD ctl_style, int result)
{
    HINSTANCE inst = GetModuleHandleA(0);
    put("%s\r\n", what);
    main_wnd = CreateWindowExA(0, "DlgActMain", "main", WS_OVERLAPPEDWINDOW, 100, 100, 400,
                               300, 0, 0, inst, 0);
    dlg = 0;
    state("after the hidden main window");
    init_result = result;
    dlg = CreateDialogIndirectParamA(inst, make(dlg_style, ctl_style), main_wnd, dlg_proc, 0);
    put("  dialog %s\r\n", dlg ? "made" : "not made");
    state("after CreateDialogIndirectParam");
    put("  GetNextDlgTabItem(dialog, 0, FALSE) %s,",
        name(GetNextDlgTabItem(dlg, 0, FALSE)));
    put(" TRUE %s\r\n", name(GetNextDlgTabItem(dlg, 0, TRUE)));
    pump();
    state("after the queue is empty");
    DestroyWindow(main_wnd);
    main_wnd = 0;
    dlg = 0;
    pump();
}

void start(void)
{
    WNDCLASSA wc = {0};
    CreateDirectoryA("C:\\DLGACT", 0);
    log = CreateFileA("C:\\DLGACT\\DLGACT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    wc.lpfnWndProc = main_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "DlgActMain";
    wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    RegisterClassA(&wc);
    pump();
    put("start\r\n");
    state("before any window");
    /* MFC's dialog bars: WS_CHILD | DS_SETFONT is what the editor's
       templates have, without a font here; WM_INITDIALOG returns TRUE
       (MFC's AfxDlgProc for a window that isn't a CDialog). */
    test("A: WS_CHILD dialog, no WS_TABSTOP, WM_INITDIALOG TRUE", WS_CHILD, 0, TRUE);
    test("B: WS_CHILD dialog, a WS_TABSTOP button, WM_INITDIALOG TRUE", WS_CHILD,
         WS_TABSTOP, TRUE);
    test("C: WS_CHILD dialog, a WS_TABSTOP button, WM_INITDIALOG FALSE", WS_CHILD,
         WS_TABSTOP, FALSE);
    test("D: WS_CHILD | DS_CONTROL dialog, a WS_TABSTOP button, WM_INITDIALOG TRUE",
         WS_CHILD | DS_CONTROL, WS_TABSTOP, TRUE);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
