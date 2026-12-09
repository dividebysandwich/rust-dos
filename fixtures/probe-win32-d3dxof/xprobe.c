/* Observes the Win98 SE D3DXOF ABI with self-authored files. */
#include <windows.h>

typedef void *Dx;
typedef HRESULT (WINAPI *Factory)(Dx *);
typedef HRESULT (WINAPI *Query)(Dx, const GUID *, Dx *);
typedef ULONG (WINAPI *Release)(Dx);
typedef HRESULT (WINAPI *Register)(Dx, void *, DWORD);
typedef HRESULT (WINAPI *OpenEnum)(Dx, const void *, DWORD, Dx *);
typedef HRESULT (WINAPI *DxGetObject)(Dx, Dx *);
typedef HRESULT (WINAPI *GetType)(Dx, const GUID **);
typedef HRESULT (WINAPI *GetName)(Dx, char *, DWORD *);
typedef HRESULT (WINAPI *GetId)(Dx, GUID *);
typedef HRESULT (WINAPI *GetData)(Dx, const char *, DWORD *, void **);
typedef HRESULT (WINAPI *ByName)(Dx, const char *, Dx *);
typedef HRESULT (WINAPI *ById)(Dx, const GUID *, Dx *);

#define METHOD(o, n, type) ((type)(*(FARPROC **)(o))[n])
#define DROP(o) METHOD(o, 2, Release)(o)
#define MARKER ((void *)0x1234)
#define KEEP 0xDEADBEEFUL

static const GUID unk = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID data_iid = {
    0x3D82AB44, 0x62DA, 0x11CF,
    {0xAB, 0x39, 0x00, 0x20, 0xAF, 0x71, 0xE4, 0x33}
};
static const GUID reference_iid = {
    0x3D82AB45, 0x62DA, 0x11CF,
    {0xAB, 0x39, 0x00, 0x20, 0xAF, 0x71, 0xE4, 0x33}
};
static const GUID data_id = {
    0x84CBF201, 0xA0B1, 0x42B9,
    {0x9D, 0x0C, 0x52, 0x6A, 0x63, 0xA1, 0, 0xC0}
};

static HANDLE log_file;
static char line[512];
static BYTE templates[4096];

static const char *ptr_state(const void *p)
{
    return p == 0 ? "null" : p == MARKER ? "untouched" : "object";
}

static void emit(void)
{
    DWORD written;
    lstrcatA(line, "\r\n");
    WriteFile(log_file, line, lstrlenA(line), &written, NULL);
    FlushFileBuffers(log_file);
}

static void text(const char *s)
{
    lstrcpyA(line, s);
    emit();
}

static void result(const char *s, HRESULT hr, const void *p)
{
    wsprintfA(line, "%s: %08lX, %s", s, hr, ptr_state(p));
    emit();
}

static void status(const char *s, HRESULT hr)
{
    wsprintfA(line, "%s: %08lX", s, hr);
    emit();
}

static void number(const char *s, DWORD count)
{
    wsprintfA(line, "%s: %lu", s, count);
    emit();
}

static BOOL object_ok(HRESULT hr, const void *p)
{
    return SUCCEEDED(hr) && p && p != MARKER;
}

static Dx fetch(const char *label, Dx source, unsigned slot)
{
    Dx got = MARKER;
    HRESULT hr = METHOD(source, slot, DxGetObject)(source, &got);
    result(label, hr, got);
    return object_ok(hr, got) ? got : 0;
}

static Dx query(const char *label, Dx o, const GUID *iid)
{
    Dx got = MARKER;
    HRESULT hr = METHOD(o, 0, Query)(o, iid, &got);
    result(label, hr, got);
    return object_ok(hr, got) ? got : 0;
}

static void bytes(const char *label, const void *raw, DWORD size)
{
    DWORD i;
    const BYTE *p = raw;
    char *end;
    if (!raw || raw == MARKER || size > 80)
        return;
    wsprintfA(line, "%s:", label);
    end = line + lstrlenA(line);
    for (i = 0; i < size; i++) {
        wsprintfA(end, " %02X", (unsigned)p[i]);
        end += 3;
    }
    emit();
}

static void object_type(const char *label, Dx o)
{
    const GUID *g = MARKER;
    HRESULT hr = METHOD(o, 6, GetType)(o, &g);
    result(label, hr, g);
    if (object_ok(hr, g))
        bytes(" type GUID, memory order", g, sizeof *g);
}

