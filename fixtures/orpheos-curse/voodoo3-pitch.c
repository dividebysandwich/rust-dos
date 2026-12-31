/* In banked VBE mode 101h, try to make each scanline 1024 bytes with
   CRTC Offset alone. A card that follows the write shows one green
   rectangle. A card still using 640 bytes shows five sets of streaks. */
#include <conio.h>
#include <dos.h>
#include <stdio.h>

int main(void)
{
    union REGS regs;
    unsigned char far *pixels = MK_FP(0xA000, 0);
    unsigned row, column;
    FILE *result;

    regs.x.ax = 0x4F02;
    regs.x.bx = 0x0101;
    int86(0x10, &regs, &regs);
    if (regs.x.ax != 0x004F)
        return 1;

#ifdef USE_VBE_SCANLINE
    regs.x.ax = 0x4F06;
    regs.x.bx = 0;
    regs.x.cx = 1024;
    int86(0x10, &regs, &regs);
    if (regs.x.ax != 0x004F || regs.x.bx != 1024)
        return 2;
#else
    outp(0x3D4, 0x13);
    outp(0x3D5, 0x80);
#endif
    outp(0x3C8, 1);
    outp(0x3C9, 0);
    outp(0x3C9, 63);
    outp(0x3C9, 0);
    for (row = 0; row < 64; ++row)
        for (column = 0; column < 128; ++column)
            pixels[row * 1024U + column] = 1;

    result = fopen("A:\\PITCH.TXT", "w");
    if (!result)
        return 1;
    fputs("ready\n", result);
    fclose(result);
    for (;;)
        delay(100);
}
