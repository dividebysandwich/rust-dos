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
 * puts it back. Writes C:\PRB\TIPSUB.TXT. Built
 * without the C runtime (build.cmd). */
#include <windows.h>
#include <commctrl.h>

static const char file[] = "C:\\PRB\\TIPSUB.TXT";
static HWND top, w, tip, tip2;
static WNDPROC under;
static char path[64];
static int calls;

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

static LRESULT CALLBACK own(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_USER + 100)
        reached('W');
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
    r = CallWindowProcA(under, h, m, wp, lp);
    depth--;
    return r;
}

static const char *whose(LONG p)
{
    return p == (LONG)own ? "W" : p == (LONG)over ? "A" : "COMCTL32's";
}

static int current(HWND t)
{
    return IsWindow(t) ? SendMessageA(t, TTM_GETCURRENTTOOLA, 0, 0) != 0 : -1;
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
    /* Windows 98 SE's COMCTL32 fills no larger one. */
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
    in_a_process(" 1");
    in_a_process(" 2");

    line("done");
    ExitProcess(0);
}
