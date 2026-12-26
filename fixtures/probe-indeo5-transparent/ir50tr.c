/* ir50tr.c: what Indeo 5's codec writes for the transparent pixels of a
 * frame. It decodes frames of 64 by 64, made for this probe, through
 * ICSendMessage. In the frames `colour` and `no_colour` the left 24 pixels
 * of each row are transparent, and the stream's transparency colour is red
 * 200, green 40 and blue 90, or it has none. `inter` depends on the frame
 * before it, changes nothing but the mask, and has the right 24 pixels
 * transparent. Each case (`cases`) opens a decompressor of its own. After
 * them come YUV outputs, and the index in 8 bits for 128 transparency
 * colours, in the codec's own palette and in four it was given. The log is
 * argv[1], or C:\IR50TR.TXT. README.md says what each line holds. */
#include <windows.h>
#include <vfw.h>
#include <stdio.h>

#define W 64
#define H 64

static const BYTE colour[] = {
    31, 0, 8, 120, 32, 0, 4, 0, 3, 145, 81, 180, 0, 0, 0, 16, 0, 0, 0, 0, 254, 39, 3, 0, 0,
    222, 123, 239, 189, 247, 222, 123, 239, 189, 247, 49, 92, 6, 137, 97, 141, 18, 67, 129,
    242, 75, 37, 134, 43, 32, 49, 108, 80, 98, 200, 81, 126, 185, 196, 112, 25, 36, 134, 53,
    74, 12, 5, 202, 47, 149, 24, 174, 128, 196, 176, 65, 137, 33, 71, 249, 229, 18, 195, 101,
    144, 24, 214, 40, 49, 20, 40, 191, 84, 98, 184, 2, 18, 195, 6, 37, 134, 28, 229, 151, 75,
    12, 151, 65, 98, 88, 163, 196, 80, 160, 252, 82, 137, 225, 10, 72, 12, 27, 148, 24, 114,
    148, 95, 46, 49, 92, 6, 137, 97, 141, 18, 67, 129, 242, 75, 37, 134, 43, 32, 49, 108, 80,
    98, 200, 81, 126, 185, 196, 112, 25, 36, 134, 53, 74, 12, 5, 202, 47, 149, 24, 174, 128,
    196, 176, 65, 137, 33, 71, 249, 229, 18, 195, 101, 144, 24, 214, 40, 49, 20, 40, 191, 84,
    98, 184, 2, 18, 195, 6, 37, 134, 28, 229, 151, 75, 12, 151, 65, 98, 88, 163, 196, 80, 160,
    252, 82, 137, 225, 10, 72, 12, 27, 148, 24, 114, 148, 95, 46, 0, 0, 254, 155, 0, 0, 0,
    170, 170, 170, 170, 127, 75, 238, 201, 61, 249, 91, 114, 79, 238, 201, 223, 146, 123, 114,
    79, 254, 150, 220, 147, 123, 242, 183, 228, 158, 220, 147, 191, 37, 0, 0, 254, 155, 0, 0,
    0, 170, 170, 170, 170, 247, 228, 158, 252, 45, 185, 39, 247, 228, 111, 201, 61, 185, 39,
    127, 75, 238, 201, 61, 249, 91, 114, 79, 238, 201, 223, 146, 123, 2, 1, 0, 0, 0, 0, 2, 0,
    2, 112, 224, 14, 0, 162, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122,
    242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242,
    232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232,
    201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201,
    163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163,
    39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39,
    143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143,
    158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 1
};
static const BYTE no_colour[] = {
    31, 0, 8, 120, 32, 0, 4, 0, 3, 0, 0, 0, 16, 0, 0, 0, 0, 254, 39, 3, 0, 0, 222, 123, 239,
    189, 247, 222, 123, 239, 189, 247, 49, 92, 6, 137, 97, 141, 18, 67, 129, 242, 75, 37, 134,
    43, 32, 49, 108, 80, 98, 200, 81, 126, 185, 196, 112, 25, 36, 134, 53, 74, 12, 5, 202, 47,
    149, 24, 174, 128, 196, 176, 65, 137, 33, 71, 249, 229, 18, 195, 101, 144, 24, 214, 40,
    49, 20, 40, 191, 84, 98, 184, 2, 18, 195, 6, 37, 134, 28, 229, 151, 75, 12, 151, 65, 98,
    88, 163, 196, 80, 160, 252, 82, 137, 225, 10, 72, 12, 27, 148, 24, 114, 148, 95, 46, 49,
    92, 6, 137, 97, 141, 18, 67, 129, 242, 75, 37, 134, 43, 32, 49, 108, 80, 98, 200, 81, 126,
    185, 196, 112, 25, 36, 134, 53, 74, 12, 5, 202, 47, 149, 24, 174, 128, 196, 176, 65, 137,
    33, 71, 249, 229, 18, 195, 101, 144, 24, 214, 40, 49, 20, 40, 191, 84, 98, 184, 2, 18,
    195, 6, 37, 134, 28, 229, 151, 75, 12, 151, 65, 98, 88, 163, 196, 80, 160, 252, 82, 137,
    225, 10, 72, 12, 27, 148, 24, 114, 148, 95, 46, 0, 0, 254, 155, 0, 0, 0, 170, 170, 170,
    170, 127, 75, 238, 201, 61, 249, 91, 114, 79, 238, 201, 223, 146, 123, 114, 79, 254, 150,
    220, 147, 123, 242, 183, 228, 158, 220, 147, 191, 37, 0, 0, 254, 155, 0, 0, 0, 170, 170,
    170, 170, 247, 228, 158, 252, 45, 185, 39, 247, 228, 111, 201, 61, 185, 39, 127, 75, 238,
    201, 61, 249, 91, 114, 79, 238, 201, 223, 146, 123, 2, 1, 0, 0, 0, 0, 2, 0, 2, 112, 224,
    14, 0, 162, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232,
    201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201,
    163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163,
    39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39,
    143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143,
    158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158,
    60, 122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 163, 39, 143, 158, 60,
    122, 242, 232, 201, 163, 39, 143, 158, 60, 122, 242, 232, 201, 1
};
static const BYTE inter[] = {
    63, 1, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 2, 0, 2, 0, 0, 147, 71, 79, 30, 61, 121, 244, 228,
    209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209,
    147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71,
    79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30,
    61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121,
    244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244,
    228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228,
    209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 147, 71, 79, 30, 61, 121, 244, 228, 209, 1
};

typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} BI8;

/* The palette that SET_PALETTE gives. */
enum { OWN, CUBE };
/* Where the frame goes: the whole output, twice its size, or at (1, 1) of
 * a DIB 4 larger each way. */
enum { WHOLE, TWICE, PLACED };

static const struct {
    const char *name;
    int bits, top_down, palette, place;
} cases[] = {
    {"24 bits", 24, 0, OWN, WHOLE},
    {"24 bits top-down", 24, 1, OWN, WHOLE},
    {"24 bits at (1, 1)", 24, 0, OWN, PLACED},
    {"24 bits twice the size", 24, 0, OWN, TWICE},
    {"16 bits", 16, 0, OWN, WHOLE},
    {"32 bits", 32, 0, OWN, WHOLE},
    {"16 bits top-down", 16, 1, OWN, WHOLE},
    {"16 bits at (1, 1)", 16, 0, OWN, PLACED},
    {"16 bits twice the size", 16, 0, OWN, TWICE},
    {"8 bits", 8, 0, OWN, WHOLE},
    {"8 bits top-down", 8, 1, OWN, WHOLE},
    {"8 bits at (1, 1)", 8, 0, OWN, PLACED},
    {"8 bits twice the size", 8, 0, OWN, TWICE},
    {"8 bits, the cube's palette", 8, 0, CUBE, WHOLE},
};

