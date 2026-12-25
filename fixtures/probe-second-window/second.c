/* Which window is in front on Windows 98 SE when a program that a setup
 * started closes its first window, which gives the foreground back to the
 * setup, and then opens a second one. The setup is this program without an
 * argument: it has one large window, takes a click in it before each case,
 * so that it is in front with the last input, and starts itself once for
 * each case,
 * "<input><step><when>":
 *   input: n no input since the program started, k a key and c a click in
 *     the program's first window, s a click in the setup's window once the
 *     first window is gone, h the same with the first window hidden in
 *     place of destroyed, m the same with it minimized, b a click in the
 *     setup's window before the first one goes, x a click there and no
 *     first window, u as s, and once the second window is shown a click in
 *     the setup's window and the step again with a third window, t as s
 *     with a click in the window of a third program in place of the
 *     setup's;
 *   step: what the program does to the second window, which it makes
 *     hidden, before ShowWindow: f SetFocus on its button, a
 *     SetActiveWindow, g SetForegroundWindow, s nothing; v makes the
 *     window visible, without ShowWindow; o as a, with a hidden window of
 *     the program as the second window's owner, q as o without
 *     SetActiveWindow, p and r the same with the setup's window as the
 *     owner; w has the setup call ShowWindow for the second window;
 *   when: 0 at once, 1 after half a second of messages.
 * Other cases, with 0 at once:
 *   e and a step: another window of the program is there, and a second
 *     thread has the first and the second window;
 *   uy0: as uw0, with SetFocus for the third window;
 *   nz0 and sz0: as nf0 and sf0, and once the first window is gone (and the
 *     setup clicked) the program puts the third program's in front.
 * The cases nd0 and kd0 have dialogs instead: DialogBox ends, and
 * CreateDialog's WM_INITDIALOG gives a button the focus and returns FALSE,
 * as MFC's CDialog::DoModal does. */
#include <windows.h>

static const char file[] = "C:\\PRB\\SECOND.TXT";
static const char exe[] = "C:\\PRB\\SECOND.EXE";
static WNDCLASSA wc;
static HWND one, two, button, back;
static int input;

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
    static char cls[40];
    if (!w)
        return "none";
    if (w == one)
        return "one";
    if (w == two)
        return "two";
    if (w == button)
        return "button";
    if (w == back)
        return "back";
    if (w == FindWindowA("SecondProbe", "setup"))
        return "setup";
    if (w == FindWindowA("SecondProbe", "third program"))
        return "third";
    GetClassNameA(w, cls, sizeof cls);
    return cls;
}

/* The top-level window at the middle of the second window's place. */
static HWND top(void)
{
    POINT p = { 200, 200 };
    HWND w = WindowFromPoint(p);
    while (w && (GetWindowLongA(w, GWL_STYLE) & WS_CHILD))
        w = GetParent(w);
    return w;
}

static void record(const char *name, const char *step)
{
    char buf[240];
    wsprintfA(buf, "%s %s fg=%s", name, step, who(GetForegroundWindow()));
    wsprintfA(buf + lstrlenA(buf), " active=%s", who(GetActiveWindow()));
    wsprintfA(buf + lstrlenA(buf), " focus=%s", who(GetFocus()));
    wsprintfA(buf + lstrlenA(buf), " top=%s", who(top()));
    line(buf);
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_KEYUP || msg == WM_LBUTTONUP)
        input++;
    if (msg == WM_DESTROY && w == FindWindowA("SecondProbe", "third program"))
        PostQuitMessage(0);
    if (msg == WM_APP)
        return ShowWindow((HWND)wp, SW_SHOWNORMAL);
    return DefWindowProcA(w, msg, wp, lp);
}

static int has(const char *s, char c)
{
    while (*s && *s != c)
        s++;
    return *s;
}

static void pump(DWORD ms, int until)
{
    MSG msg;
    DWORD start = GetTickCount();
    while (GetTickCount() - start < ms && (!until || input < until)) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static void key(BYTE vk)
{
    keybd_event(vk, 0, 0, 0);
    keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
}

static void click(int x, int y)
{
    SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
}

static const struct {
    DLGTEMPLATE t;
    WORD menu, cls, title;
} dialog = { { WS_POPUP | WS_CAPTION | WS_SYSMENU, 0, 0, 60, 60, 120, 80 }, 0, 0, 0 };

static BOOL CALLBACK first(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_INITDIALOG) {
        one = w;
        ShowWindow(w, SW_SHOW);
        SetTimer(w, 1, 700, NULL);
        if (lp)
            key(VK_RETURN);
        return TRUE;
    }
    if (msg == WM_COMMAND && LOWORD(wp) == IDOK)
        EndDialog(w, 1);
    if (msg == WM_TIMER)
        EndDialog(w, 2);
    return FALSE;
}

