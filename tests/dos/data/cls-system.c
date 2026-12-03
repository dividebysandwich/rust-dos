/* CLS from a running program (issue 2792): sets a mode up as CLSPROBE S
 * does, runs CLS through COMMAND /C with system(), and appends to R.TXT
 * as CLSPROBE D does. The shell puts the text mode back after a program
 * ends, so this is how CLS meets a graphics mode at rust-dos's prompt.
 *
 *   CLSSYS MODE        MODE in hex, as for cls-probe.c
 *
 * Build it beside cls-probe.c with OpenWatcom:
 *
 *   wcl -bt=dos -ms -0 -os cls-system.c
 */
#define main probe_main
#include "cls-probe.c"
#undef main

int main(int argc, char **argv)
{
    unsigned mode;
    if (argc < 2) {
        return 1;
    }
    mode = (unsigned)strtoul(argv[1], NULL, 16);
    setup(mode);
    system("CLS");
    dump(mode);
    return 0;
}
