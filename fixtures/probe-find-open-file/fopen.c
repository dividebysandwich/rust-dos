/* FOPEN.EXE: what DOS's directory searches (INT 21h AH=4Eh/4Fh, AH=11h/12h)
   give for a file that is still open. A 16-bit DOS program.
   Log: C:\PRB\PRB.TXT, written between the cases only, ending in "done". */
#include <dos.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned long u32;

#define T_INIT ((3 << 11) | (4 << 5) | 3)            /* 03:04:06 */
#define D_INIT (((1995 - 1980) << 9) | (1 << 5) | 2)   /* 1995-01-02 */
#define T_SET ((10 << 11) | (12 << 5) | 7)           /* 10:12:14 */
#define D_SET (((1997 - 1980) << 9) | (8 << 5) | 9)    /* 1997-08-09 */

static char logbuf[24000];
static unsigned loglen;
static u8 dta[128];
static u8 fcb[44];
static char junk[6000];
static int ncase;

static void out(const char *f, ...)
{
    va_list a;
    if (loglen > sizeof logbuf - 400) return;
    va_start(a, f);
    loglen += vsprintf(logbuf + loglen, f, a);
    va_end(a);
}

static int cf;
static u16 rax, rbx, rcx, rdx;

static u16 dos(u16 ax, u16 bx, u16 cx, u16 dx, const void *es_di)
{
    union REGS r;
    struct SREGS s;
    segread(&s);
    s.es = s.ds;
    r.w.ax = ax; r.w.bx = bx; r.w.cx = cx; r.w.dx = dx;
    r.w.di = (u16)es_di;
    r.w.cflag = 0;
    intdosx(&r, &r, &s);
    cf = r.w.cflag & 1;
    rax = r.w.ax; rbx = r.w.bx; rcx = r.w.cx; rdx = r.w.dx;
    return rax;
}
#define P(p) ((u16)(p))

static void flush(void)
{
    u16 h;
    dos(0x3D01, 0, 0, P("C:\\PRB\\PRB.TXT"), 0);
    if (cf) dos(0x3C00, 0, 0, P("C:\\PRB\\PRB.TXT"), 0);
    h = rax;
    dos(0x4202, h, 0, 0, 0);
    dos(0x4000, h, loglen, P(logbuf), 0);
    dos(0x3E00, h, 0, 0, 0);
    loglen = 0;
}

/* Names the time: INIT and SET are the probe's, NOW is within 60 s of
   the DOS clock. */
static const char *when(u16 t, u16 d)
{
    u16 day, tod;
    long a, b;
    if (t == T_INIT && d == D_INIT) return "INIT";
    if (t == T_SET && d == D_SET) return "SET";
    if (!t && !d) return "ZERO";
    dos(0x2A00, 0, 0, 0, 0);
    day = ((rcx - 1980) << 9) | ((rdx >> 8) << 5) | (rdx & 0xFF);
    dos(0x2C00, 0, 0, 0, 0);
    a = (rcx >> 8) * 3600L + (rcx & 0xFF) * 60L + (rdx >> 8);
    b = (t >> 11) * 3600L + ((t >> 5) & 63) * 60L + (t & 31) * 2L;
    tod = (a - b <= 60 && b - a <= 60);
    return d == day && tod ? "NOW" : "OTHER";
}

static void stamp(u32 size, u16 t, u16 d, u8 attr)
{
    out("size=%lu time=%04X date=%04X (%04d-%02d-%02d %02d:%02d:%02d %s) attr=%02X",
        size, t, d, (d >> 9) + 1980, (d >> 5) & 15, d & 31, t >> 11,
        (t >> 5) & 63, (t & 31) * 2, when(t, d), attr);
}

static void res(const char *what)
{
    out("  %s: CF=%d AX=%04X\r\n", what, cf, rax);
}

