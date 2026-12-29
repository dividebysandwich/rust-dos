/* How far MSVCRT's __RTDynamicCast reads the decorated names it compares.
   The program lays out the run-time type information of a class D that
   derives from B as Visual C++ does, and casts a D from B to a type whose
   descriptor has a name of its own copy. It places that name, or D's own,
   against the end of a page, with the next page readable or not, and logs
   what the cast gives: the object, 0, or the exception with its message.
   Each case runs with the hierarchy marked as single, multiple and
   virtual inheritance. Other cases give the type cast from a descriptor
   of its own, or cast to a reference. The last ones compare the same
   names with type_info's ==, != and before(). MSVCRT.DLL is loaded by
   name, so the system's copy runs, and its version is logged. Writes
   CASTPRB.TXT beside the program and quits. Built without the C
   runtime. */
#include <windows.h>

#ifndef CRT
#define CRT "MSVCRT.DLL"
#endif

typedef struct {
    void *vtable;
    void *cache;
    char name[1];
} Type;

typedef struct {
    Type *type;
    DWORD contained;
    int mdisp, pdisp, vdisp;
    DWORD attributes;
} Base;

typedef struct {
    DWORD signature, attributes, count;
    Base **bases;
} Hierarchy;

typedef struct {
    DWORD signature, offset, cd_offset;
    Type *type;
    Hierarchy *hierarchy;
} Locator;

#define PAGE 0x1000
/* D's name: ".?AV", 90 times "D", "@@" and its 0. */
#define LEN 97

static HANDLE out;
static void *cast;
static DWORD saved_esp, code, fault;
static char message[64];

static void say(const char *fmt, ...)
{
    char buf[512];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(out, buf, n, &n, NULL);
}

/* The exception's code and, for a C++ one, its object's what(). */
static void __cdecl note(EXCEPTION_RECORD *record)
{
    code = record->ExceptionCode;
    message[0] = 0;
    if (code == EXCEPTION_ACCESS_VIOLATION && record->NumberParameters >= 2)
        fault = record->ExceptionInformation[1];
    if (code == 0xE06D7363 && record->NumberParameters >= 3) {
        char **object = (char **)record->ExceptionInformation[1];
        lstrcpynA(message, object[1], sizeof message);
    }
}

/* __RTDynamicCast(object, 0, from, to, reference), with `code` set if it
   throws. */
#pragma warning(disable : 4733)
static __declspec(naked) void *__cdecl guarded(void *object, Type *from, Type *to,
                                              int reference)
{
    __asm {
        push ebp
        mov ebp, esp
        push ebx
        push esi
        push edi
        push offset caught
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
        mov saved_esp, esp
        push dword ptr [ebp + 20]
        push dword ptr [ebp + 16]
        push dword ptr [ebp + 12]
        push 0
        push dword ptr [ebp + 8]
        call dword ptr [cast]
        add esp, 20
    resume:
        pop dword ptr fs:[0]
        add esp, 4
        pop edi
        pop esi
        pop ebx
        pop ebp
        ret
    caught:
        push dword ptr [esp + 4]
        call note
        mov esp, saved_esp
        xor eax, eax
        jmp resume
    }
}

/* The member function `f` of `object` with `other`, with `code` set if it
   faults. */
static __declspec(naked) int __cdecl member(void *f, Type *object, Type *other)
{
    __asm {
        push ebp
        mov ebp, esp
        push ebx
        push esi
        push edi
        push offset caught
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
        mov saved_esp, esp
        mov ecx, [ebp + 12]
        push dword ptr [ebp + 16]
        call dword ptr [ebp + 8]
    resume:
        pop dword ptr fs:[0]
        add esp, 4
        pop edi
        pop esi
        pop ebx
        pop ebp
        ret
    caught:
        push dword ptr [esp + 4]
        call note
        mov esp, saved_esp
        xor eax, eax
        jmp resume
    }
}

static void fill(char *to, const char *from, DWORD n)
{
    volatile char *p = to;
    while (n--)
        *p++ = *from++;
}

/* The attributes of D among the bases of its class: 2 makes it ambiguous,
   so that multiple and virtual inheritance find it only as the class that
   contains the source. And B's descriptor, if it isn't the usual one. */
static DWORD d_attributes;
static Type *b_type;

/* A cast of a D, whose descriptor is `d`, to the type `to`, with each kind
   of hierarchy. It is from the type `from`, or from the hierarchy's own
   descriptor of B if that is NULL. */
