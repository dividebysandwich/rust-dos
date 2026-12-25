/* How COMCTL32 subclasses a window on Windows 98 SE when the program puts
 * its own procedure over it: a tooltip its tool's window (TTF_SUBCLASS), an
 * up-down control its buddy, and a list view and a tree view the edit
 * control of a label. For the first two also when COMCTL32 is asked more
 * than once, and when tools and controls go. A step logs whose procedure
 * GetWindowLong gives, which of the program's own procedures a message
 * reaches (A is the one put over the window's own, W), and which tooltips
 * have a current tool after a WM_MOUSEMOVE, or an up-down control's
 * position after the buddy got the up key. Also TTM_SETTOOLINFO with other
 * flags, and a program that takes COMCTL32's procedure out of the chain or
 * puts it back. Then a tool's text and flags, when a tool is the current
 * one, tools whose flags changed beside others, a tooltip and a control of
 * one window, more orders of two controls, and the ends of windows and
 * labels. A key that reaches W is logged as k. Writes C:\PRB\TIPSUB.TXT.
 * Built without the C runtime (build.cmd). */
#include <windows.h>
#include <commctrl.h>

static const char file[] = "C:\\PRB\\TIPSUB.TXT";
static HWND top, w, tip, tip2;
static WNDPROC under;
static char path[64];
static int calls, shows, pops;
/* Log whose procedure a window has as it goes; end a label's edit at once. */
static BOOL ending, refuse;
static const char *whose(LONG p);
static LRESULT CALLBACK over(HWND h, UINT m, WPARAM wp, LPARAM lp);

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

/* Without the C runtime there is no memset. */
static void zero(volatile void *p, int n)
{
    while (n--)
        ((volatile char *)p)[n] = 0;
}

static void reached(char who)
{
    if (calls < 60)
        path[calls++] = who;
}

static void end_step(HWND h, const char *who, UINT m, const char *when)
{
    char buf[200];
    if (!ending || (m != WM_DESTROY && m != WM_NCDESTROY))
        return;
    wsprintfA(buf, "  %s's %s, %s: procedure %s", who, m == WM_DESTROY ? "WM_DESTROY"
        : "WM_NCDESTROY", when, whose(GetWindowLongA(h, GWL_WNDPROC)));
    line(buf);
}

static LRESULT CALLBACK own(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_USER + 100)
        reached('W');
    if (m == WM_KEYDOWN && h == w)
        reached('k');
    if (h == w)
        end_step(h, "W", m, "called");
    if (m == WM_NOTIFY) {
        const NMHDR *n = (const NMHDR *)lp;
        if (n->code == TTN_SHOW)
            shows++;
        if (n->code == TTN_POP)
            pops++;
        if (refuse && (n->code == TVN_BEGINLABELEDITA || n->code == LVN_BEGINLABELEDITA)) {
            HWND e = (HWND)SendMessageA(n->hwndFrom, n->code == TVN_BEGINLABELEDITA
                ? TVM_GETEDITCONTROL : LVM_GETEDITCONTROL, 0, 0);
            if (e)
                under = (WNDPROC)SetWindowLongA(e, GWL_WNDPROC, (LONG)over);
            else
                reached('0');
            return TRUE;
        }
    }
    return DefWindowProcA(h, m, wp, lp);
}

/* A calls the procedure below it, but not when it is nested 20 times: the
 * two procedures call each other then. */
static LRESULT CALLBACK over(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    static int depth;
    LRESULT r = 0;
    if (m == WM_USER + 100)
        reached('A');
    if (m == WM_DESTROY)
        reached('D');
    if (m == WM_NCDESTROY)
        reached('N');
    if (depth >= 20)
        return 0;
    depth++;
    end_step(h, "A", m, "before the next");
    r = CallWindowProcA(under, h, m, wp, lp);
    if (IsWindow(h))
        end_step(h, "A", m, "after the next");
    depth--;
    return r;
}

static const char *whose(LONG p)
{
    return p == (LONG)own ? "W" : p == (LONG)over ? "A"
        : p == (LONG)GetProcAddress(GetModuleHandleA("USER32"), "DefWindowProcA")
        ? "DefWindowProc" : "COMCTL32's";
}

static int current(HWND t)
{
    return IsWindow(t) ? SendMessageA(t, TTM_GETCURRENTTOOLA, 0, 0) != 0 : -1;
}

/* The messages can have changed the procedure. */
static void later(LONG p)
{
    char buf[200];
    LONG now = GetWindowLongA(w, GWL_WNDPROC);
    if (now == p)
        return;
    wsprintfA(buf, "    and then procedure %s", whose(now));
    line(buf);
}

static void step(const char *what)
{
    char buf[200];
    LONG p = GetWindowLongA(w, GWL_WNDPROC);
    zero(path, sizeof path);
    calls = 0;
    SendMessageA(w, WM_USER + 100, 0, 0);
    SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(200, 90));
    SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(5, 5));
    wsprintfA(buf, "  %s: procedure %s, message to %s, current tool %d %d", what, whose(p), path,
        current(tip), current(tip2));
    line(buf);
    later(p);
}