/* What the last 4Eh/4Fh (fcbs 0) or 11h/12h (fcbs 1) left. */
static void found(const char *what, int fcbs)
{
    char name[16];
    out("    %s: ", what);
    if (fcbs) {
        out("AL=%02X ", rax & 0xFF);
        if (!(rax & 0xFF)) {
            memcpy(name, dta + 1, 11);
            name[11] = 0;
            out("%s ", name);
            stamp(*(u32 *)(dta + 29), *(u16 *)(dta + 23), *(u16 *)(dta + 25), dta[12]);
        }
    } else {
        out("CF=%d AX=%04X ", cf, rax);
        if (!cf) {
            out("%s ", dta + 30);
            stamp(*(u32 *)(dta + 26), *(u16 *)(dta + 22), *(u16 *)(dta + 24), dta[21]);
        }
    }
    out("\r\n");
}

/* An unopened FCB for `name` (8.3, may hold ?). */
static void mkfcb(const char *name)
{
    int i = 1;
    memset(fcb, 0, sizeof fcb);
    memset(fcb + 1, ' ', 11);
    for (; *name; name++) {
        if (*name == '.') i = 9;
        else fcb[i++] = *name;
    }
}

static void first(int fcbs, const char *name)
{
    memset(dta, 0xEE, sizeof dta);
    if (fcbs) {
        mkfcb(name);
        dos(0x1100, 0, 0, P(fcb), 0);
    } else
        dos(0x4E00, 0, 0x27, P(name), 0);
}

static void next(int fcbs)
{
    if (fcbs) {
        memset(dta, 0xEE, sizeof dta);
        dos(0x1200, 0, 0, P(fcb), 0);
    } else {
        memset(dta + 21, 0xEE, sizeof dta - 21); /* 0..20 is DOS's */
        dos(0x4F00, 0, 0, 0, 0);
    }
}

/* Fresh searches for exactly `name`, and AX=5700h on `h` unless it is 0. */
static void snap(const char *tag, const char *name, u16 h)
{
    out("   [%s] %s\r\n", tag, name);
    first(0, name);
    found("4Eh", 0);
    if (!strchr(name, '\\')) {
        first(1, name);
        found("11h", 1);
    }
    if (h) {
        dos(0x5700, h, 0, 0, 0);
        out("    5700h: CF=%d AX=%04X time=%04X date=%04X", cf, rax, rcx, rdx);
        if (!cf) out(" %s", when(rcx, rdx));
        out("\r\n");
    }
}

static u16 openf(const char *name, int mode)
{
    dos(0x3D00 | mode, 0, 0, P(name), 0);
    out("  open %s mode %d: CF=%d", name, mode, cf);
    if (cf) out(" AX=%04X", rax);
    out("\r\n");
    return cf ? 0 : rax;
}

static void writef(u16 h, u16 n, int end)
{
    char b[48];
    dos(end ? 0x4202 : 0x4200, h, 0, 0, 0);
    dos(0x4000, h, n, P(junk), 0);
    sprintf(b, "write %u bytes at the %s", n, end ? "end" : "start");
    res(b);
}

static void settime(u16 h) { dos(0x5701, h, T_SET, D_SET, 0); res("5701h SET"); }
static void commit(u16 h) { dos(0x6800, h, 0, 0, 0); res("68h commit"); }
static void closef(u16 h) { dos(0x3E00, h, 0, 0, 0); res("close"); }
static void renamef(const char *a, const char *b)
{
    dos(0x5600, 0, 0, P(a), b);
    out("  rename %s to %s: CF=%d AX=%04X\r\n", a, b, cf, rax);
}

/* A closed file of 100 bytes, INIT's time, no archive bit. */
static void make(const char *name)
{
    u16 h;
    dos(0x3C00, 0, 0, P(name), 0);
    if (cf) { res("make FAILED"); return; }
    h = rax;
    dos(0x4000, h, 100, P(junk), 0);
    dos(0x5701, h, T_INIT, D_INIT, 0);
    dos(0x3E00, h, 0, 0, 0);
    dos(0x4301, 0, 0, P(name), 0);
    if (cf) res("clear the attributes FAILED");
}

