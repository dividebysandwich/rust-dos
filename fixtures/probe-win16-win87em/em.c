/* EM16.EXE: what WIN87EM's __fpMath does for a Win16 program on a
   machine with a coprocessor. Each `call` line has the function, the
   registers and the coprocessor's state (control, status and tag word,
   and the values on its stack) before the call, and the registers, the
   carry flag and the state after it. With `t` on the command line it is
   the second task, which the first one starts. Logs C:\EM.LOG. */
#include <windows.h>
#include <string.h>

struct regs {
    WORD ax, bx, cx, dx, si, di, flags, count, raise;
    BYTE value[8][10];
    BYTE before[94], after[94];
};
extern void __far __cdecl call_fp(FARPROC f, struct regs __far *r);
extern void __far __cdecl set_cw(unsigned cw);
extern unsigned __far __cdecl get_cw(void);
extern unsigned __far __cdecl plain(int op, const void __far *value);
extern void __far __cdecl on_error(void);
extern void __far __cdecl on_error2(void);
extern WORD __cdecl handled[2];

static FARPROC fpmath;
static struct regs r;
static char line[1024];

static void say(const char __far *text)
{
    HFILE f = _lopen("C:\\EM.LOG", OF_WRITE);
    if (f == HFILE_ERROR)
        f = _lcreat("C:\\EM.LOG", 0);
    _llseek(f, 0, 2);
    _lwrite(f, text, lstrlen(text));
    _lclose(f);
}

struct value {
    const char *name;
    BYTE b[10];
};
#define V(n, s, m3, m2, m1, m0) \
    {n, {(BYTE)(m0), (BYTE)((m0) >> 8), (BYTE)(m1), (BYTE)((m1) >> 8), (BYTE)(m2), \
         (BYTE)((m2) >> 8), (BYTE)(m3), (BYTE)((m3) >> 8), (BYTE)(s), (BYTE)((s) >> 8)}}
static const struct value values[] = {
    V("0", 0x0000u, 0, 0, 0, 0),
    V("-0", 0x8000u, 0, 0, 0, 0),
    V("0.5", 0x3FFEu, 0x8000u, 0, 0, 0),
    V("-0.5", 0xBFFEu, 0x8000u, 0, 0, 0),
    V("1.5", 0x3FFFu, 0xC000u, 0, 0, 0),
    V("2.5", 0x4000u, 0xA000u, 0, 0, 0),
    V("-2.5", 0xC000u, 0xA000u, 0, 0, 0),
    V("15.75", 0x4002u, 0xFC00u, 0, 0, 0),
    V("-15.75", 0xC002u, 0xFC00u, 0, 0, 0),
    V("7", 0x4001u, 0xE000u, 0, 0, 0),
    V("32768", 0x400Eu, 0x8000u, 0, 0, 0),
    V("2147483647", 0x401Du, 0xFFFFu, 0xFFFEu, 0, 0),
    V("2147483647.5", 0x401Du, 0xFFFFu, 0xFFFFu, 0, 0),
    V("-2147483648", 0xC01Eu, 0x8000u, 0, 0, 0),
    V("-2147483649", 0xC01Eu, 0x8000u, 0x0001u, 0, 0),
    V("2^70", 0x4045u, 0x8000u, 0, 0, 0),
    V("tiny", 0x0001u, 0x8000u, 0, 0, 0),
    V("inf", 0x7FFFu, 0x8000u, 0, 0, 0),
    V("nan", 0x7FFFu, 0xC000u, 0, 0, 0),
    V("-inf", 0xFFFFu, 0x8000u, 0, 0, 0),
    V("huge", 0x7FFEu, 0xFFFFu, 0xFFFFu, 0xFFFFu, 0xFFFFu),
    V("32767.5", 0x400Du, 0xFFFFu, 0, 0, 0),
    V("1073741824", 0x401Du, 0x8000u, 0, 0, 0),
    V("2147483584", 0x401Du, 0xFFFFu, 0xFF80u, 0, 0),
    V("2147483646", 0x401Du, 0xFFFFu, 0xFFFCu, 0, 0),
    V("-2147483647", 0xC01Du, 0xFFFFu, 0xFFFEu, 0, 0),
};
#define VALUES (sizeof(values) / sizeof(values[0]))
enum { V0, M0, V05, M05, V15, V25, M25, V1575, M1575, V7, V32768, VMAXL, VMAXL5, VMINL, VUNDER, V270,
       TINY, INF, NAN_, MINF, HUGE_ };

static int state(char *at, const BYTE *s)
{
    WORD sw = *(const WORD *)(s + 2), tw = *(const WORD *)(s + 4);
    int n = wsprintf(at, " cw=%04X sw=%04X tw=%04X st=", *(const WORD *)s, sw, tw), i, k;
    for (i = 0; i < 8; ++i)
        if (((tw >> (2 * (((sw >> 11) + i) & 7))) & 3) != 3) {
            if (at[n - 1] != '=')
                at[n++] = ',';
            for (k = 9; k >= 0; --k)
                n += wsprintf(at + n, "%02X", s[14 + 10 * i + k]);
        } else if (i < 7 && at[n - 1] != '=')
            n += wsprintf(at + n, ",-");
    return n;
}

