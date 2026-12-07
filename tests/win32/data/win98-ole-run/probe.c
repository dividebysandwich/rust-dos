/*
 * Observe OleRun with our own IUnknown and IRunnableObject. The two
 * pointers are deliberately different. Build i686 with no C runtime.
 */
#include <windows.h>

typedef HRESULT (WINAPI *ole_run_fn)(void *);
typedef HRESULT (WINAPI *ole_initialize_fn)(void *);

static const GUID runnable_iid =
    {0x126, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

static void **unknown;
static void **runnable;
static void **after_run;
static HRESULT query_result;
static HRESULT run_result;
static char calls[16];
static unsigned call_count;
static char output[768];
static unsigned used;

static void put(const char *s)
{
    while (*s) output[used++] = *s++;
}

static void hex(DWORD value)
{
    static const char digits[] = "0123456789abcdef";
    int shift;
    for (shift = 28; shift >= 0; shift -= 4)
        output[used++] = digits[(value >> shift) & 15];
}

static void mark(char event)
{
    if (call_count + 1 < sizeof(calls)) {
        calls[call_count++] = event;
        calls[call_count] = 0;
    }
}

static HRESULT WINAPI query(void *object, const GUID *iid, void **out)
{
    unsigned i;
    const unsigned char *requested = (const unsigned char *)iid;
    const unsigned char *expected = (const unsigned char *)&runnable_iid;
    if (object != &unknown || !iid || !out) {
        mark('!');
        return E_POINTER;
    }
    for (i = 0; i < sizeof(GUID); ++i) {
        if (requested[i] != expected[i]) {
            mark('!');
            return E_NOINTERFACE;
        }
    }
    mark('Q');
    if (SUCCEEDED(query_result)) *out = &runnable;
    return query_result;
}

static ULONG WINAPI add_ref(void *object)
{
    mark(object == &unknown || object == &runnable ? 'A' : '!');
    return 18;
}

static HRESULT WINAPI get_running_class(void *object, CLSID *clsid)
{
    (void)object;
    (void)clsid;
    mark('!');
    return E_NOTIMPL;
}

static BOOL WINAPI is_running(void *object)
{
    (void)object;
    mark('!');
    return FALSE;
}

static HRESULT WINAPI lock_running(void *object, BOOL lock, BOOL last)
{
    (void)object;
    (void)lock;
    (void)last;
    mark('!');
    return E_NOTIMPL;
}

static HRESULT WINAPI set_contained_object(void *object, BOOL contained)
{
    (void)object;
    (void)contained;
    mark('!');
    return E_NOTIMPL;
}

static ULONG WINAPI release(void *object)
{
    mark(object == &runnable ? 'L' : '!');
    return 17;
}

static ULONG WINAPI old_release(void *object)
{
    mark(object == &runnable ? 'P' : '!');
    return 17;
}

static HRESULT WINAPI run(void *object, void *bind)
{
    mark(object == &runnable && bind == NULL ? 'R' : '!');
    if (after_run) runnable = after_run;
    return run_result;
}

static void scenario(ole_run_fn ole_run, const char *label, HRESULT q,
                     HRESULT r)
{
    HRESULT actual;
    query_result = q;
    run_result = r;
    call_count = 0;
    calls[0] = 0;
    actual = ole_run(&unknown);
    put(label);
    put(": ");
    hex(actual);
    put(" ");
    put(calls);
    put("\r\n");
}

void WINAPI probe_entry(void)
{
    static void *unknown_table[] =
        {(void *)query, (void *)add_ref, (void *)release};
    static void *runnable_table[] =
        {(void *)query, (void *)add_ref, (void *)release,
         (void *)get_running_class, (void *)run, (void *)is_running,
         (void *)lock_running, (void *)set_contained_object};
    static void *before_run_table[] =
        {(void *)query, (void *)add_ref, (void *)old_release,
         (void *)get_running_class, (void *)run, (void *)is_running,
         (void *)lock_running, (void *)set_contained_object};
    HMODULE ole = LoadLibraryA("OLE32.DLL");
    ole_initialize_fn initialize = (ole_initialize_fn)
        GetProcAddress(ole, "OleInitialize");
    ole_run_fn ole_run = (ole_run_fn)GetProcAddress(ole, "OleRun");
    DWORD written;
    HANDLE file;
    if (!initialize || !ole_run) ExitProcess(1);
    initialize(NULL);
    unknown = unknown_table;
    runnable = runnable_table;
    scenario(ole_run, "Run S_OK", S_OK, S_OK);
    scenario(ole_run, "Run S_FALSE", S_OK, S_FALSE);
    scenario(ole_run, "Run E_FAIL", S_OK, E_FAIL);
    scenario(ole_run, "QI E_NOINTERFACE", E_NOINTERFACE, E_FAIL);
    scenario(ole_run, "QI E_FAIL", E_FAIL, E_FAIL);
    put("OleRun(NULL): ");
    hex(ole_run(NULL));
    put("\r\n");
    runnable = before_run_table;
    after_run = runnable_table;
    scenario(ole_run, "Run swaps vtable", S_OK, S_OK);
    output[used] = 0;
    file = CreateFileA("A:\\OLEPROBE.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, output, used, &written, NULL);
        CloseHandle(file);
    }
    MessageBoxA(NULL, output, "OleRun probe", MB_OK);
    ExitProcess(0);
}
