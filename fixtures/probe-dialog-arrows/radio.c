/* When a radio button tells its parent BN_CLICKED on Windows 98 SE: on
 * getting the focus from SetFocus, WM_SETFOCUS, a mouse press, BM_CLICK
 * or its window's activation, checked or not, for both kinds of radio
 * button and a check box. Each step logs the parent's WM_COMMANDs, the
 * button's BM_GETSTATE before and after, and the check.
 * Writes C:\PRB\RADIO.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static const char file[] = "C:\\PRB\\RADIO.TXT";
static HWND top, a, b, other;
static WNDPROC button_proc;
static char out[600];

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static const char *who(HWND w)
{
    return w == a ? "A" : w == b ? "B" : w == other ? "other" : w ? "?" : "none";
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    char buf[60];
    if (m == WM_COMMAND) {
        wsprintfA(buf, " [%s code %d, focus %s, state %X]", who((HWND)lp), HIWORD(wp),
            who(GetFocus()), SendMessageA((HWND)lp, BM_GETSTATE, 0, 0));
        lstrcatA(out, buf);
    }
    return DefWindowProcA(w, m, wp, lp);
}

static LRESULT CALLBACK button(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_SETFOCUS || m == WM_KILLFOCUS || m == BM_SETCHECK || m == BM_CLICK) {
        lstrcatA(out, " ");
        lstrcatA(out, who(w));
        lstrcatA(out, m == WM_SETFOCUS ? ":set" : m == WM_KILLFOCUS ? ":kill"
                 : m == BM_CLICK ? ":click" : ":check");
    }
    return CallWindowProcA(button_proc, w, m, wp, lp);
}

static void begin(const char *what)
{
    wsprintfA(out, "  %s: %X", what, SendMessageA(a, BM_GETSTATE, 0, 0));
}

static void end(void)
{
    char buf[60];
    wsprintfA(buf, " -> %X, focus %s", SendMessageA(a, BM_GETSTATE, 0, 0), who(GetFocus()));
    lstrcatA(out, buf);
    line(out);
}

static void away(int check)
{
    SetFocus(other);
    SendMessageA(a, BM_SETCHECK, check, 0);
    SendMessageA(b, BM_SETCHECK, !check, 0);
}

static void kind(DWORD style, const char *name)
{
    int check;
    HINSTANCE i = GetModuleHandleA(0);
    line(name);
    top = CreateWindowExA(0, "RadioTop", "", WS_POPUP | WS_VISIBLE | WS_CAPTION, 20, 20, 300, 200,
        0, 0, i, 0);
    a = CreateWindowExA(0, "BUTTON", "A", WS_CHILD | WS_VISIBLE | WS_GROUP | WS_TABSTOP | style, 10,
        10, 80, 20, top, (HMENU)1, i, 0);
    b = CreateWindowExA(0, "BUTTON", "B", WS_CHILD | WS_VISIBLE | style, 10, 40, 80, 20, top,
        (HMENU)2, i, 0);
    other = CreateWindowExA(0, "BUTTON", "other", WS_CHILD | WS_VISIBLE | WS_GROUP, 10, 70, 80, 20,
        top, (HMENU)3, i, 0);
    button_proc = (WNDPROC)SetWindowLongA(a, GWL_WNDPROC, (LONG)button);
    SetWindowLongA(b, GWL_WNDPROC, (LONG)button);
    for (check = 0; check < 2; check++) {
        line(check ? " checked" : " not checked");
        away(check);
        begin("SetFocus");
        SetFocus(a);
        end();
        begin("SetFocus again");
        SetFocus(a);
        end();
        begin("WM_SETFOCUS sent again");
        SendMessageA(a, WM_SETFOCUS, 0, 0);
        end();
        away(check);
        begin("WM_SETFOCUS sent without the focus");
        SendMessageA(a, WM_SETFOCUS, 0, 0);
        end();
        SendMessageA(a, WM_KILLFOCUS, 0, 0);
        away(check);
        begin("mouse press");
        SendMessageA(a, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
        end();
        begin("mouse release");
        SendMessageA(a, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
        end();
        away(check);
        begin("BM_CLICK");
        SendMessageA(a, BM_CLICK, 0, 0);
        end();
        away(check);
        SetFocus(a);
        SendMessageA(a, BM_SETCHECK, check, 0);
        begin("space down");
        SendMessageA(a, WM_KEYDOWN, VK_SPACE, 0x00390001);
        end();
        begin("space up");
        SendMessageA(a, WM_KEYUP, VK_SPACE, 0xC0390001);
        end();
        away(check);
        EnableWindow(a, FALSE);
        begin("SetFocus, disabled");
        SetFocus(a);
        end();
        EnableWindow(a, TRUE);
        away(check);
        ShowWindow(a, SW_HIDE);
        begin("SetFocus, hidden");
        SetFocus(a);
        end();
        ShowWindow(a, SW_SHOW);
    }
    DestroyWindow(top);
}

void start(void)
{
    WNDCLASSA c;
    char *p = (char *)&c;
    unsigned n;
    CreateDirectoryA("C:\\PRB", 0);
    DeleteFileA(file);
    for (n = 0; n < sizeof c; n++)
        ((volatile char *)p)[n] = 0;
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(0);
    c.lpszClassName = "RadioTop";
    RegisterClassA(&c);
    line("Each step: BM_GETSTATE before, what A and B got, the parent's");
    line("WM_COMMANDs in brackets, BM_GETSTATE after.");
    kind(BS_RADIOBUTTON, "BS_RADIOBUTTON");
    kind(BS_AUTORADIOBUTTON, "BS_AUTORADIOBUTTON");
    kind(BS_RADIOBUTTON | BS_NOTIFY, "BS_RADIOBUTTON with BS_NOTIFY");
    kind(BS_AUTOCHECKBOX, "BS_AUTOCHECKBOX");
    kind(BS_PUSHBUTTON, "BS_PUSHBUTTON");
    line("done");
    ExitProcess(0);
}