static void names(Dx o)
{
    char name[64];
    DWORD size = KEEP;
    HRESULT hr = METHOD(o, 3, GetName)(o, NULL, &size);
    wsprintfA(line, " name size query: %08lX, size=%lu", hr, size);
    emit();
    name[0] = '!';
    name[1] = 0;
    size = 1;
    hr = METHOD(o, 3, GetName)(o, name, &size);
    wsprintfA(line, " short name buffer: %08lX, size=%lu, first=%02X",
              hr, size, (unsigned char)name[0]);
    emit();
    name[0] = 0;
    name[63] = 0;
    size = 63;
    hr = METHOD(o, 3, GetName)(o, name, &size);
    wsprintfA(line, " name: %08lX, size=%lu, '%s'", hr, size, name);
    emit();
}

static BOOL readable(const void *p, DWORD bytes)
{
    MEMORY_BASIC_INFORMATION m;
    ULONG_PTR offset = (ULONG_PTR)p;
    if (offset < 0x10000 || !VirtualQuery(p, &m, sizeof m) ||
        m.State != MEM_COMMIT || (m.Protect & (PAGE_NOACCESS | PAGE_GUARD)))
        return FALSE;
    offset -= (ULONG_PTR)m.BaseAddress;
    return offset <= m.RegionSize && bytes <= m.RegionSize - offset;
}

static void member(Dx o, const char *name, const BYTE *all, DWORD all_size)
{
    void *p = MARKER;
    DWORD size = KEEP;
    HRESULT hr = METHOD(o, 5, GetData)(o, name, &size, &p);
    LONG offset = -1;
    if (object_ok(hr, p) && all && (ULONG_PTR)p >= (ULONG_PTR)all &&
        (ULONG_PTR)p - (ULONG_PTR)all <= all_size)
        offset = (LONG)((ULONG_PTR)p - (ULONG_PTR)all);
    wsprintfA(line, " member %s: %08lX, size=%lu, %s, offset=%ld",
              name, hr, size, ptr_state(p), offset);
    emit();
    if (object_ok(hr, p) && !lstrcmpA(name, "label")) {
        const char *str;
        if (size == sizeof str && readable(p, size)) {
            str = *(const char **)p;
            wsprintfA(line, " label points to synthetic text: %u",
                      readable(str, 6) && str[0] == 'a' && str[1] == 'l' &&
                      str[2] == 'p' && str[3] == 'h' && str[4] == 'a' && str[5] == 0);
            emit();
        }
    } else if (object_ok(hr, p) && size <= 80 && readable(p, size)) {
        bytes(" member bytes", p, size);
    }
}

static void inspect(const char *label, Dx o, BOOL scene)
{
    DWORD size = KEEP, repeat_size = KEEP;
    void *p = MARKER, *repeat = MARKER;
    HRESULT hr, second;
    if (!o)
        return;
    text(label);
    names(o);
    object_type(" GetType", o);
    hr = METHOD(o, 5, GetData)(o, NULL, &size, &p);
    second = METHOD(o, 5, GetData)(o, NULL, &repeat_size, &repeat);
    wsprintfA(line, " GetData all: %08lX, size=%lu, %s, repeat=%u",
              hr, size, ptr_state(p),
              object_ok(hr, p) && SUCCEEDED(second) && p == repeat && size == repeat_size);
    emit();
    if (!object_ok(hr, p))
        return;
    if (scene) {
        member(o, "tag", p, size);
        member(o, "count", p, size);
        member(o, "points", p, size);
        member(o, "COUNT", p, size);
        member(o, "missing", p, size);
    } else {
        bytes(" whole", p, size);
        member(o, "id", p, size);
        member(o, "pos", p, size);
    }
}

static void register_trial(Dx x, const char *label, DWORD size, int at, BYTE replacement)
{
    BYTE old = templates[at];
    templates[at] = replacement;
    status(label, METHOD(x, 5, Register)(x, templates, size));
    templates[at] = old;
}

static Dx open_source(Dx x, const char *label, const void *source, DWORD mode)
{
    Dx e = MARKER;
    HRESULT hr = METHOD(x, 3, OpenEnum)(x, source, mode, &e);
    result(label, hr, e);
    return object_ok(hr, e) ? e : 0;
}

static Dx open_enum(Dx x, const char *label, const char *path)
{
    return open_source(x, label, path, 0);
}

