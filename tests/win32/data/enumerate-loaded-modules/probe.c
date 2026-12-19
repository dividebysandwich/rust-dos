#include <windows.h>
static HANDLE log;
static void line(char *fmt, ...) {
    char text[1024];
    DWORD wrote;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(text, fmt, ap);
    va_end(ap);
    WriteFile(log, text, lstrlenA(text), &wrote, NULL);
}
typedef BOOL (WINAPI *Enum)(HANDLE, void *, void *);
static int count;
static BOOL CALLBACK visit(char *name, DWORD base, DWORD size, void *ctx) {
    PIMAGE_DOS_HEADER dos = (PIMAGE_DOS_HEADER)base;
    PIMAGE_NT_HEADERS nt = (PIMAGE_NT_HEADERS)(base + dos->e_lfanew);
    ++count;
    line("module %s base %d size %d ctx %d\r\n", name,
         GetModuleHandleA(name) == (HMODULE)base,
         nt->OptionalHeader.SizeOfImage == size, (int)ctx);
    SetLastError(54321);
    if (count == 1) LoadLibraryA("version.dll");
    return ctx != NULL;
}

void start(void) {
    DWORD i, r, e;
    HANDLE handles[6];
    HMODULE data;
    HMODULE h = LoadLibraryA("imagehlp.dll");
    Enum enumerate = (Enum)GetProcAddress(h,"EnumerateLoadedModules");
    log = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    line("ordinal4 %u\r\n", enumerate &&
         (FARPROC)enumerate == GetProcAddress(h, (LPCSTR)4));
    LoadLibraryA("winmm.dll");
    line("shell present %u\r\n", GetModuleHandleA("shell32.dll") != NULL);
    data = LoadLibraryExA("shell32.dll", NULL, LOAD_LIBRARY_AS_DATAFILE);
    line("data loaded %u\r\n", data != NULL);
    handles[0] = GetCurrentProcess();
    handles[1] = (HANDLE)77;
    handles[2] = NULL;
    handles[3] = NULL;
    handles[4] = (HANDLE)GetCurrentProcessId();
    handles[5] = OpenProcess(PROCESS_ALL_ACCESS, FALSE, GetCurrentProcessId());
    line("opened %u\r\n", handles[5] != NULL);
    if (!enumerate) {
        line("missing\r\ndone\r\n");
        CloseHandle(log);
        ExitProcess(1);
    }
    for (i = 0; i < 6; ++i) {
        count = 0;
        SetLastError(12345);
        r = enumerate(handles[i], visit, (void *)(i == 2 ? 0 : 42));
        e = GetLastError();
        line("case %u result %u count %d last %u\r\n", i, r, count, e);
    }
    line("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
