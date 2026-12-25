/* Whether keys pressed in the help viewer that WinHelp opens come to the
   message loop of the program that called it. README.md says how to run
   it. */
#include <windows.h>

#define HELP_FILE "C:\\PRB\\ANY.HLP"

static HANDLE out;
static HWND frame, viewer;
static HACCEL table;
/* Of the loop's messages: keys for the program's window and for others,
   and the accelerators found. */
static int own_keys, other_keys, translated, commands;

static void put(LPCSTR line) {
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static LRESULT CALLBACK frame_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_COMMAND) commands++;
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static void loop(DWORD ms) {
    DWORD end = GetTickCount() + ms;
    MSG msg;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message >= WM_KEYFIRST && msg.message <= WM_KEYLAST) {
                if (msg.hwnd == frame) own_keys++;
                else other_keys++;
            }
            if (TranslateAcceleratorA(frame, table, &msg)) {
                translated++;
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static void press(BYTE key) {
    keybd_event(key, (BYTE)MapVirtualKeyA(key, 0), 0, 0);
}

static void release(BYTE key) {
    keybd_event(key, (BYTE)MapVirtualKeyA(key, 0), KEYEVENTF_KEYUP, 0);
}

static void step(LPCSTR name) {
    char line[200];
    own_keys = other_keys = translated = commands = 0;
    if (name[0] == 'A') press(VK_MENU);
    press(name[0] == 'A' ? VK_F4 : VK_F5);
    release(name[0] == 'A' ? VK_F4 : VK_F5);
    if (name[0] == 'A') release(VK_MENU);
    loop(2000);
    wsprintfA(line, "%s: keys for the program %d, for other windows %d, accelerators %d, WM_COMMAND %d,"
              " viewer open %d", name, own_keys, other_keys, translated, commands,
              viewer && IsWindow(viewer) && IsWindowVisible(viewer));
    put(line);
}

void start(void) {
    static WNDCLASSA wc;
    static ACCEL keys[2] = {{FVIRTKEY, VK_F5, 7}, {FVIRTKEY | FALT, VK_F4, 8}};
    char line[200], class[60];
    DWORD process = 0, thread;
    out = CreateFileA("C:\\PRB\\HELPKEYS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wc.lpfnWndProc = frame_proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "HelpKeysProbe";
    RegisterClassA(&wc);
    frame = CreateWindowA("HelpKeysProbe", "Probe", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 300, 200,
                          NULL, NULL, wc.hInstance, NULL);
    table = CreateAcceleratorTableA(keys, 2);
    /* A click makes the program the active one, however it was started. */
    loop(1000);
    SetCursorPos(150, 100);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    loop(1000);
    step("F5 in the program");
    wsprintfA(line, "WinHelp %d", WinHelpA(frame, HELP_FILE, HELP_CONTENTS, 0));
    put(line);
    loop(5000);
    viewer = GetForegroundWindow();
    class[0] = 0;
    GetClassNameA(viewer, class, sizeof class);
    thread = GetWindowThreadProcessId(viewer, &process);
    wsprintfA(line, "window in front: class %s, the program's own %d, of its thread %d, of its process %d",
              class, viewer == frame, thread == GetCurrentThreadId(), process == GetCurrentProcessId());
    put(line);
    step("F5 in the help");
    step("Alt+F4 in the help");
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}
