#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef DWORD (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef DWORD (FAR PASCAL *MakeMoniker)(LPSTR, LPMONIKER FAR *);
typedef DWORD (FAR PASCAL *MakeContext)(DWORD, LPBC FAR *);
typedef DWORD (FAR PASCAL *GetMalloc)(DWORD, LPMALLOC FAR *);
typedef DWORD (FAR PASCAL *GetRot)(DWORD, LPRUNNINGOBJECTTABLE FAR *);

static char relative[] = "BLOCKS.BRK";
static char alternate[] = ".\\Blocks.Brk";
static char absolute[] = "C:\\BRICKS\\BLOCKS.BRK";
static char empty[] = "";
static char missing[] = "Z:\\BRICKS\\MISSING.BRK";

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[120];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static LPMONIKER inspect(HFILE log, LPCSTR label, MakeMoniker make,
                        LPSTR path, LPBC bind, LPMALLOC allocator)
{
    DWORD result, kind = 0x11223344UL;
    CLSID clsid;
    LPSTR name = 0;
    LPMONIKER object = (LPMONIKER)0x11112222UL;

    result = make(path, &object);
    report(log, label, result);
    report(log, "  output kind (0 unchanged, 1 null, 2 object)",
           object == (LPMONIKER)0x11112222UL ? 0 : (object == 0 ? 1 : 2));
    if (result != 0 || !object)
        return 0;
    report(log, "  IsSystemMoniker", (DWORD)object->lpVtbl->IsSystemMoniker(object, &kind));
    report(log, "  kind", kind);
    memset(&clsid, 0, sizeof(clsid));
    report(log, "  GetClassID", (DWORD)object->lpVtbl->GetClassID(object, &clsid));
    report(log, "  class first field", clsid.Data1);
    result = (DWORD)object->lpVtbl->GetDisplayName(object, bind, 0, &name);
    report(log, "  GetDisplayName", result);
    if (result == 0 && name) {
        char line[120];
        int length = wsprintf(line, "  name <%s>\r\n", name);
        _lwrite(log, line, length);
        if (allocator)
            allocator->lpVtbl->Free(allocator, name);
    }
    return object;
}

static DWORD reference_count(LPMONIKER object)
{
    object->lpVtbl->AddRef(object);
    return object->lpVtbl->Release(object);
}

static void ownership(HFILE log, LPRUNNINGOBJECTTABLE table, LPMONIKER key,
                      LPMONIKER object, DWORD flags)
{
    DWORD cookie = 0x11112222UL;
    DWORD result;
    LPUNKNOWN hit = 0;
    report(log, "test registration flags", flags);
    report(log, "separate object references before Register", reference_count(object));
    report(log, "key references before Register", reference_count(key));
    result = (DWORD)table->lpVtbl->Register(table, flags, (LPUNKNOWN)object, key, &cookie);
    report(log, "Register separate object", result);
    report(log, "Register wrote a cookie", cookie != 0 && cookie != 0x11112222UL);
    if (result & 0x80000000UL)
        report(log, "failed Register output unchanged", cookie == 0x11112222UL);
    report(log, "separate object references after Register", reference_count(object));
    report(log, "key references after Register", reference_count(key));
    if ((result & 0x80000000UL) == 0) {
        report(log, "GetObject", (DWORD)table->lpVtbl->GetObject(table, key, &hit));
        report(log, "GetObject returns original pointer", hit == (LPUNKNOWN)object);
        if (hit)
            hit->lpVtbl->Release(hit);
        report(log, "Revoke", (DWORD)table->lpVtbl->Revoke(table, cookie));
    }
    report(log, "separate object references after Revoke", reference_count(object));
    report(log, "key references after Revoke", reference_count(key));
}

