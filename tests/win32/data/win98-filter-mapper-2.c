/* More about RegisterPin and RegisterFilter of the filter mapper of
 * DirectShow's first versions (CLSID_FilterMapper, IFilterMapper) on
 * Windows 98 (issue 2193): what a flag, a filter or a pin to connect to
 * does on its own, and what a second call does to what is there.
 *
 * It writes its results to MAPPRB2.TXT, in its own folder: each call's
 * result, then the registry keys under the GUIDs it made up. It lists no
 * other keys, and takes out what it registered. The class's key stays,
 * as a DLL's would. The log is closed after every line, so a crash
 * leaves the lines before it. The call most likely to crash is last.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>

static const GUID clsid_mapper = {0xe436ebb2, 0x524f, 0x11ce,
    {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_mapper = {0x56a868a3, 0x0ad4, 0x11ce,
    {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};

#define MADE_UP(n) {0x6cd20000 + (n), 0x2b94, 0x4e17, \
    {0xa3, 0x48, 0x5f, 0x02, 0xd6, 0x37, 0x1c, 0x9b}}
static const GUID filter = MADE_UP(1);
static const GUID peer = MADE_UP(3);
static const GUID major = MADE_UP(4);
static const GUID minor = MADE_UP(5);
static const GUID none;

static const char filter_text[] = "{6CD20001-2B94-4E17-A348-5F02D6371C9B}";
static const char absent_text[] = "{6CD20002-2B94-4E17-A348-5F02D6371C9B}";

/* Where IFilterMapper2 puts a filter of no category. */
#define CATEGORY "CLSID\\{083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance"

/* IFilterMapper, with its GUIDs passed by value. EnumMatchingFilters,
 * its last method, isn't called. */
typedef struct mapper mapper;
typedef struct {
    HRESULT (__stdcall *query)(mapper *, const GUID *, void **);
    ULONG (__stdcall *add_ref)(mapper *);
    ULONG (__stdcall *release)(mapper *);
    HRESULT (__stdcall *reg)(mapper *, GUID, const WCHAR *, DWORD);
    HRESULT (__stdcall *reg_instance)(mapper *, GUID, const WCHAR *, GUID *);
    HRESULT (__stdcall *reg_pin)(mapper *, GUID, const WCHAR *, BOOL, BOOL,
                                 BOOL, BOOL, GUID, const WCHAR *);
    HRESULT (__stdcall *reg_type)(mapper *, GUID, const WCHAR *, GUID, GUID);
    HRESULT (__stdcall *unreg)(mapper *, GUID);
    HRESULT (__stdcall *unreg_instance)(mapper *, GUID);
    HRESULT (__stdcall *unreg_pin)(mapper *, GUID, const WCHAR *);
} methods;
struct mapper {
    const methods *v;
};

static char log_name[MAX_PATH];

