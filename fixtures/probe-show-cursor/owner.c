#include <windows.h>

static HANDLE ready, stop, output;
static HWND other;
static HINSTANCE instance;
static const char name[] = "CursorOwnerProbe";
static WNDCLASSA wc;

static void pump(void)
{
    MSG message;
    while (PeekMessageA(&message, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&message);
}

static void sample(const char *label, HWND parent)
{
    char buffer[96];
    DWORD written;
    CURSORINFO info = { sizeof(info) };
    HWND foreground = GetForegroundWindow();
    int flags = GetCursorInfo(&info) ? (int)info.flags : -1;
    int length = wsprintfA(buffer, "%s foreground=%d visibility=%d\r\n", label,
                           foreground == parent ? 1 : foreground == other ? 2 : 0,
                           flags);
    WriteFile(output, buffer, length, &written, NULL);
}

static DWORD WINAPI worker(LPVOID arg)
{
    (void)arg;
    other = CreateWindowExA(0, name, "Worker", WS_POPUP,
                            300, 20, 200, 200, NULL, NULL, instance, NULL);
    ShowWindow(other, SW_SHOWNOACTIVATE);
    ShowCursor(FALSE);
    ShowCursor(FALSE);
    SetEvent(ready);
    while (WaitForSingleObject(stop, 10) == WAIT_TIMEOUT)
        pump();
    DestroyWindow(other);
    return 0;
}

static void point_at(int x)
{
    int i;
    SetCursorPos(x, 100);
    for (i = 0; i < 20; ++i) {
        pump();
        Sleep(10);
    }
}

static BOOL wait_while_pumping(HANDLE handle)
{
    int i;
    for (i = 0; i < 500; ++i) {
        if (WaitForSingleObject(handle, 10) == WAIT_OBJECT_0)
            return TRUE;
        pump();
    }
    return FALSE;
}

void WINAPI entry(void)
{
    HANDLE thread;
    HWND parent;
    DWORD written, tid;
    Sleep(5000);
    instance = GetModuleHandleA(NULL);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = instance;
    wc.hCursor = LoadCursorA(NULL, IDC_ARROW);
    wc.lpszClassName = name;
    RegisterClassA(&wc);
    output = CreateFileA("C:\\PRB\\OWNER.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                         NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    parent = CreateWindowExA(0, name, "Parent", WS_POPUP | WS_VISIBLE,
                             20, 20, 200, 200, NULL, NULL, instance, NULL);
    SetForegroundWindow(parent);
    point_at(100);
    sample("parent before worker", parent);
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    stop = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, worker, NULL, 0, &tid);
    if (!thread)
        ExitProcess(1);
    if (!wait_while_pumping(ready))
        ExitProcess(1);
    point_at(100);
    sample("over parent", parent);
    point_at(400);
    sample("over worker", parent);
    SetForegroundWindow(parent);
    point_at(100);
    SetCapture(parent);
    point_at(400);
    sample(GetCapture() == parent ? "captured over worker" : "capture failed", parent);
    ReleaseCapture();
    point_at(590);
    sample("over desktop", parent);
    point_at(100);
    sample("back over parent", parent);
    SetEvent(stop);
    wait_while_pumping(thread);
    point_at(100);
    sample("after worker exit", parent);
    WriteFile(output, "done\r\n", 6, &written, NULL);
    CloseHandle(output);
    ExitProcess(0);
}
