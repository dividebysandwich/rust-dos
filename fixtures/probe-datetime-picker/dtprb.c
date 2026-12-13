/* DTPRB.EXE: what Windows 98 SE's date and time picker
   (SysDateTimePick32) answers to the messages a Delphi TDateTimePicker
   sends, what it tells its parent, and the text it shows. For #4094:
   Cabela's Big Game Hunter 4 has one on a form, and stops at start when
   DTM_SETSYSTEMTIME fails. Writes C:\DTPRB\DTPRB.TXT. Built without
   the C runtime (build.cmd). */
#include <windows.h>
#include <commctrl.h>
#include <shlwapi.h>

static HANDLE log;
static HWND parent, dtp;
static char line[1024];

static void put(const char *fmt, ...)
{
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *p, int n)
{
    volatile char *c = (volatile char *)p;
    while (n--)
        *c++ = 0;
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 2; i++) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(50);
    }
}

static void put_time(const char *what, const SYSTEMTIME *t)
{
    put("%s %04d-%02d-%02d %02d:%02d:%02d.%03d dow %d", what, t->wYear, t->wMonth,
        t->wDay, t->wHour, t->wMinute, t->wSecond, t->wMilliseconds, t->wDayOfWeek);
}

static LRESULT CALLBACK parent_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (dtp && m == WM_NOTIFY && ((NMHDR *)l)->hwndFrom == dtp) {
        NMHDR *n = (NMHDR *)l;
        put("    parent: WM_NOTIFY id %d code %d", (int)w, n->code);
        if (n->code == DTN_DATETIMECHANGE) {
            NMDATETIMECHANGE *c = (NMDATETIMECHANGE *)l;
            put(" flag %d", c->dwFlags);
            put_time(" time", &c->st);
        }
        put("\r\n");
    } else if (dtp && m == WM_COMMAND && (HWND)l == dtp) {
        put("    parent: WM_COMMAND code %04X\r\n", HIWORD(w));
    } else if (dtp && m >= WM_CTLCOLORMSGBOX && m <= WM_CTLCOLORSTATIC && (HWND)l == dtp) {
        put("    parent: WM_CTLCOLOR %04X\r\n", m);
    } else if (dtp && m == WM_PARENTNOTIFY) {
        put("    parent: WM_PARENTNOTIFY %04X\r\n", LOWORD(w));
    }
    return DefWindowProcA(h, m, w, l);
}

static void text(void)
{
    char t[128];
    int n = (int)SendMessageA(dtp, WM_GETTEXTLENGTH, 0, 0);
    t[0] = 0;
    GetWindowTextA(dtp, t, sizeof t);
    put("  text \"%s\" length %d\r\n", t, n);
}

static void get_time(void)
{
    SYSTEMTIME t;
    LRESULT r;
    zero(&t, sizeof t);
    r = SendMessageA(dtp, DTM_GETSYSTEMTIME, 0, (LPARAM)&t);
    put("  DTM_GETSYSTEMTIME = %d,", (int)r);
    put_time("", &t);
    put("\r\n");
}

static void set_time(DWORD flag, int y, int mo, int d, int h, int mi, int s, int ms)
{
    SYSTEMTIME t;
    LRESULT r;
    zero(&t, sizeof t);
    t.wYear = (WORD)y;
    t.wMonth = (WORD)mo;
    t.wDay = (WORD)d;
    t.wHour = (WORD)h;
    t.wMinute = (WORD)mi;
    t.wSecond = (WORD)s;
    t.wMilliseconds = (WORD)ms;
    t.wDayOfWeek = 0;
    SetLastError(1234);
    r = SendMessageA(dtp, DTM_SETSYSTEMTIME, flag, flag == GDT_NONE ? 0 : (LPARAM)&t);
    put("DTM_SETSYSTEMTIME(%d, %04d-%02d-%02d %02d:%02d:%02d.%03d) = %d err %d\r\n", flag, y,
        mo, d, h, mi, s, ms, (int)r, GetLastError());
    pump();
    get_time();
    text();
}

static int in_f4, timer_ran, round_no;
static UINT_PTR timer_id;

/* A key posted to the window with the focus, as the keyboard sends it. */
static void post_key(UINT vk, UINT scan)
{
    HWND f = GetFocus();
    PostMessageA(f, WM_KEYDOWN, vk, 1 | scan << 16);
    PostMessageA(f, WM_KEYUP, vk, 1 | scan << 16 | 0xC0000000);
}