static void source_options(Factory create, DWORD size)
{
    static char model[] = "xof 0302txt 0064\nProbeLeaf FromMemory { 3; 9.0;8.0;; }\n";
    struct {
        void *bytes;
        DWORD length;
    } memory = {model, sizeof model - 1};
    struct {
        HMODULE module;
        LPCSTR name;
        LPCSTR type;
    } resource = {NULL, MAKEINTRESOURCEA(300), RT_RCDATA};
    Dx x = NULL, e, data;

    if (create(&x) < 0 || !x)
        return;
    status("Register for alternate sources", METHOD(x, 5, Register)(x, templates, size));
    e = open_source(x, "Open from memory", &memory, 2);
    if (e) {
        data = fetch("Read object from memory", e, 3);
        inspect("Memory object data", data, FALSE);
        if (data)
            DROP(data);
        DROP(e);
    }
    memory.length = 15;
    e = open_source(x, "Open short header from memory", &memory, 2);
    if (e)
        DROP(e);
    resource.module = GetModuleHandleA(NULL);
    e = open_source(x, "Open from PE resource", &resource, 1);
    if (e) {
        data = fetch("Read object from PE resource", e, 3);
        inspect("Resource object data", data, FALSE);
        if (data)
            DROP(data);
        DROP(e);
    }
    resource.name = MAKEINTRESOURCEA(301);
    e = open_source(x, "Open missing PE resource", &resource, 1);
    if (e)
        DROP(e);
    DROP(x);
}

static void malformed_inputs(Factory create, DWORD size)
{
    Dx x = NULL, e, got;
    if (create(&x) < 0 || !x)
        return;
    e = open_enum(x, "Open text before any templates were registered", "C:\\XPROBE\\TREE.X");
    if (e) {
        got = fetch("Read object before any registration", e, 3);
        if (got)
            DROP(got);
        DROP(e);
    }
    register_trial(x, "Register short header", 15, 0, 'x');
    register_trial(x, "Register wrong magic", size, 0, 'b');
    register_trial(x, "Register wrong version", size, 4, '9');
    register_trial(x, "Register wrong encoding", size, 8, 'z');
    register_trial(x, "Register wrong float width", size, 12, '9');
    register_trial(x, "Register one-byte truncation", size - 1, 0, 'x');
    register_trial(x, "Register truncated field declaration", size - 9, 0, 'x');
    e = open_enum(x, "Open text after truncated registration", "C:\\XPROBE\\TREE.X");
    if (e) {
        got = fetch("Read first object after truncated registration", e, 3);
        if (got)
            DROP(got);
        DROP(e);
    }
    e = open_enum(x, "Open malformed header", "C:\\XPROBE\\BADHDR.X");
    if (e)
        DROP(e);
    e = open_enum(x, "Open missing file", "C:\\XPROBE\\MISSING.X");
    if (e)
        DROP(e);
    DROP(x);
}