static void tool(HWND t, UINT message, UINT id)
{
    TTTOOLINFOA i;
    zero(&i, sizeof i);
    i.cbSize = sizeof i;
    i.uFlags = TTF_SUBCLASS;
    i.hwnd = w;
    i.uId = id;
    SetRect(&i.rect, 0, 0, 100, 60);
    i.lpszText = "a tool";
    SendMessageA(t, message, 0, (LPARAM)&i);
}

static HWND tooltip(void)
{
    return CreateWindowExA(0, TOOLTIPS_CLASSA, "", TTS_ALWAYSTIP, 0, 0, 0, 0, top, 0,
        GetModuleHandleA(0), 0);
}

static void fresh(const char *name)
{
    line(name);
    if (IsWindow(tip))
        DestroyWindow(tip);
    if (IsWindow(tip2))
        DestroyWindow(tip2);
    if (IsWindow(w))
        DestroyWindow(w);
    w = CreateWindowExA(0, "TipOwn", "", WS_CHILD | WS_VISIBLE, 0, 0, 300, 100, top, 0,
        GetModuleHandleA(0), 0);
    tip = tooltip();
    tip2 = 0;
}

static void put_over(void)
{
    under = (WNDPROC)SetWindowLongA(w, GWL_WNDPROC, (LONG)over);
}

static HWND updown(void)
{
    HWND u = CreateWindowExA(0, UPDOWN_CLASSA, "", WS_CHILD | WS_VISIBLE | UDS_ARROWKEYS, 0, 100,
        20, 40, top, 0, GetModuleHandleA(0), 0);
    SendMessageA(u, UDM_SETRANGE, 0, MAKELONG(1000, 0));
    return u;
}

static void buddy_step(const char *what, HWND u, HWND u2)
{
    char buf[200];
    LONG p = GetWindowLongA(w, GWL_WNDPROC);
    zero(path, sizeof path);
    calls = 0;
    SendMessageA(w, WM_USER + 100, 0, 0);
    SendMessageA(w, WM_KEYDOWN, VK_UP, 1);
    SendMessageA(w, WM_KEYUP, VK_UP, 1);
    wsprintfA(buf, "  %s: procedure %s, message to %s, positions %d %d", what, whose(p), path,
        IsWindow(u) ? (int)LOWORD(SendMessageA(u, UDM_GETPOS, 0, 0)) : -1,
        IsWindow(u2) ? (int)LOWORD(SendMessageA(u2, UDM_GETPOS, 0, 0)) : -1);
    line(buf);
    later(p);
}

static void buddy(HWND u, HWND b)
{
    SendMessageA(u, UDM_SETBUDDY, (WPARAM)b, 0);
}

static void buddies(void)
{
    HWND u, u2;

    fresh("an up-down control's buddy");
    u = updown();
    buddy(u, w);
    buddy_step("the buddy", u, 0);
    buddy(u, w);
    buddy_step("the buddy again", u, 0);
    buddy(u, 0);
    buddy_step("no buddy", u, 0);
    DestroyWindow(u);

    fresh("the program's procedure over the buddy");
    u = updown();
    buddy(u, w);
    put_over();
    buddy_step("the buddy, then A", u, 0);
    buddy(u, w);
    buddy_step("the buddy again", u, 0);
    buddy(u, 0);
    buddy_step("no buddy", u, 0);
    buddy(u, w);
    buddy_step("the buddy again", u, 0);
    DestroyWindow(u);
    buddy_step("the control destroyed", u, 0);
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    buddy_step("A taken away", u, 0);

    fresh("a buddy of two controls");
    u = updown();
    u2 = updown();
    buddy(u, w);
    buddy(u2, w);
    buddy_step("the buddy of each", u, u2);
    DestroyWindow(u2);
    buddy_step("the second destroyed", u, u2);
    DestroyWindow(u);
    buddy_step("the first destroyed", u, u2);
}

/* A tool with the flags `flags` and the id `id`, which with TTF_IDISHWND is
 * a window: added, changed or deleted, and the flags the tooltip has. */
static void tool_as(UINT message, HWND of, UINT id, UINT flags)
{
    TTTOOLINFOA i;
    zero(&i, sizeof i);
    i.cbSize = sizeof i;
    i.uFlags = flags;
    i.hwnd = of;
    i.uId = id;
    SetRect(&i.rect, 0, 0, 100, 60);
    i.lpszText = "a tool";
    SendMessageA(tip, message, 0, (LPARAM)&i);
}

static void flags_step(const char *what, HWND of, UINT id)
{
    char buf[200];
    TTTOOLINFOA i;
    int got;
    step(what);
    zero(&i, sizeof i);
    /* For a larger one Windows 98 SE's COMCTL32 answers 0. */
    i.cbSize = TTTOOLINFOA_V2_SIZE;
    i.hwnd = of;
    i.uId = id;
    got = SendMessageA(tip, TTM_GETTOOLINFOA, 0, (LPARAM)&i);
    wsprintfA(buf, "    TTM_GETTOOLINFO gives %d, flags %X", got, i.uFlags);
    line(buf);
}

