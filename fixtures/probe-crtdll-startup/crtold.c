/* CRTDLL.DLL's own startup names (its _dll variables and __GetMainArgs),
   its _stat and _fstat, and _except_handler2 of CRTDLL.DLL, MSVCRT20.DLL
   and MSVCRT40.DLL. Log: C:\PRB\CRTOLD.TXT. */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;
/* The compiler calls it to clear a structure. */
void *memset(void *p, int c, unsigned n) {
    volatile BYTE *b = p;
    while (n--) *b++ = (BYTE)c;
    return p;
}
static void put(const char *s) {
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, 0);
}
static void say(const char *f, ...) {
    char b[1024];
    va_list v;
    va_start(v, f);
    wvsprintfA(b, f, v);
    va_end(v);
    put(b);
}
static HMODULE crt;
static void *in(HMODULE m, const char *n) {
    return (void *)GetProcAddress(m, n);
}

/* ------------------------------------------------------------------ */
/* The handler. frame() makes the frame that Visual C++ 2's code makes: at
   EBP-38h the next frame, the handler, the scope table, the level, EBP
   itself and a word for the exception's pointers; at EBP-10h the stack
   pointer. The words around them hold CCCCCCCCh. */

struct scope {
    int prev;
    void *filter, *handler;
};
struct frame {
    struct frame *next;
    void *handler;
    struct scope *scope;
    int level;
    DWORD ebp;
    EXCEPTION_POINTERS *pointers;
    DWORD more[4];
    DWORD esp;
    DWORD last[3];
};
struct regs {
    DWORD edi, esi, ebp, esp, ebx, edx, ecx, eax;
};
void *g_setjmp, *g_longjmp;
DWORD jump[16];
void *g_handler, *g_local, *g_global, *g_abnormal;
struct frame *g_frame[2];
int g_frames, g_faults, g_moved, g_new;
DWORD g_abn;
static int script[8], next_, events;
void frame(struct scope *s, int level, void (*body)(void));
void f0(void), f1(void), f2(void), ff(void), n0(void), n1(void), n2(void);
void nf(void), h0(void), h1(void), h2(void), hr(void);
void frame3(struct scope *s, int level, void (*body)(void));
void b_local3(void), b_jump(void), b_jump3(void), b_local(void), b_global(void), b_null(void), after_null(void);
void b_direct(void), b_direct_unwind(void);

