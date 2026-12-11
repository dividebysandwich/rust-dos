/* Asks MSCDEX for the disc's track list: IOCTL input 0Ah (audio disk
   info) and 0Bh (audio track info) for tracks 0 to highest + 2, and a
   few other IOCTL input codes, through INT 2Fh AX=1510h. Prints the
   raw bytes each call returned and the request's status word. */
#include <stdio.h>
#include <string.h>
#include <dos.h>

static unsigned char req[32];
static unsigned char buf[16];
static unsigned drive;

static unsigned ioctl_in(unsigned char code, unsigned char arg, unsigned len)
{
    union REGS r;
    struct SREGS s;
    unsigned char far *b = buf;
    unsigned char far *q = req;
    memset(req, 0, sizeof req);
    memset(buf, 0xEE, sizeof buf);
    buf[0] = code;
    buf[1] = arg;
    req[0] = 26;
    req[2] = 3; /* IOCTL input */
    *(unsigned short *)(req + 14) = FP_OFF(b);
    *(unsigned short *)(req + 16) = FP_SEG(b);
    *(unsigned short *)(req + 18) = len;
    segread(&s);
    r.x.ax = 0x1510;
    r.x.cx = drive;
    r.x.bx = FP_OFF(q);
    s.es = FP_SEG(q);
    int86x(0x2F, &r, &r, &s);
    return *(unsigned short *)(req + 3);
}

static void dump(const char *what, unsigned st, unsigned n)
{
    unsigned i;
    printf("%s status=%04X bytes=", what, st);
    for (i = 0; i < n; i++)
        printf("%02X", buf[i]);
    printf("\n");
}

int main(void)
{
    union REGS r;
    unsigned st, t, hi;
    char name[16];
    r.x.ax = 0x1500;
    r.x.bx = 0;
    int86(0x2F, &r, &r);
    printf("1500 drives=%u first=%c\n", r.x.bx, 'A' + r.x.cx);
    if (r.x.bx == 0) {
        printf("done\n");
        return 0;
    }
    drive = r.x.cx;
    r.x.ax = 0x150C;
    r.x.bx = 0;
    int86(0x2F, &r, &r);
    printf("150C version=%04X\n", r.x.bx);
    st = ioctl_in(0x06, 0, 5);
    dump("06 device status", st, 5);
    st = ioctl_in(0x0A, 0, 7);
    dump("0A disk info", st, 7);
    hi = buf[2];
    for (t = 0; t <= hi + 2 && t < 100; t++) {
        st = ioctl_in(0x0B, (unsigned char)t, 7);
        sprintf(name, "0B track %u", t);
        dump(name, st, 7);
    }
    st = ioctl_in(0x07, 0, 4);
    dump("07 sector size", st, 4);
    st = ioctl_in(0x08, 0, 5);
    dump("08 volume size", st, 5);
    st = ioctl_in(0x0C, 0, 11);
    dump("0C q channel", st, 11);
    st = ioctl_in(0x0F, 0, 11);
    dump("0F audio status", st, 11);
    printf("done\n");
    return 0;
}
