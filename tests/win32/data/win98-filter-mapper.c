/* What the filter mapper of DirectShow's first versions
 * (CLSID_FilterMapper, IFilterMapper) answers and writes in the registry
 * on Windows 98 (issue 2193).
 *
 * It writes its results to MAPPRB.TXT, in its own folder: each call's
 * result, then the registry keys under the GUIDs it made up. It lists no
 * other keys, and takes out what it wrote. The log is closed after every
 * line, so a crash leaves the lines before it. The calls with NULL
 * pointers are last.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>

static const GUID clsid_mapper = {0xe436ebb2, 0x524f, 0x11ce,
    {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID clsid_mapper2 = {0xcda42200, 0xbd88, 0x11d0,
    {0xbd, 0x4e, 0x00, 0xa0, 0xc9, 0x11, 0xce, 0x86}};
static const GUID iid_mapper = {0x56a868a3, 0x0ad4, 0x11ce,
    {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_mapper2 = {0xb79bb0b0, 0x33c1, 0x11d1,
    {0xab, 0xe1, 0x00, 0xa0, 0xc9, 0x05, 0xf3, 0x75}};
static const GUID iid_mapper3 = {0xb79bb0b1, 0x33c1, 0x11d1,
    {0xab, 0xe1, 0x00, 0xa0, 0xc9, 0x05, 0xf3, 0x75}};
static const GUID iid_unknown = {0, 0, 0,
    {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

#define MADE_UP(n) {0x5ab10000 + (n), 0x7a31, 0x4c02, \
    {0x91, 0x5e, 0x3d, 0x20, 0x6f, 0x11, 0x84, 0xc7}}
static const GUID filter = MADE_UP(1);
static const GUID absent = MADE_UP(2);
static const GUID peer = MADE_UP(3);
static const GUID major = MADE_UP(4);
static const GUID minor = MADE_UP(5);
static const GUID none;

static const char filter_text[] = "{5AB10001-7A31-4C02-915E-3D206F1184C7}";
static const char absent_text[] = "{5AB10002-7A31-4C02-915E-3D206F1184C7}";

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

/* An instance's GUID is new on each run, so it isn't written out. */
static void dump_instance(const GUID *instance)
{
    char text[40];
    WCHAR wide[40];

    say("  the instance is %s", IsEqualGUID(instance, &none) ? "all zeros"
        : IsEqualGUID(instance, &filter) ? "the filter" : "another GUID");
    if (IsEqualGUID(instance, &none))
        return;
    StringFromGUID2(instance, wide, 40);
    WideCharToMultiByte(CP_ACP, 0, wide, -1, text, 40, NULL, NULL);
    dump_all(text);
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

static void interfaces(const char *what, const GUID *clsid)
{
    static const GUID *const iids[] = {
        &iid_unknown, &iid_mapper, &iid_mapper2, &iid_mapper3
    };
    static const char *const names[] = {
        "IUnknown", "IFilterMapper", "IFilterMapper2", "IFilterMapper3"
    };
    mapper *m, *other;
    HRESULT hr;
    int i, j;

    for (i = 0; i < 4; i++) {
        m = NULL;
        hr = CoCreateInstance(clsid, NULL, CLSCTX_INPROC_SERVER, iids[i],
                              (void **)&m);
        say("%s as %s: %08lx, %s", what, names[i], hr, m ? "given" : "NULL");
        if (FAILED(hr) || !m)
            continue;
        for (j = 0; j < 4; j++) {
            other = NULL;
            hr = m->v->query(m, iids[j], (void **)&other);
            say("  QueryInterface %s: %08lx, %s", names[j], hr,
                !other ? "NULL" : other == m ? "the same" : "another");
            if (SUCCEEDED(hr) && other)
                other->v->release(other);
        }
        m->v->release(m);
    }
}

static void calls(mapper *m)
{
    GUID instance, instance2;
    HKEY key;
    char path[200];

    say("1 before any call");
    parents();
    dump_all(filter_text);
    dump_all(absent_text);
    say("2 the same snapshot, with no call between");
    parents();
    dump_all(filter_text);
    dump_all(absent_text);

    say("3 UnregisterFilter of one that isn't there: %08lx",
        m->v->unreg(m, absent));
    dump_all(absent_text);
    say("4 UnregisterPin of a filter that isn't there: %08lx",
        m->v->unreg_pin(m, absent, L"In"));
    say("5 UnregisterFilterInstance of one that isn't there: %08lx",
        m->v->unreg_instance(m, absent));
    dump_all(absent_text);

    /* What a DLL writes of its class before it calls the mapper. */
    wsprintfA(path, "CLSID\\%s", filter_text);
    if (RegCreateKeyA(HKEY_CLASSES_ROOT, path, &key) == ERROR_SUCCESS) {
        RegSetValueA(key, NULL, REG_SZ, "Class", 5);
        RegSetValueA(key, "InprocServer32", REG_SZ, "none.ax", 7);
        RegCloseKey(key);
    }
    say("6 the class made, with no call");
    dump_all(filter_text);
    say("7 UnregisterFilter with only the class there: %08lx",
        m->v->unreg(m, filter));
    dump_all(filter_text);

    say("8 RegisterFilter: %08lx",
        m->v->reg(m, filter, L"Probe filter", 0x600000));
    parents();
    dump_all(filter_text);
    say("9 RegisterFilter again, another name and merit: %08lx",
        m->v->reg(m, filter, L"Probe again", 0x400001));
    dump_all(filter_text);
    say("10 RegisterPin In, all FALSE: %08lx",
        m->v->reg_pin(m, filter, L"In", FALSE, FALSE, FALSE, FALSE, none,
                      NULL));
    dump_all(filter_text);
    say("11 RegisterPin Out, 1, 2, 3 and 4, connected: %08lx",
        m->v->reg_pin(m, filter, L"Out", 1, 2, 3, 4, peer, L"Peer"));
    dump_all(filter_text);
    say("12 RegisterPin Out again, all FALSE, not connected: %08lx",
        m->v->reg_pin(m, filter, L"Out", FALSE, FALSE, FALSE, FALSE, none,
                      NULL));
    dump_all(filter_text);
    say("13 RegisterPinType In major minor: %08lx",
        m->v->reg_type(m, filter, L"In", major, minor));
    dump_all(filter_text);
    say("14 the same again: %08lx",
        m->v->reg_type(m, filter, L"In", major, minor));
    say("15 RegisterPinType In major and zeros: %08lx",
        m->v->reg_type(m, filter, L"In", major, none));
    say("16 RegisterPinType Out zeros: %08lx",
        m->v->reg_type(m, filter, L"Out", none, none));
    dump_all(filter_text);

    say("17 RegisterPinType of a pin that isn't there: %08lx",
        m->v->reg_type(m, filter, L"Gone", major, minor));
    dump_all(filter_text);
    say("18 RegisterPin of a filter that isn't there: %08lx",
        m->v->reg_pin(m, absent, L"In", FALSE, FALSE, FALSE, FALSE, none,
                      NULL));
    dump_all(absent_text);
    say("19 RegisterPinType of a filter that isn't there: %08lx",
        m->v->reg_type(m, absent, L"In", major, minor));
    dump_all(absent_text);

    ZeroMemory(&instance, sizeof(instance));
    ZeroMemory(&instance2, sizeof(instance2));
    say("20 RegisterFilterInstance: %08lx",
        m->v->reg_instance(m, filter, L"Probe instance", &instance));
    dump_instance(&instance);
    dump_all(filter_text);
    say("21 RegisterFilterInstance again: %08lx",
        m->v->reg_instance(m, filter, L"Probe instance", &instance2));
    say("  %s", IsEqualGUID(&instance, &instance2) ? "the same" : "another");
    dump_instance(&instance2);
    say("22 RegisterFilterInstance of a filter that isn't there: %08lx",
        m->v->reg_instance(m, absent, L"Probe instance", &instance2));
    dump_instance(&instance2);
    say("23 UnregisterFilterInstance of it: %08lx",
        m->v->unreg_instance(m, instance2));
    dump_instance(&instance2);
    say("24 UnregisterFilterInstance of the first: %08lx",
        m->v->unreg_instance(m, instance));
    dump_instance(&instance);

    say("25 UnregisterPin of a pin that isn't there: %08lx",
        m->v->unreg_pin(m, filter, L"Nowhere"));
    say("26 UnregisterPin In: %08lx", m->v->unreg_pin(m, filter, L"In"));
    dump_all(filter_text);
    say("27 UnregisterFilter: %08lx", m->v->unreg(m, filter));
    dump_all(filter_text);
    say("28 the same again: %08lx", m->v->unreg(m, filter));
    dump_all(filter_text);
    say("29 UnregisterFilter of what 18 and 19 wrote: %08lx",
        m->v->unreg(m, absent));
    dump_all(absent_text);
    parents();

    say("the calls with NULL pointers follow");
    say("30 RegisterFilter with no name");
    say("  %08lx", m->v->reg(m, filter, NULL, 0x600000));
    dump_all(filter_text);
    say("31 RegisterPin with no name");
    say("  %08lx", m->v->reg_pin(m, filter, NULL, FALSE, FALSE, FALSE, FALSE,
                                 none, NULL));
    say("32 RegisterPinType with no name");
    say("  %08lx", m->v->reg_type(m, filter, NULL, major, minor));
    say("33 UnregisterPin with no name");
    say("  %08lx", m->v->unreg_pin(m, filter, NULL));
    say("34 RegisterFilterInstance with no name");
    say("  %08lx", m->v->reg_instance(m, filter, NULL, &instance));
    dump_all(filter_text);
    say("35 RegisterFilterInstance with nowhere for the instance");
    say("  %08lx", m->v->reg_instance(m, filter, L"Probe instance", NULL));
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
    lstrcpyA(slash, "MAPPRB.TXT");
    DeleteFileA(log_name);

    say("CoInitialize: %08lx", CoInitialize(NULL));
    say("a class that isn't there: %08lx",
        CoCreateInstance(&absent, NULL, CLSCTX_INPROC_SERVER, &iid_unknown,
                         (void **)&m));
    interfaces("CLSID_FilterMapper", &clsid_mapper);
    interfaces("CLSID_FilterMapper2", &clsid_mapper2);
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
    MessageBoxA(NULL, "Done.", "MAPPRB", MB_OK);
    return 0;
}