/* TTM_SETTOOLINFO with other flags than TTM_ADDTOOL had. */
static void new_info(void)
{
    fresh("new information without TTF_SUBCLASS");
    tool_as(TTM_ADDTOOLA, w, 1, TTF_SUBCLASS);
    flags_step("a tool", w, 1);
    tool_as(TTM_SETTOOLINFOA, w, 1, 0);
    flags_step("changed", w, 1);
    tool_as(TTM_DELTOOLA, w, 1, 0);
    step("deleted");

    fresh("new information with TTF_SUBCLASS");
    tool_as(TTM_ADDTOOLA, w, 1, 0);
    flags_step("a tool", w, 1);
    tool_as(TTM_SETTOOLINFOA, w, 1, TTF_SUBCLASS);
    flags_step("changed", w, 1);
    tool_as(TTM_DELTOOLA, w, 1, 0);
    step("deleted");

    fresh("new information without TTF_IDISHWND");
    tool_as(TTM_ADDTOOLA, top, (UINT)w, TTF_SUBCLASS | TTF_IDISHWND);
    flags_step("a tool", top, (UINT)w);
    tool_as(TTM_SETTOOLINFOA, top, (UINT)w, TTF_SUBCLASS);
    flags_step("changed", top, (UINT)w);
    tool_as(TTM_DELTOOLA, top, (UINT)w, 0);
    step("deleted");
}

/* The tool that TTM_GETCURRENTTOOL gives: its id and its flags. */
static void current_tool(const char *what)
{
    char buf[200];
    TTTOOLINFOA i;
    int got;
    zero(&i, sizeof i);
    i.cbSize = TTTOOLINFOA_V2_SIZE;
    got = SendMessageA(tip, TTM_GETCURRENTTOOLA, 0, (LPARAM)&i);
    wsprintfA(buf, "  %s: TTM_GETCURRENTTOOL gives %d, id %d, flags %X, %d without a place", what,
        got, got ? i.uId : 0, i.uFlags, current(tip));
    line(buf);
}

static void mouse_on(void)
{
    SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(200, 90));
    SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(5, 5));
}

