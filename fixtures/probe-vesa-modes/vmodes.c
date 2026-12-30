/* VMODES.EXE [W H FRAMES]: lists the VESA BIOS's modes in VMODES.TXT, and
 * for each mode of W by H (1920 by 1080 without arguments) flips FRAMES
 * times (120) between two pages of the linear frame buffer. Each page is
 * filled whole, with a white frame around it and a bar that moves. Then it
 * sets the mode again with banks and its memory kept, writes the last pixel
 * of the second page through them, and reads it back through the frame
 * buffer. Build it with build.cmd. */
#include <conio.h>
#include <i86.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned long u32;

/* The register block of DPMI function 0300h. */
struct rm {
    u32 edi, esi, ebp, zero, ebx, edx, ecx, eax;
    u16 flags, es, ds, fs, gs, ip, cs, sp, ss;
};

static u16 seg;
static u8 *buf;
static FILE *out;

static u16 int10(u16 ax, u16 bx, u16 cx, u16 dx, struct rm *r)
{
    union REGS regs;
    struct SREGS sregs;
    memset(r, 0, sizeof *r);
    r->eax = ax;
    r->ebx = bx;
    r->ecx = cx;
    r->edx = dx;
    r->es = seg;
    memset(&regs, 0, sizeof regs);
    segread(&sregs);
    regs.x.eax = 0x0300;
    regs.x.ebx = 0x10;
    regs.x.edi = (u32)r;
    int386x(0x31, &regs, &regs, &sregs);
    return (u16)r->eax;
}

static u8 *map(u32 at, u32 size)
{
    union REGS regs;
    memset(&regs, 0, sizeof regs);
    regs.w.ax = 0x0800;
    regs.w.bx = (u16)(at >> 16);
    regs.w.cx = (u16)at;
    regs.w.si = (u16)(size >> 16);
    regs.w.di = (u16)size;
    int386(0x31, &regs, &regs);
    if (regs.x.cflag)
        return NULL;
    return (u8 *)((u32)regs.w.bx << 16 | regs.w.cx);
}

static void show(u16 number, u32 frames)
{
    struct rm r, r2;
    u16 pitch = *(u16 *)(buf + 16), w = *(u16 *)(buf + 18);
    u16 h = *(u16 *)(buf + 20), ax;
    u8 bpp = buf[25], pages = buf[29];
    u32 base = *(u32 *)(buf + 40), size = (u32)pitch * h, i, y, last;
    u32 bytes = (bpp + 7) / 8, start = 0;
    u8 *lfb = map(base, size * (pages ? 2 : 1));

    ax = int10(0x4F02, number | 0x4000, 0, 0, &r);
    if (ax != 0x004F || !lfb) {
        fprintf(out, "  set %04X, frame buffer %p\n", ax, lfb);
        return;
    }
    for (i = 0; i < frames; i++) {
        u32 page = pages ? i & 1 : 0;
        u8 *to = lfb + page * size;
        for (y = 0; y < h; y++) {
            u32 shade = (y * 255 / h) * 0x01010101;
            u8 *row = to + y * pitch;
            u32 bar = (i * 8) % (w - 32);
            memset(row, y == 0 || y == h - 1 ? 0xFF : (int)(shade & 0xFF),
                   (u32)w * bytes);
            memset(row, 0xFF, bytes);
            memset(row + (w - 1) * bytes, 0xFF, bytes);
            memset(row + bar * bytes, 0xFF, 32 * bytes);
        }
        ax = int10(0x4F07, 0x0080, 0, (u16)(page * h), &r);
        if (ax != 0x004F && start == 0)
            start = ax;
    }
    last = size * (pages ? 2 : 1) - pitch + (u32)w * bytes - 1;
    lfb[last] = 0;
    /* The banks are only there without the frame buffer (VBE 2.0, 4.8). */
    int10(0x4F02, number | 0x8000, 0, 0, &r);
    int10(0x4F05, 0, 0, (u16)(last >> 16), &r);
    *(u8 *)(0xA0000 + (last & 0xFFFF)) = 0x5A;
    int10(0x4F03, 0, 0, 0, &r);
    int10(0x4F02, number | 0xC000, 0, 0, &r2);
    fprintf(out, "  mode %04X, flips %s, bank %lu %s\n", (u16)r.ebx,
            start ? "failed" : "ok", last >> 16,
            lfb[last] == 0x5A ? "ok" : "failed");
}

int main(int argc, char **argv)
{
    static u16 modes[256];
    struct rm r;
    union REGS regs;
    u16 w = argc > 2 ? atoi(argv[1]) : 1920, h = argc > 2 ? atoi(argv[2]) : 1080;
    u32 frames = argc > 3 ? atoi(argv[3]) : 120, far_list;
    int n = 0, i;
    u16 *list;

    memset(&regs, 0, sizeof regs);
    regs.w.ax = 0x0100;
    regs.w.bx = 64;
    int386(0x31, &regs, &regs);
    seg = regs.w.ax;
    buf = (u8 *)((u32)seg << 4);
    out = fopen("VMODES.TXT", "w");
    memcpy(buf, "VBE2", 4);
    int10(0x4F00, 0, 0, 0, &r);
    fprintf(out, "VBE %04X, %u blocks of 64 KB\n", *(u16 *)(buf + 4),
            *(u16 *)(buf + 18));
    far_list = *(u32 *)(buf + 14);
    list = (u16 *)((far_list >> 16 << 4) + (far_list & 0xFFFF));
    while (n < 255 && list[n] != 0xFFFF) {
        modes[n] = list[n];
        n++;
    }
    for (i = 0; i < n; i++) {
        memset(buf, 0, 256);
        if (int10(0x4F01, 0, modes[i], 0, &r) != 0x004F)
            continue;
        fprintf(out, "%04X %ux%u %u bits, pitch %u, pages %u\n", modes[i],
                *(u16 *)(buf + 18), *(u16 *)(buf + 20), buf[25],
                *(u16 *)(buf + 16), buf[29] + 1);
        if (*(u16 *)(buf + 18) == w && *(u16 *)(buf + 20) == h)
            show(modes[i], frames);
        fflush(out);
    }
    fprintf(out, "done\n");
    fclose(out);
    regs.w.ax = 3;
    int386(0x10, &regs, &regs);
    return 0;
}
