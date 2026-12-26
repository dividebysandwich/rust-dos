/* CWDPRB: what INT 21h AH=47h (get current directory) writes into the
 * caller's 64-byte buffer, past the path's terminating NUL.
 *
 * For each case the probe fills a 72-byte buffer with AAh, calls AH=47h
 * with DS:SI at its start and DL=0 (the current drive), and appends a
 * line to R.TXT in the root of the current drive: the case, CF, AX, and
 * the 72 bytes as hex. The cases: the root, a folder one level down
 * (\CWDTSTA), and one two levels down (\CWDTSTA\SUB). The probe makes
 * the folders with AH=39h and changes to them with AH=3Bh, and goes back
 * to the root at the end.
 *
 * Build (OpenWatcom, 16-bit DOS, small model):
 *   wcl -bt=dos -ms -0 -os cwdprb.c
 */
#include <dos.h>
#include <stdio.h>
#include <string.h>

static unsigned char buf[72];

static void dos_dir(unsigned char ah, const char *path)
{
    union REGS r;
    struct SREGS s;
    segread(&s);
    r.h.ah = ah;
    r.x.dx = (unsigned)path;
    intdosx(&r, &r, &s);
}

static void probe(FILE *out, const char *name)
{
    union REGS r;
    struct SREGS s;
    int i;
    memset(buf, 0xAA, sizeof buf);
    segread(&s);
    r.h.ah = 0x47;
    r.h.dl = 0;
    r.x.si = (unsigned)buf;
    intdosx(&r, &r, &s);
    fprintf(out, "%s: CF=%d AX=%04X\n ", name, r.x.cflag ? 1 : 0, r.x.ax);
    for (i = 0; i < (int)sizeof buf; i++) {
        fprintf(out, "%02X", buf[i]);
        if (i % 24 == 23)
            fprintf(out, "\n ");
        else
            fputc(' ', out);
    }
    fputc('\n', out);
}

int main(void)
{
    FILE *out = fopen("\\R.TXT", "a");
    if (!out)
        return 1;
    dos_dir(0x3B, "\\");
    probe(out, "root");
    dos_dir(0x39, "\\CWDTSTA");
    dos_dir(0x3B, "\\CWDTSTA");
    probe(out, "one level");
    dos_dir(0x39, "SUB");
    dos_dir(0x3B, "SUB");
    probe(out, "two levels");
    dos_dir(0x3B, "\\");
    fclose(out);
    return 0;
}