static void wait(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

/* A tooltip's text and the 200h of its flags. */
static void texts(void)
{
    static LPSTR text[] = { "a tool", 0, (LPSTR)5, LPSTR_TEXTCALLBACKA, "" };
    static const char *const name[] = { "a string", "no text", "a resource's id", "a callback",
        "an empty string" };
    char buf[200];
    TTTOOLINFOA i;
    TTHITTESTINFOA hit;
    int n, got;
    for (n = 0; n < 5; n++) {
        fresh("a tool's text");
        zero(&i, sizeof i);
        i.cbSize = TTTOOLINFOA_V2_SIZE;
        i.uFlags = TTF_SUBCLASS;
        i.hwnd = w;
        i.uId = 1;
        i.hinst = GetModuleHandleA(0);
        SetRect(&i.rect, 0, 0, 100, 60);
        i.lpszText = text[n];
        got = SendMessageA(tip, TTM_ADDTOOLA, 0, (LPARAM)&i);
        wsprintfA(buf, "  %s: TTM_ADDTOOL gives %d", name[n], got);
        line(buf);
        zero(&i, sizeof i);
        i.cbSize = TTTOOLINFOA_V2_SIZE;
        i.hwnd = w;
        i.uId = 1;
        got = SendMessageA(tip, TTM_GETTOOLINFOA, 0, (LPARAM)&i);
        wsprintfA(buf, "    TTM_GETTOOLINFO gives %d, flags %X", got, i.uFlags);
        line(buf);
        zero(&i, sizeof i);
        i.cbSize = TTTOOLINFOA_V2_SIZE;
        got = SendMessageA(tip, TTM_ENUMTOOLSA, 0, (LPARAM)&i);
        wsprintfA(buf, "    TTM_ENUMTOOLS gives %d, flags %X", got, i.uFlags);
        line(buf);
        zero(&hit, sizeof hit);
        hit.hwnd = w;
        hit.pt.x = hit.pt.y = 5;
        hit.ti.cbSize = TTTOOLINFOA_V2_SIZE;
        got = SendMessageA(tip, TTM_HITTESTA, 0, (LPARAM)&hit);
        wsprintfA(buf, "    TTM_HITTEST gives %d, flags %X", got, hit.ti.uFlags);
        line(buf);
        mouse_on();
        current_tool("  the mouse on it");
    }
    fresh("a size over 44");
    tool(tip, TTM_ADDTOOLA, 1);
    zero(&i, sizeof i);
    i.cbSize = TTTOOLINFOA_V2_SIZE + 4;
    i.hwnd = w;
    i.uId = 1;
    got = SendMessageA(tip, TTM_GETTOOLINFOA, 0, (LPARAM)&i);
    wsprintfA(buf, "  TTM_GETTOOLINFO gives %d, flags %X", got, i.uFlags);
    line(buf);
}

static void shown(const char *what)
{
    char buf[200];
    LONG p = GetWindowLongA(top, GWL_WNDPROC);
    wsprintfA(buf, "  %s: the tip %s, TTN_SHOW %d, TTN_POP %d, the top window's procedure %s", what,
        IsWindowVisible(tip) ? "shows" : "is hidden", shows, pops, whose(p));
    line(buf);
}

/* Two tools of one place, and which of them the mouse is on. */
static void one_place(void)
{
    static const char *const name[] = { "two rectangles", "a rectangle, then the window",
        "the window, then a rectangle" };
    char buf[200];
    TTHITTESTINFOA hit;
    int n, got;
    for (n = 0; n < 3; n++) {
        fresh("two tools in one place");
        if (n == 2)
            tool_as(TTM_ADDTOOLA, top, (UINT)w, TTF_SUBCLASS | TTF_IDISHWND);
        tool_as(TTM_ADDTOOLA, w, 1, TTF_SUBCLASS);
        if (n == 0)
            tool_as(TTM_ADDTOOLA, w, 2, TTF_SUBCLASS);
        if (n == 1)
            tool_as(TTM_ADDTOOLA, top, (UINT)w, TTF_SUBCLASS | TTF_IDISHWND);
        zero(&hit, sizeof hit);
        hit.hwnd = w;
        hit.pt.x = hit.pt.y = 5;
        hit.ti.cbSize = TTTOOLINFOA_V2_SIZE;
        got = SendMessageA(tip, TTM_HITTESTA, 0, (LPARAM)&hit);
        wsprintfA(buf, "  %s: TTM_HITTEST gives %d, the %s", name[n], got,
            hit.ti.uFlags & TTF_IDISHWND ? "window" : hit.ti.uId == 1 ? "first rectangle"
            : hit.ti.uId == 2 ? "second rectangle" : "none");
        line(buf);
        mouse_on();
        current_tool("  the mouse on it");
    }
}

/* TTM_HITTEST with a place for the text, and the W messages. */
static void with_a_place(void)
{
    static LPSTR text[] = { "a tool", (LPSTR)5, LPSTR_TEXTCALLBACKA };
    static const char *const name[] = { "a string", "a resource's id", "a callback" };
    char buf[200], place[100];
    TTTOOLINFOA i;
    TTHITTESTINFOA hit;
    int n, wide, got;
    for (n = 0; n < 3; n++) {
        fresh("a place for the text");
        zero(&i, sizeof i);
        i.cbSize = TTTOOLINFOA_V2_SIZE;
        i.uFlags = TTF_SUBCLASS;
        i.hwnd = w;
        i.uId = 1;
        i.hinst = GetModuleHandleA(0);
        SetRect(&i.rect, 0, 0, 100, 60);
        i.lpszText = text[n];
        SendMessageA(tip, TTM_ADDTOOLA, 0, (LPARAM)&i);
        for (wide = 0; wide < 2; wide++) {
            zero(&hit, sizeof hit);
            hit.hwnd = w;
            hit.pt.x = hit.pt.y = 5;
            hit.ti.cbSize = TTTOOLINFOA_V2_SIZE;
            hit.ti.lpszText = place;
            got = SendMessageA(tip, wide ? TTM_HITTESTW : TTM_HITTESTA, 0, (LPARAM)&hit);
            wsprintfA(buf, "  %s: TTM_HITTEST%s gives %d, flags %X", name[n], wide ? "W" : "A", got,
                hit.ti.uFlags);
            line(buf);
            zero(&i, sizeof i);
            i.cbSize = TTTOOLINFOA_V2_SIZE + 4;
            i.hwnd = w;
            i.uId = 1;
            i.lpszText = place;
            got = SendMessageA(tip, wide ? TTM_GETTOOLINFOW : TTM_GETTOOLINFOA, 0, (LPARAM)&i);
            wsprintfA(buf, "    TTM_GETTOOLINFO%s of 48 bytes gives %d, flags %X, right %d",
                wide ? "W" : "A", got, i.uFlags, i.rect.right);
            line(buf);
        }
    }
}

/* A tip that has shown goes in three ways, and a tooltip turned off and on
 * with the mouse on the tool. */
static void gone_tips(void)
{
    static const char *const how[] = { "TTM_POP", "a button", "its time", "TTM_ACTIVATE FALSE" };
    POINT p = { 5, 5 };
    int n;
    for (n = 0; n < 4; n++) {
        fresh("a shown tip goes");
        SendMessageA(tip, TTM_SETDELAYTIME, TTDT_INITIAL, 50);
        SendMessageA(tip, TTM_SETDELAYTIME, TTDT_AUTOPOP, n == 2 ? 600 : 5000);
        shows = pops = 0;
        tool(tip, TTM_ADDTOOLA, 7);
        p.x = p.y = 5;
        ClientToScreen(w, &p);
        SetCursorPos(p.x + 100, p.y + 90);
        wait(100);
        SetCursorPos(p.x, p.y);
        wait(300);
        shown("the mouse on it");
        if (n == 0)
            SendMessageA(tip, TTM_POP, 0, 0);
        else if (n == 1)
            SendMessageA(w, WM_LBUTTONDOWN, MK_LBUTTON, MAKELONG(5, 5));
        else if (n == 2)
            wait(1500);
        else
            SendMessageA(tip, TTM_ACTIVATE, FALSE, 0);
        shown(how[n]);
        current_tool("then");
        wait(1000);
        shown("a second later");
        current_tool("then");
        if (n == 3) {
            SendMessageA(tip, TTM_ACTIVATE, TRUE, 0);
            wait(500);
            shown("TTM_ACTIVATE TRUE");
            current_tool("then");
            mouse_on();
            current_tool("the mouse moved on it");
            SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(200, 90));
            current_tool("the mouse moved off it");
        }
        SetCursorPos(600, 400);
        wait(100);
    }
}

