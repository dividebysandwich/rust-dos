/* DPNHPRB2.EXE: the third round of the NAT helpers' probe for pull
   request 4790, which asks what DPNHPRB.EXE didn't. For each helper, each
   part in a child process of its own, so that a fault ends only that
   part, with the exception's code as its exit code:
   - imports: the modules GetModuleHandleA finds before and after
     LoadLibraryA of the helper and after FreeLibrary, and the helper's
     import table, each DLL with its functions by name or ordinal;
   - class factory: the factory DllGetClassObject gives, its
     QueryInterface, LockServer and DllCanUnloadNow before and after
     CoInitialize, CreateInstance with an outer object, DllCanUnloadNow
     while an object lives, and CoCreateInstance and CLSIDFromProgID
     before and after CoInitialize;
   - object: the methods before Initialize, Initialize with an unknown
     flag, GetCaps with other sizes and flags and twice two seconds
     apart, three RegisterPorts and GetCaps after them, other bad
     arguments, SetAlertEvent with an event, SetAlertIOCompletionPort,
     and Initialize after Close;
   - one call each, after Initialize, that may fault: a made-up handle,
     NULL pointers.
   OLE32 is loaded with LoadLibraryA, after the imports part. Writes
   C:\DPNH\DPNH2.TXT and ends it with "done". Built without the C
   runtime (build.cmd), with imports from KERNEL32 and ADVAPI32 only. */
#include <windows.h>

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    volatile char *b = (volatile char *)p;
    while (n--)
        *b++ = (char)c;
    return p;
}

static HANDLE out;

/* A small vsprintf: %s %d %u %X, with l, a 0 flag and a width. */
static int fmt(char *buf, int max, const char *f, va_list ap)
{
    int n = 0;
    while (*f && n < max - 1) {
        char pad = ' ', num[16], *s;
        int width = 0, len, neg = 0, i;
        unsigned long v;
        if (*f != '%') {
            buf[n++] = *f++;
            continue;
        }
        f++;
        if (*f == '0') {
            pad = '0';
            f++;
        }
        while (*f >= '0' && *f <= '9')
            width = width * 10 + (*f++ - '0');
        if (*f == 'l')
            f++;
        s = num;
        len = 0;
        switch (*f) {
        case 's':
            s = va_arg(ap, char *);
            if (!s)
                s = "(null)";
            len = lstrlenA(s);
            break;
        case 'd':
        case 'u':
        case 'X':
            v = va_arg(ap, unsigned long);
            if (*f == 'd' && (long)v < 0) {
                neg = 1;
                v = (unsigned long)-(long)v;
            }
            i = 16;
            do {
                unsigned long d = *f == 'X' ? v % 16 : v % 10;
                num[--i] = (char)(d < 10 ? '0' + d : 'A' + d - 10);
                v = *f == 'X' ? v / 16 : v / 10;
            } while (v);
            if (neg)
                num[--i] = '-';
            s = num + i;
            len = 16 - i;
            break;
        default:
            num[0] = *f;
            len = 1;
        }
        if (*f)
            f++;
        for (; width > len && n < max - 1; width--)
            buf[n++] = pad;
        for (i = 0; i < len && n < max - 1; i++)
            buf[n++] = s[i];
    }
    buf[n] = 0;
    return n;
}

static int sfmt(char *buf, int max, const char *f, ...)
{
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(buf, max, f, ap);
    va_end(ap);
    return n;
}

/* Each line goes to the file as it is made, so a fault keeps those
   before it. */