static BOOL CALLBACK second(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_INITDIALOG) {
        two = w;
        button = CreateWindowExA(0, "BUTTON", "ok", WS_VISIBLE | WS_CHILD | WS_TABSTOP,
            20, 20, 50, 25, w, NULL, wc.hInstance, NULL);
        SetFocus(button);
    }
    return FALSE;
}

static void dialogs(const char *name)
{
    int r = DialogBoxIndirectParamA(wc.hInstance, &dialog.t, NULL, (DLGPROC)first,
        name[0] == 'k');
    record(name, r == 1 ? "ended by Enter" : "ended by the timer");
    CreateDialogIndirectParamA(wc.hInstance, &dialog.t, NULL, (DLGPROC)second, 0);
    record(name, "made");
    ShowWindow(two, SW_SHOWNORMAL);
    record(name, "shown");
    pump(300, 0);
    record(name, "later");
}

static void program(const char *name)
{
    char in = name[0], step = name[1];
    HWND setup = FindWindowA("SecondProbe", "setup"), owner = NULL;
    if (step == 'o' || step == 'q')
        owner = CreateWindowExA(0, wc.lpszClassName, "owner", WS_OVERLAPPEDWINDOW,
            0, 0, 100, 100, NULL, NULL, wc.hInstance, NULL);
    else if (step == 'p' || step == 'r')
        owner = setup;
    if (step == 'd') {
        dialogs(name);
        return;
    }
    if (in != 'x')
        one = CreateWindowExA(0, wc.lpszClassName, "one",
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100, 100, 200, 200, NULL, NULL, wc.hInstance, NULL);
    pump(200, 0);
    record(name, "first");
    if (in == 'k') {
        key(VK_SPACE);
    } else if (in == 'c') {
        click(200, 200);
    }
    if (in == 'k' || in == 'c') {
        pump(2000, 1);
        if (!input)
            line("no input came");
    }
    if (in == 'b') {
        click(550, 380);
        pump(500, 0);
        record(name, "after a click behind it");
    }
    if (in == 'h')
        ShowWindow(one, SW_HIDE);
    else if (in == 'm')
        ShowWindow(one, SW_MINIMIZE);
    else if (one)
        DestroyWindow(one);
    record(name, "gone");
    if (in == 's' || in == 'h' || in == 'x' || in == 'u' || in == 't' || in == 'm') {
        pump(200, 0);
        click(in == 't' ? 620 : 550, 380);
        pump(300, 0);
        record(name, in == 't' ? "after the third's click" : "after the setup's click");
    }
    if (name[2] == '1')
        pump(500, 0);
    if (step == 'z') {
        line(SetForegroundWindow(FindWindowA("SecondProbe", "third program")) ? "yes" : "no");
        pump(300, 0);
        record(name, "the third's put in front");
        step = 'f';
    }
    two = CreateWindowExA(0, wc.lpszClassName, "two",
        WS_OVERLAPPEDWINDOW | (step == 'v' ? WS_VISIBLE : 0),
        100, 100, 200, 200, owner, NULL, wc.hInstance, NULL);
    button = CreateWindowExA(0, "BUTTON", "ok", WS_VISIBLE | WS_CHILD,
        5, 5, 50, 25, two, NULL, wc.hInstance, NULL);
    if (step == 'f')
        SetFocus(button);
    else if (step == 'a' || step == 'o' || step == 'p')
        SetActiveWindow(two);
    else if (step == 'g')
        line(SetForegroundWindow(two) ? "yes" : "no");
    record(name, "made");
    if (step == 'w' || step == 'y')
        SendMessageA(setup, WM_APP, (WPARAM)two, 0);
    else if (step != 'v')
        ShowWindow(two, SW_SHOWNORMAL);
    record(name, "shown");
    pump(300, 0);
    record(name, "later");
    if (in == 'u') {
        click(550, 380);
        pump(500, 0);
        record(name, "after another click");
        two = CreateWindowExA(0, wc.lpszClassName, "three",
            WS_OVERLAPPEDWINDOW | (step == 'v' ? WS_VISIBLE : 0),
            100, 100, 200, 200, NULL, NULL, wc.hInstance, NULL);
        if (step == 'f' || step == 'y')
            SetFocus(two);
        else if (step == 'a')
            SetActiveWindow(two);
        else if (step == 'g')
            line(SetForegroundWindow(two) ? "yes" : "no");
        record(name, "third made");
        if (step != 'v')
            ShowWindow(two, SW_SHOWNORMAL);
        record(name, "third shown");
        pump(300, 0);
        record(name, "third later");
    }
}

