/* Which repaints of a button leave its focus rectangle on Windows 98 SE:
 * WM_SETFOCUS, BM_SETCHECK, BM_SETSTATE, a full repaint, a mouse press and
 * WM_KILLFOCUS, for each kind of button. A step logs how many pixels of the
 * label's part of the button, right of the check box, differ from the
 * button as it was drawn before it had the focus, and BM_GETSTATE.
 * Writes C:\PRB\FOCUSR.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static const char file[] = "C:\\PRB\\FOCUSR.TXT";
static HWND top, a, other;
static COLORREF plain[24][100];

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

/* The label's pixels that differ from `plain`; or keep them there. */
static int differ(int keep)
{
    int x, y, n = 0;
    HDC dc = GetDC(a);
    for (y = 0; y < 24; y++)
        for (x = 16; x < 100; x++) {
            COLORREF c = GetPixel(dc, x, y);
            if (keep)
                plain[y][x] = c;
            else if (plain[y][x] != c)
                n++;
        }
    ReleaseDC(a, dc);
    return n;
}

static void step(const char *what)
{
    char buf[100];
    wsprintfA(buf, "  %s: %d, state %X", what, differ(0), SendMessageA(a, BM_GETSTATE, 0, 0));
    line(buf);
}

static void after(const char *what, UINT m, WPARAM wp, LPARAM lp)
{
    SendMessageA(a, m, wp, lp);
    step(what);
}

static void kind(DWORD style, const char *name)
{
    HINSTANCE i = GetModuleHandleA(0);
    line(name);
    top = CreateWindowExA(0, "FocusTop", "", WS_POPUP | WS_VISIBLE | WS_CAPTION, 20, 20, 300, 200,
        0, 0, i, 0);
    a = CreateWindowExA(0, "BUTTON", "Label", WS_CHILD | WS_VISIBLE | WS_GROUP | style, 10, 10, 100,
        24, top, (HMENU)1, i, 0);
    other = CreateWindowExA(0, "BUTTON", "other", WS_CHILD | WS_VISIBLE | WS_GROUP, 10, 70, 80, 20,
        top, (HMENU)3, i, 0);
    SetFocus(other);
    UpdateWindow(top);
    UpdateWindow(a);
    differ(1);
    SetFocus(a);
    step("SetFocus");
    after("BM_SETCHECK 1", BM_SETCHECK, 1, 0);
    after("BM_SETCHECK 1 again", BM_SETCHECK, 1, 0);
    after("BM_SETCHECK 0", BM_SETCHECK, 0, 0);
    after("BM_SETSTATE 1", BM_SETSTATE, 1, 0);
    after("BM_SETSTATE 0", BM_SETSTATE, 0, 0);
    InvalidateRect(a, 0, TRUE);
    UpdateWindow(a);
    step("a full repaint");
    after("mouse press", WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    after("mouse release", WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    UpdateWindow(a);
    step("UpdateWindow");
    SetFocus(other);
    step("SetFocus elsewhere");
    UpdateWindow(a);
    step("UpdateWindow");
    after("BM_SETCHECK 0 without the focus", BM_SETCHECK, 0, 0);
    after("BM_SETCHECK 1 without the focus", BM_SETCHECK, 1, 0);
    after("WM_LBUTTONDOWN without the focus", WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    after("WM_LBUTTONUP", WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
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
    c.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    c.lpszClassName = "FocusTop";
    RegisterClassA(&c);
    line("Pixels of the label that differ from the button without the focus.");
    kind(BS_RADIOBUTTON, "BS_RADIOBUTTON");
    kind(BS_AUTORADIOBUTTON, "BS_AUTORADIOBUTTON");
    kind(BS_CHECKBOX, "BS_CHECKBOX");
    kind(BS_AUTOCHECKBOX, "BS_AUTOCHECKBOX");
    kind(BS_AUTO3STATE, "BS_AUTO3STATE");
    kind(BS_PUSHBUTTON, "BS_PUSHBUTTON");
    line("done");
    ExitProcess(0);
}
