/* CTL3D32.DLL on Windows 98 SE: what each flag of Ctl3dSubclassDlgEx is
 * for, Ctl3dDlgFramePaint for windows of other styles, a list box without
 * a border, message boxes, a dialog procedure's own brushes, and the
 * functions before Ctl3dRegister. Uses more.c's helpers. */
#define WinMain more_main
#include "more.c"
#undef WinMain

static LRESULT(WINAPI *frame)(HWND, UINT, WPARAM, LPARAM);
static HBRUSH(WINAPI *color)(UINT, WPARAM, LPARAM);
static BOOL(WINAPI *dlg)(HWND, WORD);

static const struct { const char *name, *cls; DWORD style; } kinds[] = {
    {"button", "Button", 0}, {"group", "Button", BS_GROUPBOX}, {"list", "ListBox", WS_BORDER},
    {"edit", "Edit", WS_BORDER}, {"combo", "ComboBox", CBS_DROPDOWNLIST}, {"text", "Static", 0},
    {"icon", "Static", SS_ICON}, {"black rectangle", "Static", SS_BLACKRECT},
    {"gray frame", "Static", SS_GRAYFRAME}, {"white frame", "Static", SS_WHITEFRAME}};
#define KINDS 10

static void single_flags(void)
{
    static const DWORD flag[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x8000, 0xFFFF, 0x10000, 0x1FFFF};
    int i, k, e;
    put("flags one by one: whose procedure changes");
    for (e = 0; e < 2; e++)
        for (k = 0; k < 13; k++) {
            char line[300];
            HWND c[KINDS], w = CreateWindowExA(WS_EX_TOPMOST, "#32770", "", WS_POPUP | WS_VISIBLE, 20, 20, 400, 200, 0, 0, inst, 0);
            LONG own_proc, old[KINDS];
            HDC dc;
            BOOL r;
            for (i = 0; i < KINDS; i++) {
                c[i] = CreateWindowExA(0, kinds[i].cls, "a", WS_CHILD | WS_VISIBLE | kinds[i].style, 10 + 70 * (i % 5),
                                       10 + 60 * (i / 5), 50, 40, w, (HMENU)(i + 1), inst, 0);
                old[i] = GetWindowLongA(c[i], GWL_WNDPROC);
            }
            own_proc = GetWindowLongA(w, GWL_WNDPROC);
            r = e ? dlg_ex(w, flag[k]) : dlg(w, (WORD)flag[k]);
            sprintf(line, "  %s %05lX gives %d:", e ? "Ctl3dSubclassDlgEx" : "Ctl3dSubclassDlg", flag[k], r);
            if (GetWindowLongA(w, GWL_WNDPROC) != own_proc)
                strcat(line, " dialog");
            for (i = 0; i < KINDS; i++)
                if (GetWindowLongA(c[i], GWL_WNDPROC) != old[i]) {
                    strcat(line, " ");
                    strcat(line, kinds[i].name);
                }
            InvalidateRect(w, 0, TRUE);
            pump();
            dc = GetDC(w);
            sprintf(line + strlen(line), "; face %06lX", GetPixel(dc, 3, 3));
            ReleaseDC(w, dc);
            put("%s", line);
            DestroyWindow(w);
            pump();
        }
}

static int painted;
static LRESULT CALLBACK framed(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (painted && (m == WM_NCPAINT || m == WM_NCACTIVATE || m == WM_SETTEXT)) {
        LRESULT r = frame(w, m, wp, lp);
        if (painted == 2)
            put("  message %X (%X) visible %d: Ctl3dDlgFramePaint %lX", m, m == WM_NCPAINT ? 0 : wp, IsWindowVisible(w), r);
        return r;
    }
    return DefWindowProcA(w, m, wp, lp);
}