static FILE *out;
static BYTE pixels[2 * W * 2 * H * 4 + 4096];
static BI8 cube, target;
static BITMAPINFOHEADER source;

/* The file that IV50 opens, and its version. */
static void version(void)
{
    static BYTE info[8192];
    char path[MAX_PATH] = "";
    VS_FIXEDFILEINFO *v;
    UINT n;
    HIC ic = ICOpen(mmioFOURCC('v', 'i', 'd', 'c'), mmioFOURCC('I', 'V', '5', '0'), ICMODE_DECOMPRESS);
    if (GetModuleHandleA("IR50_32.DLL"))
        GetModuleFileNameA(GetModuleHandleA("IR50_32.DLL"), path, sizeof path);
    fprintf(out, "Windows %08lx, IV50 opens %s", GetVersion(), path);
    if (GetFileVersionInfoA(path, 0, sizeof info, info) && VerQueryValueA(info, "\\", (void **)&v, &n))
        fprintf(out, ", file version %08lx %08lx", v->dwFileVersionMS, v->dwFileVersionLS);
    fputc('\n', out);
    ICClose(ic);
}

/* One row of pixels as runs: how many, and their value. */
static void row(const BYTE *p, int width, int bytes)
{
    int x = 0;
    while (x < width) {
        DWORD v = 0, next;
        int n = 0;
        memcpy(&v, p + x * bytes, bytes);
        do {
            ++n;
            next = 0;
            if (x + n < width) memcpy(&next, p + (x + n) * bytes, bytes);
        } while (x + n < width && next == v);
        fprintf(out, " %dx%0*lx", n, 2 * bytes, v);
        x += n;
    }
    fputc('\n', out);
}

/* How often each value stands in the columns from `from` up to `to`, if
 * there are at most 64 values. */
static void values(const char *what, int stride, int rows, int bytes, int from, int to)
{
    static DWORD seen[64];
    static long count[64];
    int n = 0, x, y, i;
    for (y = 0; y < rows; ++y)
        for (x = from; x < to; ++x) {
            DWORD v = 0;
            memcpy(&v, pixels + y * stride + x * bytes, bytes);
            for (i = 0; i < n && seen[i] != v; ++i) {}
            if (i == 64) { fprintf(out, "    %s: more than 64 values\n", what); return; }
            if (i == n) { seen[n] = v; count[n++] = 0; }
            ++count[i];
        }
    fprintf(out, "    %s:", what);
    for (i = 0; i < n; ++i) fprintf(out, " %ldx%0*lx", count[i], 2 * bytes, seen[i]);
    fputc('\n', out);
}

static LRESULT decode(HIC ic, int c, const BYTE *frame, DWORD size)
{
    static BYTE copy[4096];
    DWORD flags = frame == inter ? ICDECOMPRESS_NOTKEYFRAME : 0;
    memset(copy, 0, sizeof copy);
    memcpy(copy, frame, size);
    source.biSizeImage = size;
    if (cases[c].place == WHOLE) {
        ICDECOMPRESS d;
        memset(&d, 0, sizeof d);
        d.dwFlags = flags;
        d.lpbiInput = &source;
        d.lpInput = copy;
        d.lpbiOutput = &target.h;
        d.lpOutput = pixels;
        return ICSendMessage(ic, ICM_DECOMPRESS, (DWORD_PTR)&d, sizeof d);
    } else {
        ICDECOMPRESSEX d;
        int zoom = cases[c].place == TWICE ? 2 : 1;
        memset(&d, 0, sizeof d);
        d.dwFlags = flags;
        d.lpbiSrc = &source;
        d.lpSrc = copy;
        d.lpbiDst = &target.h;
        d.lpDst = pixels;
        d.xDst = d.yDst = cases[c].place == PLACED;
        d.dxDst = zoom * W;
        d.dyDst = zoom * H;
        d.dxSrc = W;
        d.dySrc = H;
        return ICSendMessage(ic, ICM_DECOMPRESSEX, (DWORD_PTR)&d, sizeof d);
    }
}