static void CALLBACK calendar_timer(HWND h, UINT m, UINT_PTR id, DWORD t0)
{
    HWND mc = (HWND)SendMessageA(dtp, DTM_GETMONTHCAL, 0, 0);
    char cls[64];
    LRESULT r;
    cls[0] = 0;
    timer_ran++;
    if (!mc) {
        put("  timer %d: no calendar\r\n", timer_ran);
        KillTimer(0, id);
        return;
    }
    if (timer_ran == 1) {
        SYSTEMTIME st;
        RECT rc, pr;
        GetClassNameA(mc, cls, sizeof cls);
        put("  timer, %s F4: DTM_GETMONTHCAL = a window \"%s\"\r\n",
            in_f4 ? "inside" : "after", cls);
        zero(&st, sizeof st);
        r = SendMessageA(mc, MCM_GETCURSEL, 0, (LPARAM)&st);
        put("  MCM_GETCURSEL = %d,", (int)r);
        put_time("", &st);
        put("\r\n");
        r = SendMessageA(mc, MCM_GETCOLOR, 2, 0);
        put("  MCM_GETCOLOR(2) = %08X\r\n", (DWORD)r);
        GetWindowRect(mc, &rc);
        GetWindowRect(dtp, &pr);
        put("  calendar at %d,%d from the picker's corner, %d x %d, style %08X exstyle %08X\r\n",
            rc.left - pr.left, rc.top - pr.bottom, rc.right - rc.left, rc.bottom - rc.top,
            GetWindowLongA(mc, GWL_STYLE), GetWindowLongA(mc, GWL_EXSTYLE));
        put("  GetParent %s, owner %s, focus %s, capture %s, active %s\r\n",
            GetParent(mc) == dtp ? "the picker" : GetParent(mc) == parent ? "the dialog" : GetParent(mc) ? "another" : "none",
            GetWindow(mc, GW_OWNER) == dtp ? "the picker" : GetWindow(mc, GW_OWNER) == parent ? "the dialog" : GetWindow(mc, GW_OWNER) ? "another" : "none",
            GetFocus() == mc ? "the calendar" : GetFocus() == dtp ? "the picker" : GetFocus() ? "another" : "none",
            GetCapture() == mc ? "the calendar" : GetCapture() == dtp ? "the picker" : GetCapture() ? "another" : "none",
            GetActiveWindow() == mc ? "the calendar" : GetActiveWindow() == parent ? "the dialog" : "another");
        if (round_no == 0) {
            put("  posting Escape\r\n");
            post_key(VK_ESCAPE, 1);
        } else if (round_no >= 2) {
            MCHITTESTINFO ht;
            int x, y, found = 0;
            for (y = 0; y < rc.bottom - rc.top && !found; y += 2)
                for (x = 0; x < rc.right - rc.left && !found; x += 2) {
                    zero(&ht, sizeof ht);
                    ht.cbSize = 32; /* MCHITTESTINFO_V1_SIZE: COMCTL32 5.80 takes no other */
                    ht.pt.x = x;
                    ht.pt.y = y;
                    r = SendMessageA(mc, MCM_HITTEST, 0, (LPARAM)&ht);
                    if (ht.uHit == MCHT_CALENDARDATE && ht.st.wDay == 20) {
                        put("  MCM_HITTEST: day 20 at %d,%d, = %08X\r\n", x, y, (DWORD)r);
                        if (round_no == 2) {
                            put("  posting a click there\r\n");
                            PostMessageA(mc, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(x + 3, y + 3));
                            PostMessageA(mc, WM_LBUTTONUP, 0, MAKELPARAM(x + 3, y + 3));
                        } else {
                            /* A click through the mouse's input, as a
                               player's is, with Windows' hit testing. */
                            POINT p;
                            p.x = x + 3;
                            p.y = y + 3;
                            ClientToScreen(mc, &p);
                            put("  clicking there with the mouse\r\n");
                            SetCursorPos(p.x, p.y);
                            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                        }
                        found = 1;
                    }
                }
            if (!found)
                put("  MCM_HITTEST found no day 20\r\n");
        } else {
            put("  posting Right, Return\r\n");
            post_key(VK_RIGHT, 0x4D);
            post_key(VK_RETURN, 0x1C);
        }
    } else if (timer_ran == 2) {
        put("  timer 2: still down; posting Escape to the calendar\r\n");
        PostMessageA(mc, WM_KEYDOWN, VK_ESCAPE, 0x00010001);
    } else {
        put("  timer %d: still down; destroying it\r\n", timer_ran);
        KillTimer(0, id);
        DestroyWindow(mc);
    }
}

static void drop(int which)
{
    round_no = which;
    timer_ran = 0;
    SetFocus(dtp);
    pump();
    timer_id = SetTimer(0, 0, 500, calendar_timer);
    in_f4 = 1;
    put("F4, round %d\r\n", which);
    SendMessageA(dtp, WM_KEYDOWN, VK_F4, 0x003E0001);
    in_f4 = 0;
    KillTimer(0, timer_id);
    put("F4 came back, the timer had run %d times\r\n", timer_ran);
    pump();
    put("  DTM_GETMONTHCAL = %s\r\n", SendMessageA(dtp, DTM_GETMONTHCAL, 0, 0) ? "a window" : "null");
    get_time();
    text();
}

