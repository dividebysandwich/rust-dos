/* Starts the setup program of the CD in D:, moves and clicks the mouse on
   its Next button, and logs when a tooltip shows (README.md). */
#include <windows.h>
#include <stdarg.h>

static HANDLE log;

static void put(const char *f, ...)
{
    char b[600];
    DWORD n;
    va_list a;
    va_start(a, f);
    wvsprintfA(b, f, a);
    va_end(a);
    lstrcatA(b, "\r\n");
    WriteFile(log, b, lstrlenA(b), &n, NULL);
}

static HWND found;
static const char *wanted;

static BOOL CALLBACK child(HWND w, LPARAM l)
{
    char t[80];
    GetWindowTextA(w, t, sizeof t);
    if (IsWindowVisible(w) && IsWindowEnabled(w) && !lstrcmpiA(t, wanted)) {
        found = w;
        return FALSE;
    }
    return TRUE;
}

static BOOL CALLBACK top(HWND w, LPARAM l)
{
    if (IsWindowVisible(w))
        EnumChildWindows(w, child, 0);
    return !found;
}

/* The enabled button with this text, in any window. */
static HWND button(const char *text)
{
    found = NULL;
    wanted = text;
    EnumWindows(top, 0);
    return found;
}

static HWND shown_tip(void)
{
    HWND w = NULL;
    while ((w = FindWindowExA(NULL, w, "tooltips_class32", NULL)) != NULL)
        if (IsWindowVisible(w))
            return w;
    return NULL;
}

static char was[80];

/* Whether the page has another first text than at the last call. */
static void page(HWND wizard)
{
    char t[80];
    HWND w, c;
    for (w = GetWindow(wizard, GW_CHILD); w; w = GetWindow(w, GW_HWNDNEXT))
        for (c = IsWindowVisible(w) ? GetWindow(w, GW_CHILD) : NULL; c;
             c = GetWindow(c, GW_HWNDNEXT)) {
            GetWindowTextA(c, t, sizeof t);
            if (t[0] && IsWindowVisible(c)) {
                put(lstrcmpA(t, was) ? "  another page" : "  the same page");
                lstrcpyA(was, t);
                return;
            }
        }
}

/* Logs each change of what tooltip shows for ms. */
static void watch(int ms)
{
    DWORD t0 = GetTickCount();
    HWND last = (HWND)-1;
    RECT r;
    do {
        HWND w = shown_tip();
        if (w != last) {
            if (w) {
                GetWindowRect(w, &r);
                put("  after %4d ms: a tip of %dx%d", (int)(GetTickCount() - t0) / 100 * 100,
                    r.right - r.left, r.bottom - r.top);
            } else
                put("  after %4d ms: no tip", (int)(GetTickCount() - t0) / 100 * 100);
            last = w;
        }
        Sleep(50);
    } while (GetTickCount() - t0 < (DWORD)ms);
}

static BOOL to(const char *text)
{
    RECT r;
    int i;
    HWND w = NULL;
    for (i = 0; i < 1200 && !(w = button(text)); i++)
        Sleep(100);
    if (!w) {
        put("  no button %s", text);
        return FALSE;
    }
    GetWindowRect(w, &r);
    SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    return TRUE;
}

static void click(void)
{
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(50);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
}

static void nudge(void)
{
    mouse_event(MOUSEEVENTF_MOVE, 1, 0, 0, 0);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HWND w;
    int i;
    char line[200];
    RECT r;
    log = CreateFileA("C:\\PRB\\NEXTTIP.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
        CREATE_ALWAYS, 0, NULL);
    SetCursorPos(2, 2);
    ZeroMemory(&si, sizeof si);
    si.cb = sizeof si;
    for (i = 0; i < 60; i++) {
        lstrcpyA(line, "D:\\SETUP.EXE");
        if (CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
            break;
        Sleep(1000);
    }
    put("the first page");
    if (!to("&Next >"))
        goto end;
    w = GetParent(button("&Next >"));
    /* Windows 98's welcome screen comes over the setup some time later. */
    for (i = 0; i < 40; i++) {
        HWND o = FindWindowA(NULL, "Welcome to Windows 98");
        if (o) {
            PostMessageA(o, WM_CLOSE, 0, 0);
            Sleep(3000);
            break;
        }
        if (i > 25)
            break;
        Sleep(1000);
    }
    GetWindowRect(w, &r);
    SetCursorPos(r.left + 230, r.top + 60);
    Sleep(200);
    click();
    Sleep(2000);
    put("the wizard is %s", GetForegroundWindow() == w ? "in front" : "not in front");
    page(w);

    put("to Next, and a click after 50 ms; the mouse stays");
    to("&Next >");
    Sleep(50);
    click();
    watch(6000);
    page(w);
    put("the mouse moves by one pixel on Next");
    nudge();
    watch(3000);
    put("away from Next for a second, and back");
    SetCursorPos(2, 2);
    Sleep(1000);
    to("&Next >");
    watch(3000);
    put("away from Next in the page for a second, and back");
    GetWindowRect(w, &r);
    SetCursorPos(r.left + 230, r.top + 60);
    Sleep(1000);
    to("&Next >");
    watch(3000);
    put("a click on Next with the tip shown; the mouse stays");
    click();
    watch(6000);
    page(w);
    put("the mouse moves by one pixel on Next");
    nudge();
    watch(3000);
end:
    put("done");
    CloseHandle(log);
    return 0;
}
