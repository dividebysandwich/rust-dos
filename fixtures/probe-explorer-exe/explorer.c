/* EXPLORPR.EXE: what a program gets on Windows 98 SE when it starts
   EXPLORER.EXE on a folder, as Business Tycoon's Wise setup does at its
   end (ShellExecuteExA with SEE_MASK_NOCLOSEPROCESS, the file
   "EXPLORER.EXE" and the Start menu folder as its parameters). Logs
   whether C:\WINDOWS\EXPLORER.EXE is there, each call's result, whether
   the process ends within 20 seconds and its exit code, and the folder
   windows that opened, which it then closes. Writes
   C:\EXPLORPR\EXPLORPR.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <shellapi.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* ZeroMemory without the C runtime's memset. */
static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(50);
    }
}

/* Logs and closes the folder windows that are open. */
static BOOL CALLBACK each(HWND h, LPARAM l)
{
    char cls[64], title[128];
    GetClassNameA(h, cls, sizeof cls);
    if (lstrcmpA(cls, "CabinetWClass") && lstrcmpA(cls, "ExploreWClass"))
        return TRUE;
    title[0] = 0;
    GetWindowTextA(h, title, sizeof title);
    put("  window %s \"%s\"%s\r\n", cls, title, IsWindowVisible(h) ? " visible" : "");
    PostMessageA(h, WM_CLOSE, 0, 0);
    ++*(int *)l;
    return TRUE;
}

static void windows(void)
{
    int n = 0;
    pump(3000);
    EnumWindows(each, (LPARAM)&n);
    put("  folder windows: %d\r\n", n);
    pump(2000);
}

static void ended(HANDLE p)
{
    DWORD r, code = 0;
    if (!p) {
        put("  no process handle\r\n");
        return;
    }
    r = WaitForSingleObject(p, 20000);
    GetExitCodeProcess(p, &code);
    put("  wait %s, exit code %08X\r\n",
        r == WAIT_OBJECT_0 ? "ended" : r == WAIT_TIMEOUT ? "timed out" : "failed", code);
    CloseHandle(p);
}

static void shell_execute(const char *file, const char *params)
{
    SHELLEXECUTEINFOA s;
    BOOL ok;
    zero(&s, sizeof s);
    s.cbSize = sizeof s;
    s.fMask = SEE_MASK_NOCLOSEPROCESS;
    s.lpFile = file;
    s.lpParameters = params;
    s.nShow = SW_SHOWNORMAL;
    SetLastError(0);
    ok = ShellExecuteExA(&s);
    put("ShellExecuteExA(\"%s\", \"%s\") = %d, error %d, hInstApp %d, hProcess %s\r\n",
        file, params, ok, GetLastError(), (int)s.hInstApp, s.hProcess ? "set" : "0");
    ended(s.hProcess);
    windows();
}

static void create_process(const char *cmd)
{
    char line[260];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    BOOL ok;
    lstrcpyA(line, cmd);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    zero(&pi, sizeof pi);
    SetLastError(0);
    ok = CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi);
    put("CreateProcessA(\"%s\") = %d, error %d\r\n", cmd, ok, GetLastError());
    if (ok) {
        CloseHandle(pi.hThread);
        ended(pi.hProcess);
    }
    windows();
}

void start(void)
{
    DWORD a;
    CreateDirectoryA("C:\\EXPLORPR", 0);
    log = CreateFileA("C:\\EXPLORPR\\EXPLORPR.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    a = GetFileAttributesA("C:\\WINDOWS\\EXPLORER.EXE");
    put("GetFileAttributesA(C:\\WINDOWS\\EXPLORER.EXE) = %08X\r\n", a);
    shell_execute("EXPLORER.EXE", "C:\\WINDOWS\\Start Menu\\Programs\\Accessories");
    shell_execute("EXPLORER.EXE", "C:\\NOSUCH");
    create_process("EXPLORER.EXE C:\\WINDOWS");
    create_process("C:\\WINDOWS\\EXPLORER.EXE");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