static const char *where(DWORD ebp) {
    if (g_frames > 0 && g_frame[0] && ebp == (DWORD)g_frame[0] + 0x38) return "outer";
    if (g_frames > 1 && g_frame[1] && ebp == (DWORD)g_frame[1] + 0x38) return "inner";
    if (g_frame[0] && ebp == (DWORD)g_frame[0] + 0x10) return "outer+10";
    if (g_frame[1] && ebp == (DWORD)g_frame[1] + 0x10) return "inner+10";
    if (g_moved && g_frame[0] && ebp == g_frame[0]->ebp) return "the frame's field";
    return "other";
}
static void one_frame(const char *n, struct frame *f) {
    int i, j = 0;
    if (!f) return;
    if (g_new) {
        say("      %s level %d\r\n", n, f->level);
        return;
    }
    say("      %s level %d", n, f->level);
    if ((DWORD)f->pointers == 0xAAAAAAAA) put(" pointers unset");
    else if (IsBadReadPtr(f->pointers, 8)) say(" pointers bad");
    else say(" pointers: code %08lX flags %lX", f->pointers->ExceptionRecord->ExceptionCode, f->pointers->ExceptionRecord->ExceptionFlags);
    for (i = 0; i < 4; i++) j += f->more[i] != 0xCCCCCCCC;
    for (i = 0; i < 3; i++) j += f->last[i] != 0xCCCCCCCC;
    say(" ebp field %s esp field %s others changed %d\r\n", f->ebp == (DWORD)f + 0x38 ? "kept" : "changed",
        f->esp == (DWORD)f - 0x34 ? "kept" : "changed", j);
}
void event(const char *what, struct regs *r) {
    DWORD base = !lstrcmpA(where(r->ebp), "inner") ? (DWORD)g_frame[1] : (DWORD)g_frame[0];
    if (++events > 40) {
        put("    too many events\r\n done early\r\n");
        ExitProcess(9);
    }
    say("    %s: ebp %s ebx %lX esi %lX edi %lX", what, where(r->ebp), r->ebx == 0xB1 ? 0xB1 : 0, r->esi == 0x51 ? 0x51 : 0, r->edi == 0xD1 ? 0xD1 : 0);
    /* ESP before the call that logs: the value at entry. */
    say(" esp %s\r\n", r->esp == base - 0x34 ? "as saved" : r->esp < base - 0x34 ? "below" : "above");
    one_frame("outer", g_frame[0]);
    if (g_frames > 1) one_frame("inner", g_frame[1]);
}
int decide(const char *what, struct regs *r) {
    int v;
    event(what, r);
    v = script[next_ < 7 ? next_++ : 7];
    if (v == -2) { /* go on after the faulting instruction */
        struct frame *f = g_frames > 1 ? g_frame[1] : g_frame[0];
        f->pointers->ContextRecord->Eip = (DWORD)after_null;
        v = -1;
    }
    say("      gives %d\r\n", v);
    return v;
}
void finally_(const char *what, struct regs *r) {
    event(what, r);
    say("      _abnormal_termination %lX\r\n", g_abn);
}
void went(const char *what, DWORD eax) { say("    %s, eax %lX\r\n", what, eax); }

