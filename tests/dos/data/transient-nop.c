/* Transient probe (issue 2819): does nothing.
 *
 * Build (OpenWatcom, 16-bit DOS, small model):
 *   wcl -q -bt=dos -ms -fe=nop.exe transient-nop.c
 */
int main(void)
{
    return 0;
}