/* The last tool or buddy goes below A, and then A does. */
static void left_below(void)
{
    HWND u;
    fresh("the last tool deleted below A");
    tool(tip, TTM_ADDTOOLA, 1);
    put_over();
    tool(tip, TTM_DELTOOLA, 1);
    step("deleted");
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    step("A taken away");
    step("again");
    fresh("the buddy leaves below A");
    u = updown();
    buddy(u, w);
    put_over();
    buddy(u, 0);
    buddy_step("no buddy", u, 0);
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    buddy_step("A taken away", u, 0);
    buddy_step("again", u, 0);
    DestroyWindow(u);
}

/* When the current tool goes. */
static void currents(void)
{
    int n;
    fresh("the current tool");
    tool(tip, TTM_ADDTOOLA, 7);
    current_tool("before the mouse");
    mouse_on();
    current_tool("the mouse on it");
    SendMessageA(tip, TTM_POP, 0, 0);
    current_tool("TTM_POP");
    mouse_on();
    SendMessageA(w, WM_LBUTTONDOWN, MK_LBUTTON, MAKELONG(5, 5));
    current_tool("a button down");
    SendMessageA(w, WM_LBUTTONUP, 0, MAKELONG(5, 5));
    current_tool("the button up");
    mouse_on();
    current_tool("the mouse on it again");
    SendMessageA(tip, TTM_ACTIVATE, FALSE, 0);
    current_tool("TTM_ACTIVATE FALSE");
    mouse_on();
    current_tool("the mouse on it again");
    SendMessageA(tip, TTM_ACTIVATE, TRUE, 0);
    current_tool("TTM_ACTIVATE TRUE");
    SendMessageA(w, WM_MOUSEMOVE, 0, MAKELONG(200, 90));
    current_tool("the mouse off it");

    for (n = 0; n < 2; n++) {
        POINT p = { 5, 5 };
        fresh(n ? "a shown tip, and its tool moved to the top window" : "a shown tip");
        SendMessageA(tip, TTM_SETDELAYTIME, TTDT_INITIAL, 50);
        SendMessageA(tip, TTM_SETDELAYTIME, TTDT_AUTOPOP, n ? 5000 : 600);
        shows = pops = 0;
        if (n)
            tool_as(TTM_ADDTOOLA, top, (UINT)w, TTF_SUBCLASS | TTF_IDISHWND);
        else
            tool(tip, TTM_ADDTOOLA, 7);
        ClientToScreen(w, &p);
        SetCursorPos(p.x + 100, p.y + 90);
        wait(100);
        SetCursorPos(p.x, p.y);
        wait(300);
        shown("the mouse on it");
        current_tool("the mouse on it");
        if (n) {
            tool_as(TTM_SETTOOLINFOA, top, (UINT)w, TTF_SUBCLASS);
            shown("changed");
            current_tool("changed");
            wait(100);
            shown("a little later");
            wait(400);
            shown("half a second later");
            current_tool("half a second later");
        } else {
            wait(1500);
            shown("after its time");
            current_tool("after its time");
        }
        SetCursorPos(600, 400);
        wait(100);
    }
}

/* Tools whose flags changed, beside others. */
static void changed_beside(void)
{
    int n;
    for (n = 0; n < 4; n++) {
        static const char *const name[] = { "two tools, the first loses TTF_SUBCLASS and goes first",
            "two tools, the first loses TTF_SUBCLASS and goes last",
            "two tools, the first gets TTF_SUBCLASS and goes first",
            "two tools, the first gets TTF_SUBCLASS and goes last" };
        fresh(name[n]);
        tool_as(TTM_ADDTOOLA, w, 1, n < 2 ? TTF_SUBCLASS : 0);
        tool_as(TTM_ADDTOOLA, w, 2, TTF_SUBCLASS);
        tool_as(TTM_SETTOOLINFOA, w, 1, n < 2 ? 0 : TTF_SUBCLASS);
        step("changed");
        tool_as(TTM_DELTOOLA, w, n & 1 ? 2 : 1, 0);
        step("one deleted");
        tool_as(TTM_DELTOOLA, w, n & 1 ? 1 : 2, 0);
        step("both deleted");
        tool_as(TTM_ADDTOOLA, w, 3, 0);
        step("a tool without TTF_SUBCLASS");
    }
    for (n = 0; n < 2; n++) {
        fresh(n ? "a tool that got TTF_SUBCLASS, the tooltip destroyed"
                : "a tool that lost TTF_SUBCLASS, the tooltip destroyed");
        tool_as(TTM_ADDTOOLA, w, 1, n ? 0 : TTF_SUBCLASS);
        tool_as(TTM_SETTOOLINFOA, w, 1, n ? TTF_SUBCLASS : 0);
        DestroyWindow(tip);
        step("the tooltip destroyed");
    }
}