static void explore(Dx x, DWORD size)
{
    Dx e, shared, root, unnamed, exhausted, child, embedded, ref, ref_iface;
    Dx resolved = NULL, more, ident, header, note;
    DWORD refs;
    status("Register binary templates", METHOD(x, 5, Register)(x, templates, size));
    e = open_enum(x, "Open text objects", "C:\\XPROBE\\TREE.X");
    if (!e) {
        DROP(x);
        return;
    }
    shared = fetch("Get first top-level object", e, 3);
    inspect("First top-level data", shared, FALSE);
    root = fetch("Get second top-level object", e, 3);
    inspect("Scene data before advancing the enum", root, TRUE);
    child = embedded = ref = ref_iface = NULL;
    if (root) {
        ident = query("Scene QueryInterface(IUnknown)", root, &unk);
        if (ident) {
            number(" Scene IUnknown is same pointer", ident == root);
            number(" Scene release queried identity", DROP(ident));
        }
        child = fetch("Get first child", root, 7);
        ref = fetch("Get second child", root, 7);
        more = fetch("Get exhausted child", root, 7);
        if (more)
            DROP(more);
    }
    if (child) {
        embedded = query("Child QueryInterface(Data)", child, &data_iid);
        if (embedded)
            number(" Child Data is same pointer", child == embedded);
        number("Release child object interface", DROP(child));
        inspect("Embedded child data", embedded, FALSE);
    }
    if (ref) {
        names(ref);
        ident = query("Ref QueryInterface(Data)", ref, &data_iid);
        if (ident)
            DROP(ident);
        ref_iface = query("Ref QueryInterface(DataReference)", ref, &reference_iid);
        if (ref_iface) {
            Dx object = MARKER;
            HRESULT hr = METHOD(ref_iface, 5, DxGetObject)(ref_iface, &object);
            result("Resolve the named reference", hr, object);
            if (object_ok(hr, object)) {
                resolved = object;
                number(" Resolve returns same object as first top level", resolved == shared);
            }
        }
    }

    unnamed = fetch("Get third top-level object", e, 3);
    inspect("Unnamed top-level data", unnamed, FALSE);
    header = fetch("Get WORD header object", e, 3);
    if (header) {
        DWORD used = KEEP;
        void *raw = MARKER;
        HRESULT hr = METHOD(header, 5, GetData)(header, NULL, &used, &raw);
        result("Header whole result", hr, raw);
        if (object_ok(hr, raw)) {
            bytes(" Header whole", raw, used);
            member(header, "major", raw, used);
            member(header, "minor", raw, used);
            member(header, "flags", raw, used);
        }
        DROP(header);
    }
    note = fetch("Get string object", e, 3);
    if (note) {
        member(note, "label", NULL, 0);
        DROP(note);
    }
    exhausted = fetch("Get exhausted top-level object", e, 3);
    if (exhausted)
        DROP(exhausted);

    number("Release enum; hold returned data", DROP(e));
    number("Release factory; hold returned data", DROP(x));
    inspect("Scene after releasing enum and factory", root, TRUE);
    if (root) {
        refs = DROP(root);
        number("Release scene; hold returned children", refs);
    }
    inspect("Embedded child after releasing its parent", embedded, FALSE);
    inspect("Resolved data after releasing the enum and scene", resolved, FALSE);
    if (ref_iface)
        number("Release queried reference", DROP(ref_iface));
    if (ref)
        number("Release reference object", DROP(ref));
    if (embedded)
        number("Release embedded object", DROP(embedded));
    if (resolved)
        number("Release resolved object", DROP(resolved));
    if (shared)
        number("Release first top-level object", DROP(shared));
    if (unnamed)
        number("Release unnamed object", DROP(unnamed));
}

static void duplicate_and_bad(Factory create, DWORD size)
{
    Dx x = NULL, e, more;
    if (create(&x) < 0 || !x)
        return;
    status("Register binary templates in another factory",
           METHOD(x, 5, Register)(x, templates, size));
    status("Register same templates again", METHOD(x, 5, Register)(x, templates, size));
    e = open_enum(x, "Open binary object", "C:\\XPROBE\\BINARY.X");
    if (e) {
        more = fetch("Read binary object", e, 3);
        inspect("Binary data with 32-bit file floats", more, FALSE);
        if (more)
            DROP(more);
        DROP(e);
    }
    e = open_enum(x, "Open duplicate inline templates", "C:\\XPROBE\\INLINE.X");
    if (e) {
        more = fetch("Read object after duplicate inline templates", e, 3);
        if (more)
            DROP(more);
        DROP(e);
    }
    e = open_enum(x, "Open incomplete object", "C:\\XPROBE\\BAD.X");
    if (e) {
        more = fetch("Read incomplete object", e, 3);
        if (more)
            DROP(more);
        DROP(e);
    }
    DROP(x);
}

static void lookup(Factory create, DWORD size)
{
    Dx x = NULL, e, one, named, got = MARKER;
    HRESULT hr;
    GUID id;

    if (create(&x) < 0 || !x)
        return;
    status("Register for lookup", METHOD(x, 5, Register)(x, templates, size));
    e = open_enum(x, "Open lookup file", "C:\\XPROBE\\TREE.X");
    if (e) {
        named = MARKER;
        hr = METHOD(e, 5, ByName)(e, "Shared", &named);
        result("Lookup by name before enumeration", hr, named);
        if (object_ok(hr, named)) {
            hr = METHOD(named, 4, GetId)(named, &id);
            status("Get explicitly supplied object ID", hr);
            if (SUCCEEDED(hr))
                bytes("object ID bytes", &id, sizeof id);
        } else {
            named = NULL;
        }
        one = fetch("Read first lookup object", e, 3);
        if (one) {
            names(one);
            number(" first next result is named object", one == named);
            got = MARKER;
            hr = METHOD(e, 5, ByName)(e, "sHaReD", &got);
            result("Lookup by mixed-case name", hr, got);
            if (object_ok(hr, got)) {
                number(" name lookup returns same interface", got == named);
                DROP(got);
            }
            got = MARKER;
            hr = METHOD(e, 4, ById)(e, &data_id, &got);
            result("Lookup by object ID", hr, got);
            if (object_ok(hr, got)) {
                number(" ID lookup returns same interface", got == named);
                DROP(got);
            }
            DROP(one);
        }
        got = MARKER;
        hr = METHOD(e, 5, ByName)(e, "Missing", &got);
        result("Lookup missing name", hr, got);
        one = fetch("Read next after missing name lookup", e, 3);
        if (one)
            DROP(one);
        if (named)
            DROP(named);
        DROP(e);
    }
    DROP(x);
}

