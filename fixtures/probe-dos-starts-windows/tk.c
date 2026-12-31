/* TK TEXT [/eN] [/sWORD] [/o]: a DOS program that logs TEXT and ends with
 * N. /s looks for WORD in the text screen's memory, /o writes TEXT to the
 * standard output, /wFILE waits for FILE for up to 20 s, /p waits for
 * 5 s. */
#include "doslog.h"

int main(int argc, char **argv)
{
    int i, code = 0;
    for (i = 2; i < argc; i++) {
        if (!strncmp(argv[i], "/e", 2))
            code = atoi(argv[i] + 2);
        if (!strcmp(argv[i], "/o"))
            printf("dos-%s\n", argv[1]);
        if (!strncmp(argv[i], "/w", 2)) {
            unsigned long from = ticks();
            while (access(argv[i] + 2, 0) && ticks() - from < 364)
                ;
            logf_("  dos: %s %s", argv[i] + 2,
                  access(argv[i] + 2, 0) ? "didn't come" : "came");
        }
        if (!strcmp(argv[i], "/p")) {
            unsigned long from = ticks();
            while (ticks() - from < 91)
                ;
        }
        if (!strncmp(argv[i], "/s", 2)) {
            const char __far *screen = MK_FP(0xB800, 0);
            const char *word = argv[i] + 2;
            int at, k, found = 0;
            for (at = 0; at < 80 * 50; at++) {
                for (k = 0; word[k] && screen[(at + k) * 2] == word[k]; k++)
                    ;
                if (!word[k])
                    found++;
            }
            logf_("  dos: %s on the text screen: %s", word,
                  found ? "yes" : "no");
        }
    }
    logf_("dos %s", argc > 1 ? argv[1] : "");
    return code;
}
