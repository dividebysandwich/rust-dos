/* Runs the lines of LINES.TXT with COMMAND.COM /C, each in a new folder
   with the same files, and logs what it printed (errors too) and the files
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

int main(void)
{
    static char lines[40000], setup[2000];
    char *line, *next, dir[40]; int n = 0, h, in0, out1, out2; FILE *f, *out;
    f = fopen("C:\\PRB\\LINES.TXT", "rb");
    lines[fread(lines, 1, sizeof lines - 1, f)] = 0;
    fclose(f);
    putenv("COPYCMD=/Y"); /* no question before it writes over a file */
    remove(LOG);
    for (line = lines; *line; line = next) {
        next = strstr(line, "\r\n");
        *next = 0; next += 2;
        sprintf(dir, "C:\\PRB\\W%03d", ++n);
        mkdir(dir); chdir(dir);
        command("C:\\PRB\\FILES.BAT");
        out = fopen(LOG, "ab"); setvbuf(out, NULL, _IOFBF, 512);
        fprintf(out, "[%d] %s\n", n, line); fclose(out);
        h = open(LOG, O_WRONLY | O_APPEND | O_BINARY);
        lseek(h, 0L, SEEK_END);
        /* A question is answered with Y. */
        f = fopen("C:\\PRB\\YES.TXT", "wb");
        for (in0 = 0; in0 < 20; in0++) fprintf(f, "Y\r\n");
        fclose(f);
        in0 = dup(0);
        out1 = dup(1); out2 = dup(2);
        dup2(h, 1); dup2(h, 2); close(h);
        h = open("C:\\PRB\\YES.TXT", O_RDONLY | O_BINARY);
        dup2(h, 0); close(h);
        command(line);
        dup2(in0, 0); close(in0);
        dup2(out1, 1); dup2(out2, 2); close(out1); close(out2);
        out = fopen(LOG, "ab");
        fprintf(out, "---\n"); list(out, dir, ""); fclose(out);
        chdir("C:\\PRB");
    }
    out = fopen(LOG, "ab"); fprintf(out, "done\n"); fclose(out);
    return 0;
}
