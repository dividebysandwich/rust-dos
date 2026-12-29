/* HMADOS: the DOS half of LOWMAP. Reads the byte at FFFF:FFF0 (linear
 * 0010FFE0), writes C3 there, and adds a line to lowmap.txt. */
#include <stdio.h>
#include <i86.h>

int main(void)
{
    volatile unsigned char far *p = MK_FP(0xFFFF, 0xFFF0);
    volatile unsigned char far *low = MK_FP(0x0000, 0xFFE0);
    unsigned char seen = *p, below = *low;
    FILE *out = fopen("lowmap.txt", "a");
    if (!out) return 1;
    *p = 0xC3;
    fprintf(out, "the DOS program reads %02X at FFFF:FFF0 and writes C3, %s\n",
            seen, *low == below ? "0000:FFE0 stays" : "which 0000:FFE0 shows");
    fclose(out);
    return 0;
}
