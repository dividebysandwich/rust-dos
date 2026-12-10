/* SBPRB.EXE: what Windows 98 SE repaints under a message box that
   closes over a dialog whose procedure draws over a transparent
   SS_BITMAP static through GetDC on WM_PAINT (#3715, the launcher of
   No One Lives Forever). Writes C:\SBPRB\SBPRB.TXT. Built without the C
   library (build.sh). */
#include <windows.h>

#define ID_LAUNCH 1
#define ID_QUIT 2
#define ID_ART 0x3EB
#define ID_ADVANCED 0x3EF

static HANDLE log;
static HWND dlg, art, adv, box;
static WNDPROC art_proc;
static const char *phase = "start";
static HBITMAP green;
static UINT box_timer;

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

static void put_rect(const char *what, const RECT *r)
{
    put("  %s %d,%d %d,%d\r\n", what, r->left, r->top, r->right, r->bottom);
}

/* The screen rectangle of a window. */
static void put_window(const char *what, HWND h)
{
    RECT r;
    GetWindowRect(h, &r);
    put_rect(what, &r);
}

/* The art's pixels on the screen, a grid of 8 by 6: G for the static's
   green, R for the dialog procedure's red, ? for anything else. */
static void sample(const char *when)
{
    RECT r;
    HDC dc = GetDC(0);
    int x, y, g = 0, red = 0, other = 0;
    char row[16];
    GetWindowRect(art, &r);
    put("pixels %s (phase %s)\r\n", when, phase);
    for (y = 0; y < 6; y++) {
        for (x = 0; x < 8; x++) {
            COLORREF c = GetPixel(dc, r.left + 4 + x * (r.right - r.left - 8) / 7,
                                  r.top + 4 + y * (r.bottom - r.top - 8) / 5);
            c &= 0xFFFFFF;
            if (c == RGB(0, 255, 0)) {
                row[x] = 'G';
                g++;
            } else if (c == RGB(255, 0, 0)) {
                row[x] = 'R';
                red++;
            } else {
                row[x] = '?';
                other++;
            }
        }
        row[8] = 0;
        put("  %s\r\n", row);
    }
    put("  green %d red %d other %d\r\n", g, red, other);
    ReleaseDC(0, dc);
}

/* Finds the message box: the thread's other visible dialog. */
static BOOL CALLBACK find_box(HWND h, LPARAM l)
{
    char cls[16];
    if (h != dlg && IsWindowVisible(h) && GetClassNameA(h, cls, sizeof cls) &&
        lstrcmpA(cls, "#32770") == 0) {
        box = h;
        return FALSE;
    }
    return TRUE;
}

/* Logs a message `m` to `who` with its update region's bounds, and
   whether another dialog of the thread (a message box) is visible. */
static void put_update(const char *who, HWND h, UINT m)
{
    RECT r;
    HWND kept = box;
    const char *shown;
    box = 0;
    EnumThreadWindows(GetCurrentThreadId(), find_box, 0);
    shown = box ? ", a box is visible" : "";
    box = kept;
    if (GetUpdateRect(h, &r, FALSE))
        put("%s: %s %04X update %d,%d %d,%d%s\r\n", phase, who, m, r.left, r.top, r.right,
            r.bottom, shown);
    else
        put("%s: %s %04X no update%s\r\n", phase, who, m, shown);
}

/* The update regions' bounds of the dialog and its controls, before
   anything paints them. */
static void put_updates(const char *when)
{
    static const int ids[] = {0, ID_LAUNCH, ID_ADVANCED, ID_QUIT, ID_ART};
    static const char *const names[] = {"dialog", "launch", "advanced", "quit", "art"};
    int i;
    put("updates %s:\r\n", when);
    for (i = 0; i < 5; i++) {
        HWND h = ids[i] ? GetDlgItem(dlg, ids[i]) : dlg;
        RECT r;
        if (GetUpdateRect(h, &r, FALSE))
            put("  %s %d,%d %d,%d\r\n", names[i], r.left, r.top, r.right, r.bottom);
        else
            put("  %s none\r\n", names[i]);
    }
}

static LRESULT CALLBACK art_sub(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_PAINT)
        put_update("art", h, m);
    return CallWindowProcA(art_proc, h, m, w, l);
}

/* The buttons' own procedures, and what each logs. */
static HWND buttons[3];
static const char *name_of(HWND h);
static WNDPROC button_procs[3];
static const char *const button_names[3] = {"launch", "advanced", "quit"};

