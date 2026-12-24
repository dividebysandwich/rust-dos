/* PSHCLOSE.EXE: what the owner of a modal property sheet gets, and in
   what order, as the sheet closes on Windows 98 SE. Writes
   C:\PSHCLOSE\PSHCLOSE.TXT. Built without the C runtime (build.sh). */
#include <windows.h>
#include <prsht.h>
#include <commctrl.h>

#define WM_GO (WM_APP + 1)

/* How a case ends its sheet. */
enum { BY_CLICK, BY_PRESS, BY_CLOSE, BY_SC_CLOSE, BY_QUIT, BY_DESTROY };

static HANDLE log_file;
static HWND owner, child, field, popup, inner, other, sheet, page;
static WNDPROC sheet_proc;
static int how, button, refuse_create, quiet;
/* What the page does before it ends the sheet, and what it refuses once. */
static HWND activate_first, destroy_first;
static int cancel_to_close, refuse_finish, refuse_cancel;
/* Whether the sheet is a wizard, and whether its parent is the desktop. */
static int wizard, desktop_parent;
/* How many pages the sheet has. With three, the second is visited and the
   third isn't, and each notification says which page got it. */
static int pages = 1;
/* A message box on PSN_WIZFINISH, another program in front as the sheet
   closes, and no DefWindowProc for WM_ACTIVATE. */
static int finish_box, front, show_front, swallow_activate;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log_file, line, n, &w, 0);
}

static const char *name(HWND w)
{
    if (w == 0)
        return "0";
    if (w == owner)
        return "owner";
    if (w == child)
        return "child";
    if (w == field)
        return "field";
    if (w == popup)
        return "popup";
    if (w == inner)
        return "inner";
    if (w == other)
        return "other";
    if (w == sheet)
        return "sheet";
    if (w == page)
        return "page";
    if (page && GetParent(w) == page)
        return "the page's button";
    if (sheet && IsChild(sheet, w))
        switch (GetDlgCtrlID(w)) {
        case IDOK:
            return "OK";
        case IDCANCEL:
            return "Cancel";
        default:
            return "a control";
        }
    return "unknown";
}

/* One line: what happened, then the state it happened in. */
static void event(const char *who, const char *what)
{
    if (quiet)
        return;
    put("  %s %s", who, what);
    put(" | active %s,", name(GetActiveWindow()));
    put(" focus %s,", name(GetFocus()));
    if (show_front)
        put(" foreground %s,", name(GetForegroundWindow()));
    put(" owner %s,", IsWindowEnabled(owner) ? "enabled" : "disabled");
    if (child)
        put(" child %s,", IsWindowEnabled(child) ? "enabled" : "disabled");
    if (popup)
        put(" popup %s,", IsWindowEnabled(popup) ? "enabled" : "disabled");
    if (sheet == 0 || !IsWindow(sheet))
        put(" no sheet\r\n");
    else
        put(" sheet %s\r\n", IsWindowVisible(sheet) ? "visible" : "hidden");
}

static void watch(const char *who, UINT m, WPARAM w, LPARAM l)
{
    char t[128];
    switch (m) {
    case WM_ENABLE:
        wsprintfA(t, "WM_ENABLE %d", (int)w);
        break;
    case WM_ACTIVATEAPP:
        wsprintfA(t, "WM_ACTIVATEAPP %d", (int)w);
        break;
    case WM_NCACTIVATE:
        wsprintfA(t, "WM_NCACTIVATE %d", (int)w);
        break;
    case WM_ACTIVATE:
        wsprintfA(t, "WM_ACTIVATE %d %s", (int)LOWORD(w), name((HWND)l));
        break;
    case WM_SETFOCUS:
        wsprintfA(t, "WM_SETFOCUS from %s", name((HWND)w));
        break;
    case WM_KILLFOCUS:
        wsprintfA(t, "WM_KILLFOCUS to %s", name((HWND)w));
        break;
    case WM_SHOWWINDOW:
        wsprintfA(t, "WM_SHOWWINDOW %d %d", (int)w, (int)l);
        break;
    case WM_WINDOWPOSCHANGING:
        wsprintfA(t, "WM_WINDOWPOSCHANGING %04X", ((WINDOWPOS *)l)->flags);
        break;
    case WM_WINDOWPOSCHANGED:
        wsprintfA(t, "WM_WINDOWPOSCHANGED %04X", ((WINDOWPOS *)l)->flags);
        break;
    case WM_CANCELMODE:
        wsprintfA(t, "WM_CANCELMODE");
        break;
    case WM_CLOSE:
        wsprintfA(t, "WM_CLOSE");
        break;
    case WM_DESTROY:
        wsprintfA(t, "WM_DESTROY");
        break;
    case WM_NCDESTROY:
        wsprintfA(t, "WM_NCDESTROY");
        break;
    default:
        return;
    }
    event(who, t);
}

