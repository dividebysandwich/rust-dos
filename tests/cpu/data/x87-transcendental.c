/* What a real CPU's F2XM1, FYL2X and FYL2XP1 give: the register's 80 bits
   and the status word's exception flags, SF and C1. Also the
   other instructions that round a result of many bits, at 64 bits of
   precision. x87-transcendental.md says how the results beside it were
   made. */
#include <stdio.h>
#include <string.h>

typedef unsigned long long u64;
typedef unsigned short u16;
typedef struct {
    u64 mant;
    u16 top;
} __attribute__((packed)) Reg;

static Reg reg(int neg, int exp, u64 mant) {
    Reg r = {mant, (u16)(neg << 15 | exp)};
    return r;
}

static void show(const char *op, u16 cw, Reg x, Reg y, int two) {
    u16 sw, old;
    Reg r;
    __asm__ volatile("fnstcw %0\n fninit\n fldcw %1" : "=m"(old) : "m"(cw));
    if (two) __asm__ volatile("fldt %0" : : "m"(y));
    __asm__ volatile("fldt %0\n fnclex" : : "m"(x));
    if (!strcmp(op, "F2XM1")) __asm__ volatile("f2xm1");
    else if (!strcmp(op, "FYL2X")) __asm__ volatile("fyl2x");
    else if (!strcmp(op, "FYL2XP1")) __asm__ volatile("fyl2xp1");
    else if (!strcmp(op, "FSQRT")) __asm__ volatile("fsqrt");
    else if (!strcmp(op, "FSIN")) __asm__ volatile("fsin");
    else if (!strcmp(op, "FCOS")) __asm__ volatile("fcos");
    else if (!strcmp(op, "FPTAN")) __asm__ volatile("fptan\n fstp %st(0)");
    else if (!strcmp(op, "FPATAN")) __asm__ volatile("fpatan");
    __asm__ volatile("fnstsw %0\n fstpt %1\n fninit\n fldcw %2" : "=m"(sw), "=m"(r) : "m"(old));
    printf("%s %03X %04X.%016llX ", op, cw, x.top, x.mant);
    if (two) printf("%04X.%016llX ", y.top, y.mant);
    printf("= %04X.%016llX %04X\n", r.top, r.mant, sw & 0x027F);
}

/* The same with ST(0) (1), ST(1) (2) or both (3) empty, shown as -. */
static void empty(const char *op, int which, Reg x, Reg y) {
    u16 sw, old, cw = 0x37F;
    Reg r;
    __asm__ volatile("fnstcw %0\n fninit\n fldcw %1" : "=m"(old) : "m"(cw));
    __asm__ volatile("fldt %0\n fldt %1" : : "m"(y), "m"(x));
    if (which & 1) __asm__ volatile("ffree %st(0)");
    if (which & 2) __asm__ volatile("ffree %st(1)");
    __asm__ volatile("fnclex");
    if (!strcmp(op, "F2XM1")) __asm__ volatile("f2xm1");
    else if (!strcmp(op, "FYL2X")) __asm__ volatile("fyl2x");
    else __asm__ volatile("fyl2xp1");
    __asm__ volatile("fnstsw %0\n fstpt %1\n fninit\n fldcw %2" : "=m"(sw), "=m"(r) : "m"(old));
    printf("%s %03X ", op, cw);
    if (which & 1) printf("- ");
    else printf("%04X.%016llX ", x.top, x.mant);
    if (!strcmp(op, "F2XM1")) ;
    else if (which & 2) printf("- ");
    else printf("%04X.%016llX ", y.top, y.mant);
    printf("= %04X.%016llX %04X\n", r.top, r.mant, sw & 0x027F);
}

/* One with C1 set before it. ST(0) (1), ST(1) (2) or both (3) can be
   empty. The status word has TOP too, and the tag word follows it. */
static void state(const char *op, int which, Reg x, Reg y) {
    struct {
        unsigned int cw, sw, tags, rest[4];
    } before, after;
    u16 old, cw = 0x37F;
    Reg r;
    __asm__ volatile("fnstcw %0\n fninit\n fldcw %1" : "=m"(old) : "m"(cw));
    __asm__ volatile("fldt %0\n fldt %1" : : "m"(y), "m"(x));
    if (which & 1) __asm__ volatile("ffree %st(0)");
    if (which & 2) __asm__ volatile("ffree %st(1)");
    __asm__ volatile("fnclex\n fnstenv %0" : "=m"(before));
    before.sw |= 0x200;
    __asm__ volatile("fldenv %0" : : "m"(before));
    if (!strcmp(op, "F2XM1")) __asm__ volatile("f2xm1");
    else if (!strcmp(op, "FYL2X")) __asm__ volatile("fyl2x");
    else __asm__ volatile("fyl2xp1");
    __asm__ volatile("fnstenv %0\n fstpt %1\n fninit\n fldcw %2" : "=m"(after), "=m"(r) : "m"(old));
    printf("STATE %s ", op);
    if (which & 1) printf("- ");
    else printf("%04X.%016llX ", x.top, x.mant);
    if (which & 2) printf("- ");
    else printf("%04X.%016llX ", y.top, y.mant);
    printf("= %04X.%016llX %04X %04X\n", r.top, r.mant, after.sw & 0x3A7F, after.tags & 0xFFFF);
}

