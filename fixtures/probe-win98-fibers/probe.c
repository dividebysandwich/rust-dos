/* Win98 SE: ordinary cooperative fibers, using only private stacks and data. */
#define _WIN32_WINNT 0x0400
#include <windows.h>
#include <stdio.h>

static FILE *out;
static LPVOID root, child;
static int a, b;
static DWORD slot;
static DWORD marker;
static DWORD root_record;
static DWORD stack_page;

static int released(void)
{
    MEMORY_BASIC_INFORMATION q;
    return VirtualQuery((void *)stack_page, &q, sizeof(q))
        && q.State == MEM_FREE;
}
static DWORD top(void);
#pragma aux top = "mov eax,fs:[4]" value [eax] modify exact [eax]
static DWORD low(void);
#pragma aux low = "mov eax,fs:[8]" value [eax] modify exact [eax]
static DWORD seh(void);
#pragma aux seh = "mov eax,fs:[0]" value [eax] modify exact [eax]
static unsigned short cw(void)
{
    unsigned short mode;
    _asm { fnstcw mode }
    return mode;
}

static void stack_work(void)
{
    volatile unsigned char local[12288];
    MEMORY_BASIC_INFORMATION q;
    int i;
    for (i = sizeof(local) - 1; i >= 0; i--) local[i] = 9;
    VirtualQuery((void *)low(), &q, sizeof(q));
    fprintf(out, "work span=%lu first=%lu local=%d\n",
        top() - low(), q.Protect, local[0]);
}

static void visit_inner(void *data, DWORD entry)
{
    volatile DWORD local = 72;
    DWORD error = GetLastError();
    DWORD initial = seh();
    DWORD ceiling = top(), limit = low();
    MEMORY_BASIC_INFORMATION m;
    WORD old = cw(), changed;
    stack_page = ceiling - 4096;
    VirtualQuery((void *)limit, &m, sizeof(m));
    fprintf(out, "child id=%d data=%d param=%d local=%d TLS=%d error=%lu\n",
        GetCurrentFiber() == child, GetFiberData() == &b, data == &b,
        limit <= (DWORD)&local && (DWORD)&local < ceiling,
        TlsGetValue(slot) == &a, error);
    fprintf(out, "stack initial=%lu reserve=%lu\n",
        ceiling - limit, ceiling - (DWORD)m.AllocationBase);
    fprintf(out, "entry empty=%d committed=%d protection=%lu\n",
        entry == (DWORD)-1, m.State == MEM_COMMIT, m.Protect);
    fprintf(out, "entry on_stack=%d depth=%lu terminal=%d\n",
        entry >= limit && entry <= ceiling - 8,
        entry >= limit && entry <= ceiling - 8 ? ceiling - entry : 0,
        entry >= limit && entry <= ceiling - 8 && *(DWORD *)entry == (DWORD)-1);
    TlsSetValue(slot, &b);
    changed = (old & ~0x300) | ((old & 0x300) ? 0 : 0x200);
    marker = changed;
    _asm { fldcw changed }
    __try {
        DWORD record = seh();
        SetLastError(27);
        SwitchToFiber(root);
        error = GetLastError();
        fprintf(out, "inner distinct=%d restored=%d\n",
            record != root_record && record != entry, record == seh());
    } __except (EXCEPTION_CONTINUE_SEARCH) {
        return;
    }
    fprintf(out, "again id=%d data=%d local=%d bounds=%d seh=%d error=%lu\n",
        GetCurrentFiber() == child, GetFiberData() == &b, local == 72,
        top() == ceiling && low() == limit, seh() == initial, error);
    stack_work();
    _asm { fldcw old }
    SwitchToFiber(root);
}

static void WINAPI visit(void *data)
{
    visit_inner(data, seh());
}

static void cycle(DWORD size)
{
    DWORD error, ceiling = top(), limit = low(), initial = seh();
    TlsSetValue(slot, &a);
    SetLastError(23);
    child = CreateFiber(size, visit, &b);
    error = GetLastError();
    fprintf(out, "create %lu ok=%d distinct=%d current=%d error=%lu\n",
        size, child != NULL, child != root, GetCurrentFiber() == root, error);
    if (!child) return;
    __try {
        root_record = seh();
        SetLastError(25);
        SwitchToFiber(child);
        error = GetLastError();
        fprintf(out, "outer restored=%d\n", root_record == seh());
    } __except (EXCEPTION_CONTINUE_SEARCH) {
        return;
    }
    fprintf(out, "root id=%d data=%d bounds=%d seh=%d fpu=%d TLS=%d error=%lu\n",
        GetCurrentFiber() == root, GetFiberData() == &a,
        top() == ceiling && low() == limit, seh() == initial,
        marker == cw(), TlsGetValue(slot) == &b, error);
    SetLastError(29);
    SwitchToFiber(child);
    SetLastError(31);
    DeleteFiber(child);
    error = GetLastError();
    fprintf(out, "delete current=%d error=%lu\n", GetCurrentFiber() == root, error);
    fprintf(out, "stack released=%d\n", released());
    fflush(out);
}

static void WINAPI finish(void *data)
{
    stack_page = top() - 4096;
    if (data) DeleteFiber(GetCurrentFiber());
    _asm { mov eax, 42 }
}

static DWORD WINAPI run(void *data)
{
    void *other;
    if (!ConvertThreadToFiber(NULL)) return 2;
    other = CreateFiber(0, finish, data);
    if (!other) return 3;
    SwitchToFiber(other);
    return 4;
}

static DWORD WINAPI convert_twice(void *data)
{
    void *first = ConvertThreadToFiber(&a);
    void *second;
    DWORD error;
    if (!first) return 2;
    SetLastError(37);
    second = ConvertThreadToFiber(&b);
    error = GetLastError();
    fprintf(out, "repeat ok=%d same=%d current=%d changed=%d error=%lu\n",
        second != NULL, first == second, GetCurrentFiber() == second,
        GetFiberData() == &b, error);
    return 0;
}

static void worker(void *data)
{
    DWORD code, id;
    HANDLE h = CreateThread(NULL, 0, run, data, 0, &id);
    if (!h || WaitForSingleObject(h, 5000) != WAIT_OBJECT_0) return;
    if (GetExitCodeThread(h, &code))
        fprintf(out, "thread %s exit=%lu\n", data ? "delete" : "return", code);
    fprintf(out, "worker released=%d\n", released());
    CloseHandle(h);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE prev, LPSTR cmd, int show)
{
    DWORD error, initial = GetCurrentFiber() == NULL;
    out = fopen("C:\\PROBE.TXT", "w");
    if (!out) return 1;
    slot = TlsAlloc();
    SetLastError(21);
    root = ConvertThreadToFiber(&a);
    error = GetLastError();
    if (!root) return 2;
    fprintf(out, "convert null_before=%lu id=%d data=%d error=%lu\n",
        initial, GetCurrentFiber() == root, GetFiberData() == &a, error);
    cycle(0);
    cycle(4096);
    cycle(65536);
    cycle(65537);
    cycle(131072);
    cycle(1048576);
    cycle(1048577);
    cycle(1572864);
    TlsFree(slot);
    {
        DWORD id;
        HANDLE h = CreateThread(NULL, 0, convert_twice, NULL, 0, &id);
        if (!h || WaitForSingleObject(h, 5000) != WAIT_OBJECT_0) return 3;
        CloseHandle(h);
    }
    worker(NULL);
    worker(&a);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
