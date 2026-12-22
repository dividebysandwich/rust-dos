/* EM16.EXE: what WIN87EM's __fpMath does for a Win16 program on a
   machine with a coprocessor: the registers, the carry flag and the
   coprocessor's state after functions 0, 1, 3, 4, 5, 10 and 11 in a
   program's order, and after 6 (round) and 7 (to a long) for each
   value, rounding control and control word. Logs C:\EM.LOG. */
#include <windows.h>
#include <string.h>

struct regs {
    WORD ax, bx, cx, dx, si, di, flags, count;
    BYTE value[2][10];
    BYTE state[94];
};
extern void __far __cdecl call_fp(FARPROC f, struct regs __far *r);
extern void __far __cdecl set_cw(unsigned cw);
extern void __far __cdecl on_error(void);

static FARPROC fpmath;
static struct regs r;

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

/* The registers, and the state: control, status and tag word, and the
   top of the stack if it holds a value. */
static void report(const char *what)
{
    static char line[512];
    int n, i;
    unsigned top = (*(WORD *)(r.state + 2) >> 11) & 7;
    unsigned tag = (*(WORD *)(r.state + 4) >> (2 * top)) & 3;
    n = wsprintf(line, "%s: ax=%04X bx=%04X cx=%04X dx=%04X si=%04X di=%04X cf=%d cw=%04X sw=%04X tw=%04X",
                 (LPSTR)what, r.ax, r.bx, r.cx, r.dx, r.si, r.di, r.flags & 1, *(WORD *)r.state,
                 *(WORD *)(r.state + 2), *(WORD *)(r.state + 4));
    if (tag != 3) {
        n += wsprintf(line + n, " st=");
        for (i = 9; i >= 0; --i)
            n += wsprintf(line + n, "%02X", r.state[14 + i]);
    }
    lstrcpy(line + n, "\r\n");
    say(line);
}

static void call(const char *what, WORD fn, WORD ax, WORD dx, const struct value *v)
{
    r.ax = ax;
    r.bx = fn;
    r.cx = 0xCCCC;
    r.dx = dx;
    r.si = 0x5555;
    r.di = 0xD1D1;
    r.count = v != 0;
    if (v)
        _fmemcpy(r.value[0], v->b, 10);
    call_fp(fpmath, &r);
    report(what);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    static const WORD controls[] = {0x0000, 0x0400, 0x0800, 0x0C00, 0x1332, 0xFFFF};
    HINSTANCE lib;
    char line[80];
    unsigned i, k;

    lib = LoadLibrary("WIN87EM.DLL");
    fpmath = GetProcAddress(lib, "__FPMATH");
    wsprintf(line, "winver=%08lX winflags=%08lX lib=%d found=%d\r\n", GetVersion(), GetWinFlags(),
             lib > HINSTANCE_ERROR, fpmath != 0);
    say(line);
    if (!fpmath)
        return 1;
    /* The states each function leaves, in a program's order. */
    call("11 before init", 11, 0x1111, 0x2222, 0);
    call("0 init", 0, 0, 0, 0);
    call("11", 11, 0x1111, 0x2222, 0);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("10 status", 10, 0x1111, 0x2222, 0);
    call("3 handler", 3, LOWORD((DWORD)on_error), HIWORD((DWORD)on_error), 0);
    call("4 control 1332", 4, 0x1332, 0x2222, 0);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("1 reset, a value on the stack", 1, 0x1111, 0x2222, &values[9]);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("4 control 037F", 4, 0x037F, 0x2222, 0);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("4 control 0C00", 4, 0x0C00, 0x2222, 0);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("4 control FFFF", 4, 0xFFFF, 0x2222, 0);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("6 round 2.5", 6, 0x0400, 0x2222, &values[5]);
    call("5 control", 5, 0x1111, 0x2222, 0);
    call("1 reset", 1, 0x1111, 0x2222, 0);

    for (k = 0; k < 2; ++k) {
        wsprintf(line, "control word %04X\r\n", k ? 0x1F3F : 0x1332);
        say(line);
        for (i = 0; i < VALUES; ++i) {
            unsigned c;
            for (c = 0; c < sizeof(controls) / sizeof(controls[0]); ++c) {
                if (k && c > 1)
                    break;
                set_cw(k ? 0x1F3F : 0x1332);
                wsprintf(line, "6 round %s by %04X", (LPSTR)values[i].name, controls[c]);
                call(line, 6, controls[c], 0x2222, &values[i]);
            }
        }
        for (i = 0; i < VALUES; ++i) {
            set_cw(k ? 0x1F3F : 0x1332);
            wsprintf(line, "7 long %s", (LPSTR)values[i].name);
            call(line, 7, 0x1111, 0x2222, &values[i]);
        }
        set_cw(k ? 0x1F3F : 0x1332);
        call("6 round, empty stack", 6, 0x0400, 0x2222, 0);
        set_cw(k ? 0x1F3F : 0x1332);
        call("7 long, empty stack", 7, 0x1111, 0x2222, 0);
    }

    say("done\r\n");
    return 0;
}