static void put(const char *f, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(line, sizeof line, f, ap);
    va_end(ap);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

/* Calls `fn` with `n` arguments, pushed right to left, and returns EAX.
   `left` is how many bytes of the arguments the function left on the
   stack: 0 for one that pops them, as stdcall does. */
static int left;

static DWORD call(void *fn, int n, const DWORD *args)
{
    DWORD before, after, r;
    __asm {
        mov before, esp
        mov ecx, n
        mov edx, args
    again:
        test ecx, ecx
        jz go
        dec ecx
        push dword ptr [edx + ecx * 4]
        jmp again
    go:
        call fn
        mov r, eax
        mov after, esp
        mov esp, before
    }
    left = (int)(before - after);
    return r;
}

static DWORD c0(void *fn)
{
    DWORD a[1];
    return call(fn, 0, a);
}

static DWORD c1(void *fn, DWORD a0)
{
    return call(fn, 1, &a0);
}

static DWORD c2(void *fn, DWORD a0, DWORD a1)
{
    DWORD a[2];
    a[0] = a0;
    a[1] = a1;
    return call(fn, 2, a);
}

static DWORD c3(void *fn, DWORD a0, DWORD a1, DWORD a2)
{
    DWORD a[3];
    a[0] = a0;
    a[1] = a1;
    a[2] = a2;
    return call(fn, 3, a);
}

static DWORD c4(void *fn, DWORD a0, DWORD a1, DWORD a2, DWORD a3)
{
    DWORD a[4];
    a[0] = a0;
    a[1] = a1;
    a[2] = a2;
    a[3] = a3;
    return call(fn, 4, a);
}

static DWORD c5(void *fn, DWORD a0, DWORD a1, DWORD a2, DWORD a3, DWORD a4)
{
    DWORD a[5];
    a[0] = a0;
    a[1] = a1;
    a[2] = a2;
    a[3] = a3;
    a[4] = a4;
    return call(fn, 5, a);
}

static void *method(void *obj, int slot)
{
    return (*(void ***)obj)[slot];
}

static const char *object(void *p)
{
    return p == (void *)1 ? "untouched" : p ? "not NULL" : "NULL";
}

/* ---- GUIDs ---- */

static const GUID iid_class_factory = {
    0x00000001, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID iid_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID zero_guid;
static const GUID iid_nat_b6 = {
    0x154940B6, 0x2278, 0x4A2F, {0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03}};
static const GUID iid_nat_b7 = {
    0x154940B7, 0x2278, 0x4A2F, {0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03}};
/* IClassFactory2. */
static const GUID iid_class_factory2 = {
    0xB196B28F, 0xBAB4, 0x101A, {0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07}};
static const GUID made_up = {
    0x12345678, 0x9ABC, 0xDEF0, {0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0}};
static const GUID clsid[2] = {
    {0x963AB779, 0x16A1, 0x477C, {0xA3, 0x6D, 0xCB, 0x5E, 0x71, 0x19, 0x38, 0xF7}},
    {0xB9C2E9C4, 0x68C1, 0x4D42, {0xA7, 0xA1, 0xE7, 0x6A, 0x26, 0x98, 0x2A, 0xD6}}};

static const struct {
    const GUID *guid;
    const char *name;
} iids[] = {{&zero_guid, "GUID_NULL"},
            {&iid_nat_b6, "{154940B6-...}"},
            {&iid_nat_b7, "{154940B7-...}"},
            {&iid_unknown, "IID_IUnknown"},
            {&iid_class_factory, "IID_IClassFactory"},
            {&iid_class_factory2, "IID_IClassFactory2"},
            {&made_up, "made-up"}};
#define IIDS 7

static int same_guid(const GUID *a, const GUID *b)
{
    const BYTE *x = (const BYTE *)a, *y = (const BYTE *)b;
    int i;
    for (i = 0; i < 16; i++)
        if (x[i] != y[i])
            return 0;
    return 1;
}

static const char *const helpers[] = {"dpnhpast.dll", "dpnhupnp.dll"};
static const char *const progid_names[] = {"DirectPlayNATHelperPAST",
                                           "DirectPlayNATHelperUPnP"};
static const WCHAR *const progids[] = {L"DirectPlayNATHelperPAST",
                                       L"DirectPlayNATHelperUPnP"};

typedef struct {
    void *create, *can_unload, *get;
} Entry;

static HMODULE load(int helper, Entry *e)
{
    HMODULE h = LoadLibraryA(helpers[helper]);
    if (!h) {
        put("LoadLibraryA failed, err %lu\r\n", GetLastError());
        ExitProcess(0xBAD0);
    }
    e->create = (void *)GetProcAddress(h, "DirectPlayNATHelpCreate");
    e->can_unload = (void *)GetProcAddress(h, "DllCanUnloadNow");
    e->get = (void *)GetProcAddress(h, "DllGetClassObject");
    return h;
}

/* ---- Imports ---- */

static const char *const modules[] = {
    "dpnet.dll",   "ole32.dll",  "oleaut32.dll", "dplayx.dll",   "wsock32.dll",
    "ws2_32.dll",  "user32.dll", "advapi32.dll", "winmm.dll",    "rpcrt4.dll",
    "dpnhpast.dll", "dpnhupnp.dll"};
#define MODULES 12

static void which_modules(const char *when)
{
    int i;
    put("modules %s:", when);
    for (i = 0; i < MODULES; i++)
        put(" %s %s;", modules[i], GetModuleHandleA(modules[i]) ? "yes" : "no");
    put("\r\n");
}

static void imports(HMODULE h)
{
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)h;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)((BYTE *)h + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY *dir = nt->OptionalHeader.DataDirectory;
    IMAGE_IMPORT_DESCRIPTOR *d;
    put("import directory size %lu, bound imports size %lu, delay imports size %lu\r\n",
        dir[1].Size, dir[11].Size, dir[13].Size);
    if (!dir[1].VirtualAddress)
        return;
    for (d = (IMAGE_IMPORT_DESCRIPTOR *)((BYTE *)h + dir[1].VirtualAddress); d->Name; d++) {
        DWORD *t;
        put("import %s:", (char *)h + d->Name);
        if (!d->OriginalFirstThunk) {
            put(" (no name table)\r\n");
            continue;
        }
        for (t = (DWORD *)((BYTE *)h + d->OriginalFirstThunk); *t; t++) {
            if (*t & 0x80000000)
                put(" #%lu", *t & 0xFFFF);
            else
                put(" %s", (char *)h + *t + 2);
        }
        put("\r\n");
    }
}

static void imp_child(int helper)
{
    HMODULE h;
    which_modules("before LoadLibraryA");
    h = LoadLibraryA(helpers[helper]);
    put("LoadLibraryA %s\r\n", h ? "not NULL" : "NULL");
    if (!h)
        return;
    which_modules("after LoadLibraryA");
    imports(h);
    put("FreeLibrary %d\r\n", FreeLibrary(h));
    which_modules("after FreeLibrary");
}

/* ---- The class factory and COM ---- */

/* An outer object for aggregation: counts its calls, and gives
   E_NOINTERFACE for every interface. */
static DWORD outer_calls[3];
static HRESULT __stdcall outer_qi(void *t, const GUID *g, void **p)
{
    outer_calls[0]++;
    *p = 0;
    return E_NOINTERFACE;
}
static ULONG __stdcall outer_addref(void *t)
{
    return ++outer_calls[1] + 1;
}
static ULONG __stdcall outer_release(void *t)
{
    outer_calls[2]++;
    return 1;
}
static void *outer_vtbl[3] = {(void *)outer_qi, (void *)outer_addref, (void *)outer_release};
static void *outer_obj = outer_vtbl;

static void can_unload(const Entry *e, const char *when)
{
    put("DllCanUnloadNow %s: %08lX\r\n", when, c0(e->can_unload));
}

static void lock(void *f, const Entry *e)
{
    put("LockServer(TRUE): %08lX left %d\r\n", c2(method(f, 4), (DWORD)f, TRUE), left);
    can_unload(e, "after it");
    put("LockServer(TRUE) again: %08lX\r\n", c2(method(f, 4), (DWORD)f, TRUE));
    put("LockServer(FALSE): %08lX\r\n", c2(method(f, 4), (DWORD)f, FALSE));
    can_unload(e, "after it");
    put("LockServer(FALSE) again: %08lX\r\n", c2(method(f, 4), (DWORD)f, FALSE));
    can_unload(e, "after it");
    put("LockServer(FALSE) a third time: %08lX\r\n", c2(method(f, 4), (DWORD)f, FALSE));
}

static void co_create(void *fn, int helper, const char *when)
{
    void *p = (void *)1;
    /* CLSCTX_INPROC_SERVER */
    DWORD hr = c5(fn, (DWORD)&clsid[helper], 0, 1, (DWORD)&iid_nat_b6, (DWORD)&p);
    put("CoCreateInstance(own CLSID, NULL, INPROC_SERVER, {154940B6-...}) %s: %08lX, "
        "object %s\r\n",
        when, hr, object(p));
    if (hr == S_OK && p && p != (void *)1)
        put("  its Release: %lu\r\n", c1(method(p, 2), (DWORD)p));
}

static void progid(void *fn, int helper, const char *when)
{
    GUID g;
    DWORD hr;
    memset(&g, 0xCC, sizeof g);
    hr = c2(fn, (DWORD)progids[helper], (DWORD)&g);
    put("CLSIDFromProgID(\"%s\") %s: %08lX, %s\r\n", progid_names[helper], when, hr,
        same_guid(&g, &clsid[helper]) ? "the helper's CLSID" : "not the helper's CLSID");
}

static void fac_child(int helper)
{
    Entry e;
    HMODULE ole;
    void *f = (void *)1, *p, *q;
    void *co_init, *co_uninit, *co_create_fn, *progid_fn;
    DWORD hr;
    int i;

    load(helper, &e);
    hr = c3(e.get, (DWORD)&clsid[helper], (DWORD)&iid_class_factory, (DWORD)&f);
    put("DllGetClassObject(own, IID_IClassFactory): %08lX, factory %s\r\n", hr, object(f));
    if (hr != S_OK || !f || f == (void *)1)
        return;
    for (i = 0; i < IIDS; i++) {
        q = (void *)1;
        hr = c3(method(f, 0), (DWORD)f, (DWORD)iids[i].guid, (DWORD)&q);
        put("factory QueryInterface(%s): %08lX, %s%s, left %d\r\n", iids[i].name, hr,
            object(q), q == f ? " (the factory)" : "", left);
        if (hr == S_OK && q && q != (void *)1)
            put("  its Release: %lu\r\n", c1(method(q, 2), (DWORD)q));
    }
    put("factory AddRef: %lu\r\n", c1(method(f, 1), (DWORD)f));
    put("factory Release: %lu\r\n", c1(method(f, 2), (DWORD)f));
    can_unload(&e, "with the factory held");
    put("without CoInitialize:\r\n");
    lock(f, &e);
    for (i = 0; i < 3; i++) {
        const GUID *g = i == 0 ? &iid_unknown : i == 1 ? &iid_nat_b6 : &made_up;
        p = (void *)1;
        outer_calls[0] = outer_calls[1] = outer_calls[2] = 0;
        hr = c4(method(f, 3), (DWORD)f, (DWORD)&outer_obj, (DWORD)g, (DWORD)&p);
        put("CreateInstance(outer, %s): %08lX, object %s, outer's QueryInterface %lu "
            "AddRef %lu Release %lu\r\n",
            i == 0 ? "IID_IUnknown" : i == 1 ? "{154940B6-...}" : "made-up", hr, object(p),
            outer_calls[0], outer_calls[1], outer_calls[2]);
        if (hr == S_OK && p && p != (void *)1)
            put("  its Release: %lu\r\n", c1(method(p, 2), (DWORD)p));
    }
    p = 0;
    hr = c2(e.create, (DWORD)&iid_nat_b6, (DWORD)&p);
    put("DirectPlayNATHelpCreate: %08lX\r\n", hr);
    can_unload(&e, "while an object lives");
    if (hr == S_OK && p) {
        put("its Initialize(0): %08lX\r\n", c2(method(p, 3), (DWORD)p, 0));
        can_unload(&e, "while an initialized object lives");
        put("its Close(0): %08lX\r\n", c2(method(p, 4), (DWORD)p, 0));
        put("its Release: %lu\r\n", c1(method(p, 2), (DWORD)p));
    }
    can_unload(&e, "after its Release");

    ole = LoadLibraryA("ole32.dll");
    put("LoadLibraryA(\"ole32.dll\"): %s\r\n", ole ? "not NULL" : "NULL");
    if (!ole)
        return;
    co_init = (void *)GetProcAddress(ole, "CoInitialize");
    co_uninit = (void *)GetProcAddress(ole, "CoUninitialize");
    co_create_fn = (void *)GetProcAddress(ole, "CoCreateInstance");
    progid_fn = (void *)GetProcAddress(ole, "CLSIDFromProgID");
    co_create(co_create_fn, helper, "before CoInitialize");
    progid(progid_fn, helper, "before CoInitialize");
    put("CoInitialize(NULL): %08lX\r\n", c1(co_init, 0));
    put("with CoInitialize:\r\n");
    lock(f, &e);
    co_create(co_create_fn, helper, "after CoInitialize");
    progid(progid_fn, helper, "after CoInitialize");
    put("factory Release: %lu\r\n", c1(method(f, 2), (DWORD)f));
    can_unload(&e, "after the factory's Release");
    c0(co_uninit);
    put("CoUninitialize\r\n");
}

/* ---- The object ---- */

static void *make(const Entry *e)
{
    void *p = 0;
    DWORD hr = c2(e->create, (DWORD)&iid_nat_b6, (DWORD)&p);
    if (hr != S_OK || !p) {
        put("DirectPlayNATHelpCreate: %08lX\r\n", hr);
        ExitProcess(hr);
    }
    return p;
}

static DWORD caps[6];

static void get_caps(void *p, DWORD size, DWORD flags, const char *what)
{
    DWORD hr;
    int i;
    for (i = 0; i < 6; i++)
        caps[i] = 0xCCCCCCCC;
    caps[0] = size;
    hr = c3(method(p, 5), (DWORD)p, (DWORD)caps, flags);
    put("GetCaps(dwSize %lu, flags %lX)%s: %08lX left %d, %08lX %08lX %08lX %08lX %08lX "
        "%08lX\r\n",
        size, flags, what, hr, left, caps[0], caps[1], caps[2], caps[3], caps[4], caps[5]);
}

static BYTE local[2][16];

static DWORD register_ports(void *p, int which, DWORD size, DWORD count, DWORD lease,
                            DWORD flags, DWORD *handle)
{
    DWORD b[7];
    b[0] = (DWORD)p;
    b[1] = (DWORD)local[which];
    b[2] = size;
    b[3] = count;
    b[4] = lease;
    b[5] = (DWORD)handle;
    b[6] = flags;
    return call(method(p, 6), 7, b);
}

static DWORD registered(void *p, DWORD handle, DWORD *types, DWORD *lease)
{
    DWORD b[7], size = 16;
    BYTE pub[16];
    b[0] = (DWORD)p;
    b[1] = handle;
    b[2] = (DWORD)pub;
    b[3] = (DWORD)&size;
    b[4] = (DWORD)types;
    b[5] = (DWORD)lease;
    b[6] = 0;
    *types = *lease = 0xCCCCCCCC;
    return call(method(p, 7), 7, b);
}

static DWORD query(void *p)
{
    DWORD b[6];
    BYTE q[16], r[16];
    memset(q, 0, sizeof q);
    q[0] = 2;
    q[2] = 0x08;
    q[3] = 0xFE;
    q[4] = 10;
    q[7] = 1;
    b[0] = (DWORD)p;
    b[1] = (DWORD)local[0];
    b[2] = (DWORD)q;
    b[3] = (DWORD)r;
    b[4] = sizeof r;
    b[5] = 0;
    return call(method(p, 9), 6, b);
}

static void addresses(void)
{
    int i;
    for (i = 0; i < 2; i++) {
        memset(local[i], 0, 16);
        local[i][0] = 2;
        local[i][2] = 0x08;
        local[i][3] = (BYTE)(0xFE + i);
    }
}

static void obj_child(int helper)
{
    Entry e;
    void *p;
    DWORD hr, h1, h2, h3, types, lease, t1, t2;
    HANDLE ev, ev2;

    load(helper, &e);
    addresses();
    p = make(&e);
    ev = CreateEventA(0, FALSE, FALSE, 0);
    ev2 = CreateEventA(0, FALSE, FALSE, 0);
    put("before Initialize:\r\n");
    get_caps(p, 0, 0, "");
    h1 = 0xCCCCCCCC;
    hr = register_ports(p, 0, 16, 1, 60000, 0, &h1);
    put("RegisterPorts: %08lX, handle %s\r\n", hr, h1 == 0xCCCCCCCC ? "untouched" : "set");
    hr = registered(p, 0x1234, &types, &lease);
    put("GetRegisteredAddresses(made-up handle 1234h): %08lX types %08lX lease %08lX\r\n",
        hr, types, lease);
    put("DeregisterPorts(1234h): %08lX\r\n", c3(method(p, 8), (DWORD)p, 0x1234, 0));
    put("ExtendRegisteredPortsLease(1234h, 0): %08lX\r\n",
        c4(method(p, 12), (DWORD)p, 0x1234, 0, 0));
    put("QueryAddress: %08lX\r\n", query(p));
    put("SetAlertEvent(event): %08lX\r\n", c3(method(p, 10), (DWORD)p, (DWORD)ev, 0));
    put("SetAlertIOCompletionPort(NULL): %08lX\r\n",
        c5(method(p, 11), (DWORD)p, 0, 0, 0, 0));
    put("Initialize(80000000h): %08lX\r\n", c2(method(p, 3), (DWORD)p, 0x80000000));
    put("Initialize(0): %08lX\r\n", c2(method(p, 3), (DWORD)p, 0));
    put("after Initialize:\r\n");
    get_caps(p, 0, 0, "");
    get_caps(p, 16, 0, "");
    get_caps(p, 24, 0, "");
    get_caps(p, 20, 2, "");
    get_caps(p, 20, 0x80000000, "");
    get_caps(p, 20, 1, " first");
    t1 = caps[4];
    get_caps(p, 20, 1, " at once again");
    Sleep(2000);
    get_caps(p, 20, 1, " 2 s later");
    t2 = caps[4];
    put("the interval went from %lu to %lu\r\n", t1, t2);
    get_caps(p, 20, 0, "");
    h1 = h2 = h3 = 0xCCCCCCCC;
    put("RegisterPorts(:2302): %08lX\r\n", register_ports(p, 0, 16, 1, 60000, 0, &h1));
    get_caps(p, 20, 0, " after one RegisterPorts");
    hr = register_ports(p, 1, 16, 1, 60000, 0, &h2);
    put("RegisterPorts(:2303): %08lX, handles %s, second minus first %08lX, first's low "
        "byte %02lX\r\n",
        hr, h1 == h2 ? "the same" : "different", h2 - h1, h1 & 0xFF);
    hr = register_ports(p, 0, 16, 1, 60000, 0, &h3);
    put("RegisterPorts(:2302) again: %08lX, handle %s\r\n", hr,
        h3 == h1 ? "the first's" : h3 == h2 ? "the second's" : "another");
    get_caps(p, 20, 0, " after three RegisterPorts");
    h3 = 0xCCCCCCCC;
    put("RegisterPorts with 0 addresses: %08lX\r\n",
        register_ports(p, 0, 0, 0, 60000, 0, &h3));
    put("RegisterPorts with size 8: %08lX\r\n", register_ports(p, 0, 8, 1, 60000, 0, &h3));
    put("RegisterPorts with flags 80000000h: %08lX\r\n",
        register_ports(p, 0, 16, 1, 60000, 0x80000000, &h3));
    put("RegisterPorts with lease 0: %08lX\r\n", register_ports(p, 0, 16, 1, 0, 0, &h3));
    hr = registered(p, h2, &types, &lease);
    put("GetRegisteredAddresses(second): %08lX types %08lX lease %08lX\r\n", hr, types,
        lease);
    put("DeregisterPorts(first): %08lX\r\n", c3(method(p, 8), (DWORD)p, h1, 0));
    get_caps(p, 20, 0, " after DeregisterPorts(first)");
    put("ExtendRegisteredPortsLease(second, 0): %08lX\r\n",
        c4(method(p, 12), (DWORD)p, h2, 0, 0));
    put("DeregisterPorts(second, flags 80000000h): %08lX\r\n",
        c3(method(p, 8), (DWORD)p, h2, 0x80000000));
    put("QueryAddress: %08lX\r\n", query(p));
    put("SetAlertEvent(event): %08lX\r\n", c3(method(p, 10), (DWORD)p, (DWORD)ev, 0));
    put("SetAlertEvent(another event): %08lX\r\n",
        c3(method(p, 10), (DWORD)p, (DWORD)ev2, 0));
    put("SetAlertEvent(event, flags 1): %08lX\r\n", c3(method(p, 10), (DWORD)p, (DWORD)ev, 1));
    put("the event is %s\r\n",
        WaitForSingleObject(ev, 0) == WAIT_OBJECT_0 ? "set" : "not set");
    put("SetAlertIOCompletionPort(NULL): %08lX\r\n",
        c5(method(p, 11), (DWORD)p, 0, 0, 0, 0));
    put("SetAlertIOCompletionPort(1234h, 1, 1): %08lX\r\n",
        c5(method(p, 11), (DWORD)p, 0x1234, 1, 1, 0));
    put("Close(80000000h): %08lX\r\n", c2(method(p, 4), (DWORD)p, 0x80000000));
    put("Close(0): %08lX\r\n", c2(method(p, 4), (DWORD)p, 0));
    put("after Close:\r\n");
    get_caps(p, 20, 0, "");
    put("DeregisterPorts(second): %08lX\r\n", c3(method(p, 8), (DWORD)p, h2, 0));
    put("QueryAddress: %08lX\r\n", query(p));
    put("Initialize(0): %08lX\r\n", c2(method(p, 3), (DWORD)p, 0));
    get_caps(p, 20, 0, " after Initialize again");
    put("Close(0): %08lX\r\n", c2(method(p, 4), (DWORD)p, 0));
    put("Release: %lu\r\n", c1(method(p, 2), (DWORD)p));
}

/* ---- One call that may fault ---- */

static const char *const ones[] = {
    "GetRegisteredAddresses(made-up handle 1234h)",
    "DeregisterPorts(made-up handle 1234h)",
    "ExtendRegisteredPortsLease(made-up handle 1234h, 0)",
    "QueryAddress(NULL, NULL, NULL, 0, 0)",
    "GetCaps(NULL, 0)",
    "RegisterPorts with a NULL handle pointer",
    "GetRegisteredAddresses(its handle, NULL, NULL, NULL, NULL, 0)",
    "GetCaps(NULL, 0) before Initialize"};
#define ONES 8

static void one_child(int helper, int which)
{
    Entry e;
    void *p;
    DWORD hr = 0xFFFFFFFF, types, lease, h = 0;
    DWORD b[7];
    load(helper, &e);
    addresses();
    p = make(&e);
    if (which != 7)
        c2(method(p, 3), (DWORD)p, 0);
    memset(b, 0, sizeof b);
    b[0] = (DWORD)p;
    switch (which) {
    case 0:
        hr = registered(p, 0x1234, &types, &lease);
        break;
    case 1:
        hr = c3(method(p, 8), (DWORD)p, 0x1234, 0);
        break;
    case 2:
        hr = c4(method(p, 12), (DWORD)p, 0x1234, 0, 0);
        break;
    case 3:
        hr = call(method(p, 9), 6, b);
        break;
    case 4:
    case 7:
        hr = c3(method(p, 5), (DWORD)p, 0, 0);
        break;
    case 5:
        hr = register_ports(p, 0, 16, 1, 60000, 0, 0);
        break;
    case 6:
        register_ports(p, 0, 16, 1, 60000, 0, &h);
        b[1] = h;
        hr = call(method(p, 7), 7, b);
        break;
    }
    put("%08lX left %d\r\n", hr, left);
}

/* ---- The parent ---- */

static char self[MAX_PATH];

static LONG WINAPI fault(EXCEPTION_POINTERS *ep)
{
    ExitProcess(ep->ExceptionRecord->ExceptionCode);
    return 0;
}

static HANDLE log;

static void child(const char *what, const char *args)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char cmd[MAX_PATH + 64];
    static char text[16384];
    DWORD code = 0xFFFFFFFF, r = 0, w;
    HANDLE f;

    DeleteFileA("C:\\DPNH\\CHILD2.TXT");
    sfmt(cmd, sizeof cmd, "\"%s\" %s", self, args);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    put("[%s]\r\n", what);
    if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        put("CreateProcessA failed, err %lu\r\n", GetLastError());
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 60000) != WAIT_OBJECT_0) {
        TerminateProcess(pi.hProcess, 0xDEAD);
        put("no end within 60 s\r\n");
    }
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    text[0] = 0;
    f = CreateFileA("C:\\DPNH\\CHILD2.TXT", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        if (ReadFile(f, text, sizeof text - 1, &r, 0))
            text[r] = 0;
        CloseHandle(f);
    }
    WriteFile(log, text, lstrlenA(text), &w, 0);
    put("exit code %08lX\r\n", code);
}

