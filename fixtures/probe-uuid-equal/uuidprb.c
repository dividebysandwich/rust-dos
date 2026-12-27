/* UUIDPRB: what RPCRT4's UuidEqual returns, and what it leaves at its
 * status pointer, on the real Windows 98 SE. Writes C:\UUID\UUID.TXT and
 * ends it with "done". A handler around each call catches the access
 * violations. No C runtime. */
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

/* An address without memory. */
#define NOWHERE 0xFFFF0000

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

/* The call, with a handler of its own in front of the process's: how many
 * bytes of its arguments it left on the stack, or the exception it raised
 * and the address it touched. */
static DWORD popped, code, access, address, back_eip, back_esp, back_ebp;

static EXCEPTION_DISPOSITION __cdecl caught(EXCEPTION_RECORD *record, void *frame, CONTEXT *context,
                                            void *dispatcher)
{
    code = record->ExceptionCode;
    access = record->NumberParameters > 0 ? record->ExceptionInformation[0] : 0xFFFFFFFF;
    address = record->NumberParameters > 1 ? record->ExceptionInformation[1] : 0xFFFFFFFF;
    context->Eip = back_eip;
    context->Esp = back_esp;
    context->Ebp = back_ebp;
    return ExceptionContinueExecution;
}

#pragma warning(disable : 4733)
static int call(UUID *a, UUID *b, RPC_STATUS *status)
{
    int result;
    DWORD after, saved_ebx, saved_esi, saved_edi;
    EQUAL f = equal;
    code = 0;
    __asm {
        mov saved_ebx, ebx
        mov saved_esi, esi
        mov saved_edi, edi
        push offset caught
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
        mov back_esp, esp
        mov back_ebp, ebp
        mov back_eip, offset back
        push status
        push b
        push a
        call f
        mov after, esp
        mov result, eax
    back:
        mov esp, back_esp
        pop dword ptr fs:[0]
        add esp, 4
        mov ebx, saved_ebx
        mov esi, saved_esi
        mov edi, saved_edi
    }
    popped = back_esp - after;
    return result;
}

static UUID one = {0x12345678, 0x9ABC, 0x4DEF, {0x81, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF}};

/* Calls with the status at `status`, and logs what came back. */
static void test_at(const char *what, UUID *a, UUID *b, RPC_STATUS *status)
{
    DWORD *value = (DWORD *)status;
    int result, last;
    BOOL readable = status && (DWORD)status != NOWHERE;
    SetLastError(0x1234);
    result = call(a, b, status);
    last = GetLastError();
    if (code)
        put("%s: exception %08lX, %s", what, code,
            access == 0 ? "reading" : access == 1 ? "writing" : "?");
    else
        put("%s: %ld", what, result);
    if (code && a && address - (DWORD)a < 16)
        put(" the first UUID + %lu", address - (DWORD)a);
    else if (code && b && address - (DWORD)b < 16)
        put(" the second UUID + %lu", address - (DWORD)b);
    else if (code)
        put(" %08lX", address);
    if (readable) put(", status %08lX", *value);
    if (!code) put(", last error %04lX, %lu bytes left", last, popped);
    put("\r\n");
}

static void test(const char *what, UUID *a, UUID *b)
{
    RPC_STATUS status = 0x5A5A5A5A;
    test_at(what, a, b, &status);
}

/* A store to the status alone, to tell what comes from UuidEqual and what
 * from the system. */
static int __stdcall store(UUID *a, UUID *b, RPC_STATUS *status)
{
    *status = 0;
    return 0;
}

/* A plain read of four bytes, for the same purpose. */
static int __stdcall load(UUID *a, UUID *b, RPC_STATUS *status)
{
    return *(volatile DWORD *)a;
}