/* Whether the frame goes by DS_MODALFRAME or by the class. */
static void modal(void)
{
    static const struct { const char *name, *cls; DWORD style; } f[] = {
        {"own class, WS_CAPTION and DS_MODALFRAME", "Framed", WS_CAPTION | DS_MODALFRAME},
        {"own class, DS_MODALFRAME alone", "Framed", DS_MODALFRAME},
        {"dialog class, WS_CAPTION", "#32770", WS_CAPTION},
        {"dialog class, WS_CAPTION and DS_MODALFRAME", "#32770", WS_CAPTION | DS_MODALFRAME},
        {"dialog class, DS_MODALFRAME alone", "#32770", DS_MODALFRAME}};
    int i, k;
    for (i = 0; i < 5; i++)
        for (k = 0; k < 2; k++) {
            RECT r = {60, 60, 260, 160};
            HWND w, back = CreateWindowExA(WS_EX_TOPMOST, "Static", "", WS_POPUP | WS_VISIBLE | SS_WHITERECT, 20, 20, 400, 300, 0, 0, inst, 0);
            char name[100];
            painted = k;
            w = CreateWindowExA(WS_EX_TOPMOST, f[i].cls, "", WS_POPUP | f[i].style, 60, 60, 200, 100, 0, 0, inst, 0);
            SetWindowLongA(w, GWL_WNDPROC, (LONG)framed);
            ShowWindow(w, SW_SHOW);
            pump();
            sprintf(name, "%s, %s", f[i].name, k ? "Ctl3dDlgFramePaint" : "DefWindowProc");
            corners(name, 0, r);
            DestroyWindow(w);
            DestroyWindow(back);
            pump();
        }
    painted = 0;
}

static void frames(void)
{
    static const struct { const char *name; DWORD style, ex; } f[] = {
        {"no border", WS_POPUP, 0}, {"WS_BORDER", WS_POPUP | WS_BORDER, 0}, {"WS_DLGFRAME", WS_POPUP | WS_DLGFRAME, 0},
        {"WS_THICKFRAME", WS_POPUP | WS_THICKFRAME, 0}, {"WS_CAPTION", WS_POPUP | WS_CAPTION, 0},
        {"WS_CAPTION and WS_THICKFRAME", WS_POPUP | WS_CAPTION | WS_THICKFRAME, 0},
        {"WS_CAPTION and WS_EX_DLGMODALFRAME", WS_POPUP | WS_CAPTION, WS_EX_DLGMODALFRAME},
        {"WS_EX_CLIENTEDGE", WS_POPUP, WS_EX_CLIENTEDGE}};
    WNDCLASSA c = {0, framed, 0, 0, inst, 0, LoadCursorA(0, IDC_ARROW), (HBRUSH)(COLOR_WINDOW + 1), 0, "Framed"};
    int i, k;
    RegisterClassA(&c);
    put("Ctl3dDlgFramePaint's results");
    painted = 2;
    {
        HWND w = CreateWindowExA(WS_EX_TOPMOST, "Framed", "hidden", WS_POPUP | WS_CAPTION, 20, 20, 200, 100, 0, 0, inst, 0);
        put("  DefWindowProc of WM_SETTEXT, hidden: %ld", DefWindowProcA(w, WM_SETTEXT, 0, (LPARAM)"b"));
        SetWindowTextA(w, "a");
        ShowWindow(w, SW_SHOW);
        pump();
        SetWindowTextA(w, "c");
        put("  DefWindowProc of WM_SETTEXT, shown: %ld", DefWindowProcA(w, WM_SETTEXT, 0, (LPARAM)"d"));
        SendMessageA(w, WM_NCACTIVATE, 0, 0);
        SendMessageA(w, WM_NCACTIVATE, 1, 0);
        DestroyWindow(w);
    }
    for (i = 0; i < 8; i++)
        for (k = 0; k < 2; k++) {
            RECT r = {60, 60, 260, 160};
            HWND w, back = CreateWindowExA(WS_EX_TOPMOST, "Static", "", WS_POPUP | WS_VISIBLE | SS_WHITERECT, 20, 20, 400, 300, 0, 0, inst, 0);
            char name[80];
            painted = k;
            w = CreateWindowExA(WS_EX_TOPMOST | f[i].ex, "Framed", "", f[i].style | WS_VISIBLE, 60, 60, 200, 100, 0, 0, inst, 0);
            pump();
            sprintf(name, "%s, %s", f[i].name, k ? "Ctl3dDlgFramePaint" : "DefWindowProc");
            corners(name, 0, r);
            DestroyWindow(w);
            DestroyWindow(back);
            pump();
        }
    painted = 0;
}

