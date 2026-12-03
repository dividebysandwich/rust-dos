/* CLS probe (issue 2792): what MS-DOS 6.22's COMMAND.COM leaves in video
 * memory when CLS runs in a text or graphics mode.
 *
 *   CLSPROBE S MODE    set video mode MODE (hex) through INT 10h AH=00h,
 *                      fill its memory with a pattern, put the cursor at
 *                      row 5, column 10, and exit without a mode change
 *   CLSPROBE D MODE    append to R.TXT in the current directory: the mode,
 *                      columns and page INT 10h AH=0Fh gives, the BIOS
 *                      data's rows (0484h), columns (044Ah) and cursor
 *                      (0450h), and the memory as runs of equal bytes
 *
 * MODE 50 is mode 3 with the 8x8 font (INT 10h AX=1112h), 50 rows.
 *
 * A batch file runs S, then CLS, then D. The patterns:
 *   text modes (0-3, 7, 50): every cell 'X' (58h) in 1Eh, the cursor's
 *     cell in 4Fh, over B800:0000-3FFF (B000:0000-0FFF for mode 7)
 *   modes 4-6: 5Ah over B800:0000-3FFF
 *   modes 0Dh-13h: 5Ah over A000:0000-FFFF (in planar modes, plane 0 is
 *     the one D reads)
 * so a byte that CLS wrote stands out from the runs of the pattern. S
 * also sets the background or border colour to 1 (INT 10h AH=0Bh BX=0001,
 * modes 0-6 and 50) and in the graphics modes the DAC's colour 0 to
 * 2Ah/15h/3Fh (AX=1010h), which a mode set puts back. D gives the DAC's
 * colour 0 (AX=1015h), the BIOS data's CGA palette register (0466h), and
 * AL of ANSI.SYS's installation check (INT 2Fh AX=1A00h: FFh when it is
 * loaded).
 *
 * Build (OpenWatcom, 16-bit DOS, small model):
 *   wcl -bt=dos -ms -0 -os clsprobe.c
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <dos.h>
#include <i86.h>

static unsigned char far *bda(unsigned off)
{
    return (unsigned char far *)MK_FP(0x40, off);
}

static void set_mode(unsigned mode)
{
    union REGS r;
    r.x.ax = mode == 0x50 ? 3 : mode & 0xFF;
    int86(0x10, &r, &r);
    if (mode == 0x50) {
        r.x.ax = 0x1112;
        r.h.bl = 0;
        int86(0x10, &r, &r);
    }
}

static void set_cursor(int row, int col)
{
    union REGS r;
    r.h.ah = 2;
    r.h.bh = *bda(0x62);
    r.h.dh = (unsigned char)row;
    r.h.dl = (unsigned char)col;
    int86(0x10, &r, &r);
}

/* The segment and size of the memory to fill and dump. */
static void region(unsigned mode, unsigned *seg, unsigned long *size)
{
    if (mode >= 0x0D && mode != 0x50) {
        *seg = 0xA000;
        *size = 0x10000UL;
    } else if (mode == 7) {
        *seg = 0xB000;
        *size = 0x1000UL;
    } else {
        *seg = 0xB800;
        *size = 0x4000UL;
    }
}

static int is_text(unsigned mode)
{
    return mode <= 3 || mode == 7 || mode == 0x50;
}

static void setup(unsigned mode)
{
    unsigned seg;
    unsigned long size, i;
    unsigned cols;
    union REGS r;
    set_mode(mode);
    region(mode, &seg, &size);
    if (mode <= 6 || mode == 0x50) {
        r.h.ah = 0x0B;
        r.x.bx = 0x0001;
        int86(0x10, &r, &r);
    }
    if (is_text(mode)) {
        cols = *(unsigned far *)bda(0x4A);
        for (i = 0; i < size; i += 2) {
            unsigned char far *p = (unsigned char far *)MK_FP(seg, (unsigned)i);
            p[0] = 'X';
            p[1] = 0x1E;
        }
        /* The cursor's cell, row 5 column 10, in 4Fh. */
        *((unsigned char far *)MK_FP(seg, (5 * cols + 10) * 2 + 1)) = 0x4F;
    } else {
        for (i = 0; i < size; i++) {
            *((unsigned char far *)MK_FP(seg, (unsigned)i)) = 0x5A;
        }
        r.x.ax = 0x1010;
        r.x.bx = 0;
        r.h.dh = 0x2A;
        r.h.ch = 0x15;
        r.h.cl = 0x3F;
        int86(0x10, &r, &r);
    }
    set_cursor(5, 10);
}

static void dump(unsigned mode)
{
    union REGS r;
    unsigned seg;
    unsigned long size, i, start;
    unsigned char rows, cur_row, cur_col, page;
    unsigned cols;
    unsigned char dac_r, dac_g, dac_b, cga, ansi;
    FILE *out;
    /* Read all of it before writing anything. */
    r.x.ax = 0x1015;
    r.x.bx = 0;
    int86(0x10, &r, &r);
    dac_r = r.h.dh;
    dac_g = r.h.ch;
    dac_b = r.h.cl;
    cga = *bda(0x66);
    r.x.ax = 0x1A00;
    int86(0x2F, &r, &r);
    ansi = r.h.al;
    r.h.ah = 0x0F;
    int86(0x10, &r, &r);
    rows = *bda(0x84);
    cols = *(unsigned far *)bda(0x4A);
    page = *bda(0x62);
    cur_col = *bda(0x50 + 2 * page);
    cur_row = *bda(0x51 + 2 * page);
    out = fopen("R.TXT", "a");
    if (!out) {
        return;
    }
    fprintf(out, "== mode %02X: AH=0Fh AL=%02X AH=%02X BH=%02X;"
            " BDA rows-1=%u cols=%u page=%u cursor row=%u col=%u\n",
            mode, r.h.al, r.h.ah, r.h.bh, rows, cols, page, cur_row, cur_col);
    fprintf(out, "  DAC 0 = %02X/%02X/%02X, BDA 0466h = %02X,"
            " INT 2Fh AX=1A00h AL=%02X\n", dac_r, dac_g, dac_b, cga, ansi);
    region(mode, &seg, &size);
    start = 0;
    if (is_text(mode)) {
        /* Runs of equal cells (character and attribute). */
        unsigned far *w = (unsigned far *)MK_FP(seg, 0);
        unsigned long n = size / 2;
        for (i = 1; i <= n; i++) {
            if (i == n || w[(unsigned)i] != w[(unsigned)start]) {
                fprintf(out, "  %04lX-%04lX cell %02X/%02X x%lu\n",
                        start * 2, i * 2 - 1, w[(unsigned)start] & 0xFF,
                        w[(unsigned)start] >> 8, i - start);
                start = i;
            }
        }
    } else {
        unsigned char far *b = (unsigned char far *)MK_FP(seg, 0);
        for (i = 1; i <= size; i++) {
            if (i == size || b[(unsigned)i] != b[(unsigned)start]) {
                fprintf(out, "  %04lX-%04lX byte %02X x%lu\n", start,
                        i - 1, b[(unsigned)start], i - start);
                start = i;
            }
        }
    }
    fclose(out);
}

int main(int argc, char **argv)
{
    unsigned mode;
    if (argc < 3) {
        return 1;
    }
    mode = (unsigned)strtoul(argv[2], NULL, 16);
    if (argv[1][0] == 'S') {
        setup(mode);
    } else {
        dump(mode);
    }
    return 0;
}
