/* What a 16-bit program gets from WinExec of a 32-bit one on Windows 98,
 * and how that value matches the new program's windows (issue 3255:
 * America Rock's InstallShield 3 setup waits for QuickTime's 32-bit
 * installer by looking for a window whose GWW_HINSTANCE is what WinExec
 * returned). Writes W16EXEC.TXT in its own folder.
 *
 * For NOTEPAD.EXE (32-bit on Windows 98) and then WINHELP.EXE (16-bit),
 * it logs:
 * 1. WinExec's value and the ticks it took.
 * 2. For that value: GetModuleUsage, GetModuleFileName, IsTask,
 *    GetExePtr (KERNEL.133), and the module handle GetModuleHandle gives
 *    for the program's module name.
 * 3. TOOLHELP's task list (TaskFirst, TaskNext), if TOOLHELP.DLL loads:
 *    each task's handle, instance, module and module name.
 * 4. Every 100 ms for up to 10 s, until a top-level window's
 *    GWW_HINSTANCE equals the value: then that window's class,
 *    GWW_HINSTANCE, GetWindowTask, IsTask of that task, and the ticks.
 *    If none matches, the top-level windows of the class it waits for.
 * 5. It closes the program's window with WM_CLOSE.
 *
 * It looks for no particular result.
 */
#include <windows.h>
#include <toolhelp.h>

#define LINES 80

static char lines[LINES][200];
static int line_count;
static HINSTANCE exe_value;
static HWND found;
static const char *wanted_class;

typedef BOOL(WINAPI *TASKFN)(LPTASKENTRY);
typedef HANDLE(WINAPI *EXEPTRFN)(HANDLE);

static char *next_line(void)
{
    if (line_count < LINES)
        return lines[line_count++];
    return lines[LINES - 1];
}