static void lists(void)
{
    static const DWORD ex[] = {0, WS_EX_CLIENTEDGE, WS_EX_STATICEDGE};
    int i, k;
    put("a list box and an edit control without a border");
    for (k = 0; k < 2; k++)
        for (i = 0; i < 3; i++) {
            RECT r = {50, 50, 150, 98};
            char name[60];
            HWND w = CreateWindowExA(WS_EX_TOPMOST, "#32770", "", WS_POPUP | WS_VISIBLE, 20, 20, 300, 200, 0, 0, inst, 0);
            HWND c = CreateWindowExA(ex[i], k ? "Edit" : "ListBox", "", WS_CHILD | WS_VISIBLE | (k ? 0 : LBS_NOINTEGRALHEIGHT),
                                     50, 50, 100, 48, w, (HMENU)1, inst, 0);
            int gave = ctl(c);
            if (!k)
                SendMessageA(c, LB_ADDSTRING, 0, (LPARAM) "");
            InvalidateRect(w, 0, TRUE);
            pump();
            sprintf(name, "%s, %08lX, Ctl3dSubclassCtl %d", k ? "edit" : "list", ex[i], gave);
            corners(name, w, r);
            InvalidateRect(c, 0, TRUE);
            pump();
            corners("painted again", w, r);
            DestroyWindow(w);
            pump();
        }
}

static void CALLBACK look(HWND a, UINT b, UINT_PTR id, DWORD d)
{
    HWND w = GetActiveWindow(), s;
    HDC dc;
    LONG style;
    KillTimer(0, id);
    if (!w)
        return;
    s = GetDlgItem(w, 0xFFFF);
    style = GetWindowLongA(w, GWL_STYLE);
    dc = GetDC(w);
    put("  style %08lX, the face %06lX", style, GetPixel(dc, 3, 3));
    ReleaseDC(w, dc);
    if (s) {
        dc = GetDC(s);
        put("  the text's %06lX", GetPixel(dc, 1, 1));
        ReleaseDC(s, dc);
    }
    EndDialog(w, 1);
}

static void message(const char *what)
{
    put("%s", what);
    SetTimer(0, 0, 500, look);
    MessageBoxA(0, "text", "title", MB_OK);
    pump();
}

static int brushes;
static BOOL CALLBACK painter(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_INITDIALOG) {
        put("  Ctl3dSubclassDlgEx %d", dlg_ex(w, 0xFFFF));
        return FALSE;
    }
    if (m == WM_CTLCOLORDLG || m == WM_CTLCOLORSTATIC || m == WM_CTLCOLOREDIT || m == WM_CTLCOLORLISTBOX) {
        SetBkColor((HDC)wp, PINK);
        return (BOOL)GetStockObject(BLACK_BRUSH);
    }
    return FALSE;
}

static void own_brushes(void)
{
    HWND w = CreateDialogIndirectParamA(inst, templ(0), 0, painter, 0);
    int i;
    HDC dc;
    put("a dialog procedure that returns a black brush");
    SetWindowPos(w, HWND_TOPMOST, 20, 20, 0, 0, SWP_NOSIZE);
    pump();
    dc = GetDC(w);
    put("  the face: %06lX", GetPixel(dc, 3, 3));
    ReleaseDC(w, dc);
    for (i = 1; i <= 6; i++) {
        HWND c = GetDlgItem(w, i);
        RECT r;
        GetClientRect(c, &r);
        dc = GetDC(c);
        put("  control %d: %06lX", i, GetPixel(dc, r.right / 2, r.bottom - 4));
        ReleaseDC(c, dc);
    }
    DestroyWindow(w);
    pump();
}