static void run_from(const char *name, Type *d, Type *from, Type *to, int reference)
{
    static DWORD b_words[4];
    static const char *kinds[3] = {"single", "multiple", "virtual"};
    static const DWORD attributes[3] = {0, 1, 3};
    Type *b = b_type ? b_type : (Type *)b_words;
    Base bases[2];
    Base *array[2];
    Hierarchy hierarchy;
    Locator locator;
    void *vtable[2];
    void *object[2];
    int i;

    fill(((Type *)b_words)->name, ".?AVB@@", 8);
    for (i = 0; i < 2; i++) {
        bases[i].type = i ? b : d;
        bases[i].contained = !i;
        bases[i].mdisp = bases[i].vdisp = 0;
        bases[i].pdisp = -1;
        bases[i].attributes = i ? 0 : d_attributes;
        array[i] = &bases[i];
    }
    hierarchy.signature = 0;
    hierarchy.count = 2;
    hierarchy.bases = array;
    locator.signature = locator.offset = locator.cd_offset = 0;
    locator.type = d;
    locator.hierarchy = &hierarchy;
    vtable[0] = &locator;
    vtable[1] = NULL;
    object[0] = &vtable[1];
    object[1] = NULL;
    say("%s:", name);
    for (i = 0; i < 3; i++) {
        void *result;
        hierarchy.attributes = attributes[i];
        code = 0;
        result = guarded(object, from ? from : b, to, reference);
        if (code)
            say(" %s %08X \"%s\"", kinds[i], code, message);
        else
            say(" %s %s", kinds[i],
                result == object ? "found" : result ? "elsewhere" : "0");
        say(i < 2 ? "," : "\r\n");
    }
}

static void run(const char *name, Type *d, Type *to)
{
    run_from(name, d, NULL, to, 0);
}

static char *pages;

/* type_info's ==, != and before() of `a` with `b`. A fault's address is
   logged from the start of the page that can't be read. */
static void *members[3];
static void compare(const char *name, Type *a, Type *b)
{
    static const char *names[3] = {"==", "!=", "before"};
    int i;

    say("type_info, %s:", name);
    for (i = 0; i < 3; i++) {
        int result;
        code = fault = 0;
        result = member(members[i], a, b);
        if (code)
            say(" %s %08X at %d", names[i], code, fault - (DWORD)pages - PAGE);
        else
            say(" %s %d", names[i], result);
        say(i < 2 ? "," : "\r\n");
    }
}

/* The version of the DLL that is loaded. */
static void version(HMODULE lib)
{
    static DWORD info[1024];
    char path[MAX_PATH];
    VS_FIXEDFILEINFO *fixed;
    UINT n;

    GetModuleFileNameA(lib, path, sizeof path);
    if (GetFileVersionInfoA(path, 0, sizeof info, info) &&
        VerQueryValueA(info, "\\", (void **)&fixed, &n))
        say("its file version is %d.%d.%d.%d\r\n", HIWORD(fixed->dwFileVersionMS),
            LOWORD(fixed->dwFileVersionMS), HIWORD(fixed->dwFileVersionLS),
            LOWORD(fixed->dwFileVersionLS));
}

/* A descriptor whose `len` bytes of name have `first` in the first page
   and the rest in the next, which can be read or not. */
static Type *place_in(char *page, const char *name, DWORD len, DWORD first, BOOL readable)
{
    char *next = page + PAGE;
    Type *type = (Type *)(next - first - 8);
    DWORD old;
    VirtualProtect(next, PAGE, PAGE_READWRITE, &old);
    fill(type->name, name, len);
    if (!readable)
        VirtualProtect(next, PAGE, PAGE_NOACCESS, &old);
    return type;
}

static Type *place(const char *name, DWORD len, DWORD first, BOOL readable)
{
    return place_in(pages, name, len, first, readable);
}

static DWORD d_words[32], from_words[4], long_words[2][1300];

