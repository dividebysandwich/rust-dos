/* CLASS32.EXE: which registry entries of a class OLESVR32's
 * OleRegisterServer needs, as olesvr.c asks the 16-bit library. Writes
 * C:\PRB\CLASS32.TXT. */
#include <windows.h>
#include <stdarg.h>

static void say(const char *fmt, ...)
{
    char line[400];
    DWORD w;
    HANDLE f;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    f = CreateFileA("C:\\PRB\\CLASS32.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

/* An OLESERVER: a pointer to its table of six callbacks, which nobody
 * but OleRevokeServer calls (Release, the last). */
static long WINAPI one(void *object)
{
    say("  a callback");
    return 0;
}
static void *table[6] = {one, one, one, one, one, one};
static struct {
    void **table;
} server = {table};

static long(WINAPI *reg)(const char *, void *, long *, HINSTANCE, int);
static long(WINAPI *revoke)(long);

static void needs(const char *name, const char *key, const char *value)
{
    char path[100];
    long h = 0x12345678, s, set;
    wsprintfA(path, "%s%s", name, key);
    set = RegSetValueA(HKEY_CLASSES_ROOT, path, REG_SZ, value, lstrlenA(value));
    say("%s = \"%s\" (%ld)", path, value, set);
    s = reg(name, &server, &h, GetModuleHandleA(0), 1);
    say("OleRegisterServer = %ld, handle %s", s,
        h == 0x12345678 ? "left alone" : h ? "written" : "0");
    if (h && h != 0x12345678)
        say("  revoked = %ld", revoke(h));
    RegDeleteKeyA(HKEY_CLASSES_ROOT, name);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE m = LoadLibraryA("OLESVR32.DLL");
    long h = 0x12345678;
    say("version=%08lX OLESVR32 %s", GetVersion(), m ? "loaded" : "missing");
    reg = (void *)GetProcAddress(m, "OleRegisterServer");
    revoke = (void *)GetProcAddress(m, "OleRevokeServer");
    needs("RdOleA", "", "x");
    needs("RdOleB", "\\protocol", "");
    needs("RdOleC", "\\protocol\\StdFileEditing", "");
    needs("RdOleD", "\\protocol\\StdFileEditing\\server", "");
    needs("RdOleE", "\\protocol\\StdFileEditing\\server", "class32.exe");
    needs("RdOleF", "\\protocol\\StdExecute\\server", "class32.exe");
    needs("RdOleG", "\\protocol\\StdFileEditing\\verb\\0", "Edit");
    say("no key: OleRegisterServer = %ld", reg("RdOleNotThere", &server, &h, inst, 1));
    say("done");
    return 0;
}