static void children(Dx data)
{
    Dx child, iface, target;
    unsigned i;
    for (i = 0; i < 3; i++) {
        child = fetch("  child", data, 7);
        if (!child)
            return;
        iface = query("  child QueryInterface(DataReference)", child, &reference_iid);
        if (iface) {
            target = fetch("  resolve", iface, 5);
            if (target) {
                names(target);
                DROP(target);
            }
            DROP(iface);
        }
        DROP(child);
    }
}

/* Every top-level object of one file and its children. */
static void walk(Factory create, DWORD size, const char *label, const char *path)
{
    Dx x = NULL, e, data;
    unsigned i;
    DWORD used;
    void *raw;
    HRESULT hr;
    if (create(&x) < 0 || !x)
        return;
    text(label);
    status(" register", METHOD(x, 5, Register)(x, templates, size));
    e = open_enum(x, " open", path);
    for (i = 0; e && i < 4; i++) {
        data = fetch(" object", e, 3);
        if (!data)
            break;
        names(data);
        used = KEEP;
        raw = MARKER;
        hr = METHOD(data, 5, GetData)(data, NULL, &used, &raw);
        wsprintfA(line, " GetData all: %08lX, size=%lu", hr, used);
        emit();
        if (object_ok(hr, raw))
            bytes(" whole", raw, used);
        children(data);
        DROP(data);
    }
    if (e)
        DROP(e);
    DROP(x);
}

static void exporter_shapes(Factory create, DWORD size)
{
    walk(create, size, "Hyphenated names", "C:\\XPROBE\\HYPHEN.X");
    walk(create, size, "Registered template redeclared with an undefined type",
         "C:\\XPROBE\\REDECL.X");
    walk(create, size, "Binary redeclaration with an undefined type",
         "C:\\XPROBE\\REDECLB.X");
    walk(create, size, "Unused template with an undefined type", "C:\\XPROBE\\UNUSED.X");
    walk(create, size, "Used template with an undefined type", "C:\\XPROBE\\USED.X");
    walk(create, size, "Stray value in an array", "C:\\XPROBE\\STRAY.X");
}

void start(void)
{
    HMODULE dll;
    HANDLE f;
    DWORD size = 0;
    Dx x = MARKER;
    Factory create;
    HRESULT hr;
    BOOL completed = FALSE;
    log_file = CreateFileA("C:\\XPROBE\\RESULTS.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    text("Authored D3DXOF probe");
    dll = LoadLibraryA("D3DXOF.DLL");
    if (!dll) {
        number("LoadLibrary(D3DXOF.DLL) failed, GetLastError", GetLastError());
        goto done;
    }
    create = (Factory)(ULONG_PTR)GetProcAddress(dll, "DirectXFileCreate");
    if (!create) {
        number("GetProcAddress(DirectXFileCreate) failed, GetLastError", GetLastError());
        goto done;
    }
    number("Factory is ordinal one",
           (ULONG_PTR)create == (ULONG_PTR)GetProcAddress(dll, MAKEINTRESOURCEA(1)));
    hr = create(&x);
    result("DirectXFileCreate", hr, x);
    if (!object_ok(hr, x))
        goto done;
    f = CreateFileA("C:\\XPROBE\\TMPL.X", GENERIC_READ, FILE_SHARE_READ, NULL,
                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (f == INVALID_HANDLE_VALUE) {
        number("Open authored template file failed", GetLastError());
        DROP(x);
        goto done;
    }
    if (!ReadFile(f, templates, sizeof templates, &size, NULL))
        size = 0;
    CloseHandle(f);
    number("Authored binary template size", size);
    if (size < 16) {
        DROP(x);
        goto done;
    }
    malformed_inputs(create, size);
    duplicate_and_bad(create, size);
    lookup(create, size);
    source_options(create, size);
    exporter_shapes(create, size);
    explore(x, size);
    text("done");
    completed = TRUE;

done:
    CloseHandle(log_file);
    ExitProcess(completed ? 0 : 1);
}