/* Whether Alt's release is under test: the command that opens the menu is
   logged, and goes no further. */
static int alt_test;

static LRESULT CALLBACK main_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (swallow_activate && m == WM_ACTIVATE) {
        watch(name(h), m, w, l);
        return 0;
    }
    if (alt_test && m == WM_SYSCOMMAND) {
        put("  %s WM_SYSCOMMAND %04X\r\n", name(h), (int)w);
        return 0;
    }
    if (h == owner || h == child || h == field || h == popup || h == inner || h == other)
        watch(name(h), m, w, l);
    return DefWindowProcA(h, m, w, l);
}

static LRESULT CALLBACK sheet_sub(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_COMMAND)
        put("  sheet WM_COMMAND %d\r\n", (int)LOWORD(w));
    watch("sheet", m, w, l);
    return CallWindowProcA(sheet_proc, h, m, w, l);
}

/* HCBT_DESTROYWND comes as DestroyWindow starts, before it changes
   anything. */
static LRESULT CALLBACK cbt(int code, WPARAM w, LPARAM l)
{
    if (code == HCBT_DESTROYWND && sheet && (HWND)w == sheet)
        event("hook", "DestroyWindow(sheet)");
    if (code == HCBT_ACTIVATE && !quiet)
        put("  hook activates %s\r\n", name((HWND)w));
    if (code == HCBT_SETFOCUS && !quiet)
        put("  hook gives the focus to %s\r\n", name((HWND)w));
    if (code == HCBT_CREATEWND && refuse_create) {
        /* The first window made in PropertySheet: the sheet. */
        refuse_create = 0;
        event("hook", "refuses the sheet's window");
        return 1;
    }
    return CallNextHookEx(0, code, w, l);
}

static int CALLBACK sheet_callback(HWND h, UINT m, LPARAM l)
{
    if (m == PSCB_PRECREATE)
        event("callback", "PSCB_PRECREATE");
    if (m == PSCB_INITIALIZED) {
        sheet = h;
        sheet_proc = (WNDPROC)SetWindowLongA(h, GWL_WNDPROC, (LONG)sheet_sub);
        event("callback", "PSCB_INITIALIZED");
        if (desktop_parent)
            put("  the desktop window is %s\r\n",
                IsWindowEnabled(GetDesktopWindow()) ? "enabled" : "disabled");
    }
    return 0;
}

/* Clicks the box's button, half a second after it opens. */
static void CALLBACK press_box(HWND h, UINT m, UINT_PTR id, DWORD t)
{
    HWND b = FindWindowA("#32770", "Box");
    if (b == 0)
        return;
    KillTimer(0, id);
    event("box", "is open");
    PostMessageA(FindWindowExA(b, 0, "Button", 0), BM_CLICK, 0, 0);
}

static int going;

static int pump(int ms);