static void lookup_details(HFILE log, LPRUNNINGOBJECTTABLE table,
                           MakeMoniker make, LPMONIKER key, DWORD flags)
{
    static char name[] = "PROXY.BRK";
    static IID unknown = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
    static IID moniker = {0x0f, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
    LPMONIKER source = 0;
    LPUNKNOWN hit = 0, again = 0, queried = 0;
    DWORD cookie = 0;
    report(log, "lookup details flags", flags);
    report(log, "create lookup source", make(name, &source));
    if (!source)
        return;

    report(log, "register lookup source",
           (DWORD)table->lpVtbl->Register(table, flags, (LPUNKNOWN)source, key, &cookie));
    if (!cookie) {
        source->lpVtbl->Release(source);
        return;
    }
    report(log, "first lookup", (DWORD)table->lpVtbl->GetObject(table, key, &hit));
    report(log, "second lookup", (DWORD)table->lpVtbl->GetObject(table, key, &again));
    report(log, "lookups share identity", hit && hit == again);
    report(log, "source references with proxy live", reference_count(source));
    if (again)
        again->lpVtbl->Release(again);
    if (hit) {
        report(log, "lookup QI IUnknown",
               (DWORD)hit->lpVtbl->QueryInterface(hit, &unknown, (void FAR * FAR *)&queried));
        report(log, "IUnknown equals lookup", hit == queried);
        if (queried)
            queried->lpVtbl->Release(queried);
        queried = 0;
        report(log, "lookup QI IMoniker",
               (DWORD)hit->lpVtbl->QueryInterface(hit, &moniker, (void FAR * FAR *)&queried));
        if (queried)
            queried->lpVtbl->Release(queried);
        hit->lpVtbl->Release(hit);
    }
    report(log, "last caller release", source->lpVtbl->Release(source));
    report(log, "IsRunning after caller release", (DWORD)table->lpVtbl->IsRunning(table, key));
    hit = (LPUNKNOWN)0x11112222UL;
    report(log, "lookup after caller release", (DWORD)table->lpVtbl->GetObject(table, key, &hit));
    report(log, "lookup result kind (0 unchanged, 1 null, 2 object)",
           hit == (LPUNKNOWN)0x11112222UL ? 0 : (hit ? 2 : 1));
    if (hit && hit != (LPUNKNOWN)0x11112222UL)
        hit->lpVtbl->Release(hit);
    report(log, "revoke after caller release", (DWORD)table->lpVtbl->Revoke(table, cookie));
    hit = (LPUNKNOWN)0x11112222UL;
    report(log, "lookup without registration", (DWORD)table->lpVtbl->GetObject(table, key, &hit));
    report(log, "missing lookup output kind (0 unchanged, 1 null, 2 object)",
           hit == (LPUNKNOWN)0x11112222UL ? 0 : (hit ? 2 : 1));
}
static DWORD custom_refs;
static DWORD custom_queries;
static IID unknown_iid = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

static STDMETHODIMP custom_query(LPUNKNOWN self, REFIID iid, void FAR * FAR *out)
{
    ++custom_queries;
    *out = 0;
    if (_fmemcmp(iid, &unknown_iid, sizeof(unknown_iid)) != 0)
        return (HRESULT)0x80000004UL;
    *out = self;
    ++custom_refs;
    return 0;
}

static STDMETHODIMP_(ULONG) custom_add(LPUNKNOWN self)
{
    (void)self;
    return ++custom_refs;
}

static STDMETHODIMP_(ULONG) custom_release(LPUNKNOWN self)
{
    (void)self;
    if (custom_refs)
        --custom_refs;
    return custom_refs;
}

static IUnknownVtbl custom_vtable = {custom_query, custom_add, custom_release};
static IUnknown custom = {&custom_vtable};

static void guest_object(HFILE log, LPRUNNINGOBJECTTABLE table,
                         LPMONIKER key, DWORD flags)
{
    LPUNKNOWN hit = 0, queried = 0, again = 0;
    DWORD cookie = 0;
    custom_refs = 1;
    custom_queries = 0;
    report(log, "custom flags", flags);
    report(log, "custom Register",
           (DWORD)table->lpVtbl->Register(table, flags, &custom, key, &cookie));
    report(log, "custom cookie nonzero", cookie != 0);
    report(log, "custom references after Register", custom_refs);
    report(log, "custom queries after Register", custom_queries);
    if (!cookie)
        return;
    report(log, "custom GetObject", (DWORD)table->lpVtbl->GetObject(table, key, &hit));
    report(log, "custom second GetObject", (DWORD)table->lpVtbl->GetObject(table, key, &again));
    report(log, "custom equals original", hit == &custom);
    report(log, "custom lookups share identity", hit && hit == again);
    report(log, "custom references with lookups alive", custom_refs);
    if (again)
        again->lpVtbl->Release(again);
    if (hit) {
        report(log, "custom lookup QI IUnknown",
               (DWORD)hit->lpVtbl->QueryInterface(hit, &unknown_iid, (void FAR * FAR *)&queried));
        if (queried)
            queried->lpVtbl->Release(queried);
        hit->lpVtbl->Release(hit);
    }
    report(log, "custom references before Revoke", custom_refs);
    report(log, "custom Revoke", (DWORD)table->lpVtbl->Revoke(table, cookie));
    report(log, "custom references after Revoke", custom_refs);
}
int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), com = LoadLibrary("COMPOBJ.DLL");
    LPMONIKER one, two, object;
    LPRUNNINGOBJECTTABLE rot = 0, another = 0;
    LPUNKNOWN found = 0;
    DWORD cookie = 0, duplicate = 0;
    LPMONIKER separate = 0;
    LPBC bind = 0;
    LPMALLOC allocator = 0;
    HFILE log;
    Init init;
    Uninit uninit;
    MakeMoniker make;
    MakeContext context;
    GetMalloc get_malloc;
    GetRot get_rot;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32 || com < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    make = (MakeMoniker)GetProcAddress(ole, MAKEINTRESOURCE(28));
    context = (MakeContext)GetProcAddress(ole, MAKEINTRESOURCE(26));
    get_rot = (GetRot)GetProcAddress(ole, MAKEINTRESOURCE(30));
    get_malloc = (GetMalloc)GetProcAddress(com, MAKEINTRESOURCE(4));
    if (!init || !uninit || !make || !context || !get_malloc || !get_rot)
        return 2;
    log = _lcreat("C:\\FILEMK.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    object = (LPMONIKER)0x11112222UL;
    report(log, "CreateFileMoniker before OLE init", make(relative, &object));
    if (object && object != (LPMONIKER)0x11112222UL)
        object->lpVtbl->Release(object);
    rot = (LPRUNNINGOBJECTTABLE)0x11112222UL;
    report(log, "GetRunningObjectTable before OLE init", get_rot(0, &rot));
    report(log, "pre-initialization output unchanged",
           rot == (LPRUNNINGOBJECTTABLE)0x11112222UL);
    if (rot && rot != (LPRUNNINGOBJECTTABLE)0x11112222UL)
        rot->lpVtbl->Release(rot);
    rot = 0;
    report(log, "OleInitialize", init(0));
    report(log, "CreateBindCtx", context(0, &bind));
    report(log, "CoGetMalloc", get_malloc(1, &allocator));

    one = inspect(log, "relative", make, relative, bind, allocator);
    two = inspect(log, "dotted alternate", make, alternate, bind, allocator);
    if (one && two)
        report(log, "relative equals dotted alternate", (DWORD)one->lpVtbl->IsEqual(one, two));
    rot = (LPRUNNINGOBJECTTABLE)0x11112222UL;
    report(log, "GetRunningObjectTable reserved value 1", get_rot(1, &rot));
    report(log, "reserved output null", rot == 0);
    if (rot && rot != (LPRUNNINGOBJECTTABLE)0x11112222UL)
        rot->lpVtbl->Release(rot);
    rot = 0;
    report(log, "GetRunningObjectTable", get_rot(0, &rot));
    report(log, "second table query", get_rot(0, &another));
    report(log, "second table pointer matches", another == rot);
    if (another)
        report(log, "release second table pointer", another->lpVtbl->Release(another));

    if (one && two && rot) {
        report(log, "ROT initial IsRunning",
               (DWORD)rot->lpVtbl->IsRunning(rot, one));
        report(log, "ROT Register flags zero",
               (DWORD)rot->lpVtbl->Register(rot, 0, (LPUNKNOWN)one, one, &cookie));
        report(log, "ROT register assigns cookie", cookie != 0);
        report(log, "ROT IsRunning through equivalent moniker",
               (DWORD)rot->lpVtbl->IsRunning(rot, two));
        report(log, "ROT GetObject through equivalent moniker",
               (DWORD)rot->lpVtbl->GetObject(rot, two, &found));
        report(log, "ROT GetObject returns registered interface", found == (LPUNKNOWN)one);
        if (found)
            found->lpVtbl->Release(found);
        report(log, "ROT Register duplicate moniker",
               (DWORD)rot->lpVtbl->Register(rot, 0, (LPUNKNOWN)two, two, &duplicate));
        report(log, "ROT duplicate has another cookie", duplicate != 0 && duplicate != cookie);
        if (duplicate)
            report(log, "ROT revoke duplicate", (DWORD)rot->lpVtbl->Revoke(rot, duplicate));
        if (cookie)
            report(log, "ROT revoke first", (DWORD)rot->lpVtbl->Revoke(rot, cookie));
        report(log, "ROT IsRunning after both revokes",
               (DWORD)rot->lpVtbl->IsRunning(rot, one));
        report(log, "ROT stale cookie revoke",
               (DWORD)rot->lpVtbl->Revoke(rot, cookie));
        report(log, "Create separate registered object", make(absolute, &separate));
        if (separate) {
            ownership(log, rot, one, separate, 0);
            ownership(log, rot, one, separate, 1);
            ownership(log, rot, one, separate, 2);
            ownership(log, rot, one, separate, 4);
        lookup_details(log, rot, make, one, 0);
        lookup_details(log, rot, make, one, 1);
        lookup_details(log, rot, make, one, 2);
        guest_object(log, rot, one, 0);
        guest_object(log, rot, one, 1);
        guest_object(log, rot, one, 2);
            separate->lpVtbl->Release(separate);
        }
        report(log, "release initial table pointer", rot->lpVtbl->Release(rot));
    }

    if (one)
        one->lpVtbl->Release(one);
    if (two)
        two->lpVtbl->Release(two);
    object = inspect(log, "absolute", make, absolute, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "missing drive", make, missing, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "empty", make, empty, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    if (allocator)
        allocator->lpVtbl->Release(allocator);
    if (bind)
        bind->lpVtbl->Release(bind);
    uninit();
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    FreeLibrary(com);
    FreeLibrary(ole);
    return 0;
}
