/* DEX TAG MODE PROGRAM TAIL: a DOS program that starts PROGRAM with INT
 * 21h AX=4B00h, logs what it got back and INT 21h AH=4Dh's answer, and
 * ends with AL of that. Mode n gives the child DEX's own environment and
 * handles; mode e an environment of its own, and a file as handle 1. Mode
 * s logs how many rows of the text screen have text afterwards, and adds
 * them to SCREEN.TXT. */
#include "doslog.h"

static struct {
    unsigned env;
    char __far *tail;
    void __far *fcb1, __far *fcb2;
} params;
static char tail[130];
static char fcb[16];
static char room[0x210];

int main(int argc, char **argv)
{
    union REGS r;
    struct SREGS s;
    char name[80];
    unsigned long before, after;
    unsigned n, cf, ax, code, type;
    int i, file = -1, saved = -1;

    segread(&s);
    if (argc < 4)
        return 99;
    tail[1] = 0;
    for (i = 4; i < argc; i++) {
        strcat(tail + 1, " ");
        strcat(tail + 1, argv[i]);
    }
    tail[0] = (char)strlen(tail + 1);
    strcat(tail + 1, "\r");
    params.tail = tail;
    params.fcb1 = params.fcb2 = fcb;
    if (argv[2][0] == 'e') {
        unsigned at = (FP_OFF(room) + 15) & ~15u;
        char *env = (char *)at;
        const char *path = "PRBVAR=from-dex\0windir=C:\\WINDOWS\0";
        memcpy(env, path, 35);
        params.env = s.ds + (at >> 4);
        sprintf(name, "C:\\WS\\%s.OUT", argv[1]);
        _dos_creat(name, _A_NORMAL, &file);
        _dos_write(file, "before\r\n", 8, &n);
        saved = dup(1);
        dup2(file, 1);
    }
    if (!strcmp(argv[3], "COMSPEC"))
        argv[3] = getenv("COMSPEC");
    before = ticks();
    r.x.ax = 0x4B00;
    r.x.dx = (unsigned)argv[3];
    r.x.bx = (unsigned)&params;
    s.es = s.ds;
    intdosx(&r, &r, &s);
    cf = r.x.cflag != 0;
    ax = r.x.ax;
    after = ticks();
    r.h.ah = 0x4D;
    intdos(&r, &r);
    code = r.h.al;
    type = r.h.ah;
    if (file >= 0) {
        _dos_write(1, "after\r\n", 7, &n);
        dup2(saved, 1);
        _dos_close(file);
    }
    if (argv[2][0] == 's') {
        const char __far *screen = MK_FP(0xB800, 0);
        int row, col, rows = 0;
        FILE *f = fopen("C:\\WS\\SCREEN.TXT", "a");
        fprintf(f, "== %s\n", argv[1]);
        for (row = 0; row < 25; row++) {
            char text[81];
            for (col = 0; col < 80; col++)
                text[col] = screen[(row * 80 + col) * 2];
            while (col && (text[col - 1] == ' ' || !text[col - 1]))
                col--;
            text[col] = 0;
            if (col) {
                rows++;
                fprintf(f, "%s\n", text);
            }
        }
        fclose(f);
        logf_("  dos %s: rows with text: %d", argv[1], rows);
    }
    if (cf)
        logf_("dos %s: EXEC fails with %X", argv[1], ax);
    else
        logf_("dos %s: EXEC returns after %s, AH=4Dh gives %02X%02X", argv[1],
              after - before < 18 ? "less than 1 s" : "more than 1 s", type,
              code);
    return code;
}
