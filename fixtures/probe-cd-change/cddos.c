/* What becomes of files that are open on a CD when the disc is changed,
   under DOS with MSCDEX. Usage: CDDOS D (the log is C:\CDDOS.TXT). The
   discs go in in the order of main(). */
#include <dos.h>
#include <fcntl.h>
#include <i86.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int drive = 'D';
static int one = -1, both = -1, two = -1;
static unsigned long fresh = 0x40000UL;
static FILE *out;

/* INT 24h: fail the call, and count it. */
static volatile int hard, hard_code;
static int __far on_error(unsigned ax, unsigned di, unsigned __far *dev)
{
    (void)ax;
    (void)dev;
    hard++;
    hard_code = di & 0xFF;
    return _HARDERR_FAIL;
}

static void saved(void)
{
    fflush(out);
    _dos_commit(fileno(out));
}

static void wait(int seconds)
{
    unsigned long __far *ticks = (unsigned long __far *)MK_FP(0x40, 0x6C);
    unsigned long from = *ticks;
    while (*ticks - from < seconds * 18UL)
        ;
}

static int open_it(const char *name)
{
    char s[32];
    int h;
    unsigned r;
    sprintf(s, "%c:\\%s", drive, name);
    r = _dos_open(s, O_RDONLY, &h);
    if (r) {
        fprintf(out, "  %s: not opened, error %u, INT 24h %d times (%02X)\n", name, r, hard, hard_code);
        hard = 0;
        saved();
        return -1;
    }
    return h;
}

static void look(const char *what, int h, unsigned long at, int from)
{
    union REGS r;
    char b[17];
    unsigned n = 0, e;
    unsigned long pos;
    if (h < 0)
        return;
    memset(b, 0, sizeof b);
    r.w.ax = 0x4200 | from;
    r.w.bx = h;
    r.w.cx = at >> 16;
    r.w.dx = (unsigned)at;
    intdos(&r, &r);
    pos = (unsigned long)r.w.dx << 16 | r.w.ax;
    fprintf(out, "  %s at %lX%s: seek carry %d %lX", what, at, from ? " from the end" : "", r.w.cflag & 1, pos);
    if (!from) {
        e = _dos_read(h, b, 14, &n);
        fprintf(out, ", read error %u, %u bytes, INT 24h %d times (%02X) [%s]", e, e ? 0 : n, hard, hard_code, b);
    }
    fprintf(out, "\n");
    hard = 0;
    saved();
}

static void handles(void)
{
    fprintf(out, " open files\n");
    look("ONE.DAT", one, 0, 2);
    look("ONE.DAT, read before", one, 0, 0);
    look("ONE.DAT, not read before", one, fresh, 0);
    look("BOTH.DAT, read before", both, 0, 0);
    look("BOTH.DAT, not read before", both, fresh, 0);
    look("TWO.DAT, read before", two, 0, 0);
    look("TWO.DAT, not read before", two, fresh, 0);
    fresh += 0x20000UL;
    if (fresh >= 0x1F0000UL)
        fresh = 0x48000UL;
}

static void paths(void)
{
    static const char *names[] = { "ONE.DAT", "TWO.DAT", "BOTH.DAT" };
    struct find_t f;
    char s[16];
    unsigned r;
    int i, h;
    fprintf(out, " by name\n");
    sprintf(s, "%c:\\*.*", drive);
    r = _dos_findfirst(s, _A_VOLID, &f);
    fprintf(out, "  label: error %u [%s]\n", r, r ? "" : f.name);
    hard = 0;
    for (i = 0; i < 3; i++) {
        h = open_it(names[i]);
        look(names[i], h, 0, 0);
        if (h >= 0)
            _dos_close(h);
    }
}

/* Whoever runs the probe reads this line in the log and changes the disc. */
static void change(const char *to)
{
    fprintf(out, "%s goes in\n", to);
    saved();
    wait(25);
}

int main(int argc, char **argv)
{
    if (argc > 1)
        drive = argv[1][0] & 0xDF;
    out = fopen("C:\\CDDOS.TXT", "wt");
    _harderr(on_error);
    fprintf(out, "DOS %d.%02d, drive %c:\ndisc A is in\n", _osmajor, _osminor, drive);
    paths();
    one = open_it("ONE.DAT");
    both = open_it("BOTH.DAT");
    handles();

    change("disc B");
    paths();
    two = open_it("TWO.DAT");
    look("TWO.DAT", two, 0, 0);
    change("disc A, as before");
    handles();
    paths();
    handles();

    change("disc A again");
    handles();

    change("no disc");
    handles();
    paths();
    change("disc B");
    handles();
    paths();
    handles();

    change("disc A, as before");
    paths();
    handles();

    change("disc A2, with disc A's volume descriptor and names");
    handles();
    paths();
    handles();

    change("disc A, as before");
    handles();
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