static BOOL CALLBACK page_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (pages > 1 && m == WM_NOTIFY && !quiet) {
        int c = (int)((NMHDR *)l)->code;
        MSG q;
        if (c == PSN_RESET || c == PSN_QUERYCANCEL || c == PSN_SETACTIVE)
            put("  page %d gets %s, WM_QUIT %s\r\n", (int)GetWindowLongA(h, DWL_USER),
                c == PSN_RESET ? "PSN_RESET" : c == PSN_SETACTIVE ? "PSN_SETACTIVE"
                                                                  : "PSN_QUERYCANCEL",
                PeekMessageA(&q, 0, WM_QUIT, WM_QUIT, PM_NOREMOVE) ? "in the queue"
                                                                   : "not in the queue");
    }
    switch (m) {
    case WM_INITDIALOG:
        page = h;
        SetWindowLongA(h, DWL_USER, ((PROPSHEETPAGEA *)l)->lParam);
        SetTimer(h, 1, 20000, 0);
        return TRUE;
    case WM_TIMER:
        put("  timeout\r\n");
        PostQuitMessage(99);
        return TRUE;
    case WM_DESTROY:
        event("page", "WM_DESTROY");
        return FALSE;
    case WM_NOTIFY: {
        int code = (int)((NMHDR *)l)->code;
        SetWindowLongA(h, DWL_MSGRESULT, 0);
        if (code == PSN_SETACTIVE) {
            if (wizard)
                PropSheet_SetWizButtons(GetParent(h), PSWIZB_FINISH);
            if (!going)
                PostMessageA(h, WM_GO, 0, 0);
            going = 1;
        } else if (code == PSN_APPLY)
            event("page", ((PSHNOTIFY *)l)->lParam ? "PSN_APPLY 1" : "PSN_APPLY 0");
        else if (code == PSN_RESET)
            event("page", ((PSHNOTIFY *)l)->lParam ? "PSN_RESET 1" : "PSN_RESET 0");
        else if (code == PSN_QUERYCANCEL) {
            event("page", "PSN_QUERYCANCEL");
            if (refuse_cancel) {
                refuse_cancel = 0;
                SetWindowLongA(h, DWL_MSGRESULT, 1);
                PostMessageA(h, WM_GO, 0, 0);
            }
        }
        else if (code == PSN_KILLACTIVE)
            event("page", "PSN_KILLACTIVE");
        else if (code == PSN_WIZFINISH) {
            event("page", "PSN_WIZFINISH");
            if (finish_box) {
                finish_box = 0;
                put("  the sheet is %s\r\n", IsWindowEnabled(sheet) ? "enabled" : "disabled");
                SetTimer(0, 0, 500, press_box);
                MessageBoxA(sheet, "Text", "Box", MB_OK);
                event("page", "after the box");
                put("  the sheet is %s\r\n", IsWindowEnabled(sheet) ? "enabled" : "disabled");
            }
            if (refuse_finish) {
                refuse_finish = 0;
                SetWindowLongA(h, DWL_MSGRESULT, 1);
                PostMessageA(h, WM_GO, 0, 0);
            }
        }
        return TRUE;
    }
    case WM_GO:
        /* The second time, the sheet is on the screen and its queue is
           empty: the input is what WM_GO says. */
        if (w < 5) {
            MSG q;
            if (w == 4 || PeekMessageA(&q, 0, 0, 0, PM_NOREMOVE)) {
                Sleep(50);
            }
            PostMessageA(h, WM_GO, w + 1, 0);
            return TRUE;
        }
        if (pages > 1 && GetWindowLongA(h, DWL_USER) == 0) {
            SendMessageA(sheet, PSM_SETCURSEL, 1, 0);
            PostMessageA(page, WM_GO, 0, 0);
            return TRUE;
        }
        if (front) {
            STARTUPINFOA si = {sizeof si};
            PROCESS_INFORMATION pi;
            char me[MAX_PATH + 8];
            int i;
            front = 0;
            me[0] = '"';
            i = 1 + GetModuleFileNameA(0, me + 1, MAX_PATH);
            lstrcpyA(me + i, "\" front");
            CreateProcessA(0, me, 0, 0, FALSE, 0, 0, 0, &si, &pi);
            for (i = 0; i < 40 && FindWindowA("PshFront", 0) != GetForegroundWindow(); i++)
                pump(100);
            event("page", "has another program in front of it");
        }
        if (destroy_first) {
            event("page", "destroys the window that had the focus");
            DestroyWindow(destroy_first);
            destroy_first = 0;
        }
        if (activate_first) {
            event("page", "activates another window");
            SetActiveWindow(activate_first);
            activate_first = 0;
        }
        if (cancel_to_close == 1) {
            SendMessageA(sheet, PSM_CANCELTOCLOSE, 0, 0);
            event("page", "sent PSM_CANCELTOCLOSE");
            /* What follows may do nothing: OK ends the sheet then. */
            PostMessageA(h, WM_GO, 0, 0);
            cancel_to_close = 2;
        } else if (cancel_to_close == 3) {
            EnableWindow(GetDlgItem(sheet, IDCANCEL), FALSE);
            event("page", "disabled Cancel");
            PostMessageA(h, WM_GO, 0, 0);
            cancel_to_close = 2;
        } else if (cancel_to_close == 2) {
            cancel_to_close = 0;
            event("page", "still has its sheet");
            how = wizard ? BY_PRESS : BY_CLICK;
            button = wizard ? PSBTN_FINISH : IDOK;
        }
        event("page", "closes the sheet");
        if (how == BY_CLICK)
            PostMessageA(GetDlgItem(sheet, button), BM_CLICK, 0, 0);
        else if (how == BY_PRESS)
            PostMessageA(sheet, PSM_PRESSBUTTON, button, 0);
        else if (how == BY_CLOSE)
            PostMessageA(sheet, WM_CLOSE, 0, 0);
        else if (how == BY_SC_CLOSE)
            PostMessageA(sheet, WM_SYSCOMMAND, SC_CLOSE, 0);
        else if (how == BY_QUIT)
            PostQuitMessage(7);
        else
            DestroyWindow(sheet);
        return TRUE;
    }
    return FALSE;
}

static DWORD tmpl[64];

static DLGTEMPLATE *make(void)
{
    DLGTEMPLATE *t = (DLGTEMPLATE *)tmpl;
    WORD *p;
    t->style = WS_CHILD | WS_CAPTION | WS_DISABLED;
    t->dwExtendedStyle = 0;
    t->cdit = 1;
    t->x = t->y = 0;
    t->cx = 200;
    t->cy = 60;
    p = (WORD *)(t + 1);
    *p++ = 0; /* no menu */
    *p++ = 0; /* the dialog class */
    *p++ = 'P';
    *p++ = 0;
    p = (WORD *)(((ULONG_PTR)p + 3) & ~3);
    {
        DLGITEMTEMPLATE *it = (DLGITEMTEMPLATE *)p;
        it->style = WS_CHILD | WS_VISIBLE | WS_TABSTOP;
        it->dwExtendedStyle = 0;
        it->x = it->y = 4;
        it->cx = 60;
        it->cy = 12;
        it->id = 100;
        p = (WORD *)(it + 1);
        *p++ = 0xFFFF;
        *p++ = 0x0080;
        *p++ = 'B';
        *p++ = 0;
        *p++ = 0;
    }
    return t;
}