static void say(const char *format, ...)
{
    static char text[1024];
    HANDLE file;
    DWORD done;
    va_list args;

    va_start(args, format);
    wvsprintfA(text, format, args);
    va_end(args);
    lstrcatA(text, "\r\n");
    file = CreateFileA(log_name, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return;
    SetFilePointer(file, 0, NULL, FILE_END);
    WriteFile(file, text, lstrlenA(text), &done, NULL);
    FlushFileBuffers(file);
    CloseHandle(file);
}

/* The key's values, then its subkeys, each with its own. Only ever
 * called with a key named by a made-up GUID. */
static void dump(const char *path, int depth)
{
    char name[300], child[700];
    unsigned char data[513];
    DWORD i, name_size, size, type, at;
    LONG err;
    HKEY key;

    err = RegOpenKeyExA(HKEY_CLASSES_ROOT, path, 0, KEY_READ, &key);
    if (err != ERROR_SUCCESS) {
        say("  no [%s]: error %ld", path, err);
        return;
    }
    say("  [%s]", path);
    for (i = 0;; i++) {
        name_size = sizeof(name);
        size = sizeof(data) - 1;
        err = RegEnumValueA(key, i, name, &name_size, NULL, &type, data,
                            &size);
        if (err != ERROR_SUCCESS)
            break;
        if (type == REG_SZ) {
            data[size] = 0;
            say("    '%s' string '%s', %lu bytes", name, data, size);
        } else if (type == REG_DWORD && size == 4) {
            say("    '%s' dword %08lx", name, *(DWORD *)data);
        } else {
            say("    '%s' type %lu, %lu bytes:", name, type, size);
            for (at = 0; at + 4 <= size; at += 4)
                say("      %03lx %08lx", at, *(DWORD *)(data + at));
        }
    }
    if (err != ERROR_NO_MORE_ITEMS)
        say("    the values stopped with error %ld", err);
    for (i = 0; depth < 8; i++) {
        name_size = sizeof(name);
        err = RegEnumKeyExA(key, i, name, &name_size, NULL, NULL, NULL, NULL);
        if (err != ERROR_SUCCESS)
            break;
        wsprintfA(child, "%s\\%s", path, name);
        dump(child, depth + 1);
    }
    RegCloseKey(key);
}

static void dump_all(const char *clsid)
{
    char path[200];

    wsprintfA(path, "Filter\\%s", clsid);
    dump(path, 0);
    wsprintfA(path, "CLSID\\%s", clsid);
    dump(path, 0);
    wsprintfA(path, CATEGORY "\\%s", clsid);
    dump(path, 0);
}

/* Whether a key is there, and nothing of what is in it. */
static void parent(const char *path)
{
    HKEY key;
    LONG err = RegOpenKeyExA(HKEY_CLASSES_ROOT, path, 0, KEY_READ, &key);

    say("  HKCR\\%s: %s (%ld)", path, err ? "not there" : "there", err);
    if (!err)
        RegCloseKey(key);
}

static void parents(void)
{
    parent("Filter");
    parent("CLSID");
    parent(CATEGORY);
}

/* The version in a module's fixed version information. */
static void version(const char *module)
{
    HMODULE handle = GetModuleHandleA(module);
    HRSRC found;
    const DWORD *data;
    DWORD size, i;

    if (!handle) {
        say("%s isn't loaded", module);
        return;
    }
    found = FindResourceA(handle, MAKEINTRESOURCEA(1), MAKEINTRESOURCEA(16));
    data = found ? (const DWORD *)LoadResource(handle, found) : NULL;
    size = found ? SizeofResource(handle, found) / 4 : 0;
    for (i = 0; data && i + 5 < size; i++) {
        if (data[i] == 0xfeef04bd) {
            say("%s %lu.%lu.%lu.%lu", module, data[i + 2] >> 16,
                data[i + 2] & 0xffff, data[i + 3] >> 16, data[i + 3] & 0xffff);
            return;
        }
    }
    say("%s has no version", module);
}

/* Takes Out away, so that the next RegisterPin makes it anew. */
static void no_out(mapper *m)
{
    HRESULT hr = m->v->unreg_pin(m, filter, L"Out");

    if (hr != S_OK)
        say("  UnregisterPin Out before the next step: %08lx", hr);
}

/* 12's call of the first probe (a new pin Out, the flags FALSE, and
 * nothing to connect to), with the changes the arguments make. */
static void pin(mapper *m, const char *what, BOOL rendered, BOOL output,
                BOOL zero, BOOL many, const GUID *to, const WCHAR *to_pin)
{
    no_out(m);
    say("%s", what);
    say("  %08lx", m->v->reg_pin(m, filter, L"Out", rendered, output, zero,
                                 many, *to, to_pin));
    dump_all(filter_text);
}

static void calls(mapper *m)
{
    HKEY key;
    char path[200];

    say("0 before any call");
    parents();
    dump_all(filter_text);
    dump_all(absent_text);
    wsprintfA(path, "CLSID\\%s", filter_text);
    if (RegCreateKeyA(HKEY_CLASSES_ROOT, path, &key) == ERROR_SUCCESS) {
        RegSetValueA(key, NULL, REG_SZ, "Class", 5);
        RegSetValueA(key, "InprocServer32", REG_SZ, "none.ax", 7);
        RegCloseKey(key);
    }
    say("RegisterFilter: %08lx",
        m->v->reg(m, filter, L"Probe filter", 0x600000));
    say("RegisterPin In: %08lx",
        m->v->reg_pin(m, filter, L"In", FALSE, FALSE, FALSE, FALSE, none,
                      NULL));
    dump_all(filter_text);

    pin(m, "A Out, all FALSE", 0, 0, 0, 0, &none, NULL);
    pin(m, "B bRendered 1", 1, 0, 0, 0, &none, NULL);
    pin(m, "B bRendered 2", 2, 0, 0, 0, &none, NULL);
    pin(m, "C bOutput 1", 0, 1, 0, 0, &none, NULL);
    pin(m, "C bOutput 2", 0, 2, 0, 0, &none, NULL);
    pin(m, "D bZero 1", 0, 0, 1, 0, &none, NULL);
    pin(m, "D bZero 2", 0, 0, 2, 0, &none, NULL);
    pin(m, "E bMany 1", 0, 0, 0, 1, &none, NULL);
    pin(m, "E bMany 2", 0, 0, 0, 2, &none, NULL);
    pin(m, "J all four 1", 1, 1, 1, 1, &none, NULL);
    pin(m, "K a pin to connect to, no filter", 0, 0, 0, 0, &none, L"Peer");
    pin(m, "L an empty pin name to connect to, no filter", 0, 0, 0, 0,
        &none, L"");
    pin(m, "M a filter and a pin to connect to, neither there", 0, 0, 0, 0,
        &peer, L"Peer");
    pin(m, "N this filter and its pin In to connect to", 0, 0, 0, 0,
        &filter, L"In");
    pin(m, "O 1, 2, 3 and 4, connected, as in 11", 1, 2, 3, 4, &peer,
        L"Peer");
    pin(m, "P a filter to connect to that isn't there, an empty pin name",
        0, 0, 0, 0, &peer, L"");
    pin(m, "Q A again", 0, 0, 0, 0, &none, NULL);

    say("R Out gets a type: %08lx",
        m->v->reg_type(m, filter, L"Out", major, minor));
    dump_all(filter_text);
    say("R Out again, which is there, all FALSE: %08lx",
        m->v->reg_pin(m, filter, L"Out", 0, 0, 0, 0, none, NULL));
    dump_all(filter_text);
    say("S the type again: %08lx",
        m->v->reg_type(m, filter, L"Out", major, minor));
    say("S Out again, which is there, bOutput 1: %08lx",
        m->v->reg_pin(m, filter, L"Out", 0, 1, 0, 0, none, NULL));
    dump_all(filter_text);

    say("T the type again: %08lx",
        m->v->reg_type(m, filter, L"Out", major, minor));
    dump_all(filter_text);
    say("T RegisterFilter of a filter with pins: %08lx",
        m->v->reg(m, filter, L"Probe again", 0x400001));
    dump_all(filter_text);

    say("U RegisterPin with an empty name");
    say("  %08lx",
        m->v->reg_pin(m, filter, L"", 0, 0, 0, 0, none, NULL));
    dump_all(filter_text);

    /* What a crash in V would leave is taken out by W first, and the
     * filter is made again for V. */
    say("W UnregisterFilter: %08lx", m->v->unreg(m, filter));
    dump_all(filter_text);

    say("V RegisterFilter: %08lx",
        m->v->reg(m, filter, L"Probe filter", 0x600000));
    say("V a filter to connect to that isn't there, and NULL for the pin");
    say("  %08lx", m->v->reg_pin(m, filter, L"Out", 0, 0, 0, 0, peer, NULL));
    dump_all(filter_text);
    say("V UnregisterFilter: %08lx", m->v->unreg(m, filter));
    dump_all(filter_text);
    parents();
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int show)
{
    mapper *m = NULL;
    HRESULT hr;
    char *slash, *p;

    (void)before;
    (void)line;
    (void)show;
    GetModuleFileNameA(self, log_name, 200);
    for (slash = p = log_name; *p; p++)
        if (*p == '\\')
            slash = p + 1;
    lstrcpyA(slash, "MAPPRB2.TXT");
    DeleteFileA(log_name);

    say("CoInitialize: %08lx", CoInitialize(NULL));
    m = NULL;
    hr = CoCreateInstance(&clsid_mapper, NULL, CLSCTX_INPROC_SERVER,
                          &iid_mapper, (void **)&m);
    version("QUARTZ.DLL");
    if (FAILED(hr) || !m) {
        say("no mapper: %08lx", hr);
    } else {
        calls(m);
        m->v->release(m);
    }
    say("end");
    CoUninitialize();
    MessageBoxA(NULL, "Done.", "MAPPRB2", MB_OK);
    return 0;
}