/* Transparency colour i, red in the low byte: the digits of i * 37 + 11 in
 * base 8, times 36, plus 3. */
static DWORD colour_of(int i)
{
    int n = (i * 37 + 11) % 512;
    return (n / 64 * 36 + 3) | (n / 8 % 8 * 36 + 3) << 8 | (DWORD)(n % 8 * 36 + 3) << 16;
}

static void set_entry(BI8 *p, int entry, DWORD c)
{
    p->c[entry].rgbRed = (BYTE)c;
    p->c[entry].rgbGreen = (BYTE)(c >> 8);
    p->c[entry].rgbBlue = (BYTE)(c >> 16);
}

/* The indexes for other transparency colours, with one of these palettes
 * given to the codec: none, the cube, the codec's own from GET_PALETTE, that
 * with the first 12 of the colours at 234 to 245, and with the next two at
 * 3 and 250. */
static const char *const palettes[] = {
    "its own palette",
    "the cube",
    "its own palette, given back",
    "its own palette, given back with others at 234 to 245",
    "its own palette, given back with others at 3 and 250",
};

static void colours(int given)
{
    static BYTE copy[4096];
    static BI8 palette;
    HIC ic = ICOpen(mmioFOURCC('v', 'i', 'd', 'c'), mmioFOURCC('I', 'V', '5', '0'), ICMODE_DECOMPRESS);
    int i, bit;
    fprintf(out, "indexes of %s\n", palettes[given]);
    palette = cube;
    if (given > 1) ICSendMessage(ic, ICM_DECOMPRESS_GET_PALETTE, (DWORD_PTR)&source, (DWORD_PTR)&palette);
    if (given == 3)
        for (i = 0; i < 12; ++i) set_entry(&palette, 234 + i, colour_of(i));
    if (given == 4) {
        set_entry(&palette, 3, colour_of(12));
        set_entry(&palette, 250, colour_of(13));
    }
    if (given) ICSendMessage(ic, ICM_DECOMPRESS_SET_PALETTE, (DWORD_PTR)&palette, 0);
    source.biSizeImage = sizeof colour;
    target = cube;
    for (i = 0; i < 128; ++i) {
        DWORD c = colour_of(i);
        ICDECOMPRESS d;
        long r;
        memset(copy, 0, sizeof copy);
        memcpy(copy, colour, sizeof colour);
        /* The colour's 24 bits start 73 bits into the frame. */
        for (bit = 0; bit < 24; ++bit) {
            BYTE m = (BYTE)(1 << (73 + bit) % 8), *p = copy + (73 + bit) / 8;
            *p = (BYTE)(c >> bit & 1 ? *p | m : *p & ~m);
        }
        ICSendMessage(ic, ICM_DECOMPRESS_BEGIN, (DWORD_PTR)&source, (DWORD_PTR)&target);
        memset(&d, 0, sizeof d);
        d.lpbiInput = &source;
        d.lpInput = copy;
        d.lpbiOutput = &target.h;
        d.lpOutput = pixels;
        memset(pixels, 0xEE, sizeof pixels);
        r = (long)ICSendMessage(ic, ICM_DECOMPRESS, (DWORD_PTR)&d, sizeof d);
        fprintf(out, "  %02lx%02lx%02lx %02x", c & 255, c >> 8 & 255, c >> 16, pixels[0]);
        if (r || pixels[0] != pixels[W * H - W + 23]) fprintf(out, " (%ld, %02x)", r, pixels[W * H - W + 23]);
        if (i % 8 == 7) fputc('\n', out);
        ICSendMessage(ic, ICM_DECOMPRESS_END, 0, 0);
    }
    ICClose(ic);
}

/* A YUV output of the frame's size: the answers, and the first row of each
 * plane, in units of 4 bytes for a packed one. */