static DLGTEMPLATE *make_owner(void)
{
    DLGTEMPLATE *t = make();
    t->style = WS_POPUP | WS_CAPTION | WS_VISIBLE;
    return t;
}

static BOOL CALLBACK owner_dlg(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (popup)
        watch("popup", m, w, l);
    return m == WM_INITDIALOG;
}

static int pump(int ms)
{
    DWORD t = GetTickCount();
    MSG m;
    int quit = 0;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            if (m.message == WM_QUIT) {
                put("  WM_QUIT %d in the queue\r\n", (int)m.wParam);
                quit = 1;
            }
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    } while (GetTickCount() - t < (DWORD)ms);
    return quit;
}

/* 1 if the next case sends PSM_CANCELTOCLOSE first, 3 if it disables the
   Cancel button itself. */
static int to_close;

static void run(const char *what, HWND parent, DWORD flags, int how_, int button_)
{
    PROPSHEETPAGEA p[3];
    PROPSHEETHEADERA h;
    int r;
    unsigned i;
    for (i = 0; i < sizeof p; i++)
        ((char *)p)[i] = 0;
    for (i = 0; i < sizeof h; i++)
        ((char *)&h)[i] = 0;
    how = how_;
    button = button_;
    cancel_to_close = to_close;
    wizard = (flags & PSH_WIZARD) != 0;
    desktop_parent = parent == GetDesktopWindow();
    sheet = page = 0;
    going = 0;
    for (i = 0; i < 3; i++) {
        /* The pages lie one after the other by the size they give. */
        PROPSHEETPAGEA *q = (PROPSHEETPAGEA *)((char *)p + i * PROPSHEETPAGEA_V1_SIZE);
        q->dwSize = PROPSHEETPAGEA_V1_SIZE;
        q->dwFlags = PSP_DLGINDIRECT;
        q->hInstance = GetModuleHandleA(0);
        q->pResource = make();
        q->pfnDlgProc = page_proc;
        q->lParam = i;
    }
    h.dwSize = PROPSHEETHEADERA_V1_SIZE;
    h.dwFlags = PSH_PROPSHEETPAGE | PSH_USECALLBACK | PSH_NOAPPLYNOW | flags;
    h.hwndParent = parent;
    h.hInstance = GetModuleHandleA(0);
    h.pszCaption = "Sheet";
    h.nPages = pages;
    h.ppsp = p;
    h.pfnCallback = sheet_callback;
    to_close = 0;
    put("%s\r\n", what);
    event("before", "PropertySheet");
    r = PropertySheetA(&h);
    if (flags & PSH_MODELESS) {
        put("  PropertySheet returned %s\r\n", name((HWND)r));
        pump(1500);
        put("  the sheet is %s, its page %s\r\n",
            !IsWindow(sheet) ? "gone" : IsWindowEnabled(sheet) ? "enabled" : "disabled",
            name((HWND)SendMessageA(sheet, PSM_GETCURRENTPAGEHWND, 0, 0)));
        put("  PSM_GETRESULT %d\r\n", (int)SendMessageA(sheet, PSM_GETRESULT, 0, 0));
    } else
        put("  PropertySheet returned %d\r\n", r);
    event("after", "PropertySheet");
    pump(300);
    event("after", "the queue is empty");
    /* Back to the start for the next case. */
    quiet = 1;
    if (sheet && IsWindow(sheet))
        DestroyWindow(sheet);
    sheet = page = 0;
    pages = 1;
    ShowWindow(owner, SW_SHOWNORMAL);
    EnableWindow(owner, TRUE);
    if (child)
        EnableWindow(child, TRUE);
    SetForegroundWindow(owner);
    SetActiveWindow(owner);
    SetFocus(owner);
    pump(300);
    quiet = 0;
}

/* The single calls PropertySheet could be making, on a popup of the
   owner: what each looks like in the log. */
