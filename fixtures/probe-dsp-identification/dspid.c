/* When the answers of the Sound Blaster's DSP command E2h (DMA
 * identification) start over. The card is at port 220h with 8-bit DMA
 * channel 1. Each E2h call has the card write one byte to memory by DMA.
 * 76h and 27h are the parameters that Creative's CT_VOICE.DRV sends. */
#include <conio.h>
#include <dos.h>
#include <stdio.h>

static unsigned char buffer[4];

static int put(int value)
{
    unsigned i;
    for (i = 0; i < 0xFFFF; ++i)
        if (!(inp(0x22C) & 0x80)) {
            outp(0x22C, value);
            return 1;
        }
    return 0;
}

static int get(void)
{
    unsigned i;
    for (i = 0; i < 0xFFFF; ++i)
        if (inp(0x22E) & 0x80)
            return inp(0x22A);
    return -1;
}

static int reset(void)
{
    outp(0x226, 1);
    delay(1);
    outp(0x226, 0);
    return get();
}

/* E2h with `value`: the byte the card wrote, or -1 without a transfer. */
static int identify(int value)
{
    unsigned long at = ((unsigned long)FP_SEG(buffer) << 4) + FP_OFF(buffer);
    unsigned char far *byte = MK_FP((unsigned)(at >> 4), (unsigned)(at & 15));
    unsigned i;
    *byte = 0;
    outp(0x0A, 5);
    inp(0x08);
    outp(0x0C, 0);
    outp(0x0B, 0x45);
    outp(0x02, (int)(at & 0xFF));
    outp(0x02, (int)(at >> 8 & 0xFF));
    outp(0x83, (int)(at >> 16));
    outp(0x03, 0);
    outp(0x03, 0);
    outp(0x0A, 1);
    if (!put(0xE2) || !put(value))
        return -1;
    for (i = 0; i < 200; ++i) {
        if (inp(0x08) & 2)
            return *byte;
        delay(1);
    }
    return -1;
}

static void pair(FILE *f, const char *what, int a, int b)
{
    int x = identify(a), y = identify(b);
    fprintf(f, "%s: %02X gives %02X, %02X gives %02X\n", what, a, x & 0xFFFF, b, y & 0xFFFF);
}

int main(void)
{
    FILE *f = fopen("A:\\DSPID.TXT", "w");
    int major;
    fprintf(f, "a reset answers %02X\n", reset() & 0xFFFF);
    put(0xE1);
    major = get();
    fprintf(f, "DSP version %d.%02d\n", major, get());
    pair(f, "after a reset", 0x76, 0x27);
    pair(f, "with none", 0x76, 0x27);
    reset();
    pair(f, "after a reset", 0x76, 0x27);
    reset();
    pair(f, "after a reset", 0xA5, 0x5A);
    pair(f, "with none", 0xA5, 0x5A);
    outp(0x224, 0);
    outp(0x225, 0);
    pair(f, "after a mixer reset", 0x76, 0x27);
    reset();
    fprintf(f, "after a reset: 76 gives %02X\n", identify(0x76) & 0xFFFF);
    reset();
    pair(f, "after a reset", 0x76, 0x27);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
