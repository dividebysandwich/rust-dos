#include <windows.h>
typedef BOOL (CALLBACK *Visitor)(char *, DWORD, DWORD, void *);
__declspec(dllimport) BOOL WINAPI EnumerateLoadedModules(HANDLE, Visitor, void *);

static HANDLE out;
static HMODULE pending;
static DWORD count, errors[64];
static char names[64][64];

static void line(char *fmt, ...) {
    char text[256];
    DWORD wrote;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(text, fmt, ap);
    va_end(ap);
    WriteFile(out, text, lstrlenA(text), &wrote, NULL);
}

static BOOL CALLBACK visit(char *name, DWORD base, DWORD size, void *ctx) {
    DWORD i = 0, e = GetLastError();
    if (count < 64) {
        errors[count] = e;
        while (i < 63 && name[i]) {
            names[count][i] = name[i];
            ++i;
        }
        names[count++][i] = 0;
    }
    if (ctx && count == 1) {
        line("released %u\r\n", FreeLibrary(pending));
        line("version present %u\r\n", GetModuleHandleA("version.dll") != NULL);
    }
    if (ctx) SetLastError(54321);
    return TRUE;
}

static void walk(int change) {
    DWORD i, result, last;
    count = 0;
    SetLastError(12345);
    result = EnumerateLoadedModules(NULL, visit, (void *)change);
    last = GetLastError();
    line("result %u count %u last %u\r\n", result, count, last);
    for (i = 0; i < count; ++i)
        line("%s entry %u\r\n", names[i], errors[i]);
}

void start(void) {
    HMODULE code, data;
    out = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    walk(0);
    pending = LoadLibraryA("version.dll");
    code = LoadLibraryA("wininet.dll");
    data = LoadLibraryExA("wininet.dll", NULL, LOAD_LIBRARY_AS_DATAFILE);
    line("version %u code %u data %u same %u\r\n", pending != NULL,
         code != NULL, data != NULL, code == data);
    walk(1);
    walk(0);
    line("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