static LRESULT CALLBACK button_sub(HWND h, UINT m, WPARAM w, LPARAM l)
{
    int i = 0;
    while (i < 2 && buttons[i] != h)
        i++;
    if (m == WM_PAINT || m == WM_KILLFOCUS || m == WM_SETFOCUS || m == BM_SETSTYLE)
        put_update(button_names[i], h, m);
    if (m == WM_CANCELMODE)
        put("%s: %s 001F\r\n", phase, button_names[i]);
    if (m == WM_KILLFOCUS)
        put("%s: %s loses the focus to %s, the dialog %s\r\n", phase, button_names[i],
            name_of((HWND)w), IsWindowEnabled(GetParent(h)) ? "enabled" : "disabled");
    return CallWindowProcA(button_procs[i], h, m, w, l);
}

/* Closes the message box, as a click on its OK button would. */
static void CALLBACK close_box(HWND h, UINT m, UINT_PTR id, DWORD t)
{
    HWND ok;
    KillTimer(0, box_timer);
    box = 0;
    EnumThreadWindows(GetCurrentThreadId(), find_box, 0);
    put("box up: box %s, active is %s\r\n", box ? "found" : "missing",
        GetActiveWindow() == box ? "the box" : "another");
    put_window("box", box);
    put_window("dialog", dlg);
    put_window("art", art);
    put_window("advanced", adv);
    {
        RECT b, a, i;
        GetWindowRect(box, &b);
        GetWindowRect(adv, &a);
        put("box covers the advanced button: %s\r\n",
            IntersectRect(&i, &b, &a) ? "yes" : "no");
        GetWindowRect(art, &a);
        put("box covers the art: %s\r\n", IntersectRect(&i, &b, &a) ? "yes" : "no");
    }
    sample("under the box");
    put_updates("under the box");
    ok = GetDlgItem(box, IDOK);
    put("box's OK %s\r\n", ok ? "found" : "missing");
    phase = "box closing";
    SendMessageA(ok, BM_CLICK, 0, 0);
}

/* The second message box: invalidate the dialog under it, without
   RDW_ALLCHILDREN, over the Quit button and 8 pixels of bare background
   around it, let both paint under the box, then close it. */
static void CALLBACK close_box2(HWND h, UINT m, UINT_PTR id, DWORD t)
{
    static int ticks;
    KillTimer(0, box_timer);
    if (ticks++ == 0) {
        RECT r, b, i;
        HWND quit = GetDlgItem(dlg, ID_QUIT);
        GetWindowRect(quit, &r);
        InflateRect(&r, 8, 8);
        box = 0;
        EnumThreadWindows(GetCurrentThreadId(), find_box, 0);
        put("box 2 up: box %s\r\n", box ? "found" : "missing");
        put_window("box", box);
        put_window("quit", quit);
        GetWindowRect(box, &b);
        put("box 2 covers the quit button and 8 pixels around it: %s\r\n",
            IntersectRect(&i, &b, &r) && EqualRect(&i, &r) ? "yes" : "no");
        MapWindowPoints(0, dlg, (POINT *)&r, 2);
        phase = "box 2 invalidated";
        InvalidateRect(dlg, &r, FALSE);
        put_updates("as the dialog is invalidated under box 2");
        box_timer = SetTimer(0, 0, 1000, close_box2);
        return;
    }
    put_updates("under box 2, painted");
    phase = "box 2 closing";
    SendMessageA(GetDlgItem(box, IDOK), BM_CLICK, 0, 0);
}

/* The second dialog, which the launcher opens as the message box closes
   (its Advanced dialog). */
static INT_PTR CALLBACK second_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_INITDIALOG) {
        phase = "second up";
        SetWindowPos(h, 0, GetSystemMetrics(SM_CXSCREEN) / 2 - 228, 50, 456, 380,
                     SWP_NOZORDER);
        SetTimer(h, 3, 1500, 0);
        return TRUE;
    }
    if (m == WM_TIMER && w == 3) {
        KillTimer(h, 3);
        sample("under the second dialog");
        phase = "second closing";
        EndDialog(h, 0);
        return TRUE;
    }
    return FALSE;
}

static DWORD tmpl_words[32];
#define tmpl ((WORD *)tmpl_words)

