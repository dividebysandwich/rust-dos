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
 * The input's capitals:
 *   K as k, and then a click in the setup's window as in s; N as m, with the
 *     minimized window destroyed before the click; X as x, and a third
 *     window as in u; Y as x, with the click in the third program's window;
 *   E and F as e, with a click in the thread's other window, "back", after
 *     (E) or before (F) the first window goes;
 *   G as s, with the first window in a second thread, which goes on; H the
 *     same, and that thread ends before the click; J and L as G, and after
 *     the click the two threads' input is joined (J), and parted again (L);
 *   Q and R: a message box that "back" owns ends by a key, and a window that
 *     "back" owns opens and goes (Q) or doesn't (R) before the second one.
 * The step's capitals:
 *   F, G and V as f, g and v, with the setup's window as the owner; D, B
 *     and O as r, with the setup's window disabled (D), behind another
 *     window of the setup (B), or the owner of the second window's owner
 *     (O); T as r, with the third program's window as the owner;
 *   S as s, with SetWindowPos(SWP_SHOWWINDOW); M and U: SW_SHOWNA, and then
 *     SetWindowPos that moves the window (M) or BringWindowToTop (U);
 *   H: SW_SHOWNA, and then the setup calls SetForegroundWindow for the
 *     window; the third window as with y;
 *   Z as z, with the setup's window in place of the third program's;
 *   i and j as r, with SetFocus (i) or SetActiveWindow (j) for the third
 *     window.
 * More inputs:
 *   d and i: a dialog (d) or a message box (i) that the setup's window owns
 *     ends by a key, in place of the first window, and then as s;
 *   A as h, with SetWindowPos(SWP_HIDEWINDOW); P as s, with a click in the
 *     thread's other window, "back", before the setup's click;
 *   W as s, with 16 seconds before the second window;
 *   I as R, with a click in the setup's window after the box;
 *   l, j and q as s, with "back" behind the first window, which gets the
 *     foreground next: the first window is destroyed (l), hidden with
 *     ShowWindow (j), or destroyed and owned by "back" (q);
 *   y as e, with the click as in s, and then the thread's input joined with
 *     the first thread's; z the same, and parted again.
 * More steps:
 *   2 and 3 as w, where the setup calls SetWindowPos(SWP_SHOWWINDOW) (2), or
 *     raises a window that shows already (3); the third window as with y;
 *   6 as r and B, and then the setup calls SetActiveWindow for its other
 *     window.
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
    if (msg == WM_APP + 1)
        return (LRESULT)CreateWindowExA(0, wc.lpszClassName, "setup's other",
            WS_POPUP | WS_VISIBLE, 400, 60, 150, 200, NULL, NULL, wc.hInstance, NULL);
    if (msg == WM_APP + 3)
        return SetForegroundWindow((HWND)wp);
    if (msg == WM_APP + 4)
        return SetWindowPos((HWND)wp, HWND_TOP, 0, 0, 0, 0,
            SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE);
    if (msg == WM_APP + 5)
        return SetActiveWindow((HWND)wp) != NULL;
    if (msg == WM_APP + 2)
        return DestroyWindow((HWND)wp);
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

static volatile LONG gone, leave;
static DWORD main_thread;

/* The second thread of G, H, J and L, with the first window. */
static DWORD WINAPI holder(void *name)
{
    one = CreateWindowExA(0, wc.lpszClassName, "one", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        100, 100, 200, 200, NULL, NULL, wc.hInstance, NULL);
    while (!gone)
        pump(20, 0);
    DestroyWindow(one);
    gone = 2;
    while (*(const char *)name != 'H' && !leave)
        pump(20, 0);
    return 0;
}

static DWORD WINAPI end_box(void *unused)
{
    Sleep(500);
    key(VK_RETURN);
    return 0;
}

/* A dialog or a message box of the setup's window. */
static void of_setup(const char *name, HWND setup)
{
    DWORD id;
    if (name[0] == 'd') {
        DialogBoxIndirectParamA(wc.hInstance, &dialog.t, setup, (DLGPROC)first, 1);
        one = NULL;
    } else {
        CreateThread(NULL, 0, end_box, NULL, 0, &id);
        MessageBoxA(setup, "box", "box", MB_OK);
    }
}