/* A page of committed memory with nothing after it. */
static BYTE *page_alone(void)
{
    BYTE *at = VirtualAlloc(0, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    return VirtualAlloc(at, 0x1000, MEM_COMMIT, PAGE_READWRITE);
}

void start(void)
{
    int i, j, k;
    char what[80];
    BYTE *page, *other;
    DWORD old;
    UUID a, b, c, nil;
    OSVERSIONINFOA version;
    HMODULE rpc = LoadLibraryA("RPCRT4.DLL");

    equal = (EQUAL)GetProcAddress(rpc, "UuidEqual");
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
    c = one;
    c.Data4[7] ^= 0x80;
    b = one;
    test("the same pointer twice", &a, &a);
    test("two equal UUIDs", &a, &b);
    for (i = 0; i < 16; i++) {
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

    for (i = 0; i < 16; i++) {
        b = nil;
        ((BYTE *)&b)[i] = 0x10;
        wsprintfA(what, "NULL and a UUID with only byte %d set", i);
        test(what, 0, &b);
        wsprintfA(what, "a UUID with only byte %d set and NULL", i);
        test(what, &b, 0);
    }

    /* The status in one of two equal UUIDs: 0 if it is written first. */
    b = one;
    test_at("equal, the status in the first UUID", &a, &b, (RPC_STATUS *)&a.Data1);
    a = one;
    test_at("equal, the status in the second UUID", &a, &b, (RPC_STATUS *)&b.Data1);
    b = one;

    test_at("equal, NULL status", &a, &b, 0);
    test_at("different, NULL status", &a, &nil, 0);
    test_at("equal, unwritable status", &a, &b, (RPC_STATUS *)NOWHERE);
    test("unreadable first UUID", (UUID *)NOWHERE, &a);
    test("unreadable second UUID", &a, (UUID *)NOWHERE);
    test("the same unreadable UUID twice", (UUID *)NOWHERE, (UUID *)NOWHERE);
    test("two unreadable UUIDs", (UUID *)NOWHERE, (UUID *)(NOWHERE + 0x100));
    test("NULL and an unreadable UUID", 0, (UUID *)NOWHERE);
    test("an unreadable UUID and NULL", (UUID *)NOWHERE, 0);
    test_at("unreadable first UUID, NULL status", (UUID *)NOWHERE, &a, 0);

    /* The same store to those addresses, without UuidEqual. */
    equal = store;
    test_at("a store to a NULL status", &a, &b, 0);
    test_at("a store to an unwritable status", &a, &b, (RPC_STATUS *)NOWHERE);
    equal = (EQUAL)GetProcAddress(rpc, "UuidEqual");

    /* UUIDs whose first bytes are the last ones of a committed page. */
    page = page_alone();
    other = page_alone();
    put("two pages with nothing after them: %s\r\n", page && other ? "mapped" : "failed");
    for (i = 1; page && other && i < 16; i++) {
        BYTE *cut = page + 0x1000 - i, *cut2 = other + 0x1000 - i;
        for (j = 0; j < 3; j++) {
            int k;
            for (k = 0; k < i; k++) cut[k] = cut2[k] = ((BYTE *)&one)[k];
            if (j == 1) cut[0] ^= 1;
            if (j == 2) cut[i - 1] ^= 1;
            wsprintfA(what, "%d bytes of the first UUID readable, %s", i,
                j == 0 ? "the same" : j == 1 ? "byte 0 differs" : "the last differs");
            test(what, (UUID *)cut, &a);
            wsprintfA(what, "%d bytes of the second UUID readable, %s", i,
                j == 0 ? "the same" : j == 1 ? "byte 0 differs" : "the last differs");
            test(what, &a, (UUID *)cut);
        }
        cut[i - 1] ^= 1;
        wsprintfA(what, "%d bytes of both UUIDs readable, the same", i);
        test(what, (UUID *)cut, (UUID *)cut2);
        memset(cut, 0, i);
        wsprintfA(what, "NULL and %d readable bytes of 0", i);
        test(what, 0, (UUID *)cut);
        wsprintfA(what, "%d readable bytes of 0 and NULL", i);
        test(what, (UUID *)cut, 0);
        cut[i - 1] = 0x10;
        wsprintfA(what, "NULL and %d readable bytes, only the last set", i);
        test(what, 0, (UUID *)cut);
        wsprintfA(what, "%d readable bytes, only the last set, and NULL", i);
        test(what, (UUID *)cut, 0);
    }

    /* A status that runs off the end of the page, and one that can only
     * be read. The bytes in the page are logged after the call. */
    for (i = 1; page && i < 4; i++) {
        BYTE *cut = page + 0x1000 - i;
        for (j = 0; j < 2; j++) {
            memset(cut, 0x5A, i);
            if (j) equal = store;
            code = 0;
            call(&a, &b, (RPC_STATUS *)cut);
            equal = (EQUAL)GetProcAddress(rpc, "UuidEqual");
            put("%s, %d bytes of the status writable: exception %08lX, %s the status + %ld, "
                "the bytes hold",
                j ? "a store" : "equal", i, code, access == 1 ? "writing" : "reading",
                address - (DWORD)cut);
            for (k = 0; k < i; k++) put(" %02X", cut[k]);
            put("\r\n");
        }
        equal = load;
        call((UUID *)cut, 0, 0);
        equal = (EQUAL)GetProcAddress(rpc, "UuidEqual");
        put("a read of 4 bytes, %d of them readable: exception %08lX, %s its start + %ld\r\n", i,
            code, access == 1 ? "writing" : "reading", address - (DWORD)cut);
    }
    if (page && VirtualProtect(page, 0x1000, PAGE_READONLY, &old)) {
        for (i = 0; i < 4; i++) {
            static const char *const names[4] = {"equal", "different", "NULL and NULL",
                                                 "NULL and a UUID"};
            UUID *first = i < 2 ? &a : 0, *second = i == 0 ? &b : i == 2 ? 0 : &c;
            call(first, second, (RPC_STATUS *)page);
            put("%s, read-only status: exception %08lX, %s the status + %ld\r\n", names[i], code,
                access == 1 ? "writing" : "reading", address - (DWORD)page);
            call(first, second, 0);
            put("%s, no status: exception %08lX, %s %08lX\r\n", names[i], code,
                access == 1 ? "writing" : "reading", address);
        }
    }
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
