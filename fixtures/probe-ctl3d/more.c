/* More of what CTL3D32.DLL does on Windows 98 SE: the functions that
 * ctl3d.c doesn't call, controls from a template, dialogs that have a
 * procedure of the program's, and controls that move. See README.md. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

static HMODULE lib;
static HANDLE inst;
static const char *log_name = "C:\\PRB\\MORE.TXT";
static BOOL(WINAPI *dlg_ex)(HWND, DWORD);
static BOOL(WINAPI *ctl)(HWND);
static BOOL(WINAPI *reg)(HANDLE);
static BOOL(WINAPI *unreg)(HANDLE);
static BOOL(WINAPI *autos)(HANDLE);
static BOOL(WINAPI *enabled)(void);
static BOOL(WINAPI *isauto)(void);
#define PINK RGB(255, 0, 255)

static void put(const char *form, ...)
{
    char line[600];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA(log_name, GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &n, 0);
    CloseHandle(f);
}

static char letter(COLORREF c)
{
    return c == 0 ? 'k' : c == 0xFFFFFF ? 'w' : c == 0xC0C0C0 ? '.' : c == 0x808080 ? 'g'
           : c == 0xDFDFDF ? 'l' : c == PINK ? 'p' : '?';
}

/* The pixels around the top left and the bottom right corner. */
static void corners(const char *what, HWND top, RECT r)
{
    char a[8], b[8];
    int i, x;
    HDC dc = GetDC(0);
    put("  %s, %ld by %ld, corners from 2 pixels outside", what, r.right - r.left, r.bottom - r.top);
    MapWindowPoints(top, 0, (POINT *)&r, 2);
    for (i = 0; i < 6; i++) {
        for (x = 0; x < 6; x++) {
            a[x] = letter(GetPixel(dc, r.left - 2 + x, r.top - 2 + i));
            b[x] = letter(GetPixel(dc, r.right - 4 + x, r.bottom - 4 + i));
        }
        a[6] = b[6] = 0;
        put("    %s %s", a, b);
    }
    ReleaseDC(0, dc);
}

static void pump(void)
{
    MSG m;
    DWORD end = GetTickCount() + 200;
    while ((int)(GetTickCount() - end) < 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
}

static WORD buffer[400], *at;

static void text(const char *s)
{
    do
        *at++ = (BYTE)*s;
    while (*s++);
}

/* A dialog of 220 by 110 units with four controls. */
static DLGTEMPLATE *templ(DWORD style)
{
    static const struct { const char *cls; DWORD style, ex; } c[] = {
        {"Edit", WS_BORDER, 0}, {"ListBox", WS_BORDER, 0}, {"Edit", WS_BORDER, WS_EX_CLIENTEDGE},
        {"Edit", 0, 0}, {"Static", SS_BLACKFRAME, 0}, {"Static", WS_BORDER, 0}};
    DLGTEMPLATE *t = (DLGTEMPLATE *)buffer;
    int i;
    memset(buffer, 0, sizeof buffer);
    t->style = WS_POPUP | WS_CAPTION | WS_VISIBLE | style;
    t->cdit = 6;
    t->cx = 220;
    t->cy = 110;
    at = buffer + 9 + 3;
    for (i = 0; i < 6; i++) {
        DLGITEMTEMPLATE *d;
        if ((at - buffer) & 1)
            at++;
        d = (DLGITEMTEMPLATE *)at;
        d->style = WS_CHILD | WS_VISIBLE | c[i].style;
        d->dwExtendedStyle = c[i].ex;
        d->x = 10 + 70 * (i % 3);
        d->y = 10 + 30 * (i / 3);
        d->cx = 50;
        d->cy = 20;
        d->id = i + 1;
        at = (WORD *)(d + 1);
        text(c[i].cls);
        text("");
        *at++ = 0;
    }
    return t;
}

static int how, seen_window[8], seen_dialog[8];
static WNDPROC below;

/* A procedure that the program gave the dialog. */
static LRESULT CALLBACK own(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m >= WM_CTLCOLORMSGBOX && m <= WM_CTLCOLORSTATIC)
        seen_window[m - WM_CTLCOLORMSGBOX]++;
    if (how == 2 && m == WM_CTLCOLORDLG)
        return (LRESULT)GetStockObject(WHITE_BRUSH);
    return CallWindowProcA(below, w, m, wp, lp);
}