static DWORD WINAPI second_thread(void *name)
{
    program(name);
    return 0;
}

/* A window of the program's first thread, and the case in a second one. */
static void threads(const char *name)
{
    DWORD id;
    HANDLE t;
    back = CreateWindowExA(0, wc.lpszClassName, "back", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        80, 80, 240, 240, NULL, NULL, wc.hInstance, NULL);
    pump(200, 0);
    t = CreateThread(NULL, 0, second_thread, (void *)name, 0, &id);
    while (WaitForSingleObject(t, 0) == WAIT_TIMEOUT)
        pump(20, 0);
}

static void run(const char *name)
{
    char cmd[64];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    int i, before = input;
    click(550, 380);
    pump(500, before + 1);
    record(name, "the setup");
    before = input;
    for (i = 0; i < (int)sizeof(si); i++)
        ((volatile char *)&si)[i] = 0;
    si.cb = sizeof(si);
    wsprintfA(cmd, "%s %s", exe, name);
    if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        line("no process");
        return;
    }
    while (WaitForSingleObject(pi.hProcess, 0) == WAIT_TIMEOUT)
        pump(50, 0);
    pump(300, 0);
    if (has("shbxum", name[0]) && input == before)
        line("the setup got no click");
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

/* Windows 98's Welcome screen can open after this program and take the
 * foreground. Wait for it and close it. */
static void close_welcome(void)
{
    int i;
    for (i = 0; i < 100; i++) {
        HWND w = FindWindowA(NULL, "Welcome to Windows 98");
        MSG m;
        if (w) {
            Sleep(1000);
            PostMessageA(w, WM_CLOSE, 0, 0);
            Sleep(1000);
            return;
        }
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(200);
    }
}

void start(void)
{
    static const char inputs[] = "nkshbxutm", steps[] = "fagsvoqprw";
    const char *p = GetCommandLineA();
    const char *arg = NULL;
    int i, s, w;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.hCursor = LoadCursorA(NULL, (LPCSTR)IDC_ARROW);
    wc.lpszClassName = "SecondProbe";
    RegisterClassA(&wc);
    for (; *p; p++)
        if (*p == ' ' && p[1] > ' ')
            arg = p + 1;
    if (arg && *arg == '3') {
        MSG m;
        CreateWindowExA(0, wc.lpszClassName, "third program", WS_POPUP | WS_VISIBLE,
            602, 300, 36, 140, NULL, NULL, wc.hInstance, NULL);
        while (GetMessageA(&m, 0, 0, 0) > 0)
            DispatchMessageA(&m);
        ExitProcess(0);
    }
    if (arg) {
        if (*arg == 'e')
            threads(arg);
        else
            program(arg);
        ExitProcess(0);
    }
    close_welcome();
    CreateWindowExA(0, wc.lpszClassName, "setup", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0, 0, 600, 440, NULL, NULL, wc.hInstance, NULL);
    pump(500, 0);
    WinExec("C:\\PRB\\SECOND.EXE 3", SW_SHOW);
    pump(2000, 0);
    for (i = 0; inputs[i]; i++)
        for (s = 0; steps[s]; s++)
            for (w = 0; w < (i < 2 && s < 5 ? 2 : 1); w++) {
                char name[4];
                name[0] = inputs[i];
                name[1] = steps[s];
                name[2] = (char)('0' + w);
                name[3] = 0;
                run(name);
            }
    run("ef0");
    run("ea0");
    run("eg0");
    run("es0");
    run("ev0");
    run("uy0");
    run("nz0");
    run("sz0");
    run("nd0");
    run("kd0");
    PostMessageA(FindWindowA("SecondProbe", "third program"), WM_DESTROY, 0, 0);
    line("done");
    ExitProcess(0);
}