/* Call function `fn` with the values set in r. */
static void call(WORD fn, WORD ax, WORD dx)
{
    int n;
    r.ax = ax;
    r.bx = fn;
    r.cx = 0xCCCC;
    r.dx = dx;
    r.si = 0x5555;
    r.di = 0xD1D1;
    call_fp(fpmath, &r);
    n = wsprintf(line, "call %u ax=%04X dx=%04X", fn, ax, dx);
    n += state(line + n, r.before);
    n += wsprintf(line + n, " -> ax=%04X bx=%04X cx=%04X dx=%04X si=%04X di=%04X cf=%d", r.ax, r.bx,
                  r.cx, r.dx, r.si, r.di, r.flags & 1);
    n += state(line + n, r.after);
    if (handled[0])
        n += wsprintf(line + n, " handler=%u ax=%04X", handled[0], handled[1]);
    handled[0] = 0;
    lstrcpy(line + n, "\r\n");
    say(line);
    r.count = 0;
    r.raise = 0;
}

static void load(int v)
{
    _fmemcpy(r.value[r.count++], values[v].b, 10);
}

/* Function `fn` with one value on the stack, from FNINIT and `cw`. */
static void one(WORD fn, WORD ax, int v, unsigned cw)
{
    set_cw(cw);
    load(v);
    call(fn, ax, 0x2222);
}

/* Whether a store of the value as a long (or a qword) is invalid. */
static int invalid(int v, int fn)
{
    return v >= V270 && v <= HUGE_ && v != TINY || fn == 7 && v > VMAXL && v <= VUNDER;
}

static void functions(void)
{
    static const WORD roundings[] = {0x0000, 0x0400, 0x0800, 0x0C00};
    int i, k;

    say("a program's order\r\n");
    call(11, 0x1111, 0x2222);
    call(5, 0x1111, 0x2222);
    call(0, 0x1111, 0x2222);
    call(11, 0x1111, 0x2222);
    call(5, 0x1111, 0x2222);
    call(10, 0x1111, 0x2222);
    call(3, LOWORD((DWORD)on_error2), HIWORD((DWORD)on_error2));
    call(3, LOWORD((DWORD)on_error), HIWORD((DWORD)on_error));
    say("control words\r\n");
    call(4, 0x1332, 0x2222);
    call(5, 0x1111, 0x2222);
    call(4, 0x037F, 0x2222);
    call(5, 0x1111, 0x2222);
    call(4, 0x0C00, 0x2222);
    call(5, 0x1111, 0x2222);
    call(4, 0xFFFF, 0x2222);
    call(5, 0x1111, 0x2222);
    say("start and reset, with values on the stack\r\n");
    for (i = 0; i < 2; ++i) {
        call(4, 0x037F, 0x2222);
        load(V7);
        load(V25);
        call(i, 0x1111, 0x2222);
        call(5, 0x1111, 0x2222);
    }

    say("one value\r\n");
    for (k = 0; k < 2; ++k)
        for (i = 0; i < VALUES; ++i) {
            unsigned c, cw = k ? 0x1F3F : 0x1332;
            if (!k && invalid(i, 6))
                continue;
            for (c = 0; c < 4; ++c)
                one(6, roundings[c], i, cw);
            if (k || !invalid(i, 7))
                one(7, 0, i, cw);
        }
    say("other bits of AX\r\n");
    one(6, 0xF3FF, V25, 0x133F);
    one(6, 0xFFFF, V15, 0x133F);
    for (i = V15; i <= M1575; ++i)
        for (k = 1; k < 4; ++k)
            one(7, roundings[k], i, 0x133F);

    say("no value, two and eight\r\n");
    for (k = 0; k < 3; ++k)
        for (i = 6; i < 12; ++i) {
            int v;
            if (i == 8 || i == 9)
                continue;
            set_cw(0x133F);
            for (v = 0; v < (k == 2 ? 8 : 2 * k); ++v)
                load(V05 + v);
            call(i, 0x0400, 0x2222);
        }

    say("exception flags set before\r\n");
    for (i = 0; i < 12; ++i) {
        if (i == 2 || i == 3 || i == 8 || i == 9)
            continue;
        set_cw(0x133F);
        load(V25);
        r.raise = 0x0024;
        call(i, i == 4 ? 0x133F : 0x0400, 0x2222);
    }
    one(10, 0x1111, V25, 0x133F);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    HINSTANCE lib;
    unsigned cw = get_cw();
    int mode = args[0] == ' ' ? args[1] : args[0], i;
    static const int stored[] = {V15, V7, INF, V270};

    lib = LoadLibrary("WIN87EM.DLL");
    fpmath = GetProcAddress(lib, "__FPMATH");
    wsprintf(line, "winver=%08lX winflags=%08lX control word at the start %04X, with the DLL %04X\r\n",
             GetVersion(), GetWinFlags(), cw, get_cw());
    say(line);
    if (!fpmath)
        return 1;
    if (mode == 't') {
        call(5, 0x1111, 0x2222);
        call(4, 0x0C00, 0x2222);
        call(5, 0x1111, 0x2222);
        say("the second task ends\r\n");
        return 0;
    }
    for (i = 0; i < 4; ++i) {
        wsprintf(line, "plain store of %s: sw=%04X\r\n", (LPSTR)values[stored[i]].name,
                 plain(0, values[stored[i]].b));
        say(line);
    }
    wsprintf(line, "plain 1/3: sw=%04X, 1/0: sw=%04X\r\n", plain(1, values[0].b), plain(2, values[0].b));
    say(line);
    functions();
    say("a second task\r\n");
    call(4, 0x037F, 0x2222);
    WinExec("C:\\EM16.EXE t", SW_SHOW);
    for (i = 0; i < 200; ++i)
        Yield();
    say("the first task\r\n");
    call(5, 0x1111, 0x2222);
    call(2, 0x1111, 0x2222);
    say("done\r\n");
    return 0;
}
