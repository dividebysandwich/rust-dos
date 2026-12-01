/* What iccvid.dll does with a Cinepak stream of 8 bits (issue 681).
 *
 * Loads CVREAL.DLL (a copy of Windows 98 SE's iccvid.dll), opens it
 * through its DriverProc for decompression and, for an input format of
 * 8 bits with a palette and one of 24 bits, asks ICM_DECOMPRESS_QUERY,
 * GET_FORMAT and GET_PALETTE, then decodes two frames (one of grey
 * codebooks, one of colour codebooks) to 24 and to 8 bits. Everything
 * goes to C:\P681.TXT, which is win98-cinepak-8bit.txt here, with LF
 * line ends. The tests of src/win32/vfw/codec.rs read that file.
 *
 * The 8-bit format's palette has 256 colours, none of them grey (red i,
 * green 255 - i, blue 7 i), so a pixel that took its colour from the
 * palette would show it.
 *
 * Built with Open Watcom 2.0 beta (2026-10-01): wcl386 -bt=nt -l=nt
 * p681.c, which gave P681.EXE of XXH3-128
 * 577b937121f9d78a85eac61b43934e14 (this copy's header comment was
 * written afterwards). It ran on the emulator's built-in Windows 98 SE,
 * not on real Windows: the emulator loads the DLL and runs its code on
 * the emulated CPU, and gives it the emulator's own KERNEL32, USER32,
 * GDI32 and WINMM. The DLL imports from them only memory, profile,
 * string, palette and dialog functions, so the decoding, the dither and
 * the answers are its own code's. The static colours (the first and last ten) of the palettes come from the
 * emulator's GetSystemPaletteEntries. The DLL is Radius' iccvid.dll of
 * Windows 98 SE, file version 1.10.0.6, XXH3-128
 * 866a21076dc1e732e091fdec2f58ed6d, and isn't committed.
 */
#include <windows.h>
#include <mmsystem.h>
#include <vfw.h>
#include <stdio.h>
#include <string.h>

typedef LRESULT(WINAPI *DRVPROC)(DWORD, HDRVR, UINT, LPARAM, LPARAM);

static FILE *out;
static DRVPROC proc;
static DWORD id;

#define W 16
#define H 4

typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} INFO;

static INFO in8, in24, o;
static BYTE frame[512];
static int frame_len;
static BYTE pixels[W * H * 4 + 64];

static void put24(BYTE *p, DWORD v)
{
    p[0] = (BYTE)(v >> 16);
    p[1] = (BYTE)(v >> 8);
    p[2] = (BYTE)v;
}

/* One strip of W by H, a V1 codebook chunk `id` of `n` entries
 * `entry` bytes each, then a 0x32 chunk: block k takes entry k. */
static void make_frame(BYTE cb_id, const BYTE *book, int n, int entry)
{
    BYTE *p = frame;
    int strip, cb, blocks = W / 4;
    int i;
    cb = 4 + n * entry;
    strip = 12 + cb + 4 + blocks;
    frame_len = 10 + strip;
    p[0] = 0;
    put24(p + 1, frame_len);
    p[4] = 0; p[5] = W; p[6] = 0; p[7] = H; p[8] = 0; p[9] = 1;
    p += 10;
    p[0] = 0x10;
    put24(p + 1, strip);
    p[4] = 0; p[5] = 0; p[6] = 0; p[7] = 0;
    p[8] = 0; p[9] = H; p[10] = 0; p[11] = W;
    p += 12;
    p[0] = cb_id;
    put24(p + 1, cb);
    memcpy(p + 4, book, n * entry);
    p += cb;
    p[0] = 0x32;
    put24(p + 1, 4 + blocks);
    for (i = 0; i < blocks; i++)
        p[4 + i] = (BYTE)i;
}

static void header(BITMAPINFOHEADER *h, WORD bits, DWORD comp)
{
    memset(h, 0, sizeof *h);
    h->biSize = sizeof *h;
    h->biWidth = W;
    h->biHeight = H;
    h->biPlanes = 1;
    h->biBitCount = bits;
    h->biCompression = comp;
    h->biSizeImage = bits == 8 && comp == BI_RGB ? W * H : W * H * 3;
}

static void show_info(const char *what, INFO *i)
{
    int k, n = i->h.biBitCount <= 8 ? (i->h.biClrUsed ? i->h.biClrUsed : 256) : 0;
    fprintf(out, "%s: size %lu %ldx%ld bits %u comp %08lx image %lu used %lu\n",
            what, i->h.biSize, i->h.biWidth, i->h.biHeight, i->h.biBitCount,
            i->h.biCompression, i->h.biSizeImage, i->h.biClrUsed);
    for (k = 0; k < n && k < 256; k++) {
        if (k % 8 == 0)
            fprintf(out, "  pal %3d:", k);
        fprintf(out, " %02x%02x%02x", i->c[k].rgbRed, i->c[k].rgbGreen, i->c[k].rgbBlue);
        if (k % 8 == 7)
            fprintf(out, "\n");
    }
}