static HHOOK hook;
static LRESULT CALLBACK cbt(int code, WPARAM wp, LPARAM lp)
{
    char name[20];
    if (code == HCBT_CREATEWND && !below) {
        GetClassNameA((HWND)wp, name, sizeof name);
        if (!lstrcmpA(name, "#32770"))
            below = (WNDPROC)SetWindowLongA((HWND)wp, GWL_WNDPROC, (LONG)own);
    }
    return CallNextHookEx(hook, code, wp, lp);
}

static BOOL CALLBACK dialog(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m >= WM_CTLCOLORMSGBOX && m <= WM_CTLCOLORSTATIC)
        seen_dialog[m - WM_CTLCOLORMSGBOX]++;
    if (m == WM_INITDIALOG) {
        if (how == 1 || how == 2)
            below = (WNDPROC)SetWindowLongA(w, GWL_WNDPROC, (LONG)own);
        if (how != 3 && how != 4 && dlg_ex)
            put("  Ctl3dSubclassDlgEx %d", dlg_ex(w, 0xFFFF));
        put("  the dialog's procedure is the program's: %d", GetWindowLongA(w, GWL_WNDPROC) == (LONG)own);
        return FALSE;
    }
    return FALSE;
}

static void run(const char *what, int mode, DWORD style)
{
    HWND w;
    int i;
    put("%s", what);
    how = mode;
    below = 0;
    memset(seen_window, 0, sizeof seen_window);
    memset(seen_dialog, 0, sizeof seen_dialog);
    if (mode == 4)
        hook = SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());
    w = CreateDialogIndirectParamA(inst, templ(style), 0, dialog, 0);
    if (mode == 4)
        UnhookWindowsHookEx(hook);
    SetWindowPos(w, HWND_TOPMOST, 20, 20, 0, 0, SWP_NOSIZE);
    UpdateWindow(w);
    pump();
    put("  WM_CTLCOLOR messages from MSGBOX to STATIC: the program's window procedure %d %d %d %d %d %d %d, "
        "the dialog procedure %d %d %d %d %d %d %d",
        seen_window[0], seen_window[1], seen_window[2], seen_window[3], seen_window[4], seen_window[5], seen_window[6],
        seen_dialog[0], seen_dialog[1], seen_dialog[2], seen_dialog[3], seen_dialog[4], seen_dialog[5], seen_dialog[6]);
    {
        HDC dc = GetDC(w);
        put("  the face: %06lX", GetPixel(dc, 3, 3));
        ReleaseDC(w, dc);
    }
    for (i = 1; i <= 6; i++) {
        HWND c = GetDlgItem(w, i);
        RECT r;
        char name[60];
        GetWindowRect(c, &r);
        MapWindowPoints(0, w, (POINT *)&r, 2);
        sprintf(name, "control %d, style %08lX, %08lX", i, GetWindowLongA(c, GWL_STYLE), GetWindowLongA(c, GWL_EXSTYLE));
        if (mode == 0 || mode == 3)
            corners(name, w, r);
    }
    DestroyWindow(w);
    pump();
}

