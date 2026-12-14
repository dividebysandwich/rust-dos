#define WIN32_LEAN_AND_MEAN
#include <windows.h>
extern DWORD WINAPI LoadLibrary16(LPCSTR);
extern DWORD WINAPI GetProcAddress16(DWORD, LPCSTR);
typedef DWORD (WINAPI *Mapper)(void *);
static FARPROC qt;
static WORD load(DWORD entry, DWORD file);
#pragma aux load = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push eax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [eax] value [ax] modify [ecx edx];

static DWORD module;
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
    WORD result = fn == module ? load_module(fn, file) : load(fn, file);
    wsprintfA(line, "%s loaded=%u error=%u\r\n", name, result >= 32,
              result < 32 ? result : 0);
    WriteFile(f, line, lstrlenA(line), &n, NULL);
    if (result >= 32)
        release(drop, result);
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
    if (module && fn && drop && map && qt && SetCurrentDirectoryA("C:\\")) {
        check(f, fn, drop, map, "parent beside exe", "C:\\PRB\\PARENT.DLL");
        check(f, fn, drop, map, "parent elsewhere", "C:\\ALT\\PARENT.DLL");
        check(f, fn, drop, map, "bare child", "CHILD.DLL");
        check(f, fn, drop, map, "absolute child", "C:\\PRB\\CHILD.DLL");
        check(f, fn, drop, map, "absent", "XXNOTPRB.DLL");
        check(f, module, drop, map, "module import", "C:\\ALT\\PARENT.DLL");
        check(f, module, drop, map, "module bare", "CHILD.DLL");
        check(f, module, drop, map, "module absent", "XXNOTPRB.DLL");
        line[0] = 0;
    } else {
        lstrcpyA(line, "setup failed\r\n");
    }
    lstrcatA(line, "done\r\n");
    WriteFile(f, line, lstrlenA(line), &n, NULL);
    CloseHandle(f);
    return 0;
}