/* x^y as pow_of_whole_numbers_is_exact works it out. */
static void power(double dx, double dy) {
    u16 sw, old, cw = 0x27F;
    long double lx = dx, ly = dy;
    Reg r, x = {0}, y = {0};
    memcpy(&x, &lx, 10);
    memcpy(&y, &ly, 10);
    __asm__ volatile("fnstcw %0\n fninit\n fldcw %1" : "=m"(old) : "m"(cw));
    __asm__ volatile("fldt %0\n fldt %1" : : "m"(y), "m"(x));
    __asm__ volatile("fyl2x\n fld %st(0)\n frndint\n .byte 0xDC, 0xE1\n fxch\n fchs\n"
                     "f2xm1\n fld1\n faddp\n fscale\n fstp %st(1)");
    __asm__ volatile("fnstsw %0\n fstpt %1\n fninit\n fldcw %2" : "=m"(sw), "=m"(r) : "m"(old));
    printf("POW %03X %04X.%016llX %04X.%016llX = %04X.%016llX %04X\n", cw, x.top, x.mant, y.top,
           y.mant, r.top, r.mant, sw & 0x027F);
}

static u64 seed = 0x9E3779B97F4A7C15ull;
static u64 next(void) {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return seed;
}

#define TOP 0x8000000000000000ull