#define STR(x) #x
#define FILTER(n)                                                        \
    asm(".globl _" #n "\n_" #n ":\n pushal\n push %esp\n push $t_" #n    \
        "\n call _decide\n add $8,%esp\n mov %eax,28(%esp)\n popal\n ret\n" \
        "t_" #n ": .asciz \"filter " #n "\"\n")
#define FINALLY(n)                                                       \
    asm(".globl _" #n "\n_" #n ":\n pushal\n call *_g_abnormal\n"        \
        " mov %eax,_g_abn\n push %esp\n push $t_" #n                     \
        "\n call _finally_\n add $8,%esp\n popal\n ret\n"                \
        "t_" #n ": .asciz \"finally " #n "\"\n")
#define HANDLER(n)                                                       \
    asm(".globl _" #n "\n_" #n ":\n pushal\n push %esp\n push $t_" #n    \
        "\n call _event\n add $8,%esp\n popal\n mov -0x10(%ebp),%esp\n"  \
        " jmp frame_end\n"                                               \
        "t_" #n ": .asciz \"handler " #n "\"\n")
asm(".text\n");
FILTER(f0);
FILTER(f1);
FILTER(f2);
FINALLY(n0);
FINALLY(n1);
FINALLY(n2);
HANDLER(h0);
HANDLER(h1);
HANDLER(h2);
/* A filter that faults the first time and gives 1 after that, a finally block that faults, a handler block that
   raises another exception. */
asm("_ff:\n pushal\n push %esp\n push $t_ff\n call _event\n add $8,%esp\n"
    " popal\n incl _g_faults\n cmpl $1,_g_faults\n jne 1f\n movl $0,0\n"
    "1: mov $1,%eax\n ret\nt_ff: .asciz \"filter that faults\"\n");
asm("_nf:\n pushal\n push %esp\n push $t_nf\n call _event\n add $8,%esp\n"
    " popal\n movl $0,0\n ret\nt_nf: .asciz \"finally that faults\"\n");
asm("_hr:\n pushal\n push %esp\n push $t_hr\n call _event\n add $8,%esp\n"
    " popal\n mov -0x10(%ebp),%esp\n call _b_raise2\n jmp frame_end\n"
    "t_hr: .asciz \"handler that raises\"\n");
/* frame(scope, level, body) */
asm(".globl _frame\n_frame:\n push %ebp\n mov %esp,%ebp\n sub $0x60,%esp\n"
    " push %ebx\n push %esi\n push %edi\n"
    " mov $0xCCCCCCCC,%eax\n"
    " mov %eax,-0x20(%ebp)\n mov %eax,-0x1c(%ebp)\n mov %eax,-0x18(%ebp)\n"
    " mov %eax,-0x14(%ebp)\n mov %eax,-0xc(%ebp)\n mov %eax,-8(%ebp)\n"
    " mov %eax,-4(%ebp)\n"
    " mov %esp,-0x10(%ebp)\n mov %ebp,%eax\n add _g_moved,%eax\n"
    " mov %eax,-0x28(%ebp)\n"
    " movl $0xAAAAAAAA,-0x24(%ebp)\n movl $-1,-0x2c(%ebp)\n"
    " mov 8(%ebp),%eax\n mov %eax,-0x30(%ebp)\n"
    " mov _g_handler,%eax\n mov %eax,-0x34(%ebp)\n"
    " mov %fs:0,%eax\n mov %eax,-0x38(%ebp)\n"
    " lea -0x38(%ebp),%eax\n mov %eax,%fs:0\n"
    " mov _g_frames,%ecx\n mov %eax,_g_frame(,%ecx,4)\n incl _g_frames\n"
    " mov 12(%ebp),%eax\n mov %eax,-0x2c(%ebp)\n"
    " mov $0xB1,%ebx\n mov $0x51,%esi\n mov $0xD1,%edi\n"
    " call *16(%ebp)\n"
    " push %eax\n push $t_ret\n call _went\n add $8,%esp\n"
    "frame_end:\n movl $-1,-0x2c(%ebp)\n mov -0x38(%ebp),%eax\n"
    " mov %eax,%fs:0\n decl _g_frames\n"
    " lea -0x6c(%ebp),%esp\n pop %edi\n pop %esi\n pop %ebx\n"
    " mov %ebp,%esp\n pop %ebp\n ret\n"
    "t_ret: .asciz \"body returned\"\n");
/* The same with the frame that Visual C++ 4's code makes for
   _except_handler3, at EBP-10h. */
asm(".globl _frame3\n_frame3:\n push %ebp\n mov %esp,%ebp\n push 12(%ebp)\n"
    " push 8(%ebp)\n push _g_handler\n push %fs:0\n mov %esp,%fs:0\n"
    " sub $8,%esp\n push %ebx\n push %esi\n push %edi\n mov %esp,-0x18(%ebp)\n"
    " lea -0x10(%ebp),%eax\n mov %eax,_g_frame\n incl _g_frames\n"
    " call *16(%ebp)\n push %eax\n push $t_ret\n call _went\n add $8,%esp\n"
    " mov -0x10(%ebp),%eax\n mov %eax,%fs:0\n decl _g_frames\n"
    " lea -0x24(%ebp),%esp\n pop %edi\n pop %esi\n pop %ebx\n"
    " mov %ebp,%esp\n pop %ebp\n ret\n");
asm("_b_local3:\n lea -0x10(%ebp),%eax\n push $-1\n push %eax\n call *_g_local\n"
    " add $8,%esp\n push $t_l1\n call _went1\n add $4,%esp\n xor %eax,%eax\n ret\n");
/* setjmp at level 0, longjmp at level 2. */
#define JUMP(n, level)                                                   \
    asm("_" #n ":\n push $_jump\n call *_g_setjmp\n add $4,%esp\n"      \
        " test %eax,%eax\n jnz 1f\n movl $2," level "(%ebp)\n push $5\n" \
        " push $_jump\n call *_g_longjmp\n1: ret\n")
JUMP(b_jump, "-0x2c");
JUMP(b_jump3, "-4");
/* Bodies with the frame's EBP, as the compiler's code has it. */
asm("_b_local:\n lea -0x38(%ebp),%eax\n push $0\n push %eax\n call *_g_local\n"
    " push $t_l0\n call _went1\n add $4,%esp\n lea -0x38(%ebp),%eax\n"
    " push $-1\n push %eax\n call *_g_local\n push $t_l1\n call _went1\n"
    " add $4,%esp\n add $16,%esp\n xor %eax,%eax\n ret\n"
    "t_l0: .asciz \"_local_unwind2 to 0 returned\"\n"
    "t_l1: .asciz \"_local_unwind2 to -1 returned\"\n");
asm("_b_global:\n push _g_frame\n call *_g_global\n add $4,%esp\n ret\n");
asm("_b_null:\n movl $0,0\n_after_null:\n mov $7,%eax\n ret\n");
asm("_b_direct:\n push $0\n push $_ctx\n lea -0x38(%ebp),%eax\n push %eax\n"
    " push $_rec\n call *_g_handler\n add $16,%esp\n ret\n");
void went1(const char *what) {
    say("    %s\r\n", what);
    one_frame("frame", g_frame[0]);
}
CONTEXT ctx;
EXCEPTION_RECORD rec;
void b_raise(void) { RaiseException(0xE0000001, 0, 0, 0); }
void b_raise_nc(void) { RaiseException(0xE0000001, 1, 0, 0); }
void b_raise2(void) { RaiseException(0xE0000002, 0, 0, 0); }
static struct scope *s_inner;
static int l_inner;
static void (*b_inner)(void);
static void b_nest(void) { frame(s_inner, l_inner, b_inner); }

static void start(const char *t, int a, int b, int c) {
    say("  %s\r\n", t);
    script[0] = a, script[1] = b, script[2] = c;
    script[3] = script[4] = script[5] = script[6] = script[7] = 1;
    next_ = events = g_frames = g_faults = g_moved = g_new = 0;
    g_frame[0] = g_frame[1] = 0;
}
static void two(struct scope *o, int lo, struct scope *i, int li, void (*b)(void)) {
    s_inner = i, l_inner = li, b_inner = b;
    frame(o, lo, b_nest);
}
static void handlers(const char *dll) {
    static struct scope ex[] = {{-1, f0, h0}, {0, f1, h1}};
    static struct scope fin[] = {{-1, f0, h0}, {0, 0, n1}, {1, 0, n2}};
    static struct scope outfin[] = {{-1, 0, n0}, {0, f1, h1}};
    static struct scope mix[] = {{-1, 0, n0}, {0, f1, h1}, {1, 0, n2}};
    static struct scope ffault[] = {{-1, ff, h1}};
    static struct scope nfault[] = {{-1, 0, n0}, {0, 0, nf}};
    static struct scope again[] = {{-1, f1, hr}};
    HMODULE m = LoadLibraryA(dll);
    g_handler = in(m, "_except_handler2");
    g_local = in(m, "_local_unwind2");
    g_global = in(m, "_global_unwind2");
    g_abnormal = in(m, "_abnormal_termination");
    g_setjmp = in(m, "_setjmp");
    g_longjmp = in(m, "longjmp");
    say("%s: _except_handler2 %s _local_unwind2 %s _global_unwind2 %s _abnormal_termination %s\r\n", dll,
        g_handler ? "yes" : "no", g_local ? "yes" : "no", g_global ? "yes" : "no", g_abnormal ? "yes" : "no");
    if (g_local && g_abnormal && in(m, "_except_handler3")) {
        void *old = g_handler;
        g_handler = in(m, "_except_handler3");
        start("_local_unwind2, a frame of _except_handler3", 1, 1, 1), g_new = 1, frame3(mix, 2, b_local3);
        start("longjmp, a frame of _except_handler3", 1, 1, 1), g_new = 1, frame3(mix, 0, b_jump3);
        g_handler = old;
    }
    if (!g_handler && g_local && g_abnormal) {
        g_handler = in(LoadLibraryA("CRTDLL.DLL"), "_except_handler2");
        start("_local_unwind2, a frame of CRTDLL's _except_handler2", 1, 1, 1), g_new = 1, frame(mix, 2, b_local);
        return;
    }
    if (!g_handler || !g_local || !g_global || !g_abnormal) return;
    start("filter 1", 1, 1, 1), frame(ex, 0, b_raise);
    start("inner filter 0, outer level's 1", 0, 1, 1), frame(ex, 1, b_raise);
    start("filter 2 (above 1)", 2, 1, 1), frame(ex, 0, b_raise);
    start("filter -1", -1, 1, 1), frame(ex, 0, b_raise);
    start("filter -5 (below -1)", -5, 1, 1), frame(ex, 0, b_raise);
    start("filter -1, noncontinuable", -1, 1, 1), frame(ex, 0, b_raise_nc);
    start("filter -1, the frame's EBP field 100h higher", -1, 1, 1), g_moved = 0x100, frame(ex, 0, b_raise);
    start("a fault, the filter moves EIP on", -2, 1, 1), frame(ex, 0, b_null);
    start("two finally blocks inside", 1, 1, 1), frame(fin, 2, b_raise);
    start("a finally block outside", 1, 1, 1), frame(outfin, 1, b_raise);
    start("two frames, the inner one passes it on", 0, 1, 1), two(ex, 0, mix, 2, b_raise);
    start("two frames, the inner one at level -1", 1, 1, 1), two(ex, 0, mix, -1, b_raise);
    start("a filter faults", 1, 1, 1), two(ex, 0, ffault, 0, b_raise);
    start("a finally block faults", 1, 1, 1), two(ex, 0, nfault, 1, b_raise);
    start("a handler raises", 1, 1, 1), two(ex, 0, again, 0, b_raise);
    start("_local_unwind2", 1, 1, 1), frame(mix, 2, b_local);
    start("longjmp", 1, 1, 1), frame(mix, 0, b_jump);
    start("longjmp, the frame's EBP field 100h higher", 1, 1, 1), g_moved = 0x100, frame(mix, 0, b_jump);
    start("_global_unwind2", 1, 1, 1), two(ex, 0, mix, 2, b_global);
    rec.ExceptionCode = 0xE0000003;
    rec.ExceptionFlags = 0;
    start("called itself: filters 0", 0, 0, 0), frame(ex, 1, b_direct);
    start("called itself: level -1", 0, 0, 0), frame(ex, -1, b_direct);
    start("called itself: filter -1", -1, 0, 0), frame(ex, 0, b_direct);
    rec.ExceptionFlags = 2;
    start("called itself: unwinding", 0, 0, 0), frame(mix, 2, b_direct);
    start("called itself: unwinding, the frame's EBP field 100h higher", 0, 0, 0), g_moved = 0x100, frame(mix, 2, b_direct);
    rec.ExceptionFlags = 4;
    start("called itself: exit unwind", 0, 0, 0), frame(mix, 2, b_direct);
}

/* ------------------------------------------------------------------ */
/* The variables. */
static int bad(void *p) { return IsBadReadPtr(p, 4); }
static void ints(const char *when) {
    static const char *const n[] = {"__argc", "__mb_cur_max", "_basemajor", "_baseminor", "_baseversion", "_commode", "_cpumode",
        "_daylight", "_fileinfo", "_fmode", "_osmajor", "_osminor", "_osmode", "_osver", "_osversion", "_sys_nerr", "_timezone",
        "_winmajor", "_winminor", "_winver"};
    HMODULE m = GetModuleHandleA("MSVCRT.DLL");
    char b[40];
    int i;
    DWORD *p;
    say(" %s\r\n", when);
    for (i = 0; i < 20; i++) {
        lstrcatA(lstrcpyA(b, n[i]), "_dll");
        p = in(crt, b);
        say("  %s ", b);
        if (!p) put("missing");
        else if (bad(p)) put("bad");
        else say("%lX", *p);
        p = m ? in(m, n[i]) : 0;
        if (p && !bad(p)) say(", MSVCRT's %s %lX", n[i], *p);
        put("\r\n");
    }
}
static void strings(void) {
    static const char *const s[] = {"_acmdln_dll", "_pgmptr_dll"};
    DWORD *p;
    char ***v;
    int i, n;
    for (i = 0; i < 2; i++) {
        p = in(crt, s[i]);
        if (!p) say("  %s missing\r\n", s[i]);
        else if (bad(p) || !*p) say("  %s %s\r\n", s[i], bad(p) ? "bad" : "NULL");
        else say("  %s \"%s\"\r\n", s[i], *(char **)p);
    }
    for (i = 0; i < 2; i++) {
        v = in(crt, i ? "_environ_dll" : "__argv_dll");
        say("  %s ", i ? "_environ_dll" : "__argv_dll");
        if (!v || bad(v) || !*v) {
            put(!v ? "missing\r\n" : bad(v) ? "bad\r\n" : "NULL\r\n");
            continue;
        }
        for (n = 0; (*v)[n]; n++);
        say("%d entries\r\n", n);
    }
    p = in(crt, "_aexit_rtn_dll");
    say("  _aexit_rtn_dll %s\r\n", !p ? "missing" : bad(p) ? "bad" : *p == (DWORD)in(crt, "_exit") ? "is _exit" : *p == (DWORD)in(crt, "exit") ? "is exit" : !*p ? "NULL" : "another");
    for (i = 0; i < 2; i++) {
        WORD **c = in(crt, i ? "_pwctype_dll" : "_pctype_dll");
        say("  %s ", i ? "_pwctype_dll" : "_pctype_dll");
        if (!c || bad(c) || bad(*c)) put("missing or bad\r\n");
        else say("['A'] %X ['a'] %X ['0'] %X [' '] %X [9] %X ['f'] %X ['g'] %X\r\n", (*c)['A'], (*c)['a'], (*c)['0'], (*c)[' '], (*c)[9], (*c)['f'], (*c)['g']);
    }
    p = in(crt, "_HUGE_dll");
    if (!p) put("  _HUGE_dll missing\r\n");
    else say("  _HUGE_dll %08lX %08lX\r\n", p[1], p[0]);
}
static void fmode(void) {
    int *p = in(crt, "_fmode_dll");
    void *(*open)(const char *, const char *) = in(crt, "fopen");
    int (*puts_)(const char *, void *) = in(crt, "fputs"), (*close)(void *) = in(crt, "fclose");
    int i;
    for (i = 0; p && i < 2; i++) {
        void *s;
        HANDLE h;
        *p = i ? 0x8000 : 0x4000;
        s = open("C:\\PRB\\FMODE.TMP", "w");
        puts_("a\n", s), close(s);
        h = CreateFileA("C:\\PRB\\FMODE.TMP", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
        say(" _fmode_dll %X: a line of 2 is %ld bytes\r\n", *p, GetFileSize(h, 0));
        CloseHandle(h);
    }
}
static void child(int wild) {
    int (*get)(int *, char ***, char ***, int) = in(crt, "__GetMainArgs");
    int argc = -9, i, r;
    char **argv = (void *)-9, **env = (void *)-9;
    say("startup, wildcards %d\r\n", wild);
    if (!wild) ints("before __GetMainArgs"), strings();
    if (!get) {
        put(" __GetMainArgs missing\r\n");
        return;
    }
    SetLastError(77);
    r = get(&argc, &argv, &env, wild);
    say(" the result is %s\r\n", r == (int)&argc ? "&argc" : r == (int)&argv ? "&argv" : r == (int)&env ? "&env" : r == (int)env ? "env" : r == (int)argv ? "argv" : r == argc ? "argc" : "another");
    say(" __GetMainArgs gives %X, last error %ld, argc %d\r\n", r, GetLastError(), argc);
    for (i = 0; i < argc; i++) say("  argv %d \"%s\"\r\n", i, argv[i]);
    say("  argv[argc] %s\r\n", argv[argc] ? "set" : "NULL");
    for (i = 0; env != (void *)-9 && env && env[i]; i++);
    say("  env %d entries, %s _environ_dll's\r\n", i, in(crt, "_environ_dll") && env == *(char ***)in(crt, "_environ_dll") ? "is" : "isn't");
    if (!wild) ints("after"), strings(), fmode();
}

/* MSVCRT.DLL's __getmainargs with the wildcards on, for comparison. */
static void newer(void) {
    int (*get)(int *, char ***, char ***, int, int *) = in(GetModuleHandleA("MSVCRT.DLL"), "__getmainargs");
    int argc = -9, mode = 0, i;
    char **argv, **env;
    get(&argc, &argv, &env, 1, &mode);
    say("MSVCRT's __getmainargs, wildcards 1: argc %d\r\n", argc);
    for (i = 0; i < argc; i++) say("  argv %d \"%s\"\r\n", i, argv[i]);
}

/* The same with its wide twin. */
static void wide(void) {
    int (*get)(int *, WCHAR ***, WCHAR ***, int, int *) = in(GetModuleHandleA("MSVCRT.DLL"), "__wgetmainargs");
    int argc = -9, mode = 0, i, r;
    WCHAR **argv = 0, **env = 0;
    char b[200];
    r = get(&argc, &argv, &env, 1, &mode);
    say("MSVCRT's __wgetmainargs, wildcards 1: gives %d, argc %d\r\n", r, argc);
    for (i = 0; argv && i < argc; i++) {
        WideCharToMultiByte(CP_ACP, 0, argv[i], -1, b, sizeof b, 0, 0);
        say("  argv %d \"%s\"\r\n", i, b);
    }
}

/* ------------------------------------------------------------------ */
static void dump(const char *what, int r, BYTE *b) {
    int *(*err)(void) = in(crt, "_errno");
    int i;
    say(" %s gives %d, errno %d:", what, r, r ? *err() : 0);
    for (i = 0; i < 40; i++) say("%s%02X", i % 4 ? "" : " ", b[i]);
    put("\r\n");
}
static void stats(void) {
    int (*st)(const char *, void *) = in(crt, "_stat"), (*fst)(int, void *) = in(crt, "_fstat");
    int (*op)(const char *, int, ...) = in(crt, "_open");
    BYTE b[40];
    SYSTEMTIME t = {1996, 3, 0, 12, 10, 20, 30, 0};
    FILETIME l, u;
    HANDLE h = CreateFileA("C:\\PRB\\STAT.EXE", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    DWORD n;
    static const char *const f[] = {"C:\\PRB\\STAT.EXE", "C:\\PRB", "C:\\", "C:\\PRB\\NONE.X"};
    int i;
    WriteFile(h, "12345", 5, &n, 0);
    SystemTimeToFileTime(&t, &l), LocalFileTimeToFileTime(&l, &u);
    SetFileTime(h, &u, &u, &u);
    CloseHandle(h);
    if (!st || !fst) {
        say("_stat %s, _fstat %s\r\n", st ? "yes" : "missing", fst ? "yes" : "missing");
        return;
    }
    put("_stat\r\n");
    for (i = 0; i < 5; i++) {
        if (i == 1) SetFileAttributesA(f[0], FILE_ATTRIBUTE_READONLY);
        FillMemory(b, 40, 0xCC);
        dump(i < 2 ? (i ? "the file, read-only" : "a file") : f[i - 1], st(f[i ? i - 1 : 0], b), b);
    }
    SetFileAttributesA(f[0], FILE_ATTRIBUTE_NORMAL);
    FillMemory(b, 40, 0xCC);
    dump("_fstat of the file", fst(op(f[0], 0), b), b);
    FillMemory(b, 40, 0xCC);
    dump("_fstat of 99", fst(99, b), b);
}

int start_(void) {
    const char *line = GetCommandLineA();
    int i;
    out = CreateFileA("C:\\PRB\\CRTOLD.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(out, 0, 0, FILE_END);
    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    for (i = 0; line[i] && line[i] != '~'; i++);
    crt = LoadLibraryA("CRTDLL.DLL");
    if (line[i]) {
        LoadLibraryA("MSVCRT.DLL");
        if (line[i + 1] == 's') stats();
        else if (line[i + 1] == 'w') newer();
        else if (line[i + 1] == 'u') wide();
        else if (line[i + 1] == 'h') handlers(&line[i + 2]);
        else child(line[i + 1] - '0');
        ExitProcess(0);
    }
    /* Not in the order of their names, with a directory, a hidden file and
       a long name in small letters among them. */
    CloseHandle(CreateFileA("C:\\PRB\\QA2.QQX", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0));
    CreateDirectoryA("C:\\PRB\\QA3.QQX", 0);
    CloseHandle(CreateFileA("C:\\PRB\\qa long name.qqx", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0));
    CloseHandle(CreateFileA("C:\\PRB\\QA4.QQX", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_HIDDEN, 0));
    CloseHandle(CreateFileA("C:\\PRB\\QA1.QQX", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0));
    for (i = 0; i < 11; i++) {
        static char *const a[] = {"C:\\PRB\\CRTOLD.EXE \"a b\" C:\\PRB\\Q*.QQX no*match \"C:\\PRB\\Q*.QQX\" x\\\\\"y ~0", "C:\\PRB\\CRTOLD.EXE \"a b\" C:\\PRB\\Q*.QQX no*match \"C:\\PRB\\Q*.QQX\" c:\\prb\\qa?.q* C:\\PRB\\\"Q\"*.QQX *4.QQX x\\\\\"y ~1",
            "C:\\PRB\\CRTOLD.EXE ~s", "C:\\PRB\\CRTOLD.EXE ~hCRTDLL.DLL", "C:\\PRB\\CRTOLD.EXE ~hMSVCRT20.DLL", "C:\\PRB\\CRTOLD.EXE ~hMSVCRT40.DLL", "C:\\PRB\\CRTOLD.EXE ~hMSVCRT.DLL", "C:\\PRB\\CRTOLD.EXE C:\\PRB\\Q*.QQX no*match \"C:\\PRB\\Q*.QQX\" ~w",
            /* A part in quotes, and paths of other forms. */
            "C:\\PRB\\CRTOLD.EXE \"C:\\PRB\"\\QA?.QQX C:\\PRB\\\"\"QA?.QQX \"QA\"?.QQX QA?.\"QQX\" QA\"?\".QQX QA?.QQX C:QA?.QQX C:/PRB/QA?.QQX .\\QA?.QQX ..\\PRB\\QA?.QQX C:\\P*\\QA1.QQX ~1",
            "C:\\PRB\\CRTOLD.EXE \"C:\\PRB\"\\QA?.QQX \"QA\"?.QQX QA?.QQX C:QA?.QQX C:/PRB/QA?.QQX ~w",
            "C:\\PRB\\CRTOLD.EXE QA?.QQX \"QA?.QQX\" no*match ~u"};
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char b[260];
        DWORD c;
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        lstrcpyA(b, a[i]);
        CreateProcessA(0, b, 0, 0, 0, 0, 0, "C:\\PRB", &si, &pi);
        if (WaitForSingleObject(pi.hProcess, 60000)) TerminateProcess(pi.hProcess, 0xBAD);
        GetExitCodeProcess(pi.hProcess, &c);
        SetFilePointer(out, 0, 0, FILE_END);
        say("exit code %lX\r\n", c);
    }
    put("done\r\n");
    ExitProcess(0);
}
