/* Further controls for the launcher's foreground rights. */
static const char ready[] = "FocusRead";
static const char finish[] = "FocusFinish";

static void pump(void)
{
    MSG msg;
    int i;
    for (i = 0; i < 10; ++i) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(25);
    }
}

/* Run in the other process. Stop at a known step in taking the
 * message until the child reports what SetActiveWindow did. */
static void input_step(HWND w, char mode)
{
    HANDLE read = CreateEventA(NULL, FALSE, FALSE, ready);
    HANDLE done = CreateEventA(NULL, FALSE, FALSE, finish);
    UINT target = WM_LBUTTONDOWN;
    MSG m;
    int i;
    if (mode >= '4' && mode <= '7') {
        target = WM_KEYDOWN;
        keybd_event('A', 0x1e, 0, 0);
    } else if (mode == '8') {
        target = WM_MOUSEMOVE;
        SetCursorPos(410, 80);
    } else if (mode == '9') {
        PostMessageA(w, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(60, 80));
    } else if (mode == 'U') {
        target = WM_LBUTTONUP;
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    } else if (mode == 'K') {
        target = WM_KEYUP;
        keybd_event('A', 0x1e, KEYEVENTF_KEYUP, 0);
    } else if (mode == 'Y') {
        target = WM_SYSKEYDOWN;
        keybd_event(VK_MENU, 0x38, 0, 0);
    } else {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    }
    Sleep(60);
    if (mode != '0' && mode != '4') {
        UINT flags = mode == '1' || mode == '5' ? PM_NOREMOVE : PM_REMOVE;
        for (i = 0; i < 40; ++i) {
            if (PeekMessageA(&m, NULL, target, target, flags))
                break;
            Sleep(10);
        }
        if (i == 40)
            line("input missing");
        else if (mode == '3' || mode == '7' || mode == '9')
            DispatchMessageA(&m);
    }
    SetEvent(read);
    if (WaitForSingleObject(done, 4000) != WAIT_OBJECT_0)
        line("no finish");
    if (mode >= '4' && mode <= '7')
        keybd_event('A', 0x1e, KEYEVENTF_KEYUP, 0);
    if (mode == 'Y')
        keybd_event(VK_MENU, 0x38, KEYEVENTF_KEYUP, 0);
    if (mode >= '0' && mode <= '3')
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    CloseHandle(read);
    CloseHandle(done);
}

static DWORD WINAPI new_thread(void *arg)
{
    HWND w = CreateWindowExA(0, wc.lpszClassName, "thread",
        0, 0, 0, 50, 50, NULL, NULL, wc.hInstance, NULL);
    SetActiveWindow(w);
    record("new thread", w, 0);
    DestroyWindow(w);
    return 0;
}

static void trial(char mode)
{
    HWND other = FindWindowA("FocusProbe", "other");
    HWND parent = FindWindowA("FocusProbe", "launcher");
    HWND w = CreateWindowExA(0, wc.lpszClassName, "game",
        0, 0, 0, 50, 50, NULL, NULL, wc.hInstance, NULL);
    char label[] = "case ?";
    label[5] = mode;
    record(label, w, 0);
    if (mode == 'T') {
        DWORD id;
        HANDLE t = CreateThread(NULL, 0, new_thread, NULL, 0, &id);
        if (WaitForSingleObject(t, 4000) != WAIT_OBJECT_0)
            line("thread timeout");
        CloseHandle(t);
    } else if (mode == 'N') {
        PROCESS_INFORMATION pi;
        char cmd[80];
        wsprintfA(cmd, "%s q", exe);
        if (CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL,
                NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 5000);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            SetActiveWindow(w);
            record("after newer launch", w, 0);
        }
    } else if (mode == 'R') {
        SetActiveWindow(w);
        record("before return", w, 0);
        SetForegroundWindow(other);
        pump();
        record("sibling restored", w, 0);
        SetActiveWindow(w);
        record("retry", w, 0);
    } else if (mode == 'A' || mode == 'B' || mode == 'C' || mode == 'E') {
        if (mode == 'A')
            click(80);
        if (mode == 'B')
            SetForegroundWindow(parent);
        if (mode == 'C')
            SetForegroundWindow(other);
        if (mode == 'E') {
            SetActiveWindow(w);
            SetForegroundWindow(parent);
        }
        pump();
        record("before activation", w, 0);
        SetActiveWindow(w);
        record("after activation", w, 0);
        ShowWindow(w, SW_SHOWNORMAL);
        record("after re-show", w, 0);
    } else if (mode == 'L') {
        IDirectDraw7 *dd = NULL;
        DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
        if (dd) {
            HRESULT hr;
            click(400);
            record("after late click", w, 0);
            hr = IDirectDraw7_SetCooperativeLevel(dd, w,
                DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
            record("exclusive after late click", w, hr);
            IDirectDraw7_Release(dd);
        }
    } else if (mode == 'P' || mode == 'Q') {
        BOOL ok;
        if (mode == 'Q')
            click(400);
        ok = SetForegroundWindow(parent);
        record(ok ? "parent yes" : "parent no", w, 0);
    } else if (mode == 'F' || mode == 'D') {
        click(400);
        if (mode == 'F') {
            SetFocus(w);
            record("focus after click", w, 0);
        } else {
            IDirectDraw7 *dd = NULL;
            DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
            if (dd) {
                HRESULT hr = IDirectDraw7_SetCooperativeLevel(dd, w,
                    DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
                record("exclusive after click", w, hr);
                IDirectDraw7_Release(dd);
            }
        }
    } else {
        HANDLE read = CreateEventA(NULL, FALSE, FALSE, ready);
        HANDLE done = CreateEventA(NULL, FALSE, FALSE, finish);
        PostMessageA(other, WM_APP, mode, 0);
        if (WaitForSingleObject(read, 5000) == WAIT_OBJECT_0) {
            SetActiveWindow(w);
            record("during input", w, 0);
        } else {
            line("no read");
        }
        SetEvent(done);
        Sleep(120);
        CloseHandle(read);
        CloseHandle(done);
    }
    DestroyWindow(w);
}

static void show_again(int direct)
{
    PROCESS_INFORMATION pi;
    char cmd[80];
    HWND w = CreateWindowExA(0, wc.lpszClassName, "launcher",
        WS_VISIBLE | WS_POPUP, 0, 0, 160, 160, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(w);
    pump();
    keybd_event('A', 0x1e, 0, 0);
    keybd_event('A', 0x1e, KEYEVENTF_KEYUP, 0);
    pump();
    SetWindowPos(w, NULL, 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOACTIVATE |
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
    record("hidden parent", w, 0);
    wsprintfA(cmd, "%s o", exe);
    if (CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        HWND other;
        WaitForInputIdle(pi.hProcess, 5000);
        record("parent after child", w, 0);
        if (direct) {
            SetWindowPos(w, NULL, 0, 0, 0, 0,
                SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            record("SetWindowPos parent", w, 0);
        } else {
            ShowWindow(w, SW_SHOWNORMAL);
            record("shown parent", w, 0);
        }
        other = FindWindowA("FocusProbe", "other");
        if (other)
            PostMessageA(other, WM_CLOSE, 0, 0);
        WaitForSingleObject(pi.hProcess, 5000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    DestroyWindow(w);
}
