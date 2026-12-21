/* Win98 SE: ordinary cooperative fibers, using only private stacks and data. */
#define _WIN32_WINNT 0x0400
#include <windows.h>
#include <stdio.h>

static FILE *out;
static LPVOID root, child;
static int a, b;
static DWORD slot;
static DWORD marker;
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

static void WINAPI visit(void *data)
{
    volatile DWORD local = 72;
    DWORD error = GetLastError();
    DWORD initial = seh();
    DWORD ceiling = top(), limit = low();
    MEMORY_BASIC_INFORMATION m;
    WORD old = cw(), changed;
    VirtualQuery((void *)limit, &m, sizeof(m));
    fprintf(out, "child id=%d data=%d param=%d local=%d TLS=%d error=%lu\n",
        GetCurrentFiber() == child, GetFiberData() == &b, data == &b,
        limit <= (DWORD)&local && (DWORD)&local < ceiling,
        TlsGetValue(slot) == &a, error);
    fprintf(out, "stack initial=%lu reserve=%lu\n",
        ceiling - limit, ceiling - (DWORD)m.AllocationBase);
    TlsSetValue(slot, &b);
    changed = (old & ~0x300) | ((old & 0x300) ? 0 : 0x200);
    marker = changed;
    _asm { fldcw changed }
    SetLastError(27);
    SwitchToFiber(root);
    error = GetLastError();
    fprintf(out, "again id=%d data=%d local=%d bounds=%d seh=%d error=%lu\n",
        GetCurrentFiber() == child, GetFiberData() == &b, local == 72,
        top() == ceiling && low() == limit, seh() == initial, error);
    _asm { fldcw old }
    SwitchToFiber(root);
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
    SetLastError(25);
    SwitchToFiber(child);
    error = GetLastError();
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
    fflush(out);
}

static void WINAPI finish(void *data)
{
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

static void worker(void *data)
{
    DWORD code, id;
    HANDLE h = CreateThread(NULL, 0, run, data, 0, &id);
    if (!h || WaitForSingleObject(h, 5000) != WAIT_OBJECT_0) return;
    if (GetExitCodeThread(h, &code))
        fprintf(out, "thread %s exit=%lu\n", data ? "delete" : "return", code);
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
    cycle(1572864);
    TlsFree(slot);
    worker(NULL);
    worker(&a);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