static void single(const char *what, int disabled, int call)
{
    HWND h;
    /* With the owner minimized the popup has no owner, or it would be
       hidden. */
    int minimized = disabled == 2;
    quiet = 1;
    if (minimized)
        ShowWindow(owner, SW_SHOWMINNOACTIVE);
    sheet = CreateWindowExA(0, "PshClose", "popup", WS_POPUP | WS_CAPTION | WS_VISIBLE, 60, 60,
                            150, 100, minimized ? 0 : owner, 0, GetModuleHandleA(0), 0);
    sheet_proc = (WNDPROC)SetWindowLongA(sheet, GWL_WNDPROC, (LONG)sheet_sub);
    SetActiveWindow(sheet);
    SetFocus(sheet);
    if (disabled)
        EnableWindow(owner, FALSE);
    pump(200);
    quiet = 0;
    put("%s\r\n", what);
    event("before", "the call");
    if (call == 0)
        h = SetActiveWindow(owner);
    else if (call == 1)
        h = SetFocus(owner);
    else if (call == 2)
        h = SetActiveWindow(child);
    else if (call == 3)
        h = EnableWindow(owner, TRUE) ? owner : 0;
    else if (call == 4)
        h = SetForegroundWindow(owner) ? owner : 0;
    else if (call == 5)
        h = SetActiveWindow(0);
    else if (call == 7)
        h = SetFocus(child);
    else {
        h = SetActiveWindow(owner);
        event("the owner", "is active");
        h = EnableWindow(owner, FALSE) ? owner : 0;
    }
    event("returned", name(h));
    pump(200);
    quiet = 1;
    DestroyWindow(sheet);
    sheet = 0;
    ShowWindow(owner, SW_SHOWNORMAL);
    EnableWindow(owner, TRUE);
    SetActiveWindow(owner);
    SetFocus(owner);
    pump(200);
    quiet = 0;
}

/* Whether Alt's release still asks for the menu after what comes between
   the press and the release. The messages are sent to the window with the
   focus: the owner, or its enabled child. The child is disabled in the
   cases where the owner has the focus. */
static void alt(const char *what, int child_focus, int between)
{
    HWND f = child_focus ? child : owner;
    int f10 = between == 4;
    quiet = 1;
    EnableWindow(child, child_focus || between == 5);
    SetFocus(f);
    pump(200);
    quiet = 0;
    put("%s\r\n", what);
    event("before", "Alt");
    alt_test = 1;
    if (f10)
        SendMessageA(f, WM_SYSKEYDOWN, VK_F10, 0x00440001);
    else
        SendMessageA(f, WM_SYSKEYDOWN, VK_MENU, 0x20380001);
    if (between == 1)
        EnableWindow(child, FALSE);
    else if (between == 2 || f10)
        SendMessageA(owner, WM_CANCELMODE, 0, 0);
    else if (between == 3)
        SendMessageA(child, WM_CANCELMODE, 0, 0);
    else if (between == 5) {
        SetFocus(child);
        f = child;
    } else if (between == 6) {
        /* What opening a modal dialog does. */
        quiet = 1;
        EnableWindow(owner, FALSE);
        popup = CreateWindowExA(0, "PshClose", "popup",
                                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, 60, 60, 150,
                                100, owner, 0, GetModuleHandleA(0), 0);
        SetFocus(popup);
        f = popup;
        quiet = 0;
        event("a popup", "has the focus");
    }
    if (f10)
        SendMessageA(f, WM_SYSKEYUP, VK_F10, 0xC0440001);
    else
        SendMessageA(f, WM_SYSKEYUP, VK_MENU, 0xC0380001);
    alt_test = 0;
    event("after", "Alt");
    quiet = 1;
    EnableWindow(owner, TRUE);
    if (popup) {
        DestroyWindow(popup);
        popup = 0;
    }
    EnableWindow(child, TRUE);
    SetFocus(owner);
    pump(200);
    quiet = 0;
}

/* What DefDlgProc makes of WM_CLOSE, with a Cancel button and with a
   disabled one. */
static void dialog_close(const char *what, int disabled, int id)
{
    DLGTEMPLATE *t = make_owner();
    MSG m;
    HWND h;
    /* The button's id, after the template's three words and its title. */
    ((DLGITEMTEMPLATE *)(tmpl + 7))->id = id;
    h = CreateDialogIndirectParamA(GetModuleHandleA(0), t, owner, owner_dlg, 0);
    put("%s\r\n", what);
    if (disabled)
        EnableWindow(GetDlgItem(h, IDCANCEL), FALSE);
    put("  Cancel button %s\r\n", GetDlgItem(h, IDCANCEL) ? "made" : "missing");
    pump(100);
    SendMessageA(h, WM_CLOSE, 0, 0);
    if (PeekMessageA(&m, h, WM_COMMAND, WM_COMMAND, PM_REMOVE))
        put("  posted WM_COMMAND %d\r\n", (int)m.wParam);
    else
        put("  posted no WM_COMMAND\r\n");
    DestroyWindow(h);
    pump(100);
}

/* A sheet in this thread, whose parent is the first thread's window. The
   states in the lines are of the thread that logs them. */
static DWORD WINAPI other_thread(void *unused)
{
    run("the sheet's thread", owner, 0, BY_CLICK, IDOK);
    return 0;
}