static void yuv(DWORD fourcc, int bits, const char *name, const BYTE *frame, DWORD size)
{
    static BYTE copy[4096];
    int packed = bits == 16, chroma = fourcc == mmioFOURCC('Y', 'V', 'U', '9') ? W / 4 : W / 2;
    ICDECOMPRESS d;
    HIC ic = ICOpen(mmioFOURCC('v', 'i', 'd', 'c'), mmioFOURCC('I', 'V', '5', '0'), ICMODE_DECOMPRESS);
    memset(copy, 0, sizeof copy);
    memcpy(copy, frame, size);
    source.biSizeImage = size;
    memset(&target, 0, sizeof target);
    target.h.biSize = sizeof target.h;
    target.h.biWidth = W;
    target.h.biHeight = H;
    target.h.biPlanes = 1;
    target.h.biBitCount = (WORD)bits;
    target.h.biCompression = fourcc;
    target.h.biSizeImage = W * H * bits / 8;
    fprintf(out, "%s, %.4s of %d bits\n", name, (const char *)&fourcc, bits);
    fprintf(out, "  QUERY %ld", (long)ICSendMessage(ic, ICM_DECOMPRESS_QUERY, (DWORD_PTR)&source, (DWORD_PTR)&target));
    fprintf(out, " BEGIN %ld", (long)ICSendMessage(ic, ICM_DECOMPRESS_BEGIN, (DWORD_PTR)&source, (DWORD_PTR)&target));
    memset(&d, 0, sizeof d);
    d.lpbiInput = &source;
    d.lpInput = copy;
    d.lpbiOutput = &target.h;
    d.lpOutput = pixels;
    memset(pixels, 0xEE, sizeof pixels);
    fprintf(out, " DECOMPRESS %ld\n", (long)ICSendMessage(ic, ICM_DECOMPRESS, (DWORD_PTR)&d, sizeof d));
    fprintf(out, "    row 0:");
    if (packed) row(pixels, W / 2, 4);
    else {
        row(pixels, W, 1);
        fprintf(out, "    first chroma plane, row 0:");
        row(pixels + W * H, chroma, 1);
        fprintf(out, "    second chroma plane, row 0:");
        row(pixels + W * H + chroma * chroma, chroma, 1);
    }
    ICSendMessage(ic, ICM_DECOMPRESS_END, 0, 0);
    ICClose(ic);
    fflush(out);
}

static void run(int c, const char *name, const BYTE *first, DWORD size)
{
    int bytes = cases[c].bits / 8, zoom = cases[c].place == TWICE ? 2 : 1;
    int more = cases[c].place == PLACED ? 4 : 0, frame;
    int w = zoom * W + more, h = zoom * H + more, stride = (w * bytes + 3) & ~3;
    HIC ic = ICOpen(mmioFOURCC('v', 'i', 'd', 'c'), mmioFOURCC('I', 'V', '5', '0'), ICMODE_DECOMPRESS);
    fprintf(out, "%s, %s: open %d\n", name, cases[c].name, ic != NULL);
    if (!ic) return;
    memset(&target, 0, sizeof target);
    if (bytes == 1) target = cube;
    target.h.biSize = sizeof target.h;
    target.h.biWidth = w;
    target.h.biHeight = cases[c].top_down ? -h : h;
    target.h.biPlanes = 1;
    target.h.biBitCount = (WORD)cases[c].bits;
    target.h.biSizeImage = stride * h;
    if (bytes == 1 && cases[c].palette == CUBE)
        fprintf(out, "  SET_PALETTE %ld\n", (long)ICSendMessage(ic, ICM_DECOMPRESS_SET_PALETTE, (DWORD_PTR)&cube, 0));
    if (cases[c].place == WHOLE)
        fprintf(out, "  BEGIN %ld\n", (long)ICSendMessage(ic, ICM_DECOMPRESS_BEGIN, (DWORD_PTR)&source, (DWORD_PTR)&target));
    else {
        ICDECOMPRESSEX d;
        memset(&d, 0, sizeof d);
        d.lpbiSrc = &source;
        d.lpbiDst = &target.h;
        d.xDst = d.yDst = more != 0;
        d.dxDst = zoom * W;
        d.dyDst = zoom * H;
        d.dxSrc = W;
        d.dySrc = H;
        fprintf(out, "  EX_BEGIN %ld\n", (long)ICSendMessage(ic, ICM_DECOMPRESSEX_BEGIN, (DWORD_PTR)&d, sizeof d));
    }
    for (frame = 0; frame < 2; ++frame) {
        int r;
        long same = 0;
        memset(pixels, 0xEE, sizeof pixels);
        fprintf(out, "  %s: %ld\n", frame ? "inter" : name,
                (long)decode(ic, c, frame ? inter : first, frame ? sizeof inter : size));
        for (r = 0; r < stride * h; ++r) same += pixels[r] == 0xEE;
        fprintf(out, "    bytes still EE: %ld of %d\n", same, stride * h);
        for (r = 0; r < 18; r += 17) {
            fprintf(out, "    row %d:", r);
            row(pixels + r * stride, w, bytes);
        }
        if (!more) {
            values("left 24 columns", stride, h, bytes, 0, zoom * 24);
            values("right 24 columns", stride, h, bytes, zoom * 40, zoom * 64);
        }
        fflush(out);
    }
    if (cases[c].place == WHOLE) ICSendMessage(ic, ICM_DECOMPRESS_END, 0, 0);
    else ICSendMessage(ic, ICM_DECOMPRESSEX_END, 0, 0);
    ICClose(ic);
}

