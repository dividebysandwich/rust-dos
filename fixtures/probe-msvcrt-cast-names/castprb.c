/* How far MSVCRT's __RTDynamicCast reads the decorated names it compares.
   The program lays out the run-time type information of a class D that
   derives from B as Visual C++ does, and casts a D from B to a type whose
   descriptor has a name of its own copy. It places that name, or D's own,
   against the end of a page, with the next page readable or not, and logs
   what the cast gives: the object, 0, or the exception with its message.
   Each case runs with the hierarchy marked as single, multiple and
   virtual inheritance, since the DLL has a search for each. MSVCRT.DLL is
   loaded by name, so the system's copy runs. Writes CASTPRB.TXT beside
   the program and quits. Built without the C runtime. */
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
static DWORD saved_esp, code;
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
    if (code == 0xE06D7363 && record->NumberParameters >= 3) {
        char **object = (char **)record->ExceptionInformation[1];
        lstrcpynA(message, object[1], sizeof message);
    }
}

/* __RTDynamicCast(object, 0, from, to, 0), with `code` set if it throws. */
#pragma warning(disable : 4733)
static __declspec(naked) void *__cdecl guarded(void *object, Type *from, Type *to)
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
        push 0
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

static void fill(char *to, const char *from, DWORD n)
{
    volatile char *p = to;
    while (n--)
        *p++ = *from++;
}

/* A cast of a D, whose descriptor is `d`, from B to the type `to`, with
   each kind of hierarchy. */
static void run(const char *name, Type *d, Type *to)
{
    static DWORD b_words[4];
    static const char *kinds[3] = {"single", "multiple", "virtual"};
    static const DWORD attributes[3] = {0, 1, 3};
    Type *b = (Type *)b_words;
    Base bases[2];
    Base *array[2];
    Hierarchy hierarchy;
    Locator locator;
    void *vtable[2];
    void *object[2];
    int i;

    fill(b->name, ".?AVB@@", 8);
    for (i = 0; i < 2; i++) {
        bases[i].type = i ? b : d;
        bases[i].contained = !i;
        bases[i].mdisp = bases[i].vdisp = 0;
        bases[i].pdisp = -1;
        bases[i].attributes = 0;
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
        result = guarded(object, b, to);
        if (code)
            say(" %s %08X \"%s\"", kinds[i], code, message);
        else
            say(" %s %s", kinds[i],
                result == object ? "found" : result ? "elsewhere" : "0");
        say(i < 2 ? "," : "\r\n");
    }
}

static char *pages;

/* A descriptor whose `len` bytes of name have `first` in the first page
   and the rest in the next, which can be read or not. */
static Type *place(const char *name, DWORD len, DWORD first, BOOL readable)
{
    char *next = pages + PAGE;
    Type *type = (Type *)(next - first - 8);
    DWORD old;
    VirtualProtect(next, PAGE, PAGE_READWRITE, &old);
    fill(type->name, name, len);
    if (!readable)
        VirtualProtect(next, PAGE, PAGE_NOACCESS, &old);
    return type;
}

static DWORD d_words[32], long_words[2][1300];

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
    pages = VirtualAlloc(NULL, 2 * PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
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
    }
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