static void pump(void)
{
    MSG msg;

    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

static void window_line(const char *label, HWND hwnd)
{
    char cls[64];
    HTASK task = GetWindowTask(hwnd);

    GetClassName(hwnd, cls, sizeof(cls));
    wsprintf(next_line(),
             "%s: hwnd %04X class %s GWW_HINSTANCE %04X task %04X "
             "IsTask(task) %d",
             (LPSTR)label, (UINT)hwnd, (LPSTR)cls,
             GetWindowWord(hwnd, GWW_HINSTANCE), (UINT)task,
             IsTask(task));
}

BOOL CALLBACK __export find_proc(HWND hwnd, LPARAM data)
{
    (void)data;
    if ((HINSTANCE)GetWindowWord(hwnd, GWW_HINSTANCE) == exe_value) {
        found = hwnd;
        return FALSE;
    }
    return TRUE;
}

BOOL CALLBACK __export class_proc(HWND hwnd, LPARAM data)
{
    char cls[64];

    (void)data;
    GetClassName(hwnd, cls, sizeof(cls));
    if (lstrcmpi(cls, wanted_class) == 0) {
        if (found == NULL)
            found = hwnd;
        window_line("  window of the class", hwnd);
    }
    return TRUE;
}

static void task_list(void)
{
    HINSTANCE lib = LoadLibrary("TOOLHELP.DLL");
    TASKFN first, next;
    TASKENTRY te;
    BOOL more;

    if ((UINT)lib < 32) {
        wsprintf(next_line(), "  TOOLHELP.DLL: LoadLibrary %u", (UINT)lib);
        return;
    }
    first = (TASKFN)GetProcAddress(lib, "TaskFirst");
    next = (TASKFN)GetProcAddress(lib, "TaskNext");
    if (first == NULL || next == NULL) {
        lstrcpy(next_line(), "  TOOLHELP.DLL: no TaskFirst/TaskNext");
        FreeLibrary(lib);
        return;
    }
    te.dwSize = sizeof(te);
    for (more = first(&te); more; more = next(&te)) {
        wsprintf(next_line(),
                 "  task %04X instance %04X module %04X name %s",
                 (UINT)te.hTask, (UINT)te.hInst, (UINT)te.hModule,
                 (LPSTR)te.szModule);
    }
    FreeLibrary(lib);
}

static void probe(const char *command, const char *module, const char *cls)
{
    char name[128];
    DWORD start, took;
    HANDLE kernel = GetModuleHandle("KERNEL");
    EXEPTRFN exe_ptr = (EXEPTRFN)GetProcAddress(kernel, MAKEINTRESOURCE(133));
    FARPROC proc;
    int tries;

    wsprintf(next_line(), "== WinExec(\"%s\", SW_SHOWNORMAL)",
             (LPSTR)command);
    start = GetTickCount();
    exe_value = (HINSTANCE)WinExec(command, SW_SHOWNORMAL);
    took = GetTickCount() - start;
    wsprintf(next_line(), "  returned %04X after %lu ms", (UINT)exe_value,
             took);
    if ((UINT)exe_value < 32)
        return;
    name[0] = 0;
    GetModuleFileName(exe_value, name, sizeof(name));
    wsprintf(next_line(),
             "  GetModuleUsage %d, GetModuleFileName \"%s\", IsTask %d",
             GetModuleUsage(exe_value), (LPSTR)name,
             IsTask((HTASK)exe_value));
    wsprintf(next_line(), "  GetExePtr %04X, GetModuleHandle(\"%s\") %04X",
             exe_ptr ? (UINT)exe_ptr(exe_value) : 0xFFFF, (LPSTR)module,
             (UINT)GetModuleHandle(module));
    task_list();

    found = NULL;
    proc = MakeProcInstance((FARPROC)find_proc, GetModuleHandle(NULL));
    for (tries = 0; tries < 100 && found == NULL; tries++) {
        EnumWindows((WNDENUMPROC)proc, 0);
        if (found == NULL) {
            DWORD until = GetTickCount() + 100;
            while (GetTickCount() < until)
                pump();
        }
    }
    FreeProcInstance(proc);
    if (found != NULL) {
        wsprintf(next_line(), "  a window with GWW_HINSTANCE %04X after "
                 "%lu ms", (UINT)exe_value, GetTickCount() - start);
        window_line("  it", found);
    } else {
        wsprintf(next_line(), "  no window with GWW_HINSTANCE %04X in 10 s;"
                 " windows of class %s:", (UINT)exe_value, (LPSTR)cls);
        wanted_class = cls;
        proc = MakeProcInstance((FARPROC)class_proc, GetModuleHandle(NULL));
        EnumWindows((WNDENUMPROC)proc, 0);
        FreeProcInstance(proc);
    }
    if (found != NULL) {
        PostMessage(found, WM_CLOSE, 0, 0);
        start = GetTickCount();
        while (GetTickCount() - start < 2000)
            pump();
    }
}

static void write_log(HINSTANCE instance)
{
    char path[260];
    HFILE file;
    int end, i;

    GetModuleFileName(instance, path, sizeof(path));
    end = lstrlen(path);
    while (end > 0 && path[end - 1] != '\\')
        end--;
    lstrcpy(path + end, "W16EXEC.TXT");
    file = _lcreat(path, 0);
    if (file == HFILE_ERROR)
        return;
    for (i = 0; i < line_count; i++) {
        _lwrite(file, lines[i], lstrlen(lines[i]));
        _lwrite(file, "\r\n", 2);
    }
    _lclose(file);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    DWORD version = GetVersion();

    (void)previous;
    (void)command;
    (void)show;
    wsprintf(next_line(), "== start, GetVersion %04X%04X, own instance %04X",
             HIWORD(version), LOWORD(version), (UINT)instance);
    probe("NOTEPAD.EXE", "NOTEPAD", "Notepad");
    probe("WINHELP.EXE", "WINHELP", "MS_WINHELP");
    lstrcpy(next_line(), "== end");
    write_log(instance);
    return 0;
}