static int arg(const char *cmd, int n)
{
    int v = -1;
    for (; n >= 0; n--) {
        while (*cmd && *cmd != ' ')
            cmd++;
        while (*cmd == ' ')
            cmd++;
    }
    if (*cmd >= '0' && *cmd <= '9')
        v = 0;
    while (*cmd >= '0' && *cmd <= '9')
        v = v * 10 + (*cmd++ - '0');
    return v;
}

void start(void)
{
    const char *cmd = GetCommandLineA();
    char args[32], what[160], dx[64];
    DWORD type, len = sizeof dx - 1;
    HKEY k;
    int i, j;

    GetModuleFileNameA(0, self, sizeof self);
    if (*cmd == '"') {
        cmd++;
        while (*cmd && *cmd != '"')
            cmd++;
        if (*cmd)
            cmd++;
    } else {
        while (*cmd && *cmd != ' ')
            cmd++;
    }
    while (*cmd == ' ')
        cmd++;
    if (*cmd) {
        /* A child: "imp H", "fac H", "obj H" or "one H N". */
        SetUnhandledExceptionFilter(fault);
        out = CreateFileA("C:\\DPNH\\CHILD2.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                          CREATE_ALWAYS, 0, 0);
        if (cmd[0] == 'i')
            imp_child(arg(cmd, 0));
        else if (cmd[0] == 'f')
            fac_child(arg(cmd, 0));
        else if (cmd[0] == 'o' && cmd[1] == 'b')
            obj_child(arg(cmd, 0));
        else
            one_child(arg(cmd, 0), arg(cmd, 1));
        CloseHandle(out);
        ExitProcess(0);
    }

    CreateDirectoryA("C:\\DPNH", 0);
    log = out = CreateFileA("C:\\DPNH\\DPNH2.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                            CREATE_ALWAYS, 0, 0);
    dx[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &k) ==
        ERROR_SUCCESS) {
        if (RegQueryValueExA(k, "Version", 0, &type, (BYTE *)dx, &len) == ERROR_SUCCESS)
            dx[len] = 0;
        RegCloseKey(k);
    }
    put("DirectX %s\r\n", dx[0] ? dx : "(no Version value)");
    for (i = 0; i < 2; i++) {
        sfmt(what, sizeof what, "%s: imports", helpers[i]);
        sfmt(args, sizeof args, "imp %d", i);
        child(what, args);
        sfmt(what, sizeof what, "%s: class factory", helpers[i]);
        sfmt(args, sizeof args, "fac %d", i);
        child(what, args);
        sfmt(what, sizeof what, "%s: object", helpers[i]);
        sfmt(args, sizeof args, "obj %d", i);
        child(what, args);
        for (j = 0; j < ONES; j++) {
            sfmt(what, sizeof what, "%s: %s, after Initialize but the last", helpers[i],
                 ones[j]);
            sfmt(args, sizeof args, "one %d %d", i, j);
            child(what, args);
        }
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