/* A tooltip and an up-down control of the same window. */
static void both(void)
{
    static const char *const order[] = { "a tool, A, then the buddy", "the buddy, A, then a tool",
        "a tool and the buddy, the tool goes first", "a tool and the buddy, the buddy goes first",
        "the buddy and a tool, the tool goes first", "the buddy and a tool, the buddy goes first" };
    HWND u;
    int n;
    for (n = 0; n < 6; n++) {
        BOOL tool_first = n == 0 || n == 2 || n == 3;
        fresh(order[n]);
        u = updown();
        if (tool_first)
            tool(tip, TTM_ADDTOOLA, 1);
        else
            buddy(u, w);
        if (n < 2) {
            buddy_step("one", u, 0);
            put_over();
        }
        if (tool_first)
            buddy(u, w);
        else
            tool(tip, TTM_ADDTOOLA, 1);
        buddy_step("both", u, 0);
        step("both");
        if (n == 3 || n == 5)
            DestroyWindow(u);
        else
            DestroyWindow(tip);
        buddy_step("one gone", u, 0);
        step("one gone");
        if (n == 3 || n == 5)
            DestroyWindow(tip);
        else
            DestroyWindow(u);
        buddy_step("both gone", u, 0);
    }
}

static HWND no_keys(void)
{
    HWND u = CreateWindowExA(0, UPDOWN_CLASSA, "", WS_CHILD | WS_VISIBLE, 0, 100, 20, 40, top, 0,
        GetModuleHandleA(0), 0);
    SendMessageA(u, UDM_SETRANGE, 0, MAKELONG(1000, 0));
    return u;
}

static void more_buddies(void)
{
    static const char *const name[] = { "two controls, the first goes first",
        "two controls, the first asks again", "two controls, A between them",
        "two controls, only the first takes keys, and it goes",
        "two controls, only the second takes keys, and it goes",
        "two controls, the second leaves for another buddy",
        "two controls, the first leaves for another buddy",
        "two controls, only the first takes keys, and the second leaves" };
    HWND u, u2;
    int n;
    for (n = 0; n < 8; n++) {
        fresh(name[n]);
        u = n == 4 ? no_keys() : updown();
        u2 = n == 3 || n == 7 ? no_keys() : updown();
        buddy(u, w);
        buddy_step("the buddy of the first", u, u2);
        if (n == 2)
            put_over();
        buddy(u2, w);
        buddy_step("the buddy of each", u, u2);
        if (n == 1) {
            buddy(u, w);
            buddy_step("the first asks again", u, u2);
        }
        if (n >= 5)
            buddy(n == 6 ? u : u2, top);
        else
            DestroyWindow(n == 2 || n == 4 ? u2 : u);
        buddy_step(n >= 5 ? "one left" : "one destroyed", u, u2);
        DestroyWindow(n == 2 || n == 4 ? u : u2);
        buddy_step(n >= 5 ? "the second destroyed" : "both destroyed", u, u2);
        if (IsWindow(u))
            DestroyWindow(u);
    }
}

/* Whose procedure the window has as it goes. */
static void ends(void)
{
    static const char *const name[] = { "a tool's window goes", "a tool's window goes, with A",
        "a buddy goes", "a buddy goes, with A" };
    HWND u;
    int n;
    for (n = 0; n < 4; n++) {
        fresh(name[n]);
        u = 0;
        if (n < 2)
            tool(tip, TTM_ADDTOOLA, 1);
        else
            buddy(u = updown(), w);
        if (n & 1)
            put_over();
        ending = TRUE;
        DestroyWindow(w);
        ending = FALSE;
        if (u)
            DestroyWindow(u);
    }
}

/* Labels whose edit control ends in other ways. */
static void more_labels(void)
{
    HWND v, e;
    LVITEMA i;
    TVINSERTSTRUCTA t;
    LRESULT item;
    char buf[200];
    int n;
    line("the edit control of a label, other ends");
    for (n = 0; n < 4; n++) {
        BOOL tree = n & 1;
        v = CreateWindowExA(0, tree ? WC_TREEVIEWA : WC_LISTVIEWA, "", WS_CHILD | WS_VISIBLE
            | (tree ? TVS_EDITLABELS : LVS_LIST | LVS_EDITLABELS), 0, 0, 200, 90, top, 0,
            GetModuleHandleA(0), 0);
        if (tree) {
            zero(&t, sizeof t);
            t.hInsertAfter = TVI_LAST;
            t.item.mask = TVIF_TEXT;
            t.item.pszText = "item";
            item = SendMessageA(v, TVM_INSERTITEMA, 0, (LPARAM)&t);
        } else {
            zero(&i, sizeof i);
            i.mask = LVIF_TEXT;
            i.pszText = "item";
            item = SendMessageA(v, LVM_INSERTITEMA, 0, (LPARAM)&i);
        }
        SetFocus(v);
        zero(path, sizeof path);
        calls = 0;
        refuse = n < 2;
        e = (HWND)SendMessageA(v, tree ? TVM_EDITLABELA : LVM_EDITLABELA, tree ? 0 : item,
            tree ? item : 0);
        refuse = FALSE;
        if (n >= 2) {
            if (IsWindow(e))
                under = (WNDPROC)SetWindowLongA(e, GWL_WNDPROC, (LONG)over);
            DestroyWindow(v);
        }
        wsprintfA(buf, "  a %s view's, %s: A gets %s, the control %s", tree ? "tree" : "list",
            n < 2 ? "refused with A over it" : "the view destroyed", path,
            e ? "was given" : "wasn't given");
        line(buf);
        if (n < 2)
            DestroyWindow(v);
    }
}

