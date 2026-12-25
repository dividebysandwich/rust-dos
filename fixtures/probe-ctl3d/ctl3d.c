/* What CTL3D32.DLL does on Windows 98 SE. See README.md. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

typedef BOOL(WINAPI *H)(HANDLE);
static HMODULE lib;
static const char *log_name;
static int mode;
static BOOL(WINAPI *dlg_ex)(HWND, DWORD);
static BOOL(WINAPI *dlg_)(HWND, WORD);
static BOOL(WINAPI *ctl)(HWND);
static HBRUSH(WINAPI *color)(UINT, WPARAM, LPARAM);
static LONG(WINAPI *frame)(HWND, UINT, WPARAM, LPARAM);
static HANDLE inst;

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

/* The colors of an area, the most frequent first. */
static void colors(const char *what, HDC dc, int w, int h)
{
    static COLORREF c[16];
    static int n[16];
    char text[400];
    int x, y, i, k = 0, at = 0;
    DWORD sum = 0;
    memset(n, 0, sizeof n);
    for (y = 0; y < h; y++)
        for (x = 0; x < w; x++) {
            COLORREF p = GetPixel(dc, x, y);
            sum = sum * 31 + p;
            for (i = 0; i < k && c[i] != p; i++)
                ;
            if (i == k && k < 16) {
                c[k] = p;
                n[k++] = 0;
            }
            if (i < 16)
                n[i]++;
        }
    text[0] = 0;
    for (i = 0; i < k; i++)
        at += sprintf(text + at, " %06lX:%d", c[i], n[i]);
    put("  %s: sum %08lX%s", what, sum, text);
}

/* One letter for a pixel's color. */
static char letter(COLORREF c)
{
    return c == 0 ? 'k' : c == 0xFFFFFF ? 'w' : c == 0xC0C0C0 ? '.' : c == 0x808080 ? 'g'
           : c == 0xDFDFDF ? 'l' : '?';
}

/* The pixels around the corners of a rectangle of the DC. */
static void corners(const char *what, HDC dc, RECT r)
{
    char a[20], b[20];
    int i, x;
    put("  the corners of %s, %ld by %ld, from 3 pixels outside", what, r.right - r.left,
        r.bottom - r.top);
    for (i = 0; i < 18; i++) {
        int y = i < 9 ? r.top - 3 + i : r.bottom - 6 + i - 9;
        for (x = 0; x < 9; x++) {
            a[x] = letter(GetPixel(dc, r.left - 3 + x, y));
            b[x] = letter(GetPixel(dc, r.right - 6 + x, y));
        }
        a[9] = b[9] = 0;
        put("    %s %s", a, b);
        if (i == 8)
            put("    ");
    }
}

/* A dialog's frame: its corners, and four columns down through the
   caption. */
static void frame_of(HDC dc, RECT r)
{
    static const int from[] = {3, 5, 30, 130};
    char down[41];
    int k, y;
    corners("the dialog", dc, r);
    for (k = 0; k < 4; k++) {
        for (y = 0; y < 40; y++)
            down[y] = letter(GetPixel(dc, from[k], y));
        down[40] = 0;
        put("  down at %d: %s", from[k], down);
    }
}

static int shapes;
static int activation;

static const struct {
    const char *cls, *text;
    DWORD style;
    int id;
} items[] = {
    {"Static", "Static", SS_LEFT, 1},
    {"Edit", "Edit", WS_BORDER, 2},
    {"Button", "Push", BS_PUSHBUTTON, 3},
    {"Button", "Check", BS_AUTOCHECKBOX, 4},
    {"Button", "Radio", BS_AUTORADIOBUTTON, 5},
    {"Button", "Group", BS_GROUPBOX, 6},
    {"ListBox", "", WS_BORDER | LBS_NOTIFY, 7},
    {"ComboBox", "", CBS_DROPDOWNLIST, 8},
    {"Static", "", SS_BLACKFRAME, 9},
    {"Static", "", SS_GRAYRECT, 10},
    {"Static", "", SS_WHITEFRAME, 11},
    {"Static", "", SS_BLACKRECT, 12},
};
#define ITEMS ((int)(sizeof items / sizeof items[0]))
static WNDPROC before[ITEMS];

