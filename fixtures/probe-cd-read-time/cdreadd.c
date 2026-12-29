/* CDREADD.EXE: how long a DOS program's reads from a CD take (#1389), on
   the disc of make_disc.py, and whether the timer's interrupts go on
   during a read that the caller makes with interrupts off. Times INT 21h
   AH=3Fh with the processor's time stamp counter, against the BIOS's
   ticks. Takes the CD drive from MSCDEX and prints its results. */
#include <stdio.h>
#include <string.h>
#include <dos.h>
#include <i86.h>

unsigned long tsc(void);
#pragma aux tsc = ".586" "rdtsc" "mov edx,eax" "shr edx,16" value [dx ax] modify exact [ax dx];
unsigned flags(void);
#pragma aux flags = "pushf" "pop ax" value [ax];

static unsigned char __far buf[32768u];
static volatile unsigned long ticks;
static void (__interrupt __far *old1c)(void);
static unsigned long per_ms;
static char root = '?';

static void __interrupt __far tick(void)
{
    ticks++;
    _chain_intr(old1c);
}

static int open_cd(const char *name)
{
    char path[32];
    union REGS r;
    struct SREGS s;
    char far *p = path;
    sprintf(path, "%c:\\%s", root, name);
    segread(&s);
    r.x.ax = 0x3D00;
    r.x.dx = FP_OFF(p);
    s.ds = FP_SEG(p);
    int86x(0x21, &r, &r, &s);
    if (r.x.cflag) printf("can't open %s: %u\n", path, r.x.ax);
    return r.x.ax;
}

static void seek(int h, unsigned long at)
{
    union REGS r;
    r.x.ax = 0x4200;
    r.x.bx = h;
    r.x.cx = (unsigned)(at >> 16);
    r.x.dx = (unsigned)at;
    int86(0x21, &r, &r);
}

static unsigned long us;
static unsigned after;

/* Reads n bytes, with interrupts off at the call if `off`. */
static void timed(int h, unsigned n, int off)
{
    union REGS r;
    struct SREGS s;
    unsigned long a, b;
    segread(&s);
    r.x.ax = 0x3F00;
    r.x.bx = h;
    r.x.cx = n;
    r.x.dx = FP_OFF(buf);
    s.ds = FP_SEG(buf);
    if (off) _disable();
    a = tsc();
    int86x(0x21, &r, &r, &s);
    b = tsc();
    after = flags();
    us = (b - a) / (per_ms / 1000);
    if (r.x.cflag || r.x.ax != n) printf("short read: %u\n", r.x.ax);
}

static void show(const char *what)
{
    printf("%s: %lu us, sector %lu\n", what, us, *(unsigned long far *)buf);
}

int main(void)
{
    union REGS r;
    static const char *names[3] = {"S1.BIN", "S2.BIN", "S3.BIN"};
    int a, b, c, d, e, s[3], i;
    unsigned n;
    unsigned long t, x, total = 0, longest = 0, slow = 0;

    r.x.ax = 0x3306;
    int86(0x21, &r, &r);
    printf("DOS %u.%02u\n", r.h.bl, r.h.bh);
    r.x.ax = 0x150C;
    int86(0x2F, &r, &r);
    printf("MSCDEX %u.%02u\n", r.h.bh, r.h.bl);
    r.x.ax = 0x1500;
    r.x.bx = 0;
    int86(0x2F, &r, &r);
    if (!r.x.bx) { printf("no CD drive\ndone\n"); return 0; }
    root = 'A' + r.x.cx;
    old1c = _dos_getvect(0x1C);
    _dos_setvect(0x1C, tick);
    t = ticks; while (ticks == t) ;
    t = ticks; x = tsc(); while (ticks - t < 18) ;
    per_ms = (tsc() - x) / 989; /* 18 ticks are 988.6 ms */
    printf("%lu cycles a ms, CD drive %c:\n", per_ms, root);

    a = open_cd("A.BIN"); b = open_cd("B.BIN"); c = open_cd("C.BIN");
    d = open_cd("D.BIN"); e = open_cd("E.BIN");
    for (i = 0; i < 3; i++) s[i] = open_cd(names[i]);
    timed(a, 4096, 0); show("A at 0, first read, 4 KB");
    for (i = 0; i < 6; i++) { timed(a, 4096, 0); show("A, reads on, 4 KB"); }
    seek(a, 0); timed(a, 4096, 0); show("A at 0 again");
    seek(a, 0); timed(a, 4096, 0); show("and again");
    seek(a, 0); timed(a, 2048, 0); show("A at 0, 2 KB");
    seek(a, 0); timed(a, 2048, 0); show("the same again");
    seek(a, 0); timed(a, 100, 0); show("A at 0, 100 bytes");
    timed(a, 100, 0); show("the next 100, in the same sector");
    timed(b, 4096, 0); show("B at 0, first read");
    seek(a, 0); timed(a, 4096, 0); show("A at 0, after B");
    seek(b, 0); timed(b, 4096, 0); show("B at 0, after A");
    for (i = 0; i < 3; i++) { timed(s[i], 10240, 0); show(names[i]); }
    for (i = 0; i < 3; i++) { seek(s[i], 0); timed(s[i], 10240, 0); show("the same again"); }
    timed(d, 2048, 0); show("D at 0, 2 KB");
    seek(d, 0); timed(d, 25600, 0); show("D at 0, 25600 bytes");
    for (n = 0; n < 512; n++) {
        timed(c, 2048, 0);
        total += us;
        if (us > longest) longest = us;
        if (us >= 1000) slow++;
    }
    printf("C, 512 reads of 2 KB one after the other: %lu us, longest %lu, %lu of 1 ms or more\n",
           total, longest, slow);
    for (i = 0; i < 2; i++) {
        /* Eight reads, each longer than a millisecond. The caller keeps
           interrupts off between them in the second round, so a tick
           then comes during a read, or once at the end if none did. */
        unsigned iff = 0;
        seek(e, i ? 4194304ul : 0);
        t = ticks;
        total = 0;
        if (i) _disable();
        for (n = 0; n < 8; n++) {
            timed(e, 32768u, i);
            total += us;
            iff += after >> 9 & 1;
        }
        x = ticks - t;
        _enable();
        printf("8 reads of 32 KB called with interrupts %s: %lu us, %lu ticks during them, IF on after %u\n",
               i ? "off" : "on", total, x, iff);
    }
    _dos_setvect(0x1C, old1c);
    printf("done\n");
    return 0;
}