void start(void)
{
    static char equal[LEN], other[LEN];
    char path[MAX_PATH];
    Type *d = (Type *)d_words;
    HMODULE lib;
    DWORD i, n;

    n = GetModuleFileNameA(NULL, path, sizeof path);
    lstrcpyA(path + n - 3, "TXT");
    out = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    say("GetVersion %08X\r\n", (unsigned)GetVersion());
    lib = LoadLibraryA(CRT);
    cast = lib ? (void *)GetProcAddress(lib, "__RTDynamicCast") : NULL;
    say("MSVCRT.DLL %s, __RTDynamicCast %s\r\n", lib ? "loaded" : "missing",
        cast ? "found" : "missing");
    if (lib) {
        version(lib);
        members[0] = (void *)GetProcAddress(lib, "??8type_info@@QBEHABV0@@Z");
        members[1] = (void *)GetProcAddress(lib, "??9type_info@@QBEHABV0@@Z");
        members[2] = (void *)GetProcAddress(lib, "?before@type_info@@QBEHABV1@@Z");
    }
    pages = VirtualAlloc(NULL, 4 * PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    for (i = 0; i < LEN; i++)
        equal[i] = i < 4 ? ".?AV"[i] : i < 94 ? 'D' : i < 96 ? '@' : 0;
    fill(d->name, equal, LEN);
    if (cast && pages) {
#define OTHER(at, c) (fill(other, equal, LEN), other[at] = (c), other)
        run("the target's name is D's, the next page can't be read", d,
            place(equal, LEN, 70, FALSE));
        run("it differs at 10, the next page can't be read", d,
            place(OTHER(10, 'X'), LEN, 70, FALSE));
        run("it differs at 69, the page's last byte", d,
            place(OTHER(69, 'X'), LEN, 70, FALSE));
        run("it differs at 70, in the page that can't be read", d,
            place(OTHER(70, 'X'), LEN, 70, FALSE));
        run("it is D's and ends with the page", d, place(equal, LEN, LEN, FALSE));
        run("it differs at 10 and ends with the page", d,
            place(OTHER(10, 'X'), LEN, LEN, FALSE));
        run("it is the start of D's and ends with the page", d,
            place(OTHER(20, 0), 21, 21, FALSE));
        run("it is D's and goes on in the next page", d, place(equal, LEN, 70, TRUE));
        run("it differs at 80, in the next page", d,
            place(OTHER(80, 'X'), LEN, 70, TRUE));
        run("it differs at 0 only", d, place(OTHER(0, 'X'), LEN, LEN, FALSE));
        /* The same with D's own name against the page's end. */
        fill(d->name, equal, LEN);
        run("D's name runs into the page, the target's is the same",
            place(equal, LEN, 70, FALSE), d);
        fill(d->name, OTHER(10, 'X'), LEN);
        run("D's name runs into the page, the target's differs at 10",
            place(equal, LEN, 70, FALSE), d);
        fill(d->name, OTHER(69, 'X'), LEN);
        run("D's name runs into the page, the target's differs at 69",
            place(equal, LEN, 70, FALSE), d);
        /* One descriptor for both, whose name can't be read. */
        {
            Type *same = place(equal, LEN, 0, FALSE);
            run("the target is D's own descriptor, its name can't be read", same, same);
        }
        /* Two names of 5,000 characters. */
        for (n = 0; n < 2; n++)
            for (i = 0; i < 5000; i++)
                ((Type *)long_words[n])->name[i] = i < 4 ? ".?AV"[i] : 'L';
        run("both names have 5,000 characters", (Type *)long_words[0],
            (Type *)long_words[1]);
        ((Type *)long_words[1])->name[4999] = 'X';
        run("both have 5,000 and differ in the last", (Type *)long_words[0],
            (Type *)long_words[1]);
        ((Type *)long_words[1])->name[4999] = 'L';
        run_from("to a reference, both have 5,000 characters", (Type *)long_words[0], NULL,
                 (Type *)long_words[1], 1);
        ((Type *)long_words[1])->name[4999] = 'X';
        /* D's own descriptor again, with a name that B's differs from
           before the page that can't be read. */
        {
            Type *same = place(equal, LEN, 70, FALSE);
            run("the target is D's own descriptor, its name runs into the page", same,
                same);
            run_from("the same to a reference", same, NULL, same, 1);
        }
        /* The type cast from has a descriptor of its own. */
        fill(d->name, equal, LEN);
        {
            Type *from = (Type *)from_words;
            fill(from->name, ".?AVB@@", 8);
            run_from("another descriptor of B to cast from", d, from, d, 0);
            fill(from->name, ".?AVX@@", 8);
            run_from("a type that isn't a base to cast from", d, from, d, 0);
        }
        run_from("the name cast from is B's and runs into the page", d,
                 place(".?AVB@@", 8, 5, FALSE), d, 0);
        run_from("the name cast from differs at 4 and runs into the page", d,
                 place(".?AVX@@", 8, 5, FALSE), d, 0);
        run_from("the same to a reference", d, place(".?AVX@@", 8, 5, FALSE), d, 1);
        /* The same with D ambiguous, so that the cast finds it only if the
           type cast from is taken as B. */
        d_attributes = 2;
        {
            Type *from = (Type *)from_words;
            Type *a = (Type *)long_words[0], *b = (Type *)long_words[1];
            fill(from->name, ".?AVB@@", 8);
            run_from("D ambiguous, another descriptor of B to cast from", d, from, d, 0);
            fill(from->name, ".?AVX@@", 8);
            run_from("D ambiguous, a type that isn't a base", d, from, d, 0);
            run_from("D ambiguous, the name cast from differs at 4 and runs into the page",
                     d, place(".?AVX@@", 8, 5, FALSE), d, 0);
            b_type = a;
            b->name[4999] = 'L';
            run_from("D ambiguous, B's name and the one cast from have 5,000 characters",
                     d, b, d, 0);
            b->name[4999] = 'X';
            run_from("D ambiguous, they differ in the last", d, b, d, 0);
            b_type = NULL;
        }
        d_attributes = 0;
        /* Casts to a reference. */
        run_from("to a reference, the target's name is D's", d, NULL,
                 place(equal, LEN, LEN, FALSE), 1);
        run_from("to a reference, it differs at 10, in readable memory", d, NULL,
                 place(OTHER(10, 'X'), LEN, LEN, FALSE), 1);
        run_from("to a reference, it differs at 10, the next page can't be read", d,
                 NULL, place(OTHER(10, 'X'), LEN, 70, FALSE), 1);
        run_from("to a reference, it is D's, the next page can't be read", d, NULL,
                 place(equal, LEN, 70, FALSE), 1);
    }
    if (members[0] && members[1] && members[2] && pages) {
        Type *a = (Type *)long_words[0], *b = (Type *)long_words[1];
        compare("the same name", d, place(equal, LEN, LEN, FALSE));
        compare("the other's differs at 0 only", d,
                place(OTHER(0, 'X'), LEN, LEN, FALSE));
        compare("the other's is greater at 10", d,
                place(OTHER(10, 'X'), LEN, LEN, FALSE));
        compare("the other's is less at 10", d, place(OTHER(10, 'A'), LEN, LEN, FALSE));
        compare("the other's has 0xE9 at 10", d,
                place(OTHER(10, '\xE9'), LEN, LEN, FALSE));
        compare("the other's is greater at 10, the next page can't be read", d,
                place(OTHER(10, 'X'), LEN, 70, FALSE));
        compare("this one's is greater at 10, the next page can't be read",
                place(OTHER(10, 'X'), LEN, 70, FALSE), d);
        compare("the other's is greater at 69, the page's last byte", d,
                place(OTHER(69, 'X'), LEN, 70, FALSE));
        compare("this one's is greater at 69, the page's last byte",
                place(OTHER(69, 'X'), LEN, 70, FALSE), d);
        compare("the same name, the next page can't be read", d,
                place(equal, LEN, 70, FALSE));
        {
            Type *same = place(equal, LEN, 0, FALSE);
            compare("one descriptor, its name can't be read", same, same);
        }
        compare("both have 5,000 characters and differ in the last", a, b);
        b->name[4999] = 'L';
        compare("both have the same 5,000 characters", a, b);
        compare("the other's is the start of this one's", d,
                place(OTHER(20, 0), 21, 21, FALSE));
        compare("this one's is the start of the other's",
                place(OTHER(20, 0), 21, 21, FALSE), d);
        compare("the same name, this one's runs into the page",
                place(equal, LEN, 70, FALSE), d);
        /* The same name twice, each running into a page of its own that
           can't be read, 0x2000 apart. */
        {
            Type *first = place(equal, LEN, 70, FALSE);
            char *page = pages + 2 * PAGE;
            compare("both run into a page, this one's first",
                    place_in(page, equal, LEN, 40, FALSE), first);
            compare("both run into a page, the other's first", first,
                    place_in(page, equal, LEN, 40, FALSE));
            compare("both run into a page at the same character", first,
                    place_in(page, equal, LEN, 70, FALSE));
            compare("the same the other way round",
                    place_in(page, equal, LEN, 70, FALSE), first);
        }
    }
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
