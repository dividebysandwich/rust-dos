/* Transient probe (issue 2819): runs COMMAND /C REM through C's
 * system(), as Bilingual Adventure's interpreter runs COMMAND /C C:.
 *
 * Build (OpenWatcom, 16-bit DOS, small model):
 *   wcl -q -bt=dos -ms -fe=subcmd.exe transient-subcmd.c
 */
#include <stdlib.h>
int main(void)
{
    system("REM");
    return 0;
}