static void decode(const char *what, INFO *in, WORD bits)
{
    ICDECOMPRESS d;
    LRESULT r;
    int x, y, stride;
    memset(&o, 0x5A, sizeof o);
    header(&o.h, bits, BI_RGB);
    if (bits == 8) {
        memcpy(o.c, in->c, sizeof o.c);
        o.h.biClrUsed = 0;
    }
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_QUERY, (LPARAM)in, (LPARAM)&o);
    fprintf(out, "%s to %u: query %ld\n", what, bits, (long)r);
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_BEGIN, (LPARAM)in, (LPARAM)&o);
    fprintf(out, "  begin %ld\n", (long)r);
    memset(pixels, 0xEE, sizeof pixels);
    memset(&d, 0, sizeof d);
    d.lpbiInput = &in->h;
    d.lpInput = frame;
    d.lpbiOutput = &o.h;
    d.lpOutput = pixels;
    in->h.biSizeImage = frame_len;
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS, (LPARAM)&d, sizeof d);
    fprintf(out, "  decompress %ld\n", (long)r);
    stride = bits == 8 ? W : W * 3;
    for (y = 0; y < H; y++) {
        fprintf(out, "  row %d:", y);
        for (x = 0; x < stride; x++) {
            if (bits == 24 && x % 3 == 0)
                fprintf(out, " ");
            fprintf(out, bits == 8 ? " %3u" : "%02x", pixels[y * stride + x]);
        }
        fprintf(out, "\n");
    }
    proc(id, (HDRVR)1, ICM_DECOMPRESS_END, 0, 0);
}

static void formats(const char *what, INFO *in)
{
    LRESULT r;
    WORD bits[3] = {8, 16, 24};
    int k;
    for (k = 0; k < 3; k++) {
        memset(&o, 0, sizeof o);
        header(&o.h, bits[k], BI_RGB);
        r = proc(id, (HDRVR)1, ICM_DECOMPRESS_QUERY, (LPARAM)in, (LPARAM)&o);
        fprintf(out, "%s: query to %u bits %ld\n", what, bits[k], (long)r);
    }
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_QUERY, (LPARAM)in, 0);
    fprintf(out, "%s: query, no output %ld\n", what, (long)r);
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_GET_FORMAT, (LPARAM)in, 0);
    fprintf(out, "%s: get_format size %ld\n", what, (long)r);
    memset(&o, 0x5A, sizeof o);
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_GET_FORMAT, (LPARAM)in, (LPARAM)&o);
    fprintf(out, "%s: get_format %ld\n", what, (long)r);
    show_info("  format", &o);
    memset(&o, 0x5A, sizeof o);
    header(&o.h, 8, BI_RGB);
    r = proc(id, (HDRVR)1, ICM_DECOMPRESS_GET_PALETTE, (LPARAM)in, (LPARAM)&o);
    fprintf(out, "%s: get_palette %ld\n", what, (long)r);
    show_info("  palette", &o);
}

int main(void)
{
    HMODULE m;
    ICOPEN op;
    int k;
    /* Grey V1 entries 0..3: four samples each. */
    static BYTE grey[16] = {
        5, 17, 40, 41,
        100, 101, 102, 103,
        200, 201, 250, 255,
        0, 64, 128, 192,
    };
    /* Colour V1 entries: four luma samples, then u and v. */
    static BYTE colour[24] = {
        5, 17, 40, 41, 0, 0,
        100, 101, 102, 103, 0x20, 0xE0,
        200, 201, 250, 255, 0xC0, 0x30,
        0, 64, 128, 192, 0x7F, 0x80,
    };
    out = fopen("C:\\P681.TXT", "w");
    m = LoadLibrary("CVREAL.DLL");
    fprintf(out, "module %p\n", (void *)m);
    proc = (DRVPROC)GetProcAddress(m, "DriverProc");
    fprintf(out, "proc %p\n", (void *)proc);
    if (!proc)
        goto done;
    fprintf(out, "load %ld\n", (long)proc(0, (HDRVR)1, DRV_LOAD, 0, 0));
    fprintf(out, "enable %ld\n", (long)proc(0, (HDRVR)1, DRV_ENABLE, 0, 0));
    memset(&op, 0, sizeof op);
    op.dwSize = sizeof op;
    op.fccType = mmioFOURCC('v', 'i', 'd', 'c');
    op.fccHandler = mmioFOURCC('c', 'v', 'i', 'd');
    op.dwFlags = ICMODE_DECOMPRESS;
    id = (DWORD)proc(0, (HDRVR)1, DRV_OPEN, 0, (LPARAM)&op);
    fprintf(out, "open %lx error %ld\n", id, (long)op.dwError);

    header(&in8.h, 8, mmioFOURCC('c', 'v', 'i', 'd'));
    in8.h.biClrUsed = 256;
    for (k = 0; k < 256; k++) {
        in8.c[k].rgbRed = (BYTE)k;
        in8.c[k].rgbGreen = (BYTE)(255 - k);
        in8.c[k].rgbBlue = (BYTE)(k * 7);
        in8.c[k].rgbReserved = 0;
    }
    header(&in24.h, 24, mmioFOURCC('c', 'v', 'i', 'd'));

    formats("in8", &in8);
    formats("in24", &in24);

    make_frame(0x26, grey, 4, 4);
    decode("in8 grey", &in8, 24);
    decode("in8 grey", &in8, 8);
    decode("in24 grey", &in24, 24);
    make_frame(0x22, colour, 4, 6);
    decode("in8 colour", &in8, 24);
    decode("in8 colour", &in8, 8);
    decode("in24 colour", &in24, 24);
done:
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