static BOOL CALLBACK dialog(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    int i;
    if (mode == 6 && (m == WM_NCPAINT || m == WM_NCACTIVATE || m == WM_SETTEXT)) {
        static int logged;
        LONG n = frame(w, m, wp, lp);
        if (m == WM_NCACTIVATE)
            activation = wp != 0;
        if (logged++ < 8)
            put("  Ctl3dDlgFramePaint(%X, %X): %lX", m, m == WM_NCACTIVATE ? wp : 0, n);
        SetWindowLongA(w, DWL_MSGRESULT, n);
        return TRUE;
    }
    switch (m) {
    case WM_INITDIALOG: {
        LONG own = GetWindowLongA(w, GWL_WNDPROC);
        for (i = 0; i < ITEMS; i++) {
            HWND c = CreateWindowExA(0, items[i].cls, items[i].text,
                                     WS_CHILD | WS_VISIBLE | items[i].style,
                                     10 + 100 * (i % 3), 10 + 35 * (i / 3), 90, 30, w,
                                     (HMENU)items[i].id, inst, 0);
            before[i] = (WNDPROC)GetWindowLongA(c, GWL_WNDPROC);
            if (mode == 4)
                put("  Ctl3dSubclassCtl %s: %d", items[i].text, ctl(c));
        }
        if (mode == 1)
            put("  Ctl3dSubclassDlg(CTL3D_ALL): %d", dlg_(w, 0xFFFF));
        if (mode == 2)
            put("  Ctl3dSubclassDlgEx(CTL3D_ALL): %d", dlg_ex(w, 0xFFFF));
        if (mode == 3)
            put("  Ctl3dSubclassDlgEx(38h): %d", dlg_ex(w, 0x38));
        put("  the dialog's procedure changed: %d",
            own != GetWindowLongA(w, GWL_WNDPROC));
        for (i = 0; i < ITEMS; i++)
            if (before[i] !=
                (WNDPROC)GetWindowLongA(GetDlgItem(w, items[i].id), GWL_WNDPROC))
                put("  the procedure of %d changed", items[i].id);
        SetWindowTextA(w, "Dialog");
        SetTimer(w, 1, 300, 0);
        return FALSE;
    }
    case WM_CTLCOLORDLG:
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN:
    case WM_CTLCOLOREDIT:
    case WM_CTLCOLORLISTBOX:
        if (mode == 5) {
            HBRUSH b = color(m, wp, lp);
            static UINT seen[8];
            LOGBRUSH l = {9, 9, 9};
            if (!seen[m - WM_CTLCOLOREDIT]++) {
                if (b)
                    GetObjectA(b, sizeof l, &l);
                put("  Ctl3dCtlColorEx(%X): %s style %u color %06lX text %06lX back %06lX",
                    m, b ? "a brush" : "0", l.lbStyle, l.lbColor,
                    GetTextColor((HDC)wp), GetBkColor((HDC)wp));
            }
            return (BOOL)b;
        }
        return FALSE;
    case WM_TIMER: {
        RECT r;
        HDC dc = GetDC(w);
        GetClientRect(w, &r);
        colors("client", dc, r.right, r.bottom);
        for (i = 0; i < ITEMS; i++) {
            HWND c = GetDlgItem(w, items[i].id);
            HDC d = GetWindowDC(c);
            char name[20];
            RECT q;
            GetWindowRect(c, &q);
            sprintf(name, "control %d", items[i].id);
            colors(name, d, q.right - q.left, q.bottom - q.top);
            ReleaseDC(c, d);
        }
        if (shapes) {
            for (i = 0; i < ITEMS; i++) {
                RECT q;
                char name[40];
                if (i == 2 || i == 3 || i == 4 || i == 5 || i == 0)
                    continue;
                GetWindowRect(GetDlgItem(w, items[i].id), &q);
                MapWindowPoints(0, w, (POINT *)&q, 2);
                sprintf(name, "%s %lX", items[i].cls, items[i].style);
                corners(name, dc, q);
            }
            dc = GetWindowDC(w);
            GetWindowRect(w, &r);
            OffsetRect(&r, -r.left, -r.top);
            frame_of(dc, r);
            if (mode == 6) {
                /* The frame of the other activation. */
                SendMessageA(w, WM_NCACTIVATE, activation ^= 1, 0);
                GdiFlush();
                put("  after WM_NCACTIVATE %d", activation);
                frame_of(dc, r);
            }
        }
        ReleaseDC(w, dc);
        EndDialog(w, 1);
        return TRUE;
    }
    }
    return FALSE;
}

static void show(const char *what, int how, DWORD style)
{
    static DWORD t[32];
    put("%s", what);
    mode = how;
    memset(t, 0, sizeof t);
    t[0] = WS_POPUP | WS_VISIBLE | WS_CAPTION | style;
    ((short *)t)[7] = 160;
    ((short *)t)[8] = 90;
    put("  result %d", DialogBoxIndirectParamA(inst, (DLGTEMPLATE *)t, 0, dialog, 0));
}

