/* OleRegGetMiscStatus probe: what Windows 98 SE's OLE32 returns, and
 * what it leaves in the status, for a class that isn't registered, one
 * with no MiscStatus key, and MiscStatus keys whose values are strings,
 * a DWORD, text that isn't a number or nothing, with and without a
 * subkey for the aspect. The probe makes its own class's keys under
 * HKEY_CLASSES_ROOT\CLSID and deletes them at the end. A windowed
 * program with no window, no C runtime. Its log is C:\PRB\MISCST.TXT,
 * flushed after each line, ending with "done". */
#include <windows.h>
#include <ole2.h>
#include <stdarg.h>

static HANDLE out;

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

/* {6A1D3C55-0B41-4F9E-9C1F-2D7B5E8A4C01}, a class no one registers. */
static const CLSID test_class = {0x6a1d3c55, 0x0b41, 0x4f9e,
                                 {0x9c, 0x1f, 0x2d, 0x7b, 0x5e, 0x8a, 0x4c, 0x01}};
#define KEY "CLSID\\{6A1D3C55-0B41-4F9E-9C1F-2D7B5E8A4C01}"

static void ask(const char *what, DWORD aspect)
{
    DWORD status = 0xDEADBEEF;
    HRESULT hr = OleRegGetMiscStatus(&test_class, aspect, &status);
    say("%s, aspect %lu: hr %08lX status %08lX", what, aspect, hr, status);
}

static void set_string(const char *path, const char *text)
{
    LONG r = RegSetValueA(HKEY_CLASSES_ROOT, path, REG_SZ, text, lstrlenA(text));
    if (r != ERROR_SUCCESS)
        say("RegSetValueA %s failed: %ld", path, r);
}

static void delete_tree(void)
{
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1");
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus");
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY);
}

void start(void)
{
    HKEY key;
    DWORD dword = 77;

    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\MISCST.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    delete_tree();

    ask("not registered", 1);

    set_string(KEY, "Probe class");
    ask("no MiscStatus key", 1);

    RegCreateKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus", &key);
    RegCloseKey(key);
    ask("MiscStatus with no value", 1);

    set_string(KEY "\\MiscStatus", "131473");
    ask("MiscStatus \"131473\"", 1);
    ask("MiscStatus \"131473\"", 4);

    RegCreateKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1", &key);
    RegCloseKey(key);
    ask("subkey 1 with no value", 1);

    set_string(KEY "\\MiscStatus\\1", "5");
    ask("subkey 1 \"5\"", 1);
    ask("subkey 1 \"5\"", 2);

    set_string(KEY "\\MiscStatus\\1", "0x10");
    ask("subkey 1 \"0x10\"", 1);
    set_string(KEY "\\MiscStatus\\1", " 12abc");
    ask("subkey 1 \" 12abc\"", 1);
    set_string(KEY "\\MiscStatus\\1", "abc");
    ask("subkey 1 \"abc\"", 1);
    set_string(KEY "\\MiscStatus\\1", "4294967297");
    ask("subkey 1 \"4294967297\"", 1);

    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1");
    if (RegOpenKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus", &key) == ERROR_SUCCESS) {
        RegSetValueExA(key, NULL, 0, REG_DWORD, (BYTE *)&dword, 4);
        RegCloseKey(key);
    }
    ask("MiscStatus DWORD 77", 1);

    delete_tree();
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