int main(int argc, char **argv)
{
    int i;
    out = fopen(argc > 1 ? argv[1] : "C:\\IR50TR.TXT", "w");
    if (!out) return 1;
    source.biSize = sizeof source;
    source.biWidth = W;
    source.biHeight = H;
    source.biPlanes = 1;
    source.biBitCount = 24;
    source.biCompression = mmioFOURCC('I', 'V', '5', '0');
    /* 40 greys, a cube of 6 levels from white down to black, which comes
     * last, and one of the colours of `colours` twice. */
    for (i = 0; i < 256; ++i) {
        int n = 255 - i;
        cube.c[i].rgbRed = (BYTE)(n / 36 * 51);
        cube.c[i].rgbGreen = (BYTE)(n / 6 % 6 * 51);
        cube.c[i].rgbBlue = (BYTE)(n % 6 * 51);
        if (i < 40) cube.c[i].rgbRed = cube.c[i].rgbGreen = cube.c[i].rgbBlue = (BYTE)(i * 6 + 3);
    }
    cube.c[5].rgbRed = cube.c[200].rgbRed = 0x4B;
    cube.c[5].rgbGreen = cube.c[200].rgbGreen = 0x93;
    cube.c[5].rgbBlue = cube.c[200].rgbBlue = 0x93;
    version();
    cube.h.biSize = sizeof cube.h;
    cube.h.biWidth = W;
    cube.h.biHeight = H;
    cube.h.biPlanes = 1;
    cube.h.biBitCount = 8;
    cube.h.biSizeImage = W * H;
    cube.h.biClrUsed = 256;
    for (i = 0; i < (int)(sizeof cases / sizeof *cases); ++i) {
        run(i, "colour", colour, sizeof colour);
        run(i, "no_colour", no_colour, sizeof no_colour);
    }
    {
        static const struct {
            const char *fourcc;
            int bits;
        } formats[] = {{"YUY2", 16}, {"UYVY", 16}, {"YV12", 12}, {"YVU9", 9}};
        for (i = 0; i < 4; ++i) {
            const char *f = formats[i].fourcc;
            DWORD fourcc = mmioFOURCC(f[0], f[1], f[2], f[3]);
            yuv(fourcc, formats[i].bits, "colour", colour, sizeof colour);
            yuv(fourcc, formats[i].bits, "no_colour", no_colour, sizeof no_colour);
        }
    }
    for (i = 0; i < 5; ++i) colours(i);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