/* What is left of the frame outside an edit control. */
static void moves(void)
{
    static const char *what[] = {"moved by SetWindowPos", "made smaller", "hidden by SetWindowPos", "hidden by ShowWindow",
                                 "destroyed", "raised over a sibling"};
    int i;
    put("an edit control with the frame");
    for (i = 0; i < 6; i++) {
        HWND w = CreateWindowExA(WS_EX_TOPMOST, "#32770", "", WS_POPUP | WS_VISIBLE, 20, 20, 300, 200, 0, 0, inst, 0);
        HWND s = 0, c = CreateWindowExA(0, "Edit", "", WS_CHILD | WS_VISIBLE | WS_BORDER, 50, 50, 100, 30, w, (HMENU)1, inst, 0);
        RECT r = {50, 50, 150, 80};
        put("  Ctl3dSubclassCtl %d", ctl(c));
        InvalidateRect(w, 0, TRUE);
        pump();
        if (i == 0) {
            corners("before", w, r);
            SetWindowPos(c, 0, 50, 120, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        }
        if (i == 1) SetWindowPos(c, 0, 0, 0, 60, 20, SWP_NOMOVE | SWP_NOZORDER);
        if (i == 2) SetWindowPos(c, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_HIDEWINDOW);
        if (i == 3) ShowWindow(c, SW_HIDE);
        if (i == 4) DestroyWindow(c);
        if (i == 5) {
            s = CreateWindowExA(0, "Button", "", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 46, 46, 30, 30, w, (HMENU)2, inst, 0);
            SetWindowPos(s, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            pump();
            InvalidateRect(c, 0, TRUE);
        }
        pump();
        corners(what[i], w, r);
        if (i < 2) {
            GetWindowRect(c, &r);
            MapWindowPoints(0, w, (POINT *)&r, 2);
            corners("the new place", w, r);
        }
        DestroyWindow(w);
        pump();
    }
}

/* The inside of frames and rectangles in a parent that doesn't paint
 * there. */
static void inside(void)
{
    static const DWORD kind[] = {SS_BLACKRECT, SS_GRAYRECT, SS_WHITERECT, SS_BLACKFRAME, SS_GRAYFRAME, SS_WHITEFRAME, SS_ETCHEDFRAME};
    int i, k;
    for (k = 0; k < 2; k++) {
        HWND w = CreateWindowExA(WS_EX_TOPMOST, "#32770", "", WS_POPUP | WS_VISIBLE | (k ? 0 : WS_CLIPCHILDREN), 20, 20, 400, 200, 0, 0, inst, 0);
        put("static controls in a parent %s WS_CLIPCHILDREN, painted pink before", k ? "without" : "with");
        for (i = 0; i < 7; i++) {
            HWND c = CreateWindowExA(0, "Static", "", WS_CHILD | WS_VISIBLE | kind[i], 10 + 50 * i, 10, 40, 30, w, (HMENU)(i + 1), inst, 0);
            RECT r;
            HDC dc;
            HBRUSH pink = CreateSolidBrush(PINK);
            char name[60];
            ctl(c);
            pump();
            GetClientRect(c, &r);
            dc = GetDC(c);
            FillRect(dc, &r, pink);
            ReleaseDC(c, dc);
            DeleteObject(pink);
            GdiFlush();
            if (k) InvalidateRect(w, 0, TRUE);
            else InvalidateRect(c, 0, TRUE);
            pump();
            GetWindowRect(c, &r);
            MapWindowPoints(0, w, (POINT *)&r, 2);
            dc = GetDC(c);
            sprintf(name, "type %lX, inside %c", kind[i], letter(GetPixel(dc, 20, 15)));
            ReleaseDC(c, dc);
            corners(name, w, r);
        }
        DestroyWindow(w);
        pump();
    }
}

/* Call a function of the DLL with up to four arguments: its result and how
 * many of them it took off the stack. */
static DWORD taken;
static DWORD __attribute__((noinline)) call(void *p, DWORD a, DWORD b, DWORD c, DWORD d)
{
    DWORD r, n;
    __asm__ volatile("movl %%esp, %%esi\n\tpushl %6\n\tpushl %5\n\tpushl %4\n\tpushl %3\n\tmovl %%esp, %%edi\n\tcall *%2\n\t"
                     "movl %%esp, %%ecx\n\tsubl %%edi, %%ecx\n\tmovl %%esi, %%esp"
                     : "=&a"(r), "=&c"(n)
                     : "b"(p), "m"(a), "m"(b), "m"(c), "m"(d)
                     : "edx", "esi", "edi", "memory", "cc");
    taken = n / 4;
    return r;
}

static void others(void)
{
    HWND w = CreateWindowExA(0, "#32770", "", WS_POPUP, 20, 20, 300, 200, 0, 0, inst, 0);
    static const char *cls[] = {"Button", "ListBox", "Edit", "ComboBox", "Static"};
    int i, k;
    DWORD n;
    HDC dc = GetDC(w);
    void *p;
#define GET(name) p = GetProcAddress(lib, name)
    put("the other functions");
    GET("Ctl3dAutoSubclassEx");
    n = call(p, (DWORD)inst, 0xFFFF, 0, 0);
    put("  Ctl3dAutoSubclassEx(instance, FFFFh) %lX, takes %lu; Ctl3dIsAutoSubclass %d", n, taken, isauto());
    GET("Ctl3dUnAutoSubclass");
    n = call(p, 0, 0, 0, 0);
    put("  Ctl3dUnAutoSubclass %lX, takes %lu; Ctl3dIsAutoSubclass %d", n, taken, isauto());
    n = call(p, 0, 0, 0, 0);
    put("  again %lX", n);
    GET("Ctl3dWinIniChange");
    n = call(p, 0, 0, 0, 0);
    put("  Ctl3dWinIniChange %lX, takes %lu", n, taken);
    for (i = 0; i < 5; i++)
        for (k = 0; k < 6; k++) {
            HWND c = CreateWindowExA(0, cls[i], "", WS_CHILD | WS_VISIBLE | WS_BORDER, 0, 0, 50, 20, w, 0, inst, 0);
            LONG old = GetWindowLongA(c, GWL_WNDPROC);
            DWORD a, b;
            GET("Ctl3dSubclassCtlEx");
            a = call(p, (DWORD)c, k, 0, 0);
            b = taken;
            n = old != GetWindowLongA(c, GWL_WNDPROC);
            GET("Ctl3dUnsubclassCtl");
            old = GetWindowLongA(c, GWL_WNDPROC) == old;
            {
                DWORD u = call(p, (DWORD)c, 0, 0, 0);
                LONG now = GetWindowLongA(c, GWL_WNDPROC);
                put("  Ctl3dSubclassCtlEx(%s, %d) %lX, takes %lu, procedure changed %lu; Ctl3dUnsubclassCtl %lX, takes %lu, "
                    "procedure back %d; again %lX", cls[i], k, a, b, n, u, taken,
                    now == (LONG)GetClassLongA(c, GCL_WNDPROC), call(p, (DWORD)c, 0, 0, 0));
            }
            DestroyWindow(c);
        }
    GET("Ctl3dCtlColor");
    for (i = 0; i < 7; i++) {
        HWND c = CreateWindowExA(0, i < 5 ? cls[i] : "Static", "", WS_CHILD | WS_VISIBLE | WS_BORDER, 0, 0, 50, 20, w, 0, inst, 0);
        LOGBRUSH l = {9, 9, 9};
        SetTextColor(dc, 0x112233);
        SetBkColor(dc, 0x445566);
        /* the 16-bit WM_CTLCOLOR's lParam: the control and its kind */
        n = call(p, (DWORD)dc, i == 6 ? (DWORD)c : MAKELONG((WORD)c, i), 0, 0);
        if (n)
            GetObjectA((HGDIOBJ)n, sizeof l, &l);
        put("  Ctl3dCtlColor(dc, %s, %s) %s style %u color %06lX, takes %lu; text %06lX back %06lX", i < 5 ? cls[i] : "Static",
            i == 6 ? "the window" : "window and kind", n ? "a brush" : "0", l.lbStyle, l.lbColor, taken, GetTextColor(dc), GetBkColor(dc));
        DestroyWindow(c);
    }
    ReleaseDC(w, dc);
    DestroyWindow(w);
}

static void load(void)
{
    lib = LoadLibraryA("CTL3D32.DLL");
    dlg_ex = (void *)GetProcAddress(lib, "Ctl3dSubclassDlgEx");
    ctl = (void *)GetProcAddress(lib, "Ctl3dSubclassCtl");
    reg = (void *)GetProcAddress(lib, "Ctl3dRegister");
    unreg = (void *)GetProcAddress(lib, "Ctl3dUnregister");
    autos = (void *)GetProcAddress(lib, "Ctl3dAutoSubclass");
    enabled = (void *)GetProcAddress(lib, "Ctl3dEnabled");
    isauto = (void *)GetProcAddress(lib, "Ctl3dIsAutoSubclass");
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int s)
{
    inst = i;
    if (!*line)
        DeleteFileA(log_name);
    put("== %s", *line ? "subsystem 3.10" : "subsystem 4.0");
    load();
    put("Ctl3dRegister %d", reg(i));
    run("a template's controls, Ctl3dSubclassDlgEx", 0, 0);
    run("a template's controls, Ctl3dSubclassDlgEx, DS_3DLOOK", 0, 4);
    run("no Ctl3d", 3, 0);
    run("a procedure of the program's, then Ctl3dSubclassDlgEx", 1, 0);
    run("the same with a white brush for WM_CTLCOLORDLG", 2, 0);
    moves();
    inside();
    others();
    put("Ctl3dAutoSubclass %d", autos(i));
    run("auto subclassing, a template's controls", 3, 0);
    run("auto subclassing after the program's procedure from a hook", 4, 0);
    FreeLibrary(lib);
    load();
    put("loaded again without Ctl3dUnregister: Ctl3dEnabled %d, Ctl3dIsAutoSubclass %d", enabled(), isauto());
    put("Ctl3dUnregister %d", unreg(i));
    put("again %d", unreg(i));
    put("again %d", unreg(i));
    FreeLibrary(lib);
    load();
    put("loaded again after too many: Ctl3dRegister %d", reg(i));
    put("Ctl3dUnregister %d", unreg(i));
    if (!*line) {
        STARTUPINFOA si = {sizeof si};
        PROCESS_INFORMATION pi;
        char cmd[] = "C:\\PRB\\MORE310.EXE again";
        if (CreateProcessA(0, cmd, 0, 0, 0, 0, 0, 0, &si, &pi))
            WaitForSingleObject(pi.hProcess, INFINITE);
        put("done");
    }
    return 0;
}