int main(void) {
    static const u16 words[] = {0x37F, 0x27F, 0x07F, 0x77F, 0xB7F, 0xF7F};
    /* Whole numbers, and their powers as a C runtime's pow makes them. */
    static const int whole[] = {3, 5, 6, 7, 9, 10, 12, 17, 33, 100, 1000};
    /* Zeros, denormals, the least and greatest normal numbers, powers of
       two, numbers beside 1, infinities, NaNs and unsupported formats. */
    const Reg edge[] = {
        reg(0, 0, 0), reg(1, 0, 0), reg(0, 0, 1), reg(1, 0, 0x4000000000000000ull), reg(0, 1, TOP),
        reg(1, 1, TOP), reg(0, 0x7FFE, ~0ull), reg(0, 0x3FFF, TOP), reg(1, 0x3FFF, TOP),
        reg(0, 0x4000, TOP), reg(0, 0x4002, TOP), reg(0, 0x3FFE, TOP), reg(1, 0x3FFE, TOP),
        reg(0, 0x3FFF, TOP | 1), reg(0, 0x3FFE, ~0ull), reg(0, 0x3FBE, TOP), reg(1, 0x3FBE, TOP),
        reg(0, 0x3F00, 0xC000000000000000ull), reg(0, 0x7FFF, TOP), reg(1, 0x7FFF, TOP),
        reg(0, 0x7FFF, 0xC000000000001234ull), reg(1, 0x7FFF, 0xC000000000005678ull),
        reg(0, 0x7FFF, 0x8000000000000042ull), reg(0, 0x3FFF, 0x4000000000000000ull),
    };
    const int edges = sizeof edge / sizeof *edge;
    Reg one = reg(0, 0x3FFF, TOP), three = reg(0, 0x4000, 0xC000000000000000ull), none = one;
    int i, j, k;
    for (i = 0; i < 11; i++)
        for (j = 1; j < 6; j++) {
            long double n = whole[i], p = j;
            Reg x = {0}, y = {0};
            memcpy(&x, &n, 10);
            memcpy(&y, &p, 10);
            show("FYL2X", 0x27F, x, y, 1);
        }
    for (k = 0; k < 6; k++) {
        u16 cw = words[k];
        for (i = 0; i < 24; i++) {
            /* In each one's range: |x| < 1, any x, |x| < 1 - sqrt(2) / 2. */
            u64 r = next();
            int neg = r & 1, e = r >> 1 & 7;
            show("F2XM1", cw, reg(neg, 0x3FFE - e * e / 2, next() | TOP), none, 0);
            show("FYL2X", cw, reg(0, 0x3FFF + (int)(r >> 8 & 63) - 32, next() | TOP),
                 reg(r >> 20 & 1, 0x3FFF + (int)(r >> 24 & 15) - 8, next() | TOP), 1);
            show("FYL2X", cw, reg(0, 0x3FFE + (int)(r >> 30 & 1), (r >> 31 & 1 ? next() >> 12 | TOP : ~(next() >> 12))),
                 reg(0, 0x3FFF, next() | TOP), 1);
            show("FYL2XP1", cw, reg(neg, 0x3FFC - e * e, next() | TOP), reg(0, 0x3FFF, next() | TOP), 1);
        }
        for (i = 0; i < 4; i++) {
            show("F2XM1", cw, edge[15 + i % 2], none, 0);
            show("FYL2X", cw, edge[13 + i % 2], three, 1);
            /* Results that are denormal, too small and too large. */
            show("F2XM1", cw, reg(i & 1, 1, next() | TOP), none, 0);
            show("FYL2X", cw, reg(0, 0x3FFF, TOP | 3ull << 40), reg(i & 1, 10 + i * 8, next() | TOP), 1);
            show("FYL2X", cw, reg(0, 0x3FFF, TOP | 3), reg(i & 1, 1, next() | TOP), 1);
            show("FYL2X", cw, reg(0, 0x7000, next() | TOP), reg(i & 1, 0x7FFE, next() | TOP), 1);
            show("FYL2XP1", cw, reg(i & 1, 0x3F00, next() | TOP), reg(0, 0x0100, next() | TOP), 1);
        }
    }
    for (i = 0; i < edges; i++) {
        show("F2XM1", 0x37F, edge[i], none, 0);
        for (j = 0; j < edges; j++) {
            show("FYL2X", 0x37F, edge[i], edge[j], 1);
            show("FYL2XP1", 0x37F, edge[i], edge[j], 1);
        }
    }
    for (i = 0; i < 12; i++) {
        Reg x = reg(0, 0x3FFF + i - 6, next() | TOP), y = reg(0, 0x3FFF, next() | TOP);
        show("FSQRT", 0x37F, x, none, 0);
        show("FSIN", 0x37F, x, none, 0);
        show("FCOS", 0x37F, x, none, 0);
        show("FPTAN", 0x37F, x, none, 0);
        show("FPATAN", 0x37F, x, y, 1);
    }
    /* Outside the ranges of F2XM1 and FYL2XP1, on both sides. */
    for (i = 0; i < 2; i++) {
        const Reg out[] = {
            reg(i, 0x3FFF, TOP | 1), reg(i, 0x3FFF, 0xC000000000000000ull), reg(i, 0x4000, TOP),
            reg(i, 0x4002, 0xB800000000000001ull), reg(i, 0x4013, TOP), reg(i, 0x7FFE, ~0ull),
        };
        for (j = 0; j < 6; j++) {
            show("F2XM1", 0x37F, out[j], none, 0);
            show("F2XM1", 0xF7F, out[j], none, 0);
            show("FYL2XP1", 0x37F, out[j], three, 1);
            show("FYL2XP1", 0x37F, out[j], reg(1, 0x3FFE, TOP), 1);
        }
    }
    for (i = 0; i < 2; i++)
        for (j = 0; j < edges; j++)
            show("FYL2XP1", 0x37F, reg(1, 0x3FFF + i, i ? TOP : 0xC000000000000000ull), edge[j], 1);
    for (i = 0; i < 24; i++) {
        /* |x| from 1/4 to 1. */
        Reg x = reg(i & 1, 0x3FFD + (i >> 1 & 1), next() | TOP);
        show("FYL2XP1", words[i % 6], x, reg(0, 0x3FFF, next() | TOP), 1);
    }
    {
        /* Exact results, under each rounding. */
        const Reg half = reg(0, 0x3FFE, TOP), two = reg(0, 0x4000, TOP), eight = reg(0, 0x4002, TOP),
                  minus = reg(1, 0x3FFF, TOP), less = reg(1, 0x3FFE, TOP);
        /* Formats that no instruction makes now: pseudo-denormals,
           pseudo-infinities and pseudo-NaNs, and NaNs of one payload. */
        const Reg odd[] = {
            reg(0, 0, TOP), reg(1, 0, TOP | 5), reg(0, 0x7FFF, 0), reg(1, 0x7FFF, 0),
            reg(0, 0x7FFF, 0x4000000000000001ull), reg(1, 0x7FFF, 0xC000000000001234ull),
            reg(0, 0x7FFF, 0xC000000000001234ull), reg(0, 0x7FFF, 0x8000000000000001ull),
            reg(1, 0x7FFF, 0x8000000000000001ull), reg(1, 0x7FFF, 0x8000000000000777ull),
        };
        for (k = 0; k < 6; k++) {
            u16 cw = words[k];
            show("F2XM1", cw, one, none, 0);
            show("F2XM1", cw, minus, none, 0);
            show("FYL2X", cw, one, three, 1);
            show("FYL2X", cw, one, less, 1);
            show("FYL2X", cw, two, one, 1);
            show("FYL2X", cw, eight, three, 1);
            show("FYL2X", cw, half, one, 1);
            show("FYL2XP1", cw, one, one, 1);
            show("FYL2XP1", cw, one, less, 1);
            show("FYL2XP1", cw, less, three, 1);
            for (i = 0; i < 4; i++) {
                /* Denormal results and ones too large. */
                show("FYL2XP1", cw, reg(i & 1, 0x3F00, next() | TOP), reg(0, 0x00F0 - i * 8, next() | TOP), 1);
                show("F2XM1", cw, reg(i & 1, 0, next() >> (1 + i * 12)), none, 0);
                show("FYL2XP1", cw, reg(0, 0x4005, next() | TOP), reg(i & 1, 0x7FFE, next() | TOP), 1);
            }
        }
        for (i = 0; i < 10; i++) {
            show("F2XM1", 0x37F, odd[i], none, 0);
            for (j = 0; j < 10; j++) {
                show("FYL2X", 0x37F, odd[i], odd[j], 1);
                show("FYL2XP1", 0x37F, odd[i], odd[j], 1);
            }
            show("FYL2X", 0x37F, odd[i], three, 1);
            show("FYL2X", 0x37F, three, odd[i], 1);
            show("FYL2XP1", 0x37F, odd[i], three, 1);
            show("FYL2XP1", 0x37F, half, odd[i], 1);
        }
        for (i = 1; i < 4; i++) {
            empty("F2XM1", i, half, three);
            empty("FYL2X", i, three, three);
            empty("FYL2XP1", i, half, three);
        }
    }
    {
        static const double pairs[][2] = {
            {10, 2}, {10, 3}, {10, 15}, {33, 3}, {3, 5}, {7, 3}, {6, 4},
            {12, 5}, {100, 4}, {17, 6}, {3, 20}, {1.5, 7},
        };
        for (i = 0; i < 12; i++) power(pairs[i][0], pairs[i][1]);
    }
    {
        static const u16 others[] = {0x67F, 0xA7F, 0xE7F, 0x47F, 0x87F, 0xC7F};
        static const char *ops[] = {"F2XM1", "FYL2X", "FYL2XP1"};
        const Reg half = reg(0, 0x3FFE, TOP), least = reg(0, 0, 1), two = reg(0, 0x4000, TOP),
                  nan = reg(0, 0x7FFF, 0xC000000000001234ull), bad = reg(0, 0x3FFF, 0x4000000000000000ull);
        for (k = 0; k < 6; k++)
            for (i = 0; i < 8; i++) {
                u16 cw = others[k];
                show("F2XM1", cw, reg(i & 1, 0x3FFE - i, next() | TOP), none, 0);
                show("FYL2X", cw, reg(0, 0x3FF8 + 2 * i, next() | TOP), reg(i & 1, 0x3FFF, next() | TOP), 1);
                show("FYL2XP1", cw, reg(i & 1, 0x3FFD - i, next() | TOP), reg(0, 0x3FFF, next() | TOP), 1);
            }
        for (k = 0; k < 6; k++) {
            /* Too small for a denormal, in both signs, and FYL2XP1 of -1
               and less. */
            u16 cw = words[k];
            for (i = 0; i < 2; i++) {
                show("F2XM1", cw, reg(i, 0, 1), none, 0);
                show("FYL2X", cw, reg(0, 0x3FFF, TOP | 1), reg(i, 0, 0x1234), 1);
                show("FYL2X", cw, reg(0, 0x3FFF, TOP | 1), reg(i, 1, TOP), 1);
                show("FYL2XP1", cw, reg(i, 0x3F00, TOP | 5), reg(0, 0x0040, TOP), 1);
                show("FYL2XP1", cw, reg(i, 0, 1), least, 1);
                show("FYL2XP1", cw, reg(1, 0x3FFF + i, 0xC000000000000000ull), three, 1);
                show("FYL2XP1", cw, reg(1, 0x3FFF, TOP), reg(i, 0x3FFF, TOP), 1);
            }
        }
        for (i = 0; i < 3; i++) {
            state(ops[i], 0, half, three);
            state(ops[i], 0, one, three);
            state(ops[i], 0, reg(0, 0, 0), three);
            state(ops[i], 0, two, reg(0, 0x7FFE, ~0ull));
            state(ops[i], 0, reg(1, 0x7FFF, TOP), three);
            state(ops[i], 0, nan, three);
            state(ops[i], 0, bad, three);
            for (j = 1; j < 4; j++) {
                state(ops[i], j, half, three);
                state(ops[i], j, nan, nan);
                state(ops[i], j, bad, bad);
            }
        }
    }
    return 0;
}
