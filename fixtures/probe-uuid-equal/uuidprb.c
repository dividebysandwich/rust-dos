/* UUIDPRB: what RPCRT4's UuidEqual returns, and what it leaves at its
 * status pointer, on the real Windows 98 SE. Writes C:\UUID\UUID.TXT and
 * ends it with "done". The calls that can fault run in child processes,
 * started as "UUIDPRB n", whose exit code is the result or the exception.
 * No C runtime. */
#include <windows.h>
#include <rpc.h>

typedef int (__stdcall *EQUAL)(UUID *, UUID *, RPC_STATUS *);

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    char *q = p;
    while (n--) *q++ = (char)c;
    return p;
}

static HANDLE out;
static EQUAL equal;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list args;
    va_start(args, fmt);
    n = wvsprintfA(line, fmt, args);
    va_end(args);
    WriteFile(out, line, n, &n, 0);
}

/* The call, and how many bytes of its arguments it left on the stack. */
static DWORD popped;
static int call(UUID *a, UUID *b, RPC_STATUS *status)
{
    int result;
    DWORD before, after;
    EQUAL f = equal;
    __asm {
        mov before, esp
        push status
        push b
        push a
        call f
        mov after, esp
        mov esp, before
        mov result, eax
    }
    popped = before - after;
    return result;
}

static UUID one = {0x12345678, 0x9ABC, 0x4DEF, {0x81, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF}};

static void test(const char *what, UUID *a, UUID *b)
{
    RPC_STATUS status = 0x5A5A5A5A;
    int result;
    SetLastError(0x1234);
    result = call(a, b, &status);
    put("%s: %ld, status %08lX, last error %04lX, %lu bytes left\r\n", what, result, status,
        GetLastError(), popped);
}

static LONG WINAPI fault(EXCEPTION_POINTERS *ep)
{
    ExitProcess(ep->ExceptionRecord->ExceptionCode);
    return 0;
}

static void child(int n)
{
    RPC_STATUS status = 0x5A5A5A5A;
    UUID nil;
    memset(&nil, 0, sizeof nil);
    SetUnhandledExceptionFilter(fault);
    switch (n) {
    case 1: ExitProcess(0x100 + call(&one, &one, 0));
    case 2: ExitProcess(0x100 + call((UUID *)0xFFFF0000, &one, &status));
    case 3: ExitProcess(0x100 + call(&one, (UUID *)0xFFFF0000, &status));
    case 4: ExitProcess(0x100 + call(&one, &one, (RPC_STATUS *)0xFFFF0000));
    case 5: ExitProcess(0x100 + call((UUID *)0xFFFF0000, (UUID *)0xFFFF0000, &status));
    }
    ExitProcess(0xBAD);
}

static const char *children[] = {
    0,
    "equal, NULL status",
    "unreadable first UUID",
    "unreadable second UUID",
    "equal, unwritable status",
    "the same unreadable UUID twice",
};

void start(void)
{
    char *arg = GetCommandLineA(), cmd[] = "C:\\UUID\\UUIDPRB.EXE 0";
    int n, i;
    UUID a, b, nil;
    OSVERSIONINFOA version;
    HMODULE rpc = LoadLibraryA("RPCRT4.DLL");

    equal = (EQUAL)GetProcAddress(rpc, "UuidEqual");
    n = lstrlenA(arg);
    while (n && arg[n - 1] == ' ') n--;
    if (n > 1 && arg[n - 2] == ' ' && arg[n - 1] >= '1' && arg[n - 1] <= '9')
        child(arg[n - 1] - '0');

    CreateDirectoryA("C:\\UUID", 0);
    out = CreateFileA("C:\\UUID\\UUID.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionExA(&version);
    put("Windows %lu.%lu build %lu %s\r\n", version.dwMajorVersion, version.dwMinorVersion,
        LOWORD(version.dwBuildNumber), version.szCSDVersion);
    put("UuidEqual by name: %s, by ordinal 391: %s\r\n", equal ? "found" : "missing",
        (EQUAL)GetProcAddress(rpc, (LPCSTR)391) == equal ? "the same" : "another");

    memset(&nil, 0, sizeof nil);
    a = one;
    b = one;
    test("the same pointer twice", &a, &a);
    test("two equal UUIDs", &a, &b);
    for (i = 0; i < 16; i++) {
        char what[40];
        wsprintfA(what, "byte %d differs in one bit", i);
        b = one;
        ((BYTE *)&b)[i] ^= 1;
        test(what, &a, &b);
        b = one;
        ((BYTE *)&b)[i] ^= 0x80;
        wsprintfA(what, "byte %d differs in its top bit", i);
        test(what, &b, &a);
    }
    test("nil and nil", &nil, &nil);
    test("NULL and NULL", 0, 0);
    test("NULL and nil", 0, &nil);
    test("nil and NULL", &nil, 0);
    test("NULL and a UUID", 0, &a);
    test("a UUID and NULL", &a, 0);

    for (i = 1; i <= 5; i++) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        DWORD code = 0;
        memset(&si, 0, sizeof si);
        si.cb = sizeof si;
        cmd[sizeof cmd - 2] = (char)('0' + i);
        if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
            put("%s: CreateProcessA failed, %lu\r\n", children[i], GetLastError());
            continue;
        }
        if (WaitForSingleObject(pi.hProcess, 60000)) {
            put("%s: no end\r\n", children[i]);
            continue;
        }
        GetExitCodeProcess(pi.hProcess, &code);
        if (code == 0x100 || code == 0x101)
            put("%s, in a child: %lu\r\n", children[i], code - 0x100);
        else
            put("%s, in a child: exception %08lX\r\n", children[i], code);
    }
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