/* The other program of case 57: a window in front for six seconds. */
static void be_in_front(void)
{
    WNDCLASSA wc = {0};
    HWND h;
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "PshFront";
    RegisterClassA(&wc);
    h = CreateWindowExA(0, "PshFront", "front", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 350, 200, 200,
                        150, 0, 0, wc.hInstance, 0);
    SetForegroundWindow(h);
    pump(6000);
    DestroyWindow(h);
    ExitProcess(0);
}

static HWND window(const char *title, DWORD style, HWND parent, int x)
{
    return CreateWindowExA(0, "PshClose", title, style, x, 20, 200, 150, parent, 0,
                           GetModuleHandleA(0), 0);
}

void start(void)
{
    WNDCLASSA wc = {0};
    INITCOMMONCONTROLSEX ic = {sizeof ic, ICC_TAB_CLASSES};
    {
        const char *c = GetCommandLineA();
        int n = lstrlenA(c);
        if (n > 6 && lstrcmpA(c + n - 6, " front") == 0)
            be_in_front();
    }
    CreateDirectoryA("C:\\PSHCLOSE", 0);
    log_file = CreateFileA("C:\\PSHCLOSE\\PSHCLOSE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, 0, 0);
    InitCommonControlsEx(&ic);
    wc.lpfnWndProc = main_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "PshClose";
    wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    RegisterClassA(&wc);
    /* Windows 98 gives the foreground back to the desktop for a while
       after it starts a program from WIN.INI. */
    quiet = 1;
    pump(8000);
    owner = window("owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 20);
    SetForegroundWindow(owner);
    pump(500);
    quiet = 0;
    SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());
    put("start: foreground %s\r\n", name(GetForegroundWindow()));

    run("1: OK clicked", owner, 0, BY_CLICK, IDOK);
    run("2: OK by PSM_PRESSBUTTON", owner, 0, BY_PRESS, PSBTN_OK);
    run("3: Cancel clicked", owner, 0, BY_CLICK, IDCANCEL);
    run("4: WM_CLOSE", owner, 0, BY_CLOSE, 0);
    run("5: a wizard's Finish", owner, PSH_WIZARD, BY_PRESS, PSBTN_FINISH);
    run("6: a wizard's Cancel", owner, PSH_WIZARD, BY_CLICK, IDCANCEL);
    run("7: WM_QUIT", owner, 0, BY_QUIT, 0);
    run("8: the page destroys the sheet", owner, 0, BY_DESTROY, 0);

    EnableWindow(owner, FALSE);
    run("9: OK, the owner disabled before", owner, 0, BY_CLICK, IDOK);
    EnableWindow(owner, FALSE);
    run("10: Cancel, the owner disabled before", owner, 0, BY_CLICK, IDCANCEL);
    run("11: OK, no owner", 0, 0, BY_CLICK, IDOK);

    child = window("child", WS_CHILD | WS_VISIBLE, owner, 5);
    run("12: OK, a child window as hwndParent", child, 0, BY_CLICK, IDOK);
    EnableWindow(child, FALSE);
    run("13: OK, a disabled child window as hwndParent", child, 0, BY_CLICK, IDOK);
    DestroyWindow(child);
    child = 0;

    refuse_create = 1;
    run("14: the sheet's window isn't made", owner, 0, BY_CLICK, IDOK);
    refuse_create = 0;
    EnableWindow(owner, FALSE);
    refuse_create = 1;
    run("15: the sheet's window isn't made, the owner disabled before", owner, 0,
        BY_CLICK, IDOK);
    refuse_create = 0;

    quiet = 1;
    other = window("other", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 300);
    SetActiveWindow(owner);
    pump(300);
    quiet = 0;
    run("16: OK, the program has another window", owner, 0, BY_CLICK, IDOK);
    EnableWindow(owner, FALSE);
    run("17: OK, another window, the owner disabled before", owner, 0, BY_CLICK, IDOK);

    quiet = 1;
    SetActiveWindow(other);
    SetFocus(other);
    quiet = 0;
    run("18: OK, another window had the focus", owner, 0, BY_CLICK, IDOK);
    EnableWindow(owner, FALSE);
    SetActiveWindow(other);
    SetFocus(other);
    run("19: OK, another window had the focus, the owner disabled before", owner, 0,
        BY_CLICK, IDOK);
    activate_first = other;
    run("20: OK, another window active as the sheet closes", owner, 0, BY_PRESS, PSBTN_OK);
    EnableWindow(owner, FALSE);
    activate_first = other;
    run("21: OK, another window active as the sheet closes, the owner disabled before", owner,
        0, BY_PRESS, PSBTN_OK);
    EnableWindow(owner, FALSE);
    run("22: OK, no owner, no focus before", 0, 0, BY_CLICK, IDOK);

    quiet = 1;
    field = window("field", WS_CHILD | WS_VISIBLE, owner, 5);
    SetFocus(field);
    quiet = 0;
    run("23: OK, a child of the owner had the focus", owner, 0, BY_CLICK, IDOK);
    SetFocus(field);
    run("24: the page destroys the sheet, a child of the owner had the focus", owner, 0,
        BY_DESTROY, 0);
    SetFocus(field);
    destroy_first = field;
    run("25: OK, the window that had the focus is gone", owner, 0, BY_CLICK, IDOK);
    field = 0;

    quiet = 1;
    popup = window("popup", WS_POPUP | WS_CAPTION | WS_VISIBLE, owner, 60);
    SetActiveWindow(popup);
    SetFocus(popup);
    pump(200);
    quiet = 0;
    run("26: OK, a popup of the owner as hwndParent", popup, 0, BY_CLICK, IDOK);
    quiet = 1;
    EnableWindow(popup, TRUE);
    inner = window("inner", WS_CHILD | WS_VISIBLE, popup, 5);
    SetActiveWindow(popup);
    SetFocus(inner);
    pump(200);
    quiet = 0;
    run("27: OK, a child of the popup as hwndParent", inner, 0, BY_CLICK, IDOK);
    quiet = 1;
    DestroyWindow(popup);
    popup = inner = 0;
    EnableWindow(owner, TRUE);
    SetActiveWindow(owner);
    SetFocus(owner);
    pump(200);
    quiet = 0;

    refuse_finish = 1;
    run("28: a wizard's Finish, refused once", owner, PSH_WIZARD, BY_PRESS, PSBTN_FINISH);
    refuse_finish = 1;
    run("29: a wizard's Finish clicked, refused once", owner, PSH_WIZARD, BY_CLICK, 12325);

    run("30: the sheet's own close box", owner, 0, BY_SC_CLOSE, 0);
    refuse_cancel = 1;
    run("31: WM_CLOSE, refused once", owner, 0, BY_CLOSE, 0);
    to_close = 1;
    run("32: WM_CLOSE after PSM_CANCELTOCLOSE", owner, 0, BY_CLOSE, 0);
    run("33: modeless, OK", owner, PSH_MODELESS, BY_CLICK, IDOK);
    run("34: modeless, WM_CLOSE", owner, PSH_MODELESS, BY_CLOSE, 0);
    run("35: a modeless wizard's Finish", owner, PSH_MODELESS | PSH_WIZARD, BY_PRESS,
        PSBTN_FINISH);
    refuse_finish = 1;
    run("36: a modeless wizard's Finish, refused once", owner, PSH_MODELESS | PSH_WIZARD,
        BY_PRESS, PSBTN_FINISH);

    to_close = 1;
    run("39: the sheet's own close box after PSM_CANCELTOCLOSE", owner, 0, BY_SC_CLOSE, 0);
    to_close = 3;
    run("42: the sheet's own close box, Cancel disabled by the program", owner, 0, BY_SC_CLOSE,
        0);
    run("40: modeless, its close box", owner, PSH_MODELESS, BY_SC_CLOSE, 0);
    run("41: OK, the desktop window as hwndParent", GetDesktopWindow(), 0, BY_CLICK, IDOK);

    /* A dialog as the owner, its button with the focus. */
    quiet = 1;
    popup = CreateDialogIndirectParamA(GetModuleHandleA(0), make_owner(), owner, owner_dlg, 0);
    inner = GetDlgItem(popup, 100);
    SetActiveWindow(popup);
    SetFocus(inner);
    pump(200);
    quiet = 0;
    run("37: OK, a dialog as the owner, its button had the focus", popup, 0, BY_CLICK, IDOK);
    quiet = 1;
    EnableWindow(popup, FALSE);
    SetActiveWindow(popup);
    pump(200);
    quiet = 0;
    run("38: OK, a dialog as the owner, disabled before", popup, 0, BY_CLICK, IDOK);
    quiet = 1;
    DestroyWindow(popup);
    popup = inner = 0;
    SetActiveWindow(owner);
    SetFocus(owner);
    pump(200);

    DestroyWindow(other);
    other = 0;
    child = window("child", WS_CHILD | WS_VISIBLE, owner, 5);
    SetActiveWindow(owner);
    pump(200);
    quiet = 0;
    single("S1: SetActiveWindow(owner), the owner disabled", 1, 0);
    single("S2: SetActiveWindow(owner)", 0, 0);
    single("S3: SetFocus(owner)", 0, 1);
    single("S4: SetFocus(owner), the owner disabled", 1, 1);
    single("S5: SetActiveWindow(child)", 0, 2);
    single("S6: SetActiveWindow(child), the owner disabled", 1, 2);
    single("S7: EnableWindow(owner, TRUE)", 1, 3);
    single("S8: SetForegroundWindow(owner), the owner disabled", 1, 4);
    single("S9: SetActiveWindow(0)", 0, 5);
    single("S12: EnableWindow(owner, FALSE), the owner disabled and with the focus", 1, 6);
    alt("S13: Alt", 0, 0);
    alt("S14: Alt, a disabled child disabled again before its release", 0, 1);
    alt("S15: Alt, WM_CANCELMODE to the window with the focus", 0, 2);
    alt("S16: Alt, WM_CANCELMODE to a child, its parent with the focus", 0, 3);
    alt("S17: Alt, WM_CANCELMODE to the parent of the window with the focus", 1, 2);
    alt("S18: F10, WM_CANCELMODE to the window with the focus", 0, 4);
    alt("S25: Alt, released in a child that got the focus", 0, 5);
    alt("S26: Alt, released in a popup that got the focus, the owner disabled", 0, 6);

    swallow_activate = 1;
    single("S19: SetActiveWindow(owner), the owner disabled, its WM_ACTIVATE not passed on", 1,
           0);
    single("S20: SetForegroundWindow(owner), the owner disabled, its WM_ACTIVATE not passed on",
           1, 4);
    single("S21: SetActiveWindow(owner), its WM_ACTIVATE not passed on", 0, 0);
    swallow_activate = 0;
    single("S22: SetActiveWindow(owner), the owner disabled and minimized", 2, 0);
    single("S23: SetForegroundWindow(owner), the owner disabled and minimized", 2, 4);
    single("S24: SetFocus(child), the owner disabled", 1, 7);

    pages = 3;
    run("43: WM_QUIT, three pages, two of them visited", owner, 0, BY_QUIT, 0);
    pages = 3;
    run("44: Cancel, three pages, two of them visited", owner, 0, BY_CLICK, IDCANCEL);
    run("45: a wizard's own close box", owner, PSH_WIZARD, BY_SC_CLOSE, 0);
    run("46: WM_CLOSE to a wizard", owner, PSH_WIZARD, BY_CLOSE, 0);
    to_close = 1;
    run("47: a wizard's own close box after PSM_CANCELTOCLOSE", owner, PSH_WIZARD, BY_SC_CLOSE,
        0);
    to_close = 1;
    run("48: WM_CLOSE to a wizard after PSM_CANCELTOCLOSE", owner, PSH_WIZARD, BY_CLOSE, 0);
    to_close = 1;
    run("49: modeless, its close box after PSM_CANCELTOCLOSE", owner, PSH_MODELESS, BY_SC_CLOSE,
        0);
    to_close = 3;
    run("50: modeless, its close box, Cancel disabled by the program", owner, PSH_MODELESS,
        BY_SC_CLOSE, 0);
    finish_box = 1;
    run("51: a wizard's Finish with a message box", owner, PSH_WIZARD, BY_PRESS, PSBTN_FINISH);
    quiet = 1;
    SetFocus(child);
    EnableWindow(owner, FALSE);
    quiet = 0;
    run("52: OK, a child of the owner had the focus, the owner disabled before", owner, 0,
        BY_CLICK, IDOK);
    quiet = 1;
    ShowWindow(owner, SW_HIDE);
    pump(200);
    quiet = 0;
    run("53: OK, the owner hidden", owner, 0, BY_CLICK, IDOK);
    quiet = 1;
    other = window("other", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 300);
    ShowWindow(owner, SW_HIDE);
    SetActiveWindow(other);
    pump(200);
    quiet = 0;
    run("54: OK, the owner hidden, the program has another window", owner, 0, BY_CLICK, IDOK);
    quiet = 1;
    ShowWindow(owner, SW_SHOWMINNOACTIVE);
    SetActiveWindow(other);
    pump(200);
    quiet = 0;
    run("55: OK, the owner minimized, the program has another window", owner, 0, BY_CLICK,
        IDOK);
    quiet = 1;
    DestroyWindow(other);
    other = 0;
    ShowWindow(owner, SW_SHOWMINNOACTIVE);
    pump(200);
    quiet = 0;
    run("56: OK, the owner minimized", owner, 0, BY_CLICK, IDOK);
    front = show_front = 1;
    run("57: OK, another program in front", owner, 0, BY_PRESS, PSBTN_OK);
    pump(6000);
    show_front = 0;
    quiet = 1;
    dialog_close("S10: WM_CLOSE to a dialog", 0, IDCANCEL);
    dialog_close("S11: WM_CLOSE to a dialog whose Cancel is disabled", 1, IDCANCEL);
    dialog_close("S27: WM_CLOSE to a dialog without a Cancel button", 0, 100);

    put("58: OK, the parent in another thread\r\n");
    quiet = 0;
    {
        DWORD id;
        HANDLE t = CreateThread(0, 0, other_thread, 0, 0, &id);
        int i;
        for (i = 0; i < 300 && WaitForSingleObject(t, 0) == WAIT_TIMEOUT; i++)
            pump(100);
        put("  the thread %s\r\n", i < 300 ? "ended" : "hangs");
    }

    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
