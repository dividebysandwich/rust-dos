/* Transient probe (issue 2819): writes the top 64 KB of the largest free
 * block to TOP.BIN and the block's first and end segments to TOP.TXT, to
 * find where COMMAND.COM's transient part is.
 *
 * Build (OpenWatcom, 16-bit DOS, large model):
 *   wcl -q -bt=dos -ml -fe=topdump.exe transient-topdump.c
 */
#include <dos.h>
#include <i86.h>
#include <stdio.h>
int main(void)
{
    unsigned seg, max, i, top;
    FILE *f;
    if (_dos_allocmem(0xFFFF, &max) == 0)
        return 1;
    if (_dos_allocmem(max, &seg) != 0)
        return 2;
    top = seg + max;
    f = fopen("TOP.BIN", "wb");
    for (i = 0; i < 0x1000; i++)
        fwrite(MK_FP(top - 0x1000 + i, 0), 1, 16, f);
    fclose(f);
    f = fopen("TOP.TXT", "w");
    fprintf(f, "%04X %04X\n", seg, top);
    fclose(f);
    return 0;
}
