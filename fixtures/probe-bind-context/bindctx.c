/* CreateBindCtx's IBindCtx, and OleLockRunning, OleIsRunning and
 * OleSetContainedObject, on Windows 98 SE: results, references and the
 * calls that an object of the program's own gets. Writes
 * C:\PRB\BINDCTX.TXT. */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>

static const char file[] = "C:\\PRB\\BINDCTX.TXT";
static const IID iid_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_bindctx = {0xE, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_marshal = {3, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_persist = {0x10C, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_runnable = {0x126, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

static void put(const char *fmt, ...)
{
    char buf[400];
    DWORD n;
    HANDLE h;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    lstrcatA(buf, "\r\n");
    h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, buf, lstrlenA(buf), &n, NULL);
    CloseHandle(h);
}

static int same(const IID *x, const IID *y)
{
    const DWORD *p = (const DWORD *)x, *q = (const DWORD *)y;
    return p[0] == q[0] && p[1] == q[1] && p[2] == q[2] && p[3] == q[3];
}

/* An object that logs its calls, with IRunnableObject if `runnable`. */
typedef struct {
    const void *const *vtbl;
    char name;
    int refs, runnable;
    HRESULT answer;
} OBJ;

static HRESULT refuses = E_NOINTERFACE;

static HRESULT WINAPI obj_qi(OBJ *o, const IID *iid, void **out)
{
    int run = same(iid, &iid_runnable);
    put("    %c QueryInterface %08lX", o->name, iid->Data1);
    if (!same(iid, &iid_unknown) && !(run && o->runnable)) {
        *out = NULL;
        return refuses;
    }
    ++o->refs;
    *out = o;
    return S_OK;
}
static ULONG WINAPI obj_addref(OBJ *o)
{
    put("    %c AddRef %d", o->name, o->refs + 1);
    return ++o->refs;
}
static ULONG WINAPI obj_release(OBJ *o)
{
    put("    %c Release %d", o->name, o->refs - 1);
    return --o->refs;
}
static HRESULT WINAPI obj_class(OBJ *o, CLSID *id)
{
    put("    %c GetRunningClass", o->name);
    return o->answer;
}
static HRESULT WINAPI obj_run(OBJ *o, void *ctx)
{
    put("    %c Run %d", o->name, ctx != NULL);
    return o->answer;
}
static BOOL WINAPI obj_is_running(OBJ *o)
{
    put("    %c IsRunning", o->name);
    return o->answer;
}
static HRESULT WINAPI obj_lock(OBJ *o, BOOL lock, BOOL last)
{
    put("    %c LockRunning %d %d", o->name, lock, last);
    return o->answer;
}
static HRESULT WINAPI obj_contained(OBJ *o, BOOL contained)
{
    put("    %c SetContainedObject %d", o->name, contained);
    return o->answer;
}
static const void *const vtbl[] = {obj_qi, obj_addref, obj_release, obj_class, obj_run,
    obj_is_running, obj_lock, obj_contained};
static OBJ a = {vtbl, 'A', 1}, b = {vtbl, 'B', 1}, c = {vtbl, 'C', 1};
#define U(o) ((IUnknown *)&(o))

static ULONG refs(IBindCtx *ctx)
{
    IBindCtx_AddRef(ctx);
    return IBindCtx_Release(ctx);
}

/* GetBindOptions into a structure whose cbStruct is `size`. */
static void options(IBindCtx *ctx, DWORD size)
{
    DWORD o[16];
    HRESULT hr;
    int i;
    for (i = 0; i < 16; ++i)
        o[i] = 0xCCCCCCCC;
    o[0] = size;
    hr = IBindCtx_GetBindOptions(ctx, (BIND_OPTS *)o);
    put("  GetBindOptions size %lu: %08lX", size, hr);
    put("    %08lX %08lX %08lX %08lX  %08lX %08lX %08lX %08lX  %08lX %08lX %08lX", o[0], o[1], o[2],
        o[3], o[4], o[5], o[6], o[7], o[8], o[9], o[10]);
}

static void set_options(IBindCtx *ctx, DWORD size)
{
    DWORD o[16];
    int i;
    for (i = 0; i < 16; ++i)
        o[i] = 0x11111111 * (i & 15);
    o[0] = size;
    put("  SetBindOptions size %lu: %08lX", size, IBindCtx_SetBindOptions(ctx, (BIND_OPTS *)o));
}

static void get(IBindCtx *ctx, const char *what, OLECHAR *key)
{
    IUnknown *u = (IUnknown *)0xCCCCCCCC;
    HRESULT hr = IBindCtx_GetObjectParam(ctx, key, &u);
    put("  GetObjectParam %s: %08lX %s", what, hr,
        u == U(a) ? "A" : u == U(b) ? "B" : u == U(c) ? "C" : u ? "untouched" : "null");
}

static void query(IBindCtx *ctx, const char *what, const IID *iid)
{
    IUnknown *u = (IUnknown *)0xCCCCCCCC;
    HRESULT hr = IBindCtx_QueryInterface(ctx, iid, (void **)&u);
    put("  QueryInterface %s: %08lX %s", what, hr, u == (IUnknown *)ctx ? "itself" : u ? "other" : "null");
    if (SUCCEEDED(hr))
        IUnknown_Release(u);
}

static void bind_ctx(void)
{
    static OLECHAR one[] = L"One", lower[] = L"one", two[] = L"Two", alpha[] = L"Alpha", empty[] = L"";
    IBindCtx *ctx = (IBindCtx *)0xCCCCCCCC, *second;
    IRunningObjectTable *t1 = NULL, *t2 = NULL;
    IEnumString *e = (IEnumString *)0xCCCCCCCC;
    HRESULT hr;
    int i;

    put("CreateBindCtx no output: %08lX", CreateBindCtx(0, NULL));
    hr = CreateBindCtx(1, &ctx);
    put("CreateBindCtx reserved 1: %08lX %s", hr, SUCCEEDED(hr) ? "made" : ctx ? "untouched" : "null");
    if (SUCCEEDED(hr))
        IBindCtx_Release(ctx);
    hr = CreateBindCtx(0, &ctx);
    put("CreateBindCtx: %08lX, refs %lu", hr, refs(ctx));
    query(ctx, "IUnknown", &iid_unknown);
    query(ctx, "IBindCtx", &iid_bindctx);
    query(ctx, "IMarshal", &iid_marshal);
    query(ctx, "IPersist", &iid_persist);

    put("options");
    options(ctx, 16);
    options(ctx, 32);
    options(ctx, 36);
    options(ctx, 40);
    options(ctx, 64);
    options(ctx, 8);
    options(ctx, 0);
    put("  GetBindOptions null: %08lX", IBindCtx_GetBindOptions(ctx, NULL));
    put("  SetBindOptions null: %08lX", IBindCtx_SetBindOptions(ctx, NULL));
    set_options(ctx, 16);
    options(ctx, 32);
    set_options(ctx, 32);
    options(ctx, 32);
    options(ctx, 16);
    set_options(ctx, 8);
    options(ctx, 32);
    set_options(ctx, 0);
    options(ctx, 32);
    set_options(ctx, 64);
    options(ctx, 64);

    put("the running object table");
    hr = IBindCtx_GetRunningObjectTable(ctx, &t1);
    GetRunningObjectTable(0, &t2);
    put("  GetRunningObjectTable: %08lX, %s", hr, t1 == t2 ? "the same" : "another");
    put("  no output: %08lX", IBindCtx_GetRunningObjectTable(ctx, NULL));
    if (t1)
        IRunningObjectTable_Release(t1);
    if (t2)
        IRunningObjectTable_Release(t2);

    put("parameters");
    get(ctx, "One, none yet", one);
    put("  RevokeObjectParam One, none yet: %08lX", IBindCtx_RevokeObjectParam(ctx, one));
    hr = IBindCtx_EnumObjectParam(ctx, &e);
    put("  EnumObjectParam: %08lX %s", hr, e == (void *)0xCCCCCCCC ? "untouched" : e ? "made" : "null");
    put("  Register One A: %08lX", IBindCtx_RegisterObjectParam(ctx, one, U(a)));
    put("  Register Two B: %08lX", IBindCtx_RegisterObjectParam(ctx, two, U(b)));
    get(ctx, "One", one);
    get(ctx, "one", lower);
    get(ctx, "Two", two);
    put("  Register One C: %08lX", IBindCtx_RegisterObjectParam(ctx, one, U(c)));
    get(ctx, "One", one);
    put("  Register one B: %08lX", IBindCtx_RegisterObjectParam(ctx, lower, U(b)));
    get(ctx, "One", one);
    put("  Register empty A: %08lX", IBindCtx_RegisterObjectParam(ctx, empty, U(a)));
    get(ctx, "empty", empty);
    put("  Revoke one: %08lX", IBindCtx_RevokeObjectParam(ctx, lower));
    put("  Revoke one again: %08lX", IBindCtx_RevokeObjectParam(ctx, lower));
    hr = IBindCtx_EnumObjectParam(ctx, &e);
    put("  EnumObjectParam: %08lX", hr);

    put("bound objects");
    put("  RegisterObjectBound A: %08lX", IBindCtx_RegisterObjectBound(ctx, U(a)));
    put("  RegisterObjectBound A again: %08lX", IBindCtx_RegisterObjectBound(ctx, U(a)));
    put("  RegisterObjectBound B: %08lX", IBindCtx_RegisterObjectBound(ctx, U(b)));
    put("  RevokeObjectBound A: %08lX", IBindCtx_RevokeObjectBound(ctx, U(a)));
    put("  RevokeObjectBound C: %08lX", IBindCtx_RevokeObjectBound(ctx, U(c)));
    put("  ReleaseBoundObjects: %08lX", IBindCtx_ReleaseBoundObjects(ctx));
    put("  ReleaseBoundObjects again: %08lX", IBindCtx_ReleaseBoundObjects(ctx));
    for (i = 0; i < 40; ++i) { /* more than a small array holds */
        hr = IBindCtx_RegisterObjectBound(ctx, U(c));
        if (hr)
            break;
    }
    put("  RegisterObjectBound C, %d times: %08lX", i, hr);
    put("  ReleaseBoundObjects: %08lX", IBindCtx_ReleaseBoundObjects(ctx));

    put("which of two registrations goes");
    IBindCtx_RegisterObjectBound(ctx, U(a));
    IBindCtx_RegisterObjectBound(ctx, U(b));
    IBindCtx_RegisterObjectBound(ctx, U(a));
    IBindCtx_RevokeObjectBound(ctx, U(a));
    put("  then ReleaseBoundObjects");
    IBindCtx_ReleaseBoundObjects(ctx);

    put("three parameters, registered Two A, One B, Alpha C, and One again");
    IBindCtx_Release(ctx);
    CreateBindCtx(0, &ctx);
    IBindCtx_RegisterObjectParam(ctx, two, U(a));
    IBindCtx_RegisterObjectParam(ctx, one, U(b));
    IBindCtx_RegisterObjectParam(ctx, alpha, U(c));
    IBindCtx_RegisterObjectParam(ctx, one, U(b));
    put("  Release: %lu", IBindCtx_Release(ctx));

    put("another locale: the thread's was %04lX, the user's %04lX, the system's %04lX",
        GetThreadLocale(), GetUserDefaultLCID(), GetSystemDefaultLCID());
    put("  SetThreadLocale 407: %d", SetThreadLocale(0x407));
    CreateBindCtx(0, &ctx);
    options(ctx, 32);
    SetThreadLocale(LOCALE_USER_DEFAULT);

    put("the last release");
    IBindCtx_RegisterObjectBound(ctx, U(b));
    IBindCtx_RegisterObjectBound(ctx, U(a));
    IBindCtx_RegisterObjectParam(ctx, one, U(c));
    IBindCtx_RegisterObjectParam(ctx, two, U(b));
    CreateBindCtx(0, &second);
    get(second, "One of another context", one);
    IBindCtx_Release(second);
    put("  Release: %lu", IBindCtx_Release(ctx));
    put("  refs: A %d, B %d, C %d", a.refs, b.refs, c.refs);
}

static void running(void)
{
    static const HRESULT answers[] = {S_OK, S_FALSE, E_FAIL};
    int i;
    put("an object without IRunnableObject");
    put("  OleRun: %08lX", OleRun(U(a)));
    refuses = E_FAIL;
    put("  OleRun, QueryInterface gives E_FAIL: %08lX", OleRun(U(a)));
    put("  OleLockRunning, it too: %08lX", OleLockRunning(U(a), TRUE, FALSE));
    put("  OleIsRunning, it too: %d", OleIsRunning((IOleObject *)&a));
    refuses = E_NOINTERFACE;
    put("  OleLockRunning 1 0: %08lX", OleLockRunning(U(a), TRUE, FALSE));
    put("  OleLockRunning 0 1: %08lX", OleLockRunning(U(a), FALSE, TRUE));
    put("  OleIsRunning: %d", OleIsRunning((IOleObject *)&a));
    put("  OleSetContainedObject 1: %08lX", OleSetContainedObject(U(a), TRUE));
    a.runnable = 1;
    for (i = 0; i < 3; ++i) {
        a.answer = answers[i];
        put("an object with IRunnableObject that answers %08lX", a.answer);
        put("  OleLockRunning 1 0: %08lX", OleLockRunning(U(a), TRUE, FALSE));
        put("  OleLockRunning 0 1: %08lX", OleLockRunning(U(a), FALSE, TRUE));
        put("  OleRun: %08lX", OleRun(U(a)));
        put("  OleLockRunning 5 7: %08lX", OleLockRunning(U(a), 5, 7));
        put("  OleIsRunning: %d", OleIsRunning((IOleObject *)&a));
        put("  OleSetContainedObject 1: %08lX", OleSetContainedObject(U(a), TRUE));
        put("  OleSetContainedObject 0: %08lX", OleSetContainedObject(U(a), FALSE));
    }
}

/* The null arguments, each in a process of its own, which logs a fault. */
#define NULLS 12
static LONG WINAPI faulted(EXCEPTION_POINTERS *e)
{
    put("    fault %08lX", e->ExceptionRecord->ExceptionCode);
    ExitProcess(0);
    return 0;
}

static void null_case(int n)
{
    static OLECHAR one[] = L"One";
    IUnknown *u = (IUnknown *)0xCCCCCCCC;
    IBindCtx *ctx;
    HRESULT hr;
    SetUnhandledExceptionFilter(faulted);
    OleInitialize(NULL);
    CreateBindCtx(0, &ctx);
    IBindCtx_RegisterObjectParam(ctx, one, U(b));
    switch (n) {
    case 0:
        put("  RegisterObjectParam null key");
        put("    %08lX", IBindCtx_RegisterObjectParam(ctx, NULL, U(a)));
        break;
    case 1:
        put("  GetObjectParam null key");
        hr = IBindCtx_GetObjectParam(ctx, NULL, &u);
        put("    %08lX %s", hr, u ? "untouched" : "null");
        break;
    case 2:
        put("  RevokeObjectParam null key");
        put("    %08lX", IBindCtx_RevokeObjectParam(ctx, NULL));
        break;
    case 3:
        put("  RegisterObjectParam One, null object");
        put("    %08lX", IBindCtx_RegisterObjectParam(ctx, one, NULL));
        get(ctx, "One", one);
        break;
    case 4:
        put("  GetObjectParam no output");
        put("    %08lX", IBindCtx_GetObjectParam(ctx, one, NULL));
        break;
    case 5:
        put("  RegisterObjectBound null");
        put("    %08lX", IBindCtx_RegisterObjectBound(ctx, NULL));
        break;
    case 6:
        put("  RevokeObjectBound null");
        put("    %08lX", IBindCtx_RevokeObjectBound(ctx, NULL));
        break;
    case 7:
        put("  EnumObjectParam no output");
        put("    %08lX", IBindCtx_EnumObjectParam(ctx, NULL));
        break;
    case 8:
        put("  OleLockRunning null");
        put("    %08lX", OleLockRunning(NULL, TRUE, FALSE));
        break;
    case 9:
        put("  OleIsRunning null");
        put("    %d", OleIsRunning(NULL));
        break;
    case 10:
        put("  OleSetContainedObject null");
        put("    %08lX", OleSetContainedObject(NULL, TRUE));
        break;
    case 11:
        put("  OleRun null");
        put("    %08lX", OleRun(NULL));
        break;
    }
}

static void nulls(void)
{
    char path[MAX_PATH], line[MAX_PATH + 16];
    PROCESS_INFORMATION pi;
    STARTUPINFOA si;
    int i;
    put("null arguments");
    GetModuleFileNameA(NULL, path, MAX_PATH);
    for (i = 0; i < NULLS; ++i) {
        GetStartupInfoA(&si);
        wsprintfA(line, "%s =%c", path, 'a' + i);
        if (CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, INFINITE);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }
}

void start(void)
{
    IBindCtx *ctx = (IBindCtx *)0xCCCCCCCC;
    const char *line = GetCommandLineA();
    HRESULT hr;
    for (; *line; ++line) {
        if (*line == '=') {
            null_case(line[1] - 'a');
            ExitProcess(0);
        }
    }
    DeleteFileA(file);
    hr = CreateBindCtx(0, &ctx);
    put("CreateBindCtx before OleInitialize: %08lX", hr);
    if (SUCCEEDED(hr))
        IBindCtx_Release(ctx);
    put("OleInitialize: %08lX", OleInitialize(NULL));
    bind_ctx();
    running();
    OleUninitialize();
    nulls();
    put("done");
    ExitProcess(0);
}