static void make(DWORD style, const char *name)
{
    RECT r;
    if (dtp)
        DestroyWindow(dtp);
    dtp = 0;
    pump();
    put("== create %s, style %08X\r\n", name, style);
    dtp = CreateWindowExA(0, DATETIMEPICK_CLASSA, "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                          10, 10, 186, 21, parent, (HMENU)100, GetModuleHandleA(0), 0);
    put("  handle %s\r\n", dtp ? "ok" : "null");
    if (!dtp)
        return;
    pump();
    GetClientRect(dtp, &r);
    put("  client %d x %d, style %08X exstyle %08X\r\n", r.right, r.bottom,
        GetWindowLongA(dtp, GWL_STYLE), GetWindowLongA(dtp, GWL_EXSTYLE));
    get_time();
    text();
}

void start(void)
{
    INITCOMMONCONTROLSEX icc;
    WNDCLASSA wc;
    SYSTEMTIME range[2];
    HMODULE cc;
    DLLVERSIONINFO dv;
    HRESULT(CALLBACK * dllver)(DLLVERSIONINFO *);
    LRESULT r;
    int i;

    CreateDirectoryA("C:\\DTPRB", 0);
    log = CreateFileA("C:\\DTPRB\\DTPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    cc = LoadLibraryA("COMCTL32.DLL");
    dllver = (HRESULT(CALLBACK *)(DLLVERSIONINFO *))GetProcAddress(cc, "DllGetVersion");
    zero(&dv, sizeof dv);
    dv.cbSize = sizeof dv;
    if (dllver && dllver(&dv) == S_OK)
        put("COMCTL32 %d.%d.%d\r\n", dv.dwMajorVersion, dv.dwMinorVersion, dv.dwBuildNumber);
    else
        put("COMCTL32 without DllGetVersion\r\n");
    icc.dwSize = sizeof icc;
    icc.dwICC = ICC_DATE_CLASSES;
    put("InitCommonControlsEx(ICC_DATE_CLASSES) = %d\r\n", InitCommonControlsEx(&icc));

    zero(&wc, sizeof wc);
    wc.lpfnWndProc = parent_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "DtPrbParent";
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "DtPrbParent", "DtPrb", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0,
                             0, 400, 300, 0, 0, GetModuleHandleA(0), 0);
    pump();

    /* As a Delphi TDateTimePicker sets itself up: the calendar's
       colours, the calendar's window, then the date. */
    make(0, "short date (Delphi's default)");
    for (i = 0; i <= 5; i++) {
        r = SendMessageA(dtp, DTM_GETMCCOLOR, i, 0);
        put("DTM_GETMCCOLOR(%d) = %08X\r\n", i, (DWORD)r);
    }
    r = SendMessageA(dtp, DTM_SETMCCOLOR, 0, 0xFFFFFF);
    put("DTM_SETMCCOLOR(0, FFFFFF) = %08X\r\n", (DWORD)r);
    r = SendMessageA(dtp, DTM_SETMCCOLOR, 1, 0);
    put("DTM_SETMCCOLOR(1, 0) = %08X\r\n", (DWORD)r);
    r = SendMessageA(dtp, DTM_SETMCCOLOR, 2, 0x800000);
    put("DTM_SETMCCOLOR(2, 800000) = %08X\r\n", (DWORD)r);
    r = SendMessageA(dtp, DTM_SETMCCOLOR, 2, 0x800000);
    put("DTM_SETMCCOLOR(2, 800000) again = %08X\r\n", (DWORD)r);
    r = SendMessageA(dtp, DTM_SETMCCOLOR, 6, 0x123456);
    put("DTM_SETMCCOLOR(6, 123456) = %08X\r\n", (DWORD)r);
    put("DTM_GETMONTHCAL = %s\r\n", SendMessageA(dtp, DTM_GETMONTHCAL, 0, 0) ? "a window" : "null");
    put("DTM_GETMCFONT = %s\r\n", SendMessageA(dtp, DTM_GETMCFONT, 0, 0) ? "a font" : "null");

    set_time(GDT_VALID, 2000, 11, 15, 0, 0, 0, 0);
    set_time(GDT_VALID, 2000, 11, 15, 13, 45, 30, 500);
    set_time(GDT_VALID, 1999, 2, 29, 0, 0, 0, 0);
    set_time(GDT_VALID, 2000, 13, 1, 0, 0, 0, 0);
    set_time(GDT_VALID, 1600, 1, 1, 0, 0, 0, 0);
    set_time(GDT_VALID, 1752, 9, 14, 0, 0, 0, 0);
    set_time(GDT_VALID, 9999, 12, 31, 23, 59, 59, 999);
    set_time(GDT_VALID, 2000, 1, 1, 24, 0, 0, 0);
    set_time(GDT_NONE, 0, 0, 0, 0, 0, 0, 0);
    set_time(5, 2000, 1, 1, 0, 0, 0, 0);

    zero(range, sizeof range);
    r = SendMessageA(dtp, DTM_GETRANGE, 0, (LPARAM)range);
    put("DTM_GETRANGE = %d,", (int)r);
    put_time(" min", &range[0]);
    put_time(" max", &range[1]);
    put("\r\n");
    zero(range, sizeof range);
    range[0].wYear = 2000; range[0].wMonth = 1; range[0].wDay = 1;
    range[1].wYear = 2000; range[1].wMonth = 12; range[1].wDay = 31;
    r = SendMessageA(dtp, DTM_SETRANGE, GDTR_MIN | GDTR_MAX, (LPARAM)range);
    put("DTM_SETRANGE(2000-01-01, 2000-12-31) = %d\r\n", (int)r);
    zero(range, sizeof range);
    r = SendMessageA(dtp, DTM_GETRANGE, 0, (LPARAM)range);
    put("DTM_GETRANGE = %d,", (int)r);
    put_time(" min", &range[0]);
    put_time(" max", &range[1]);
    put("\r\n");
    get_time();
    set_time(GDT_VALID, 1999, 6, 1, 0, 0, 0, 0);
    set_time(GDT_VALID, 2001, 6, 1, 0, 0, 0, 0);
    set_time(GDT_VALID, 2000, 6, 1, 0, 0, 0, 0);

    r = SendMessageA(dtp, DTM_SETFORMATA, 0, (LPARAM)"yyyy'/'MM'/'dd");
    put("DTM_SETFORMAT(yyyy'/'MM'/'dd) = %d\r\n", (int)r);
    text();
    r = SendMessageA(dtp, DTM_SETFORMATA, 0, 0);
    put("DTM_SETFORMAT(NULL) = %d\r\n", (int)r);
    text();

    r = SendMessageA(dtp, WM_SETTEXT, 0, (LPARAM)"a");
    put("WM_SETTEXT(a) = %d\r\n", (int)r);
    text();
    r = SendMessageA(dtp, WM_GETDLGCODE, 0, 0);
    put("WM_GETDLGCODE = %X\r\n", (DWORD)r);

    /* The calendar: F4 drops it down. A timer looks at it, as the
       drop-down may run a message loop of its own, and posts keys. */
    drop(0);
    drop(1);
    drop(2);
    /* The date round 2 started with, so the mouse's click changes it
       whatever the posted click did. */
    set_time(GDT_VALID, 2000, 6, 2, 0, 0, 0, 0);
    drop(3);
    /* Keys, through the queue as the keyboard sends them: the field
       they change and what the parent hears. */
    SetFocus(dtp);
    pump();
    put("Up, sent:\r\n");
    SendMessageA(dtp, WM_KEYDOWN, VK_UP, 0x00480001);
    pump();
    get_time();
    put("Up, posted:\r\n");
    post_key(VK_UP, 0x48);
    pump();
    get_time();
    put("Right, Up:\r\n");
    post_key(VK_RIGHT, 0x4D);
    post_key(VK_UP, 0x48);
    pump();
    get_time();
    put("Right, Down:\r\n");
    post_key(VK_RIGHT, 0x4D);
    post_key(VK_DOWN, 0x50);
    pump();
    get_time();
    put("Left, Left, 1, 2:\r\n");
    post_key(VK_LEFT, 0x4B);
    post_key(VK_LEFT, 0x4B);
    post_key('1', 2);
    pump();
    get_time();
    post_key('2', 3);
    pump();
    get_time();
    text();
    put("Home, End, Page Up:\r\n");
    post_key(VK_HOME, 0x47);
    pump();
    get_time();
    post_key(VK_END, 0x4F);
    pump();
    get_time();
    post_key(VK_PRIOR, 0x49);
    pump();
    get_time();

    make(DTS_SHOWNONE, "show none");
    set_time(GDT_NONE, 0, 0, 0, 0, 0, 0, 0);
    set_time(GDT_VALID, 2000, 11, 15, 0, 0, 0, 0);
    make(DTS_LONGDATEFORMAT, "long date");
    set_time(GDT_VALID, 2000, 11, 15, 0, 0, 0, 0);
    make(DTS_TIMEFORMAT, "time");
    set_time(GDT_VALID, 2000, 11, 15, 13, 45, 30, 0);
    make(DTS_UPDOWN, "up-down");
    set_time(GDT_VALID, 2000, 11, 15, 0, 0, 0, 0);

    DestroyWindow(parent);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
