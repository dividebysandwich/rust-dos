/* TK TEXT [/eN] [/sWORD] [/o]: a DOS program that logs TEXT and ends with
 * N. /s looks for WORD in the text screen's memory, /o writes TEXT to the
 * standard output, /wFILE waits for FILE for up to 20 s, /p waits for
 * 5 s, /l logs a line each second for 6 s, /v logs PRBVAR, and /r reads a
 * line of the standard input. /O writes to it with AH=02h, 06h and 09h, /h
 * logs AX=4400h's DX for handles 0 to 2, and /i reads the standard input
 * with AH=0Bh, 08h, 01h, 07h, 06h and 0Ah, and /j then goes on at its end,
 * where each call can wait for a key. */
#include "doslog.h"

static unsigned call(unsigned ax, unsigned dx, unsigned *flags)
{
    union REGS r;
    r.x.ax = ax;
    r.x.dx = dx;
    intdos(&r, &r);
    *flags = r.x.cflag;
    return r.x.ax;
}

/* AH=06h with DL=FFh: AL, or 100h without a character (ZF). */
static unsigned direct(void)
{
    unsigned char al_got = 0, none = 0;
    __asm {
        mov ah, 6
        mov dl, 0FFh
        int 21h
        mov al_got, al
        jnz there
        mov none, 1
    there:
    }
    return none ? 0x100 : al_got;
}

/* What the console input functions give. */
static void inputs(const char *tag, int at_end)
{
    static char line[24];
    unsigned f;
    logf_("  dos: %s: 0Bh gives %02X", tag, call(0x0B00, 0, &f) & 0xFF);
    logf_("  dos: %s: 08h gives %02X", tag, call(0x0800, 0, &f) & 0xFF);
    if (at_end)
        logf_("  dos: %s: 06h gives %03X", tag, direct());
    logf_("  dos: %s: 01h gives %02X", tag, call(0x0100, 0, &f) & 0xFF);
    logf_("  dos: %s: 07h gives %02X", tag, call(0x0700, 0, &f) & 0xFF);
    if (!at_end)
        logf_("  dos: %s: 06h gives %03X", tag, direct());
    line[0] = 20;
    line[1] = 0;
    call(0x0A00, FP_OFF(line), &f);
    line[2 + (line[1] & 31)] = 0;
    logf_("  dos: %s: 0Ah gives %d [%s]", tag, line[1], line + 2);
}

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
        if (!strcmp(argv[i], "/O")) {
            static char text[] = "by-09h\r\n$";
            unsigned f;
            call(0x0200, '2', &f);
            call(0x0600, '6', &f);
            call(0x0900, FP_OFF(text), &f);
        }
        if (!strcmp(argv[i], "/h")) {
            int h;
            for (h = 0; h < 3; h++) {
                union REGS r;
                r.x.ax = 0x4400;
                r.x.bx = h;
                intdos(&r, &r);
                logf_("  dos: %s: handle %d: carry=%d DX=%04X", argv[1], h,
                      r.x.cflag != 0, r.x.dx);
            }
        }
        if (!strcmp(argv[i], "/i"))
            inputs(argv[1], 0);
        if (!strcmp(argv[i], "/j"))
            inputs(argv[1], 1);
        if (!strcmp(argv[i], "/p")) {
            unsigned long from = ticks();
            while (ticks() - from < 91)
                ;
        }
        if (!strcmp(argv[i], "/l")) {
            unsigned long from = ticks();
            int second = 0;
            while (second < 6)
                if (ticks() - from >= second * 18)
                    logf_("  dos: %s, second %d", argv[1], second++);
        }
        if (!strcmp(argv[i], "/v")) {
            char *var = getenv("PRBVAR");
            logf_("  dos: %s: PRBVAR=[%s]", argv[1], var ? var : "");
        }
        if (!strcmp(argv[i], "/r")) {
            char text[64];
            unsigned n = 0;
            unsigned failed = _dos_read(0, text, sizeof text - 1, &n);
            while (n && (text[n - 1] == '\r' || text[n - 1] == '\n'))
                n--;
            text[n] = 0;
            logf_("  dos: %s: read of handle 0: error=%u [%s]", argv[1],
                  failed, text);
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
