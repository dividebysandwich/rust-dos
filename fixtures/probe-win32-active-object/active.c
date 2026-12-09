/* RegisterActiveObject, GetActiveObject and RevokeActiveObject on
   Windows 98 SE: their results, the moniker the Running Object Table
   keeps the object under, and the references the table holds for a
   strong and a weak registration. The object is the probe's own, an
   IUnknown that counts its references and logs the interfaces it is
   asked for. Command & Conquer: Tiberian Sun calls RegisterActiveObject
   at startup. */
#include <windows.h>
#include <objbase.h>
#include <oleauto.h>

#define LOG "C:\\ACTIVE\\RESULTS.TXT"

static HANDLE log_file;
static LONG refs;
static char asked[256];
static int asked_len;

/* The probe's class, {7E57AC71-0001-0002-0304-05060708090A}. */
static const CLSID CLSID_PROBE = {
    0x7E57AC71, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
static const CLSID CLSID_OTHER = {
    0x7E57AC72, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};

static void put(const char *text)
{
    DWORD written;
    WriteFile(log_file, text, lstrlenA(text), &written, 0);
    FlushFileBuffers(log_file);
}

static void line(const char *name, DWORD value)
{
    char text[128];
    wsprintfA(text, "%s: %08lX\r\n", name, value);
    put(text);
}

static void note(const char *name, const char *text)
{
    put(name);
    put(": ");
    put(text);
    put("\r\n");
}

static HRESULT STDMETHODCALLTYPE query(IUnknown *self, REFIID iid,
                                       void **out)
{
    if (asked_len < 200) {
        wsprintfA(asked + asked_len, "%08lX ", iid->Data1);
        asked_len = lstrlenA(asked);
    }
    /* IID_IUnknown, compared without the C runtime's memcmp. */
    if (iid->Data1 == 0 && iid->Data2 == 0 && iid->Data3 == 0 &&
        iid->Data4[0] == 0xC0 && iid->Data4[7] == 0x46) {
        *out = self;
        InterlockedIncrement(&refs);
        return S_OK;
    }
    *out = 0;
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE add_ref(IUnknown *self)
{
    return InterlockedIncrement(&refs);
}

static ULONG STDMETHODCALLTYPE release(IUnknown *self)
{
    return InterlockedDecrement(&refs);
}

static IUnknownVtbl vtable = {query, add_ref, release};
static IUnknown object = {&vtable};

/* What the table finds under the item moniker "!" and the class's
   CLSID in braces: 1 and the object itself, 2 and another, 0 none. */
static int found_under_item(const CLSID *clsid, const WCHAR *delimiter)
{
    WCHAR item[40];
    IMoniker *moniker = 0;
    IRunningObjectTable *table = 0;
    IUnknown *found = 0;
    int result = 0;
    StringFromGUID2(clsid, item, 40);
    if (FAILED(CreateItemMoniker(delimiter, item, &moniker)))
        return -1;
    if (FAILED(GetRunningObjectTable(0, &table))) {
        moniker->lpVtbl->Release(moniker);
        return -2;
    }
    if (SUCCEEDED(table->lpVtbl->GetObject(table, moniker, &found)) &&
        found) {
        result = found == &object ? 1 : 2;
        found->lpVtbl->Release(found);
    }
    table->lpVtbl->Release(table);
    moniker->lpVtbl->Release(moniker);
    return result;
}

/* The lower-case CLSID as the item: whether the table compares
   items without regard to case. */
static int found_lower(void)
{
    WCHAR item[40];
    IMoniker *moniker = 0;
    IRunningObjectTable *table = 0;
    IUnknown *found = 0;
    int i, result = 0;
    StringFromGUID2(&CLSID_PROBE, item, 40);
    for (i = 0; item[i]; ++i)
        if (item[i] >= 'A' && item[i] <= 'F')
            item[i] += 'a' - 'A';
    CreateItemMoniker(L"!", item, &moniker);
    GetRunningObjectTable(0, &table);
    if (SUCCEEDED(table->lpVtbl->GetObject(table, moniker, &found)) &&
        found) {
        result = found == &object ? 1 : 2;
        found->lpVtbl->Release(found);
    }
    table->lpVtbl->Release(table);
    moniker->lpVtbl->Release(moniker);
    return result;
}

void __stdcall start(void)
{
    DWORD cookie = 0, second = 0, weak = 0;
    IUnknown *found;
    IRunningObjectTable *rot;
    HRESULT hr;

    CreateDirectoryA("C:\\ACTIVE", 0);
    log_file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);

    /* Before COM is initialized. */
    hr = RegisterActiveObject(&object, &CLSID_PROBE, ACTIVEOBJECT_STRONG,
                              &cookie);
    line("uninit register", hr);
    line("uninit cookie zero", cookie == 0);
    line("uninit refs", refs);
    if (SUCCEEDED(hr))
        RevokeActiveObject(cookie, 0);
    found = (IUnknown *)1;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("uninit get", hr);
    line("uninit get out", found == 0 ? 0 : found == &object ? 1 : 2);
    line("uninit revoke", RevokeActiveObject(1, 0));
    rot = (IRunningObjectTable *)1;
    line("uninit rot", GetRunningObjectTable(0, &rot));
    line("uninit rot out", rot == 0 ? 0 : rot == (IRunningObjectTable *)1 ? 1 : 2);
    if (rot != 0 && rot != (IRunningObjectTable *)1)
        rot->lpVtbl->Release(rot);
    refs = 0;
    asked_len = 0;
    asked[0] = 0;

    line("CoInitialize", CoInitialize(0));

    /* Not registered. */
    found = (IUnknown *)1;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("get none", hr);
    line("get none out", found == 0 ? 0 : found == &object ? 1 : 2);
    line("revoke none", RevokeActiveObject(0x12345, 0));
    line("revoke zero", RevokeActiveObject(0, 0));

    /* A strong registration. */
    hr = RegisterActiveObject(&object, &CLSID_PROBE, ACTIVEOBJECT_STRONG,
                              &cookie);
    line("strong register", hr);
    line("strong cookie zero", cookie == 0);
    line("strong refs", refs);
    note("strong asked", asked);
    asked_len = 0;
    asked[0] = 0;
    line("item ! found", found_under_item(&CLSID_PROBE, L"!"));
    line("item none found", found_under_item(&CLSID_PROBE, 0));
    line("item lower found", found_lower());
    line("other class found", found_under_item(&CLSID_OTHER, L"!"));

    found = 0;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("get", hr);
    line("get out", found == 0 ? 0 : found == &object ? 1 : 2);
    line("get refs", refs);
    note("get asked", asked);
    asked_len = 0;
    asked[0] = 0;
    if (found)
        found->lpVtbl->Release(found);
    line("after release refs", refs);
    found = (IUnknown *)1;
    hr = GetActiveObject(&CLSID_OTHER, 0, &found);
    line("get other", hr);
    line("get other out", found == 0 ? 0 : found == &object ? 1 : 2);

    /* The same class again, weakly. */
    hr = RegisterActiveObject(&object, &CLSID_PROBE, ACTIVEOBJECT_WEAK,
                              &second);
    line("again register", hr);
    line("again cookie zero", second == 0);
    line("again cookie same", second == cookie);
    line("again refs", refs);

    line("revoke", RevokeActiveObject(cookie, 0));
    line("revoke refs", refs);
    line("revoke again", RevokeActiveObject(cookie, 0));
    found = 0;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("get after revoke", hr);
    line("get after revoke out",
         found == 0 ? 0 : found == &object ? 1 : 2);
    if (found)
        found->lpVtbl->Release(found);
    line("revoke second", RevokeActiveObject(second, 0));
    line("revoke second refs", refs);
    found = (IUnknown *)1;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("get after both", hr);
    line("get after both out",
         found == 0 ? 0 : found == &object ? 1 : 2);

    /* A weak registration alone. */
    asked_len = 0;
    asked[0] = 0;
    hr = RegisterActiveObject(&object, &CLSID_PROBE, ACTIVEOBJECT_WEAK,
                              &weak);
    line("weak register", hr);
    line("weak refs", refs);
    note("weak asked", asked);
    found = 0;
    hr = GetActiveObject(&CLSID_PROBE, 0, &found);
    line("weak get", hr);
    line("weak get out", found == 0 ? 0 : found == &object ? 1 : 2);
    if (found)
        found->lpVtbl->Release(found);
    line("weak revoke", RevokeActiveObject(weak, 0));
    line("weak revoke refs", refs);

    /* Flags other than the two. */
    hr = RegisterActiveObject(&object, &CLSID_PROBE, 2, &weak);
    line("flags 2 register", hr);
    line("flags 2 refs", refs);
    if (SUCCEEDED(hr))
        line("flags 2 revoke", RevokeActiveObject(weak, 0));
    line("flags 2 end refs", refs);

    CoUninitialize();
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
