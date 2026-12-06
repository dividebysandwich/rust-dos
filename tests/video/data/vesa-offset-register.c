/* vesa-offset-register.c, built as CR13.EXE: what a VESA BIOS leaves in
   CRTC 13h (Offset) after a mode set and after function 06h, and
   whether 06h's get reads the register back after a program writes it.
   Writes A:\CR13.TXT. */
#include <stdio.h>
#include <dos.h>
#include <conio.h>

static unsigned cr13(void)
{
    outp(0x3D4, 0x13);
    return inp(0x3D5);
}

static unsigned vbe(unsigned ax, unsigned bx, unsigned cx, unsigned *rbx)
{
    union REGS r;
    r.x.ax = ax;
    r.x.bx = bx;
    r.x.cx = cx;
    r.x.dx = 0;
    int86(0x10, &r, &r);
    if (rbx)
        *rbx = r.x.bx;
    return r.x.ax;
}

int main(void)
{
    unsigned s101, c101, s06, b06, c06, bget, s111, c111, b111, bget111;
    union REGS r;
    FILE *fp;
    s101 = vbe(0x4F02, 0x101, 0, 0);
    c101 = cr13();
    s06 = vbe(0x4F06, 0x0000, 1024, &b06);
    c06 = cr13();
    outp(0x3D4, 0x13);
    outp(0x3D5, 100);
    vbe(0x4F06, 0x0001, 0, &bget);
    s111 = vbe(0x4F02, 0x111, 0, 0);
    c111 = cr13();
    vbe(0x4F06, 0x0001, 0, &b111);
    outp(0x3D4, 0x13);
    outp(0x3D5, 200);
    vbe(0x4F06, 0x0001, 0, &bget111);
    r.x.ax = 3;
    int86(0x10, &r, &r);
    fp = fopen("A:\\CR13.TXT", "w");
    if (!fp)
        return 1;
    fprintf(fp, "4F02 101: AX=%04X CR13=%02X (%u)\n", s101, c101, c101);
    fprintf(fp, "4F06 BL=0 CX=1024: AX=%04X BX=%u, then CR13=%02X (%u)\n", s06, b06, c06, c06);
    fprintf(fp, "CR13:=100 (64h), 4F06 BL=1: BX=%u\n", bget);
    fprintf(fp, "4F02 111: AX=%04X CR13=%02X (%u), 4F06 BL=1: BX=%u\n", s111, c111, c111, b111);
    fprintf(fp, "CR13:=200 (C8h), 4F06 BL=1: BX=%u\n", bget111);
    fclose(fp);
    return 0;
}