/* COMCTL32 over A, and the program puts W back past both. */
static void taken_out(void)
{
    HWND u;

    fresh("W put back past A and a tooltip");
    put_over();
    tool(tip, TTM_ADDTOOLA, 1);
    step("A, then a tool");
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    step("W put back");
    tool(tip, TTM_ADDTOOLA, 2);
    step("a second tool");
    DestroyWindow(tip);
    step("the tooltip destroyed");
    tip = tooltip();
    tool(tip, TTM_ADDTOOLA, 1);
    step("a new tooltip's tool");

    fresh("W put back past A and an up-down control");
    put_over();
    u = updown();
    buddy(u, w);
    buddy_step("A, then the buddy", u, 0);
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    buddy_step("W put back", u, 0);
    buddy(u, w);
    buddy_step("the buddy again", u, 0);
    DestroyWindow(u);
    u = updown();
    buddy(u, w);
    buddy_step("a new control's buddy", u, 0);
    DestroyWindow(u);
}

/* The program puts COMCTL32's procedure back after it left the chain, in a
 * process of its own, as it can end that. */
static void put_back(BOOL of_updown)
{
    HWND u;
    LONG theirs;
    char buf[200];
    int set, length;

    if (!of_updown) {
        fresh("a tooltip's procedure put back");
        tool(tip, TTM_ADDTOOLA, 1);
        theirs = GetWindowLongA(w, GWL_WNDPROC);
        tool(tip, TTM_DELTOOLA, 1);
        SetWindowLongA(w, GWL_WNDPROC, theirs);
        step("put back");
        tool(tip, TTM_ADDTOOLA, 1);
        step("a tool");
        tool(tip, TTM_DELTOOLA, 1);
        step("the tool deleted");
    } else {
        fresh("an up-down control's procedure put back");
        u = updown();
        buddy(u, w);
        theirs = GetWindowLongA(w, GWL_WNDPROC);
        buddy(u, 0);
        SetWindowLongA(w, GWL_WNDPROC, theirs);
        buddy_step("put back", u, 0);
        buddy(u, w);
        buddy_step("the buddy", u, 0);
        buddy(u, 0);
        buddy_step("no buddy", u, 0);
    }
    line("  the process goes on to its end");
    set = SendMessageA(w, WM_SETTEXT, 0, (LPARAM) "text");
    length = SendMessageA(w, WM_GETTEXTLENGTH, 0, 0);
    wsprintfA(buf, "  WM_SETTEXT gives %d, then WM_GETTEXTLENGTH %d", set, length);
    line(buf);
    line(theirs == GetWindowLongA(w, GWL_WNDPROC) ? "  the procedure is COMCTL32's as before"
                                                  : "  the procedure is another");
}

static void in_a_process(const char *command)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char buf[300];
    int n = GetModuleFileNameA(0, buf, 260);
    lstrcpyA(buf + n, command);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(0, buf, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        line("  no process");
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 20000) == WAIT_TIMEOUT) {
        TerminateProcess(pi.hProcess, 1);
        line("  the process hangs");
    }
}

/* A is put over the edit control of a label, and the edit ends. */
static void edit(const char *name, HWND e, BOOL enter)
{
    char buf[200];
    LONG p;
    zero(path, sizeof path);
    calls = 0;
    if (!IsWindow(e)) {
        line("  no edit control");
        return;
    }
    p = GetWindowLongA(e, GWL_WNDPROC);
    under = (WNDPROC)SetWindowLongA(e, GWL_WNDPROC, (LONG)over);
    SendMessageA(e, WM_KEYDOWN, enter ? VK_RETURN : VK_ESCAPE, 1);
    wsprintfA(buf, "  %s: A gets %s, the control is %s, its procedure was %s", name, path,
        IsWindow(e) ? "there" : "gone", p == (LONG)own ? "W" : "COMCTL32's or USER32's");
    line(buf);
}