/* A dialog template with no controls, at 0,0, 100 by 100 units. */
static DLGTEMPLATE *make_template(DWORD style)
{
    DLGTEMPLATE *t = (DLGTEMPLATE *)tmpl;
    t->style = style;
    t->dwExtendedStyle = 0;
    t->cdit = 0;
    t->x = 0;
    t->y = 0;
    t->cx = 100;
    t->cy = 100;
    tmpl[9] = 0;  /* no menu */
    tmpl[10] = 0; /* the dialog class */
    tmpl[11] = 0; /* no title */
    return t;
}

/* The name of a window the probe knows, for the focus lines. */
static const char *name_of(HWND h)
{
    int i;
    if (h == 0)
        return "none";
    for (i = 0; i < 3; i++)
        if (buttons[i] == h)
            return button_names[i];
    return "other";
}

static INT_PTR CALLBACK main_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    /* Where the focus is as the dialog is disabled, enabled, activated
       and deactivated, and whether it gets WM_CANCELMODE. */
    if (m == WM_ACTIVATE || m == WM_ENABLE || m == WM_CANCELMODE)
        put("%s: dialog %04X %d, focus %s\r\n", phase, m, (int)(w & 0xFFFF),
            name_of(GetFocus()));
    switch (m) {
    case WM_INITDIALOG: {
        HINSTANCE inst = GetModuleHandleA(0);
        HWND welcome;
        int i;
        HDC sdc, mdc;
        HBRUSH b;
        RECT r = {0, 0, 320, 160};
        int cx = GetSystemMetrics(SM_CXSCREEN), cy = GetSystemMetrics(SM_CYSCREEN);
        dlg = h;
        SetWindowTextA(h, "Probe");
        CreateWindowExA(WS_EX_NOPARENTNOTIFY, "BUTTON", "Launch",
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON, 11, 200, 105, 26,
                        h, (HMENU)ID_LAUNCH, inst, 0);
        adv = CreateWindowExA(WS_EX_NOPARENTNOTIFY, "BUTTON", "Advanced...",
                              WS_CHILD | WS_VISIBLE | WS_TABSTOP, 227, 200, 93, 26, h,
                              (HMENU)ID_ADVANCED, inst, 0);
        CreateWindowExA(WS_EX_NOPARENTNOTIFY, "BUTTON", "Quit",
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP, 227, 240, 72, 26, h,
                        (HMENU)ID_QUIT, inst, 0);
        art = CreateWindowExA(WS_EX_NOPARENTNOTIFY | WS_EX_TRANSPARENT, "STATIC", "",
                              WS_CHILD | WS_VISIBLE | SS_BITMAP | SS_CENTERIMAGE |
                                  SS_REALSIZEIMAGE,
                              48, 13, 321, 161, h, (HMENU)ID_ART, inst, 0);
        sdc = GetDC(0);
        green = CreateCompatibleBitmap(sdc, 320, 160);
        mdc = CreateCompatibleDC(sdc);
        SelectObject(mdc, green);
        b = CreateSolidBrush(RGB(0, 255, 0));
        FillRect(mdc, &r, b);
        DeleteObject(b);
        DeleteDC(mdc);
        put("screen %dx%d, %d bits a pixel, palette %s\r\n", cx, cy,
            GetDeviceCaps(sdc, BITSPIXEL) * GetDeviceCaps(sdc, PLANES),
            GetDeviceCaps(sdc, RASTERCAPS) & RC_PALETTE ? "yes" : "no");
        ReleaseDC(0, sdc);
        SendMessageA(art, STM_SETIMAGE, IMAGE_BITMAP, (LPARAM)green);
        art_proc = (WNDPROC)SetWindowLongA(art, GWL_WNDPROC, (LONG)art_sub);
        buttons[0] = GetDlgItem(h, ID_LAUNCH);
        buttons[1] = adv;
        buttons[2] = GetDlgItem(h, ID_QUIT);
        for (i = 0; i < 3; i++)
            button_procs[i] =
                (WNDPROC)SetWindowLongA(buttons[i], GWL_WNDPROC, (LONG)button_sub);
        SetWindowPos(h, 0, cx / 2 - 210, cy / 2 - 240, 420, 491, SWP_NOZORDER);
        /* The first start of the kept image shows Windows' welcome
           window, which would cover the probe's. */
        welcome = FindWindowA(0, "Welcome to Windows 98");
        put("welcome window %s\r\n", welcome ? "closed" : "not there");
        if (welcome)
            PostMessageA(welcome, WM_CLOSE, 0, 0);
        SetTimer(h, 1, 3000, 0);
        return TRUE;
    }
    case WM_PAINT: {
        /* As the launcher does: draw another picture over the art through
           GetDC, and let the dialog manager validate the dialog. */
        HDC dc;
        RECT r;
        HBRUSH b = CreateSolidBrush(RGB(255, 0, 0));
        put_update("dialog", h, m);
        GetWindowRect(art, &r);
        MapWindowPoints(0, h, (POINT *)&r, 2);
        dc = GetDC(h);
        FillRect(dc, &r, b);
        ReleaseDC(h, dc);
        DeleteObject(b);
        return FALSE;
    }
    case WM_TIMER:
        if (w == 1) {
            static int tries;
            HWND welcome = FindWindowA(0, "Welcome to Windows 98");
            if (welcome && ++tries < 10) {
                put("welcome window closed\r\n");
                PostMessageA(welcome, WM_CLOSE, 0, 0);
                return TRUE;
            }
            KillTimer(h, 1);
            SetForegroundWindow(h);
            put("active at the start is %s, foreground %s\r\n",
                GetActiveWindow() == h ? "the dialog" : "another",
                GetForegroundWindow() == h ? "the dialog" : "another");
            sample("at the start");
            phase = "clicked";
            SendMessageA(adv, BM_CLICK, 0, 0);
            SetTimer(h, 2, 1500, 0);
        } else if (w == 2) {
            KillTimer(h, 2);
            phase = "end";
            sample("at the end");
            phase = "box 2 up";
            box_timer = SetTimer(0, 0, 1500, close_box2);
            MessageBoxA(h,
                        "WARNING! Changing the advanced options can make the program "
                        "run worse (or not at all) on your system. Please click on the "
                        "Help button to read about each advanced option before you "
                        "change it.",
                        "Advanced Options", MB_OKCANCEL | MB_ICONEXCLAMATION);
            phase = "box 2 closed";
            put_updates("as the second MessageBox returns");
            SetTimer(h, 4, 1000, 0);
        } else if (w == 4) {
            KillTimer(h, 4);
            phase = "end 2";
            put_updates("at the end");
            /* Where the focus goes as the dialog, with the focus on a
               button, is minimized and restored. */
            phase = "minimize";
            SetFocus(adv);
            put("before: focus %s, active %s\r\n", name_of(GetFocus()),
                GetActiveWindow() == h ? "the dialog" : "other");
            ShowWindow(h, SW_SHOWMINIMIZED);
            put("minimized: focus %s%s, active %s\r\n", name_of(GetFocus()),
                GetFocus() == h ? " (the dialog)" : "",
                GetActiveWindow() == h ? "the dialog" : "other");
            ShowWindow(h, SW_RESTORE);
            put("restored: focus %s%s, active %s\r\n", name_of(GetFocus()),
                GetFocus() == h ? " (the dialog)" : "",
                GetActiveWindow() == h ? "the dialog" : "other");
            EndDialog(h, 0);
        }
        return TRUE;
    case WM_COMMAND:
        if (LOWORD(w) == ID_ADVANCED) {
            int r;
            put_updates("as the message box is called");
            box_timer = SetTimer(0, 0, 1500, close_box);
            phase = "box up";
            r = MessageBoxA(h,
                            "WARNING! Changing the advanced options can make the program "
                            "run worse (or not at all) on your system. Please click on the "
                            "Help button to read about each advanced option before you "
                            "change it.",
                            "Advanced Options", MB_OKCANCEL | MB_ICONEXCLAMATION);
            phase = "box closed";
            put("MessageBox returned %d\r\n", r);
            put_updates("as MessageBox returns");
            sample("as MessageBox returns");
            DialogBoxIndirectParamA(GetModuleHandleA(0),
                                    make_template(WS_POPUP | WS_CAPTION | WS_SYSMENU |
                                                  DS_MODALFRAME),
                                    h, second_proc, 0);
            phase = "second closed";
            put("second dialog closed\r\n");
            put_updates("as the second dialog closes");
            sample("as the second dialog closes");
            return TRUE;
        }
        return FALSE;
    }
    return FALSE;
}

void start(void)
{
    CreateDirectoryA("C:\\SBPRB", 0);
    log = CreateFileA("C:\\SBPRB\\SBPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    DialogBoxIndirectParamA(GetModuleHandleA(0),
                            make_template(WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX |
                                          WS_VISIBLE),
                            0, main_proc, 0);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
