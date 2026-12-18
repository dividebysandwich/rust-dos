#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <string.h>
extern DWORD WINAPI LoadLibrary16(LPCSTR);
extern DWORD WINAPI GetProcAddress16(DWORD, LPCSTR);
typedef DWORD (WINAPI *Mapper)(void *);
static FARPROC qt;
static WORD load(DWORD entry, DWORD file);
#pragma aux load = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push eax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [eax] value [ax] modify [ecx edx];

static DWORD module, find_module;
static WORD load_module(DWORD entry, DWORD file);
#pragma aux load_module = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push eax" "push 0" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [eax] value [ax] modify [ecx edx];

static WORD release(DWORD entry, WORD instance);
#pragma aux release = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push ax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] value [ax] modify [ecx edx];

static void check(HANDLE f, DWORD fn, DWORD drop, Mapper map,
                  char *name, char *path)
{
    char line[128];
    DWORD n;
    DWORD file = map(path);
    WORD result;
    if (load(find_module, map("PARENT")) || load(find_module, map("CHILD"))) {
        wsprintfA(line, "%s already loaded\r\n", name);
        WriteFile(f, line, lstrlenA(line), &n, NULL);
        return;
    }
    result = fn == module ? load_module(fn, file) : load(fn, file);
    wsprintfA(line, "%s loaded=%u error=%u\r\n", name, result >= 32,
              result < 32 ? result : 0);
    WriteFile(f, line, lstrlenA(line), &n, NULL);
    if (result >= 32)
        release(drop, result);
}

static int on_path(char *dir)
{
    char path[2048], *p, *q;
    DWORD size = GetEnvironmentVariableA("PATH", path, sizeof(path));
    if (!size || size >= sizeof(path))
        return 0;
    for (p = path; p && *p; p = q) {
        q = strchr(p, ';');
        if (q)
            *q++ = 0;
        if (!lstrcmpiA(p, dir))
            return 1;
    }
    return 0;
}

static char *location(WORD h)
{
    if (GetProcAddress16(h, "HERE"))
        return "current";
    if (GetProcAddress16(h, "BESIDE"))
        return "executable";
    if (GetProcAddress16(h, "INWIN"))
        return "windows";
    if (GetProcAddress16(h, "INSYS"))
        return "system";
    if (GetProcAddress16(h, "ROOTDIR"))
        return on_path("C:\\") ? "root on PATH" : "root outside PATH";
    if (GetProcAddress16(h, "CMDDIR"))
        return on_path("C:\\WINDOWS\\COMMAND") ?
            "command on PATH" : "command outside PATH";
    return "unknown";
}

static void order(HANDLE f, DWORD fn, DWORD drop, Mapper map,
                  char *name, char *lib, int nested)
{
    char line[128], file[64], parent[16], error[32];
    DWORD n;
    WORD result;
    char *which = "already loaded";
    wsprintfA(parent, "N%s", lib);
    if (nested)
        wsprintfA(file, "C:\\TREE\\%s.DLL", parent);
    else
        wsprintfA(file, "%s.DLL", lib);
    if (!load(find_module, map(lib)) && !load(find_module, map(parent))) {
        result = fn == module ? load_module(fn, map(file)) : load(fn, map(file));
        wsprintfA(error, "error %u", result);
        which = error;
        if (result >= 32) {
            which = location(nested ? load(find_module, map(lib)) : result);
            release(drop, result);
        }
    }
    wsprintfA(line, "%s %s %s chose=%s\r\n",
              fn == module ? "module" : "library",
              nested ? "import" : "direct", name, which);
    WriteFile(f, line, lstrlenA(line), &n, NULL);
}

static void both(HANDLE f, DWORD fn, DWORD drop, Mapper map,
                 char *name, char *lib)
{
    int nested;
    for (nested = 0; nested <= 1; ++nested) {
        order(f, fn, drop, map, name, lib, nested);
        order(f, module, drop, map, name, lib, nested);
    }
}


int WINAPI WinMain(HINSTANCE i, HINSTANCE prev, LPSTR cmd, int show)
{
    HANDLE f;
    char line[256];
    DWORD h, fn, n;
    DWORD drop;
    HMODULE k = GetModuleHandleA("KERNEL32.DLL");
    Mapper map = (Mapper)GetProcAddress(k, "MapLS");
    qt = GetProcAddress(k, "QT_Thunk");
    f = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                    CREATE_ALWAYS, 0, NULL);
    h = LoadLibrary16("KRNL386.EXE");
    fn = GetProcAddress16(h, "LoadLibrary");
    module = GetProcAddress16(h, "LoadModule");
    drop = GetProcAddress16(h, "FreeLibrary");
    find_module = GetProcAddress16(h, "GetModuleHandle");
    if (module && fn && drop && find_module && map && qt &&
        SetCurrentDirectoryA("C:\\")) {
        check(f, fn, drop, map, "parent beside exe", "C:\\PRB\\PARENT.DLL");
        check(f, fn, drop, map, "parent elsewhere", "C:\\ALT\\PARENT.DLL");
        check(f, fn, drop, map, "bare child", "CHILD.DLL");
        check(f, fn, drop, map, "absolute child", "C:\\PRB\\CHILD.DLL");
        check(f, fn, drop, map, "absent", "XXNOTPRB.DLL");
        check(f, module, drop, map, "module import", "C:\\ALT\\PARENT.DLL");
        check(f, module, drop, map, "module bare", "CHILD.DLL");
        check(f, module, drop, map, "module absent", "XXNOTPRB.DLL");
        check(f, fn, drop, map, "no extension", "CHILD");
        check(f, fn, drop, map, "absolute no extension", "C:\\PRB\\CHILD");
        check(f, module, drop, map, "module no extension", "CHILD");
        check(f, fn, drop, map, "exe match", "XEXEC");
        check(f, module, drop, map, "module exe match", "XEXEC");
        check(f, fn, drop, map, "exact match", "XBARE");
        check(f, module, drop, map, "module exact match", "XBARE");
        if (SetCurrentDirectoryA("C:\\ALT")) {
            both(f, fn, drop, map, "cwd vs exe vs path", "Q4264");
            both(f, fn, drop, map, "windows vs exe", "QW4264");
            both(f, fn, drop, map, "system vs exe", "QS4264");
            both(f, fn, drop, map, "path only", "QP4264");
            both(f, fn, drop, map, "missing", "QM4264");
        }
        if (SetCurrentDirectoryA("C:\\TREE"))
            both(f, fn, drop, map, "exe vs path", "Q4264");
        line[0] = 0;
    } else {
        lstrcpyA(line, "setup failed\r\n");
    }
    lstrcatA(line, "done\r\n");
    WriteFile(f, line, lstrlenA(line), &n, NULL);
    CloseHandle(f);
    return 0;
}