/* Each case has a new folder, so the entries are in the order made. */
static void begin(const char *id, const char *title)
{
    char d[24];
    sprintf(d, "C:\\PRBF\\C%02d", ++ncase);
    dos(0x3900, 0, 0, P(d), 0);
    if (cf) res("make the folder FAILED");
    dos(0x3B00, 0, 0, P(d), 0);
    out("\r\ncase %s: %s\r\n", id, title);
}

static void end(void) { flush(); }

/* ops of the searches */
enum { O_SET, O_SETRO, O_WRITE, O_WCOMMIT, O_WCLOSE, O_WSET, O_RENAME, O_WDEL, O_WOPENED };
static const char *opname[] = {
    "5701h on a read/write handle", "5701h on a read-only handle",
    "a longer write", "a longer write and a commit", "a longer write and a close",
    "a longer write and 5701h", "a longer write and a rename to A2X.DAT",
    "a longer write, then A1.DAT deleted", "a longer write, opened after FindFirst"
};

static void mid(int op, int fcbs)
{
    char id[8], t[90];
    u16 h = 0;
    sprintf(id, "4%c%s", 'a' + op, fcbs ? "-fcb" : "");
    sprintf(t, "%s search, at A1.DAT: %s, of A2.DAT", fcbs ? "11h/12h" : "4Eh/4Fh", opname[op]);
    begin(id, t);
    make("A1.DAT");
    make("A2.DAT");
    make("A3.DAT");
    if (op != O_WOPENED) h = openf("A2.DAT", op == O_SETRO ? 0 : 2);
    first(fcbs, fcbs ? "A??.DAT" : "A*.DAT");
    found("first", fcbs);
    if (op == O_WOPENED) h = openf("A2.DAT", 2);
    if (op == O_SET || op == O_SETRO) settime(h);
    else writef(h, 5000, 1);
    if (op == O_WCOMMIT) commit(h);
    if (op == O_WCLOSE) { closef(h); h = 0; }
    if (op == O_WSET) settime(h);
    if (op == O_RENAME) renamef("A2.DAT", "A2X.DAT");
    if (op == O_WDEL) { dos(0x4100, 0, 0, P("A1.DAT"), 0); res("delete A1.DAT"); }
    next(fcbs);
    found("next", fcbs);
    next(fcbs);
    found("next", fcbs);
    next(fcbs);
    found("next", fcbs);
    if (h) closef(h);
    snap("after the close", op == O_RENAME ? "A2X.DAT" : "A2.DAT", 0);
    end();
}

static void ren(const char *id, const char *title, const char *to, int before)
{
    u16 h;
    begin(id, title);
    make("R1.DAT");
    dos(0x3900, 0, 0, P("SUB"), 0);
    h = openf("R1.DAT", 2);
    if (before) writef(h, 5000, 1);
    snap("before the rename", "R1.DAT", h);
    renamef("R1.DAT", to);
    snap("after the rename, old name", "R1.DAT", h);
    snap("after the rename, new name", to, 0);
    writef(h, 1000, 1);
    snap("after a write, old name", "R1.DAT", h);
    snap("after a write, new name", to, 0);
    commit(h);
    snap("after the commit, old name", "R1.DAT", h);
    snap("after the commit, new name", to, 0);
    closef(h);
    snap("after the close, old name", "R1.DAT", 0);
    snap("after the close, new name", to, 0);
    end();
}

static void version(void)
{
    union REGS r;
    dos(0x3000, 0, 0, 0, 0);
    out("30h: AX=%04X BX=%04X (version %d.%02d)\r\n", rax, rbx, rax & 0xFF, rax >> 8);
    dos(0x3306, 0, 0, 0, 0);
    out("3306h: BX=%04X DX=%04X\r\n", rbx, rdx);
    r.w.ax = 0x1600;
    int86(0x2F, &r, &r);
    out("2Fh/1600h (Windows): AL=%02X\r\n", r.h.al);
    r.w.ax = 0x1000;
    int86(0x2F, &r, &r);
    out("2Fh/1000h (SHARE): AL=%02X\r\n", r.h.al);
}

