/* Runs the lines of LINES.TXT with COMMAND.COM /C, each in a new folder
   with the same files, and logs what it printed (errors too), what went to
   the screen, the printer and the serial port past that, and the files
   after it. Built with OpenWatcom (build.cmd). */

#include <direct.h>
#include <dos.h>
#include <fcntl.h>
#include <io.h>
#include <process.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#define LOG "C:\\PRB\\OUT.TXT"

static struct { unsigned long attr; char times[24]; unsigned long hi, lo;
                char pad[8]; char name[260]; char alias[14]; } found;

/* The names in `dir` and below by the long-name calls, with the text of
   each file. */
static void list(FILE *out, const char *dir, const char *shown)
{
    static char spec[300];
    char inner[200], label[200], line[80];
    union REGS r; struct SREGS s; unsigned handle; FILE *f;
    sprintf(spec, "%s\\*.*", dir);
    segread(&s);
    r.x.ax = 0x714E; r.x.cx = 0x0016; r.x.si = 1;
    r.x.dx = FP_OFF(spec); s.ds = FP_SEG((void far *)spec);
    r.x.di = FP_OFF(&found); s.es = FP_SEG((void far *)&found);
    r.x.cflag = 1;
    int86x(0x21, &r, &r, &s);
    if (r.x.cflag) { fprintf(out, "%s: no search, %04X\n", shown, r.x.ax); return; }
    handle = r.x.ax;
    do {
        if (strcmp(found.name, ".") && strcmp(found.name, "..")) {
            sprintf(inner, "%s\\%s", dir, found.alias[0] ? found.alias : found.name);
            sprintf(label, "%s%s", shown, found.name);
            if (found.attr & 0x10) {
                fprintf(out, "  %s\\ (%s)\n", label, found.alias);
                strcat(label, "\\");
                list(out, inner, label);
            } else {
                fprintf(out, "  %s (%s):", label, found.alias);
                f = fopen(inner, "rb");
                while (f && fgets(line, sizeof line, f)) {
                    char *p;
                    for (p = line; *p; p++)
                        fprintf(out, *p < 32 ? "<%02X>" : "%c", *p);
                }
                if (f) fclose(f);
                fprintf(out, "\n");
            }
        }
        segread(&s);
        r.x.ax = 0x714F; r.x.bx = handle; r.x.si = 1;
        r.x.di = FP_OFF(&found); s.es = FP_SEG((void far *)&found);
        r.x.cflag = 1;
        int86x(0x21, &r, &r, &s);
    } while (!r.x.cflag);
    r.x.ax = 0x71A1; r.x.bx = handle;
    int86(0x21, &r, &r);
}

static void command(const char *line)
{
    static char tail[160];
    sprintf(tail, "/C %s", line);
    spawnl(P_WAIT, getenv("COMSPEC"), "COMMAND", tail, NULL);
}

/* What the DOS devices send through the BIOS, which these take in place of
   the BIOS so that no printer or modem has to answer. */
static unsigned char sent[2][200];
static unsigned count[2];

static void __interrupt __far serial(union INTPACK r)
{
    if (r.h.ah == 1 && count[0] < 200) sent[0][count[0]++] = r.h.al;
    if (r.h.ah == 2) { r.h.ah = 0x80; return; }
    r.h.ah = 0x60; r.h.al = 0x30;
}

static void __interrupt __far printer(union INTPACK r)
{
    if (r.h.ah == 0 && count[1] < 200) sent[1][count[1]++] = r.h.al;
    r.h.ah = 0x90;
}

static void show_sent(FILE *out, const char *name, int which)
{
    unsigned i;
    if (!count[which]) return;
    fprintf(out, "%s:", name);
    for (i = 0; i < count[which]; i++)
        fprintf(out, sent[which][i] < 32 ? "<%02X>" : "%c", sent[which][i]);
    fprintf(out, "\n");
}

/* The screen's rows that aren't empty. */
static void show_screen(FILE *out)
{
    unsigned char __far *cell = MK_FP(0xB800, 0);
    int row, col, end;
    for (row = 0; row < 25; row++) {
        for (end = 80; end; end--) {
            unsigned char c = cell[(row * 80 + end - 1) * 2];
            if (c != 0 && c != 32) break;
        }
        if (!end) continue;
        fprintf(out, "CON:");
        for (col = 0; col < end; col++) {
            unsigned char c = cell[(row * 80 + col) * 2];
            fprintf(out, c < 32 ? "<%02X>" : "%c", c);
        }
        fprintf(out, "\n");
    }
}

static void clear_screen(void)
{
    union REGS r;
    r.x.ax = 3;
    int86(0x10, &r, &r);
}

