/* Transient probe (issue 2819): a program that writes over the end of
 * its memory, where COMMAND.COM keeps its transient part, and prints
 * nothing. transient-probe.txt has the runs.
 *
 * Build (OpenWatcom, 16-bit DOS, small model):
 *   wcl -q -bt=dos -ms -fe=bigmem.exe transient-bigmem.c
 */
#include <dos.h>
#include <i86.h>
#include <string.h>
int main(void)
{
    unsigned seg, max, i;
    if (_dos_allocmem(0xFFFF, &max) == 0)
        return 1;
    if (_dos_allocmem(max, &seg) != 0)
        return 2;
    for (i = 0; i < max; i++)
        _fmemset(MK_FP(seg + i, 0), 0, 16);
    _dos_freemem(seg);
    return 0;
}