static void labels(void)
{
    HWND v;
    LVITEMA i;
    TVINSERTSTRUCTA t;
    HTREEITEM item;

    line("the edit control of a label");
    v = CreateWindowExA(0, WC_LISTVIEWA, "", WS_CHILD | WS_VISIBLE | LVS_LIST | LVS_EDITLABELS, 0, 0,
        200, 90, top, 0, GetModuleHandleA(0), 0);
    zero(&i, sizeof i);
    i.mask = LVIF_TEXT;
    i.pszText = "item";
    SendMessageA(v, LVM_INSERTITEMA, 0, (LPARAM)&i);
    SetFocus(v);
    edit("a list view's, Esc", (HWND)SendMessageA(v, LVM_EDITLABELA, 0, 0), FALSE);
    SetFocus(v);
    edit("a list view's, Enter", (HWND)SendMessageA(v, LVM_EDITLABELA, 0, 0), TRUE);
    DestroyWindow(v);
    v = CreateWindowExA(0, WC_TREEVIEWA, "", WS_CHILD | WS_VISIBLE | TVS_EDITLABELS, 0, 0, 200, 90,
        top, 0, GetModuleHandleA(0), 0);
    zero(&t, sizeof t);
    t.hInsertAfter = TVI_LAST;
    t.item.mask = TVIF_TEXT;
    t.item.pszText = "item";
    item = (HTREEITEM)SendMessageA(v, TVM_INSERTITEMA, 0, (LPARAM)&t);
    SetFocus(v);
    edit("a tree view's, Esc", (HWND)SendMessageA(v, TVM_EDITLABELA, 0, (LPARAM)item), FALSE);
    SetFocus(v);
    edit("a tree view's, Enter", (HWND)SendMessageA(v, TVM_EDITLABELA, 0, (LPARAM)item), TRUE);
    DestroyWindow(v);
}

void start(void)
{
    WNDCLASSA c;
    const char *command = GetCommandLineA();
    char last = command[lstrlenA(command) - 1];
    BOOL child = last == '1' || last == '2';
    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    if (!child) {
        CreateDirectoryA("C:\\PRB", 0);
        DeleteFileA(file);
    }
    InitCommonControls();
    zero(&c, sizeof c);
    c.lpfnWndProc = own;
    c.hInstance = GetModuleHandleA(0);
    c.lpszClassName = "TipOwn";
    RegisterClassA(&c);
    top = CreateWindowExA(0, "TipOwn", "", WS_POPUP | WS_VISIBLE, 20, 20, 320, 200, 0, 0,
        c.hInstance, 0);
    if (child) {
        put_back(last == '2');
        ExitProcess(0);
    }

    fresh("one tooltip");
    step("no tool");
    tool(tip, TTM_ADDTOOLA, 1);
    step("a tool");
    tool(tip, TTM_ADDTOOLA, 2);
    step("a second tool");
    tool(tip, TTM_ADDTOOLA, 1);
    step("the first tool again");
    tool(tip, TTM_DELTOOLA, 1);
    step("the first tool deleted");
    tool(tip, TTM_DELTOOLA, 2);
    step("the second tool deleted");
    tool(tip, TTM_DELTOOLA, 1);
    step("the first tool deleted again");

    fresh("the program's procedure over it");
    tool(tip, TTM_ADDTOOLA, 1);
    put_over();
    step("a tool, then A");
    tool(tip, TTM_ADDTOOLA, 2);
    step("a second tool");
    tool(tip, TTM_DELTOOLA, 1);
    step("the first tool deleted");
    tool(tip, TTM_DELTOOLA, 2);
    step("the second tool deleted");
    tool(tip, TTM_ADDTOOLA, 3);
    step("a third tool");
    DestroyWindow(tip);
    step("the tooltip destroyed");

    fresh("A taken away before the tools");
    tool(tip, TTM_ADDTOOLA, 1);
    put_over();
    tool(tip, TTM_ADDTOOLA, 2);
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    step("A taken away");
    DestroyWindow(tip);
    step("the tooltip destroyed");

    fresh("the tooltip destroyed under A");
    tool(tip, TTM_ADDTOOLA, 1);
    put_over();
    DestroyWindow(tip);
    step("the tooltip destroyed");
    tip = tooltip();
    tool(tip, TTM_ADDTOOLA, 1);
    step("a new tooltip's tool");
    SetWindowLongA(w, GWL_WNDPROC, (LONG)under);
    step("A taken away");

    fresh("two tooltips");
    tip2 = tooltip();
    tool(tip, TTM_ADDTOOLA, 1);
    tool(tip2, TTM_ADDTOOLA, 1);
    step("a tool of each");
    DestroyWindow(tip);
    step("the first destroyed");
    DestroyWindow(tip2);
    step("the second destroyed");

    fresh("two tooltips, A between them");
    tip2 = tooltip();
    tool(tip, TTM_ADDTOOLA, 1);
    put_over();
    tool(tip2, TTM_ADDTOOLA, 1);
    step("a tool of each");
    DestroyWindow(tip2);
    step("the second destroyed");
    DestroyWindow(tip);
    step("the first destroyed");

    buddies();
    labels();
    new_info();
    taken_out();
    texts();
    one_place();
    with_a_place();
    gone_tips();
    left_below();
    currents();
    changed_beside();
    both();
    more_buddies();
    ends();
    more_labels();
    in_a_process(" 1");
    in_a_process(" 2");

    line("done");
    ExitProcess(0);
}