/* A line of LINES.TXT that starts with '@' sets up the next line:
     @N        questions are answered with N
     @ASK      COPYCMD isn't set, so that COPY may ask
     @BAT      the line runs from a batch file
     @EOF      files with an end of file mark (1Ah) in them, too
     @EMPTY    a file without contents, too
     @LONG     files whose 8.3 names differ more from the long ones, too
     @H NAME, @S NAME, @R NAME
               the file is hidden, a system file or read-only */
static void put(const char *name, const char *text)
{
    FILE *f = fopen("C:\\PRB\\T.TMP", "wb");
    char line[120];
    fputs(text, f); fclose(f);
    sprintf(line, "COPY /B C:\\PRB\\T.TMP \"%s\" >NUL", name);
    command(line);
}

static int answer_no, by_batch;

static void set_up(const char *line)
{
    if (!strcmp(line, "@N")) answer_no = 1;
    else if (!strcmp(line, "@ASK")) putenv("COPYCMD=");
    else if (!strcmp(line, "@BAT")) by_batch = 1;
    else if (!strcmp(line, "@EOF")) {
        put("MID.TXT", "one\r\n\x1Atwo\r\n");
        put("END.TXT", "end\r\n\x1A");
        put("ONE.DAT", "bin\x1A" "ary\r\n");
    } else if (!strcmp(line, "@EMPTY")) fclose(fopen("EMPTY.TXT", "wb"));
    else if (!strcmp(line, "@LONG")) {
        put("My.Old.File.txt", "dots\r\n");
        put("LongerName.text", "longer\r\n");
    } else _dos_setfileattr(line + 3, line[1] == 'H' ? _A_HIDDEN : line[1] == 'S' ? _A_SYSTEM : _A_RDONLY);
}

int main(void)
{
    static char lines[30000], setup[2000];
    void (__interrupt __far *old14)(); void (__interrupt __far *old17)();
    char *line, *next, *first, *end, dir[40]; int n = 0, h, in0, out1, out2; FILE *f, *out;
    f = fopen("C:\\PRB\\LINES.TXT", "rb");
    lines[fread(lines, 1, sizeof lines - 1, f)] = 0;
    fclose(f);
    remove(LOG);
    old14 = _dos_getvect(0x14); old17 = _dos_getvect(0x17);
    _dos_setvect(0x14, serial); _dos_setvect(0x17, printer);
    for (line = lines; *line; line = next) {
        for (first = line; *line == '@'; line = strstr(line, "\r\n") + 2);
        next = strstr(line, "\r\n");
        *next = 0; next += 2;
        sprintf(dir, "C:\\PRB\\W%03d", ++n);
        mkdir(dir); chdir(dir);
        putenv("COPYCMD=/Y"); /* no question before it writes over a file */
        answer_no = by_batch = 0;
        command("C:\\PRB\\FILES.BAT");
        out = fopen(LOG, "ab"); setvbuf(out, NULL, _IOFBF, 512);
        fprintf(out, "[%d] %s\n", n, line);
        for (; first < line; first = end + 2) {
            end = strstr(first, "\r\n");
            *end = 0;
            fprintf(out, "%s\n", first);
            set_up(first);
        }
        fclose(out);
        h = open(LOG, O_WRONLY | O_APPEND | O_BINARY);
        lseek(h, 0L, SEEK_END);
        /* A question is answered with Y, or N. */
        f = fopen("C:\\PRB\\YES.TXT", "wb");
        for (in0 = 0; in0 < 20; in0++) fprintf(f, answer_no ? "N\r\n" : "Y\r\n");
        fclose(f);
        in0 = dup(0);
        out1 = dup(1); out2 = dup(2);
        dup2(h, 1); dup2(h, 2); close(h);
        h = open("C:\\PRB\\YES.TXT", O_RDONLY | O_BINARY);
        dup2(h, 0); close(h);
        clear_screen(); count[0] = count[1] = 0;
        if (by_batch) {
            f = fopen("C:\\PRB\\T.BAT", "wb");
            fprintf(f, "@ECHO OFF\r\n%s\r\n", line); fclose(f);
            command("C:\\PRB\\T.BAT");
        } else command(line);
        dup2(in0, 0); close(in0);
        dup2(out1, 1); dup2(out2, 2); close(out1); close(out2);
        out = fopen(LOG, "ab");
        show_screen(out);
        show_sent(out, "COM1", 0); show_sent(out, "LPT1", 1);
        fprintf(out, "---\n"); list(out, dir, ""); fclose(out);
        chdir("C:\\PRB");
    }
    _dos_setvect(0x14, old14); _dos_setvect(0x17, old17);
    out = fopen(LOG, "ab"); fprintf(out, "done\n"); fclose(out);
    return 0;
}