static void unregistered(void)
{
    HWND w = CreateWindowExA(0, "#32770", "", WS_POPUP | WS_CAPTION, 20, 20, 300, 200, 0, 0, inst, 0);
    HWND c = CreateWindowExA(0, "Edit", "", WS_CHILD | WS_VISIBLE, 0, 0, 50, 20, w, (HMENU)1, inst, 0);
    LONG a = GetWindowLongA(w, GWL_WNDPROC), b = GetWindowLongA(c, GWL_WNDPROC);
    HDC dc = GetDC(w);
    static const char *one[] = {"Ctl3dSubclassCtlEx", "Ctl3dUnsubclassCtl", "Ctl3dAutoSubclassEx", "Ctl3dUnAutoSubclass"};
    int i;
    put("  Ctl3dEnabled %d, Ctl3dIsAutoSubclass %d", enabled(), isauto());
    put("  Ctl3dSubclassDlg %d", dlg(w, 0xFFFF));
    put("  Ctl3dSubclassDlgEx %d", dlg_ex(w, 0xFFFF));
    put("  Ctl3dSubclassCtl %d", ctl(c));
    for (i = 0; i < 4; i++)
        put("  %s %lX", one[i], call(GetProcAddress(lib, one[i]), (DWORD)(i < 2 ? c : (HWND)inst), i ? 0xFFFF : 2, 0, 0));
    put("  procedures changed: dialog %d, control %d", GetWindowLongA(w, GWL_WNDPROC) != a, GetWindowLongA(c, GWL_WNDPROC) != b);
    for (i = WM_CTLCOLORMSGBOX; i <= WM_CTLCOLORSTATIC; i++)
        put("  Ctl3dCtlColorEx %X: %s", i, color(i, (WPARAM)dc, (LPARAM)c) ? "a brush" : "0");
    put("  Ctl3dDlgFramePaint of WM_SETTEXT %lX, of WM_NCACTIVATE %lX", frame(w, WM_SETTEXT, 0, (LPARAM) "x"), frame(w, WM_NCACTIVATE, 0, 0));
    ReleaseDC(w, dc);
    DestroyWindow(w);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int s)
{
    inst = i;
    log_name = "C:\\PRB\\FLAGS.TXT";
    if (!*line)
        DeleteFileA(log_name);
    put("== %s", *line ? "subsystem 3.10" : "subsystem 4.0");
    load();
    dlg = (void *)GetProcAddress(lib, "Ctl3dSubclassDlg");
    frame = (void *)GetProcAddress(lib, "Ctl3dDlgFramePaint");
    color = (void *)GetProcAddress(lib, "Ctl3dCtlColorEx");
    put("before Ctl3dRegister");
    unregistered();
    put("Ctl3dRegister %d", reg(i));
    single_flags();
    frames();
    modal();
    lists();
    own_brushes();
    message("a message box");
    put("Ctl3dAutoSubclass %d", autos(i));
    message("a message box, auto subclassing");
    put("Ctl3dUnregister %d", unreg(i));
    put("after Ctl3dUnregister");
    unregistered();
    message("a message box after Ctl3dUnregister");
    if (!*line) {
        STARTUPINFOA si = {sizeof si};
        PROCESS_INFORMATION pi;
        char cmd[] = "C:\\PRB\\FLAG310.EXE again";
        if (CreateProcessA(0, cmd, 0, 0, 0, 0, 0, 0, &si, &pi))
            WaitForSingleObject(pi.hProcess, INFINITE);
        put("done");
    }
    return 0;
}