static void box(const char *name)
{
    DWORD id;
    back = CreateWindowExA(0, wc.lpszClassName, "back", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        80, 80, 240, 240, NULL, NULL, wc.hInstance, NULL);
    pump(200, 0);
    CreateThread(NULL, 0, end_box, NULL, 0, &id);
    MessageBoxA(back, "box", "box", MB_OK);
    record(name, "after the box");
    if (name[0] == 'Q') {
        one = CreateWindowExA(0, wc.lpszClassName, "one", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100, 100, 200, 200, back, NULL, wc.hInstance, NULL);
        record(name, "the owned window");
        DestroyWindow(one);
    }
}

static void program(const char *name)
{
    DWORD tid = 0;
    HANDLE thread = NULL;
    HWND other = NULL;
    HWND third = FindWindowA("SecondProbe", "third program");
    char in = name[0], step = name[1];
    HWND setup = FindWindowA("SecondProbe", "setup"), owner = NULL;
    if (step == 'o' || step == 'q')
        owner = CreateWindowExA(0, wc.lpszClassName, "owner", WS_OVERLAPPEDWINDOW,
            0, 0, 100, 100, NULL, NULL, wc.hInstance, NULL);
    else if (has("prFGVDBij6", step))
        owner = setup;
    else if (step == 'O')
        owner = CreateWindowExA(0, wc.lpszClassName, "owner", WS_OVERLAPPEDWINDOW,
            0, 0, 100, 100, setup, NULL, wc.hInstance, NULL);
    else if (step == 'T')
        owner = third;
    if (step == 'd') {
        dialogs(name);
        return;
    }
    if (has("GHJL", in))
        thread = CreateThread(NULL, 0, holder, (void *)name, 0, &tid);
    else if (in == 'Q' || in == 'R' || in == 'I')
        box(name);
    else if (in == 'd' || in == 'i')
        of_setup(name, setup);
    else if (!has("xXY", in)) {
        if (has("ljq", in)) {
            back = CreateWindowExA(0, wc.lpszClassName, "back", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                80, 80, 240, 240, NULL, NULL, wc.hInstance, NULL);
            pump(200, 0);
        }
        one = CreateWindowExA(0, wc.lpszClassName, "one",
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100, 100, 200, 200, in == 'q' ? back : NULL, NULL, wc.hInstance, NULL);
    }
    if (in == 'P') {
        /* Beside the setup's window and behind it, which gets the foreground
         * next. */
        back = CreateWindowExA(0, wc.lpszClassName, "back", WS_POPUP,
            602, 20, 36, 200, NULL, NULL, wc.hInstance, NULL);
        SetWindowPos(back, setup, 0, 0, 0, 0,
            SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    pump(200, 0);
    record(name, "first");
    if (in == 'k' || in == 'K') {
        key(VK_SPACE);
    } else if (in == 'c') {
        click(200, 200);
    }
    if (in == 'k' || in == 'K' || in == 'c') {
        pump(2000, 1);
        if (!input)
            line("no input came");
    }
    if (in == 'b') {
        click(550, 380);
        pump(500, 0);
        record(name, "after a click behind it");
    }
    if (in == 'F') {
        click(90, 305);
        pump(500, 0);
        record(name, "after a click in back");
    }
    if (thread) {
        gone = 1;
        while (gone != 2)
            pump(20, 0);
        if (in == 'H')
            WaitForSingleObject(thread, INFINITE);
    }
    if (in == 'N')
        ShowWindow(one, SW_MINIMIZE);
    if (in == 'h' || in == 'j')
        ShowWindow(one, SW_HIDE);
    else if (in == 'A')
        SetWindowPos(one, NULL, 0, 0, 0, 0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
    else if (in == 'm')
        ShowWindow(one, SW_MINIMIZE);
    else if (one && !thread && in != 'Q')
        DestroyWindow(one);
    record(name, "gone");
    if (in == 'E') {
        pump(200, 0);
        click(90, 305);
        pump(300, 0);
        record(name, "after a click in back");
    }
    if (in == 'P') {
        pump(200, 0);
        click(620, 100);
        pump(300, 0);
        record(name, "after a click in back");
    }
    if (has("shxutmKNXYGHJLdiAPWIyzljq", in)) {
        int at_third = in == 't' || in == 'Y';
        pump(200, 0);
        click(at_third ? 620 : 550, 380);
        pump(300, 0);
        record(name, at_third ? "after the third's click" : "after the setup's click");
    }
    if (name[2] == '1')
        pump(500, 0);
    if (in == 'W')
        pump(16000, 0);
    if (in == 'y' || in == 'z')
        line(AttachThreadInput(GetCurrentThreadId(), main_thread, TRUE) ? "joined"
                                                                        : "not joined");
    if (in == 'z')
        AttachThreadInput(GetCurrentThreadId(), main_thread, FALSE);
    if (in == 'J' || in == 'L')
        line(AttachThreadInput(tid, GetCurrentThreadId(), TRUE) ? "joined" : "not joined");
    if (in == 'L')
        AttachThreadInput(tid, GetCurrentThreadId(), FALSE);
    if (step == 'D')
        EnableWindow(setup, FALSE);
    if (step == 'B' || step == '6')
        other = (HWND)SendMessageA(setup, WM_APP + 1, 0, 0);
    if (step == 'z' || step == 'Z') {
        line(SetForegroundWindow(step == 'z' ? third : setup) ? "yes" : "no");
        pump(300, 0);
        record(name, step == 'z' ? "the third's put in front" : "the setup's put in front");
        step = 'f';
    }
    two = CreateWindowExA(0, wc.lpszClassName, "two",
        WS_OVERLAPPEDWINDOW | (step == 'v' || step == 'V' ? WS_VISIBLE : 0),
        100, 100, 200, 200, owner, NULL, wc.hInstance, NULL);
    button = CreateWindowExA(0, "BUTTON", "ok", WS_VISIBLE | WS_CHILD,
        5, 5, 50, 25, two, NULL, wc.hInstance, NULL);
    if (step == 'f' || step == 'F')
        SetFocus(button);
    else if (step == 'a' || step == 'o' || step == 'p')
        SetActiveWindow(two);
    else if (step == 'g' || step == 'G')
        line(SetForegroundWindow(two) ? "yes" : "no");
    record(name, "made");
    if (step == 'w' || step == 'y')
        SendMessageA(setup, WM_APP, (WPARAM)two, 0);
    else if (step == '2')
        SendMessageA(setup, WM_APP + 4, (WPARAM)two, 0);
    else if (step == '3') {
        ShowWindow(two, SW_SHOWNA);
        SendMessageA(setup, WM_APP + 4, (WPARAM)two, 0);
    } else if (step == 'H') {
        ShowWindow(two, SW_SHOWNA);
        line(SendMessageA(setup, WM_APP + 3, (WPARAM)two, 0) ? "yes" : "no");
    } else if (step == 'S')
        SetWindowPos(two, HWND_TOP, 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE);
    else if (step == 'M' || step == 'U') {
        ShowWindow(two, SW_SHOWNA);
        record(name, "shown without activation");
        if (step == 'M')
            SetWindowPos(two, HWND_TOP, 104, 104, 0, 0, SWP_NOSIZE);
        else
            BringWindowToTop(two);
    } else if (step != 'v' && step != 'V')
        ShowWindow(two, SW_SHOWNORMAL);
    record(name, "shown");
    pump(300, 0);
    record(name, "later");
    if (step == '6') {
        line(SendMessageA(setup, WM_APP + 5, (WPARAM)other, 0) ? "yes" : "no");
        pump(300, 0);
        record(name, "the setup's other activated");
    }
    if (step == 'D')
        EnableWindow(setup, TRUE);
    if (other)
        SendMessageA(setup, WM_APP + 2, (WPARAM)other, 0);
    leave = 1;
    if (in == 'u' || in == 'X') {
        click(550, 380);
        pump(500, 0);
        record(name, "after another click");
        two = CreateWindowExA(0, wc.lpszClassName, "three",
            WS_OVERLAPPEDWINDOW | (step == 'v' ? WS_VISIBLE : 0),
            100, 100, 200, 200, NULL, NULL, wc.hInstance, NULL);
        if (has("fyiH23", step))
            SetFocus(two);
        else if (step == 'a' || step == 'j')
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
    main_thread = GetCurrentThreadId();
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
    if (has("shbxumKNXGHJLdiAPWIyzljq", name[0]) && input == before)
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
    static const char more[] = "uiujKfKaKgKsKvNfXyXHEfEsFfFsGfGsHfHsJfLfQfQsRfRs"
        "xFxGxVxDxBxOYTYfsSsMsUbSbMbUsZ"
        "dfdsifisAfAsPfPsWfWsIfIsyfyszfzsuHYrYFX2X3s6x6lflsjfjsqfqs";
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
        if (has("eEFyz", *arg))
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
    for (i = 0; more[i]; i += 2) {
        char name[4];
        name[0] = more[i];
        name[1] = more[i + 1];
        name[2] = '0';
        name[3] = 0;
        run(name);
    }
    PostMessageA(FindWindowA("SecondProbe", "third program"), WM_DESTROY, 0, 0);
    line("done");
    ExitProcess(0);
}