static FARPROC f(const char *n)
{
    FARPROC p = GetProcAddress(lib, n);
    if (!p)
        put("no %s", n);
    return p;
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int s)
{
    H reg, unreg, autos, isauto;
    WORD(WINAPI * ver)(void);
    BOOL(WINAPI * enabled)(void);
    BOOL(WINAPI * change)(void);
    char path[MAX_PATH];
    OSVERSIONINFOA v = {sizeof v};
    inst = i;
    log_name = "C:\\PRB\\CTL3D.TXT";
    /* The program is started a second time from an EXE that differs only
     * in its subsystem version, 3.10 for 4.0, and adds to the log. */
    if (!*line)
        DeleteFileA(log_name);
    put("== %s", *line ? "subsystem 3.10" : "subsystem 4.0");
    GetVersionExA(&v);
    lib = LoadLibraryA("CTL3D32.DLL");
    GetModuleFileNameA(lib, path, sizeof path);
    put("CTL3D32 %s, %s, GetVersion %08lX, sys colors 5 %06lX 15 %06lX 16 %06lX 20 %06lX",
        lib ? "loaded" : "missing", path, GetVersion(), GetSysColor(5),
        GetSysColor(15), GetSysColor(16), GetSysColor(20));
    reg = (H)f("Ctl3dRegister");
    unreg = (H)f("Ctl3dUnregister");
    autos = (H)f("Ctl3dAutoSubclass");
    isauto = (H)f("Ctl3dIsAutoSubclass");
    ver = (void *)f("Ctl3dGetVer");
    enabled = (void *)f("Ctl3dEnabled");
    change = (void *)f("Ctl3dColorChange");
    dlg_ = (void *)f("Ctl3dSubclassDlg");
    dlg_ex = (void *)f("Ctl3dSubclassDlgEx");
    ctl = (void *)f("Ctl3dSubclassCtl");
    color = (void *)f("Ctl3dCtlColorEx");
    frame = (void *)f("Ctl3dDlgFramePaint");
    put("Ctl3dGetVer %04X", ver());
    put("before Ctl3dRegister: Ctl3dEnabled %d Ctl3dAutoSubclass %d "
        "Ctl3dIsAutoSubclass %d Ctl3dColorChange %d",
        enabled(), autos(i), ((BOOL(WINAPI *)(void))isauto)(), change());
    show("no Ctl3d", 0, 0);
    put("Ctl3dUnregister %d", unreg(i));
    put("Ctl3dRegister %d", reg(i));
    put("again %d", reg(i));
    put("Ctl3dEnabled %d Ctl3dIsAutoSubclass %d Ctl3dColorChange %d", enabled(),
        ((BOOL(WINAPI *)(void))isauto)(), change());
    show("registered", 0, 0);
    show("Ctl3dSubclassDlg", 1, 0);
    show("Ctl3dSubclassDlgEx", 2, 0);
    show("Ctl3dSubclassDlgEx 38h", 3, 0);
    show("Ctl3dSubclassDlg, DS_3DLOOK", 1, 4);
    show("Ctl3dSubclassCtl", 4, 0);
    shapes = 1;
    show("shapes: none, DS_MODALFRAME", 0, 0x80);
    show("shapes: Ctl3dSubclassDlg, DS_MODALFRAME", 1, 0x80);
    show("shapes: Ctl3dSubclassDlgEx, DS_MODALFRAME", 2, 0x80);
    show("shapes: Ctl3dDlgFramePaint, DS_MODALFRAME", 6, 0x80);
    show("shapes: Ctl3dDlgFramePaint, DS_3DLOOK, DS_MODALFRAME", 6, 0x84);
    shapes = 0;
    show("Ctl3dCtlColorEx", 5, 0);
    put("Ctl3dAutoSubclass %d", autos(i));
    put("again %d", autos(i));
    put("Ctl3dIsAutoSubclass %d", ((BOOL(WINAPI *)(void))isauto)());
    show("auto subclassing", 0, 0);
    show("auto subclassing, DS_3DLOOK", 0, 4);
    put("Ctl3dUnregister %d", unreg(i));
    put("again %d", unreg(i));
    put("third %d", unreg(i));
    put("Ctl3dEnabled %d", enabled());
    FreeLibrary(lib);
    if (!*line) {
        STARTUPINFOA si = {sizeof si};
        PROCESS_INFORMATION pi;
        char cmd[] = "C:\\PRB\\CTL3D310.EXE again";
        if (CreateProcessA(0, cmd, 0, 0, 0, 0, 0, 0, &si, &pi))
            WaitForSingleObject(pi.hProcess, INFINITE);
        put("done");
    }
    return 0;
}