int main(void)
{
    u16 h, h2;
    int i;

    memset(junk, 'x', sizeof junk);
    dos(0x4100, 0, 0, P("C:\\PRB\\PRB.TXT"), 0);
    dos(0x0E02, 0, 0, 2, 0);
    dos(0x1A00, 0, 0, P(dta), 0);
    version();
    dos(0x3900, 0, 0, P("C:\\PRBF"), 0);
    res("make C:\\PRBF");
    flush();

    begin("1a", "5701h through a read/write handle");
    make("F.DAT");
    h = openf("F.DAT", 2);
    snap("before", "F.DAT", h);
    settime(h);
    snap("after 5701h", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("1b", "5701h through a read-only handle");
    make("F.DAT");
    h = openf("F.DAT", 0);
    snap("before", "F.DAT", h);
    settime(h);
    snap("after 5701h", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("1c", "5701h through a read/write handle, closed without a commit");
    make("F.DAT");
    h = openf("F.DAT", 2);
    settime(h);
    snap("after 5701h", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("1d", "5701h through a read-only handle, closed without a commit");
    make("F.DAT");
    h = openf("F.DAT", 0);
    settime(h);
    snap("after 5701h", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2a", "a write that makes the file longer");
    make("F.DAT");
    h = openf("F.DAT", 2);
    snap("before", "F.DAT", h);
    writef(h, 5000, 1);
    snap("after the write", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    writef(h, 1000, 1);
    snap("after a second write", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2b", "a longer write, closed without a commit");
    make("F.DAT");
    h = openf("F.DAT", 2);
    writef(h, 5000, 1);
    snap("after the write", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2c", "a write over the first 50 bytes");
    make("F.DAT");
    h = openf("F.DAT", 2);
    writef(h, 50, 0);
    snap("after the write", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2d", "a new file (3Ch), written");
    dos(0x3C00, 0, 0, P("F.DAT"), 0);
    h = rax;
    out("  create: CF=%d\r\n", cf);
    snap("after the create", "F.DAT", h);
    writef(h, 5000, 1);
    snap("after the write", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2e", "a longer write, then 5701h");
    make("F.DAT");
    h = openf("F.DAT", 2);
    writef(h, 5000, 1);
    settime(h);
    snap("after 5701h", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2f", "5701h, then a longer write");
    make("F.DAT");
    h = openf("F.DAT", 2);
    settime(h);
    writef(h, 5000, 1);
    snap("after the write", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2g", "a write of 0 bytes at the start, which empties the file");
    make("F.DAT");
    h = openf("F.DAT", 2);
    writef(h, 0, 0);
    snap("after the write", "F.DAT", h);
    commit(h);
    snap("after the commit", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    begin("2h", "a longer write, then a duplicate of the handle (45h) closed");
    make("F.DAT");
    h = openf("F.DAT", 2);
    writef(h, 5000, 1);
    dos(0x4500, h, 0, 0, 0);
    h2 = rax;
    out("  45h: CF=%d\r\n", cf);
    closef(h2);
    snap("after the duplicate's close", "F.DAT", h);
    closef(h);
    snap("after the close", "F.DAT", 0);
    end();

    ren("3a", "write, rename in the folder, write", "R2.DAT", 1);
    ren("3b", "rename in the folder, write", "R2.DAT", 0);
    ren("3c", "write, move to another folder, write", "SUB\\R2.DAT", 1);
    ren("3d", "move to another folder, write", "SUB\\R2.DAT", 0);

    for (i = O_SET; i <= O_WOPENED; i++) mid(i, 0);
    for (i = O_SET; i <= O_WOPENED; i++) mid(i, 1);

    dos(0x3B00, 0, 0, P("C:\\"), 0);
    out("\r\ndone\r\n");
    flush();
    return 0;
}
