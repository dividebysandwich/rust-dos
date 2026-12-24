/* VOLDOS.EXE: DOS's two calls for a volume's serial number, and the
 * long file names' call for a volume's information, on C: and D:.
 * With an argument it ends the log itself, for a run in plain DOS. */
#include <dos.h>
#include <i86.h>
#include <stdio.h>
#include <string.h>

#pragma pack(1)
struct media { unsigned level; unsigned long serial; char label[11]; char fs[8]; } media;

int main(int count, char **args)
{
    FILE *out = fopen("C:\\VOL.TXT", "ab");
    union REGS r;
    struct SREGS s;
    int drive, call;

    (void)args;
    for (drive = 3; drive <= 4; drive++) {
        static char root[] = "C:\\", fs[32];
        root[0] = drive + 64;
        memset(fs, 0, sizeof fs);
        segread(&s);
        r.x.ax = 0x71A0;
        r.x.bx = 0;
        r.x.cx = sizeof fs;
        r.x.dx = FP_OFF(root);
        r.x.di = FP_OFF(fs);
        r.x.cflag = 1;
        s.ds = FP_SEG(root);
        s.es = FP_SEG(fs);
        intdosx(&r, &r, &s);
        fprintf(out, "DOS %c: 71A0h: carry %u AX %04X, flags %04X longest name %u path %u [%s]\r\n",
            drive + 64, r.x.cflag, r.x.ax, r.x.bx, r.x.cx, r.x.dx, fs);
    }
    for (drive = 3; drive <= 4; drive++)
        for (call = 0; call < 2; call++) {
            memset(&media, 0, sizeof media);
            segread(&s);
            r.x.ax = call ? 0x6900 : 0x440D;
            r.x.bx = drive;
            r.x.cx = 0x0866;
            r.x.dx = FP_OFF(&media);
            s.ds = FP_SEG(&media);
            intdosx(&r, &r, &s);
            fprintf(out, "DOS %c: %s: carry %u AX %04X, level %u serial %08lX [%.11s] [%.8s]\r\n",
                drive + 64, call ? "6900h" : "440Dh/0866h", r.x.cflag, r.x.ax,
                media.level, media.serial, media.label, media.fs);
        }
    if (count > 1) fprintf(out, "done\r\n");
    fclose(out);
    return 0;
}
