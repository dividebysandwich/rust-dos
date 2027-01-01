/* What a real CPU's F2XM1, FYL2X and FYL2XP1 give: the register's 80 bits
   and the status word (C0 and C3 left out, which are undefined). Also the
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
    printf("= %04X.%016llX %04X\n", r.top, r.mant, sw & 0x023F);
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
    return 0;
}
