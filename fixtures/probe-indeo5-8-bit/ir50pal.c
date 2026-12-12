/* ir50pal.c: what Indeo 5's ir50_32.dll writes to an 8-bit output, with
 * frames it compressed itself, as fixtures/probe-indeo3-8-bit's ir32pal.c
 * does for Indeo 3. Makes FRAMES pictures of 64x64 whose 4x4 cells each
 * have one colour, 256 colours a picture spread over the RGB cube, and
 * compresses each with the DLL as a key frame. It logs
 * ICM_DECOMPRESS_GET_PALETTE's answer for an 8-bit and a 24-bit output, the
 * header fields and the 256 colours it gives for the 8-bit one, which
 * header fields and colours it writes for outputs of 8, 16, 24 and 32 bits
 * whose fields and colours hold markers, where the colours go after a
 * 108-byte header, and its answer for an input that isn't Indeo 5. Then it
 * decodes each frame with a decompressor opened for each case of `names`
 * (README.md lists them), and logs how the 8-bit pictures differ from the
 * second case's, where the placed frames went, and, for the second case,
 * how far each pixel's colour is from the source's. argv[1] is the DLL,
 * argv[2] the log, and argv[3] a file for every picture and compressed
 * frame (tag, length, data records). Without arguments, as WIN.INI's run=
 * line starts it, the DLL is C:\WINDOWS\SYSTEM\IR50_32.DLL, the log
 * C:\IR50PAL.TXT and the file C:\IR50PAL.BIN. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define W 64
#define H 64
#define FRAMES 8
#define ICM_USER 0x4000
#define CASES 20

typedef LRESULT(WINAPI *DRVPROC)(DWORD, HDRVR, UINT, LPARAM, LPARAM);
typedef struct {
    DWORD dwSize, fccType, fccHandler, dwVersion, dwFlags;
    LRESULT dwError;
    LPVOID pV1, pV2;
    DWORD dnDevNode;
} ICOPEN;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiOutput;
    LPVOID lpOutput;
    LPBITMAPINFOHEADER lpbiInput;
    LPVOID lpInput;
    LPDWORD lpckid, lpdwFlags;
    LONG lFrameNum;
    DWORD dwFrameSize, dwQuality;
    LPBITMAPINFOHEADER lpbiPrev;
    LPVOID lpPrev;
} ICCOMP;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiInput;
    LPVOID lpInput;
    LPBITMAPINFOHEADER lpbiOutput;
    LPVOID lpOutput;
    DWORD ckid;
} ICDEC;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiSrc;
    LPVOID lpSrc;
    LPBITMAPINFOHEADER lpbiDst;
    LPVOID lpDst;
    int xDst, yDst, dxDst, dyDst;
    int xSrc, ySrc, dxSrc, dySrc;
} ICDECEX;
typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} BI8;

static FILE *log_, *dump;
static DRVPROC proc;
static BYTE rgb[W * H * 3], packed[W * H * 3], pix[CASES][4 * W * H * 3];
/* GET_PALETTE's colours with 234..245 set to black, and with entry 100
 * set to black: palettes for SET_PALETTE that differ from the DLL's own
 * only where it doesn't write and only where it does. */
static BI8 gp_hi, gp_one;
static BITMAPINFOHEADER in24, cbi;
static int frame_no;
static BYTE cbuf[sizeof(BITMAPINFOHEADER) + 64];

static void rec(const char *t, const void *p, DWORD n)
{
    if (!dump) return;
    fwrite(t, 1, 4, dump);
    fwrite(&n, 4, 1, dump);
    fwrite(p, 1, n, dump);
}

static DWORD open_codec(DWORD mode)
{
    ICOPEN op;
    memset(&op, 0, sizeof op);
    op.dwSize = sizeof op;
    op.fccType = mmioFOURCC('v', 'i', 'd', 'c');
    op.fccHandler = mmioFOURCC('i', 'v', '5', '0');
    op.dwFlags = mode;
    return (DWORD)proc(0, (HDRVR)1, DRV_OPEN, 0, (LPARAM)&op);
}

/* Frame k's pictures: cell (cx, cy) of frame k has colour number
 * n = (k * 256 + cy * 16 + cx) * 61 mod 32768, its red, green and blue
 * the three base-32 digits of n times 8, plus 4: 512 colours spread
 * over the RGB cube. */
static void make(int k)
{
    int x, y;
    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++) {
            long n = ((long)k * 256 + (y / 4) * 16 + x / 4) * 61;
            BYTE *p = rgb + ((H - 1 - y) * W + x) * 3;
            n %= 32768;
            p[2] = (BYTE)(n / 1024 * 8 + 4);
            p[1] = (BYTE)(n / 32 % 32 * 8 + 4);
            p[0] = (BYTE)(n % 32 * 8 + 4);
        }
}

static const char *names[CASES] = {
    "DECOMPRESS to 24 bits",
    "DECOMPRESS to 8 bits, GET_PALETTE's colours in the table",
    "DECOMPRESS to 8 bits, the cube's colours in the table",
    "SET_PALETTE of the cube, then DECOMPRESS to 8 bits, GET_PALETTE's colours in the table",
    "ICM_DECOMPRESSEX to 8 bits, the cube's colours in the table",
    "ICM_DECOMPRESSEX to 8 bits twice the size, the cube's colours in the table",
    "SET_PALETTE of GET_PALETTE's colours, then DECOMPRESS to 8 bits, the cube's colours in the table",
    "DECOMPRESS to 8 bits top-down, GET_PALETTE's colours in the table",
    "ICM_DECOMPRESSEX to 8 bits at (1, 1) of a DIB 4 larger each way, GET_PALETTE's colours in the table",
    "ICM_DECOMPRESSEX to 24 bits at (1, 1) of a DIB 4 larger each way",
    "ICM_DECOMPRESSEX to 8 bits top-down at (1, 1) of a DIB 4 larger each way, GET_PALETTE's colours in the table",
    "SET_PALETTE of GET_PALETTE's colours with 234..245 black, then DECOMPRESS to 8 bits, GET_PALETTE's colours in the table",
    "SET_PALETTE of GET_PALETTE's colours with 100 black, then DECOMPRESS to 8 bits, GET_PALETTE's colours in the table",
    "SET_PALETTE of the cube, then SET_PALETTE of NULL, then DECOMPRESS to 8 bits, the cube's colours in the table",
    "ICM_DECOMPRESSEX to 24 bits top-down at (1, 1) of a DIB 4 larger each way",
    "DECOMPRESS to 16 bits",
    "ICM_DECOMPRESSEX to 16 bits at (1, 1) of a DIB 4 larger each way",
    "DECOMPRESS to 32 bits",
    "ICM_DECOMPRESSEX to 32 bits at (1, 1) of a DIB 4 larger each way",
    "ICM_DECOMPRESSEX to 8 bits twice the size at (1, 1) of a DIB 4 larger each way, the cube's colours in the table",
};

/* The placed cases' outputs (`placed`), the frame at (PLACE, PLACE) of a
 * DIB 4 larger each way than the frame, whose other bytes keep
 * UNTOUCHED. */
#define PLACE 1
#define UNTOUCHED 0xEE

/* The biClrImportant GET_PALETTE's marked outputs start with. */
#define MARK 77

/* Decode the frame in `packed` as case m says (`names`), with a
 * decompressor opened for it, into pix[m]. The answer of the decode. */
static long decode(int m, BI8 *gp, BI8 *cube)
{
    static BI8 out;
    DWORD d = open_codec(2); /* ICMODE_DECOMPRESS */
    int zoom = m == 5 || m == 19 ? 2 : 1;
    /* The output's size: the placed cases' DIBs are 4 larger each way. */
    int placed = m == 8 || m == 9 || m == 10 || m == 14 || m == 16 || m == 18 || m == 19;
    int ow = zoom * W + (placed ? 4 : 0), oh = zoom * H + (placed ? 4 : 0);
    /* Bytes a pixel. */
    int bytes = m == 0 || m == 9 || m == 14 ? 3 : m == 15 || m == 16 ? 2 : m == 17 || m == 18 ? 4 : 1;
    int top_down = m == 7 || m == 10 || m == 14;
    /* The case's colour table and the palette SET_PALETTE gives. */
    BI8 *table = m == 1 || m == 3 || m == 7 || m == 8 || m == 10 || m == 11 || m == 12 ? gp : cube;
    BI8 *set = m == 3 || m == 13 ? cube : m == 6 ? gp : m == 11 ? &gp_hi : m == 12 ? &gp_one : NULL;
    long r;
    if (bytes > 1) {
        out.h = in24;
        out.h.biBitCount = (WORD)(8 * bytes);
        out.h.biSizeImage = ow * oh * bytes;
    } else {
        out = *table;
        out.h.biSizeImage = ow * oh;
    }
    out.h.biWidth = ow;
    out.h.biHeight = top_down ? -oh : oh;
    if (placed)
        memset(pix[m], UNTOUCHED, ow * oh * bytes);
    if (set)
        fprintf(log_, "  SET_PALETTE of %s: %ld\n",
                set == cube ? "the cube" : set == gp ? "GET_PALETTE's colours" : "a changed copy of GET_PALETTE's colours",
                (long)proc(d, (HDRVR)1, ICM_USER + 29, (LPARAM)set, 0));
    if (m == 13)
        fprintf(log_, "  SET_PALETTE of NULL: %ld\n", (long)proc(d, (HDRVR)1, ICM_USER + 29, 0, 0));
    if (m < 4 || m == 6 || m == 7 || m == 11 || m == 12 || m == 13 || m == 15 || m == 17) {
        ICDEC dc;
        proc(d, (HDRVR)1, ICM_USER + 12, (LPARAM)&cbi, (LPARAM)&out.h);
        memset(&dc, 0, sizeof dc);
        dc.lpbiInput = &cbi;
        dc.lpInput = packed;
        dc.lpbiOutput = &out.h;
        dc.lpOutput = pix[m];
        r = (long)proc(d, (HDRVR)1, ICM_USER + 13, (LPARAM)&dc, sizeof dc);
        proc(d, (HDRVR)1, ICM_USER + 14, 0, 0);
    } else {
        ICDECEX ex;
        memset(&ex, 0, sizeof ex);
        ex.lpbiSrc = &cbi;
        ex.lpSrc = packed;
        ex.lpbiDst = &out.h;
        ex.lpDst = pix[m];
        if (placed)
            ex.xDst = ex.yDst = PLACE;
        ex.dxDst = zoom * W;
        ex.dyDst = zoom * H;
        ex.dxSrc = W;
        ex.dySrc = H;
        {
            long begin = (long)proc(d, (HDRVR)1, ICM_USER + 60, (LPARAM)&ex, sizeof ex);
            if (begin)
                fprintf(log_, "  DECOMPRESSEX_BEGIN: %ld\n", begin);
        }
        r = (long)proc(d, (HDRVR)1, ICM_USER + 62, (LPARAM)&ex, sizeof ex);
        proc(d, (HDRVR)1, ICM_USER + 63, 0, 0);
    }
    proc(d, (HDRVR)1, DRV_CLOSE, 0, 0);
    {
        char t[5];
        sprintf(t, "%c%03X", '0' + m, frame_no);
        rec(t, pix[m], ow * oh * bytes);
    }
    return r;
}

/* How many pixels of case 7's top-down picture differ from case 1's
 * bottom-up one, row for row of the frame. */
static void report_top_down(void)
{
    long diff = 0;
    int x, y;
    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++)
            diff += pix[7][y * W + x] != pix[1][(H - 1 - y) * W + x];
    fprintf(log_, "  8 bits top-down: %ld pixels differ from GET_PALETTE's colours' picture\n",
            diff);
}

/* Case m's DIB, of `bytes` a pixel, its rows from the top when
 * top_down, holding a frame zoom times W by H at (PLACE, PLACE) of a DIB 4
 * larger each way, against case base's bottom-up picture of the frame
 * alone, with the frame's top row at the DIB's row PLACE counted from its
 * top, then with its bottom row at the row PLACE counted from the DIB's
 * bottom: how many of the frame's pixels differ from case base's, and how
 * many pixels outside the frame's place the DLL changed. */
static void report_placed(int m, int base, int bytes, int top_down, int zoom, const char *what)
{
    int fw = zoom * W, fh = zoom * H, from_top, x, r;
    for (from_top = 1; from_top >= 0; from_top--) {
        long diff = 0, outside = 0;
        for (r = 0; r < fh + 4; r++)
            for (x = 0; x < fw + 4; x++) {
                BYTE *p = pix[m] + (r * (fw + 4) + x) * bytes;
                /* The DIB's row from its top that is row r in memory,
                 * and the frame's row there, from the frame's top. */
                int t = top_down ? r : fh + 3 - r;
                int fy = from_top ? t - PLACE : t + PLACE - 4;
                if (fy >= 0 && fy < fh && x >= PLACE && x < PLACE + fw) {
                    BYTE *q = pix[base] + ((fh - 1 - fy) * fw + x - PLACE) * bytes;
                    diff += memcmp(p, q, bytes) != 0;
                } else {
                    int b;
                    for (b = 0; b < bytes && p[b] == UNTOUCHED; b++)
                        ;
                    outside += b < bytes;
                }
            }
        fprintf(log_, "  %s placed from the DIB's %s: %ld pixels differ from the frame's own size's, %ld changed outside it\n",
                what, from_top ? "top" : "bottom", diff, outside);
    }
}

/* How many of pix[m]'s pixels differ from pix[base]'s, each of which
 * stands for zoom by zoom of them, and how many are outside 10..245. */
static void report(int base, int m, int zoom, const char *what)
{
    long diff = 0, low = 0, high = 0;
    int x, y;
    for (y = 0; y < zoom * H; y++)
        for (x = 0; x < zoom * W; x++) {
            BYTE p = pix[m][y * zoom * W + x];
            diff += p != pix[base][y / zoom * W + x / zoom];
            low += p < 10 || p > 245;
            high += p >= 234 && p <= 245;
        }
    fprintf(log_, "  %s: %ld pixels differ from GET_PALETTE's colours' picture, %ld outside 10..245, %ld in 234..245\n",
            what, diff, low, high);
}

/* How far the 8-bit picture of case 1, in GET_PALETTE's colours, is
 * from the 24-bit one of case 0: the sum over the pixels of the largest
 * difference of a channel, and the largest of those. */
static void far_(BI8 *gp)
{
    long sum = 0;
    int most = 0, x, y, c;
    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++) {
            RGBQUAD q = gp->c[pix[1][y * W + x]];
            BYTE *p = pix[0] + (y * W + x) * 3;
            int v[3], big = 0;
            v[0] = q.rgbBlue - p[0];
            v[1] = q.rgbGreen - p[1];
            v[2] = q.rgbRed - p[2];
            for (c = 0; c < 3; c++) {
                int a = v[c] < 0 ? -v[c] : v[c];
                if (a > big) big = a;
            }
            sum += big;
            if (big > most) most = big;
        }
    fprintf(log_, "  8 bits in GET_PALETTE's colours against 24 bits: %ld in all, %d at most\n",
            sum, most);
}

int main(int argc, char **argv)
{
    HMODULE lib;
    const char *dll;
    DWORD c, d, flags, ckid, size;
    BI8 gp, cube;
    BITMAPINFOHEADER out24;
    ICCOMP cc;
    int k, m, i;

    dll = argc > 1 ? argv[1] : "C:\\WINDOWS\\SYSTEM\\IR50_32.DLL";
    log_ = fopen(argc > 2 ? argv[2] : "C:\\IR50PAL.TXT", "w");
    setvbuf(log_, NULL, _IONBF, 0);
    dump = fopen(argc > 3 ? argv[3] : "C:\\IR50PAL.BIN", "wb");
    lib = LoadLibraryA(dll);
    fprintf(log_, "LoadLibrary %s\n", lib ? "ok" : "failed");
    if (!lib) return 1;
    proc = (DRVPROC)GetProcAddress(lib, "DriverProc");
    proc(0, (HDRVR)1, DRV_LOAD, 0, 0);
    proc(0, (HDRVR)1, DRV_ENABLE, 0, 0);

    memset(&in24, 0, sizeof in24);
    in24.biSize = 40;
    in24.biWidth = W;
    in24.biHeight = H;
    in24.biPlanes = 1;
    in24.biBitCount = 24;
    in24.biSizeImage = W * H * 3;

    c = open_codec(1); /* ICMODE_COMPRESS */
    fprintf(log_, "compressor %s\n", c ? "open" : "not open");
    if (!c) return 1;
    memset(cbuf, 0, sizeof cbuf);
    fprintf(log_, "COMPRESS_GET_FORMAT %ld\n",
            (long)proc(c, (HDRVR)1, ICM_USER + 4, (LPARAM)&in24, (LPARAM)cbuf));
    memcpy(&cbi, cbuf, sizeof cbi);
    fprintf(log_, "compressed format %.4s, %ld bytes of header\n",
            (char *)&cbi.biCompression, (long)cbi.biSize);
    fprintf(log_, "COMPRESS_BEGIN %ld\n",
            (long)proc(c, (HDRVR)1, ICM_USER + 7, (LPARAM)&in24, (LPARAM)cbuf));

    d = open_codec(2); /* ICMODE_DECOMPRESS */
    memset(&gp, 0, sizeof gp);
    gp.h = in24;
    gp.h.biBitCount = 8;
    gp.h.biSizeImage = W * H;
    fprintf(log_, "GET_PALETTE %ld\n",
            (long)proc(d, (HDRVR)1, ICM_USER + 30, (LPARAM)cbuf, (LPARAM)&gp));
    fprintf(log_, "GET_PALETTE wrote biClrUsed %lu, biClrImportant %lu\n",
            (unsigned long)gp.h.biClrUsed, (unsigned long)gp.h.biClrImportant);
    for (i = 0; i < 256; i++)
        fprintf(log_, "%3d %02X %02X %02X %02X%s", i, gp.c[i].rgbRed, gp.c[i].rgbGreen,
                gp.c[i].rgbBlue, gp.c[i].rgbReserved, i % 4 == 3 ? "\n" : "   ");
    {
        BI8 deep;
        memset(&deep, 0, sizeof deep);
        deep.h = in24;
        fprintf(log_, "GET_PALETTE for a 24-bit output %ld\n",
                (long)proc(d, (HDRVR)1, ICM_USER + 30, (LPARAM)cbuf, (LPARAM)&deep));
    }
    /* GET_PALETTE again, for outputs of 8, 16, 24 and 32 bits whose
     * biClrImportant is MARK and whose colour table is all CCh, the
     * 8-bit one with biClrUsed 256 as Test of Time has it: which header
     * fields and colours the DLL writes. */
    {
        static const WORD depths[4] = {8, 16, 24, 32};
        int n;
        for (n = 0; n < 4; n++) {
            BI8 marked;
            long r;
            int same = 0, kept = 0;
            memset(&marked, 0xCC, sizeof marked);
            marked.h = in24;
            marked.h.biBitCount = depths[n];
            marked.h.biSizeImage = W * H * depths[n] / 8;
            marked.h.biClrUsed = depths[n] == 8 ? 256 : 0;
            marked.h.biClrImportant = MARK;
            r = (long)proc(d, (HDRVR)1, ICM_USER + 30, (LPARAM)cbuf, (LPARAM)&marked);
            for (i = 0; i < 256; i++) {
                same += memcmp(&marked.c[i], &gp.c[i], 4) == 0;
                kept += *(DWORD *)&marked.c[i] == 0xCCCCCCCCu;
            }
            fprintf(log_, "GET_PALETTE for %d bits, marked: %ld, biClrUsed %lu, biClrImportant %lu, "
                          "%d colours as above, %d left as they were\n",
                    depths[n], r, (unsigned long)marked.h.biClrUsed,
                    (unsigned long)marked.h.biClrImportant, same, kept);
            fprintf(log_, "  header after: biSize %lu, %ld x %ld, planes %u, %u bits, compression %08lX, "
                          "biSizeImage %lu, pels %ld x %ld\n",
                    (unsigned long)marked.h.biSize, (long)marked.h.biWidth, (long)marked.h.biHeight,
                    marked.h.biPlanes, marked.h.biBitCount, (unsigned long)marked.h.biCompression,
                    (unsigned long)marked.h.biSizeImage, (long)marked.h.biXPelsPerMeter,
                    (long)marked.h.biYPelsPerMeter);
        }
    }
    /* GET_PALETTE for an 8-bit output with a BITMAPV4HEADER (108 bytes),
     * all else CCh: which fields it writes and where the colours go. */
    {
        static BYTE v4[108 + 1024];
        BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)v4;
        long r;
        int at40 = 0, at108 = 0;
        memset(v4, 0xCC, sizeof v4);
        *h = in24;
        h->biSize = 108;
        h->biBitCount = 8;
        h->biSizeImage = W * H;
        h->biClrUsed = 256;
        h->biClrImportant = MARK;
        r = (long)proc(d, (HDRVR)1, ICM_USER + 30, (LPARAM)cbuf, (LPARAM)v4);
        for (i = 0; i < 256; i++) {
            at108 += memcmp(v4 + 108 + 4 * i, &gp.c[i], 4) == 0;
            if (40 + 4 * i + 4 <= 108)
                at40 += memcmp(v4 + 40 + 4 * i, &gp.c[i], 4) == 0;
        }
        fprintf(log_, "GET_PALETTE for 8 bits, 108-byte header: %ld, biSize %lu, biClrUsed %lu, "
                      "biClrImportant %lu, %d colours as above at 108, %d of the first 17 at 40\n",
                r, (unsigned long)h->biSize, (unsigned long)h->biClrUsed,
                (unsigned long)h->biClrImportant, at108, at40);
    }
    /* GET_PALETTE with a 24-bit uncompressed input, which isn't Indeo 5. */
    {
        BI8 marked;
        memset(&marked, 0xCC, sizeof marked);
        marked.h = in24;
        marked.h.biBitCount = 8;
        marked.h.biClrImportant = MARK;
        fprintf(log_, "GET_PALETTE with a 24-bit RGB input: %ld, biClrImportant %lu\n",
                (long)proc(d, (HDRVR)1, ICM_USER + 30, (LPARAM)&in24, (LPARAM)&marked),
                (unsigned long)marked.h.biClrImportant);
    }
    gp.h.biClrUsed = 256;
    rec("gpal", &gp, sizeof gp);
    proc(d, (HDRVR)1, DRV_CLOSE, 0, 0);
    cube = gp;
    for (i = 0; i < 256; i++) {
        BYTE v = (BYTE)(i < 216 ? 0 : (i - 216) * 255 / 39);
        cube.c[i].rgbRed = i < 216 ? (BYTE)(i / 36 * 51) : v;
        cube.c[i].rgbGreen = i < 216 ? (BYTE)(i / 6 % 6 * 51) : v;
        cube.c[i].rgbBlue = i < 216 ? (BYTE)(i % 6 * 51) : v;
        cube.c[i].rgbReserved = 0;
    }

    gp_hi = gp;
    for (i = 234; i <= 245; i++)
        memset(&gp_hi.c[i], 0, 4);
    gp_one = gp;
    memset(&gp_one.c[100], 0, 4);

    for (k = 0; k < FRAMES; k++) {
        make(k);
        frame_no = k;
        memset(&cc, 0, sizeof cc);
        cc.dwFlags = 1; /* ICCOMPRESS_KEYFRAME */
        cc.lpbiOutput = &cbi;
        cc.lpOutput = packed;
        cc.lpbiInput = &in24;
        cc.lpInput = rgb;
        cc.lpckid = &ckid;
        cc.lpdwFlags = &flags;
        cc.lFrameNum = k;
        cc.dwQuality = 10000;
        cbi.biSizeImage = sizeof packed;
        fprintf(log_, "frame %d: COMPRESS %ld,", k,
                (long)proc(c, (HDRVR)1, ICM_USER + 8, (LPARAM)&cc, sizeof cc));
        size = cbi.biSizeImage;
        fprintf(log_, " %lu bytes\n", (unsigned long)size);
        rec("src ", rgb, sizeof rgb);
        rec("pack", packed, size);
        for (m = 0; m < CASES; m++)
            fprintf(log_, "  %s: %ld\n", names[m], decode(m, &gp, &cube));
        far_(&gp);
        report(1, 2, 1, "8 bits, the cube's colours in the table");
        report(1, 3, 1, "8 bits, after SET_PALETTE of the cube");
        report(1, 4, 1, "ICM_DECOMPRESSEX, the cube's colours in the table");
        report(1, 5, 2, "ICM_DECOMPRESSEX doubled, the cube's colours in the table");
        report(1, 6, 1, "8 bits, after SET_PALETTE of GET_PALETTE's colours");
        report_top_down();
        report(1, 1, 1, "8 bits, GET_PALETTE's colours in the table");
        report(1, 11, 1, "8 bits, after SET_PALETTE of GET_PALETTE's colours with 234..245 black");
        report(1, 12, 1, "8 bits, after SET_PALETTE of GET_PALETTE's colours with 100 black");
        report(1, 13, 1, "8 bits, after SET_PALETTE of the cube and of NULL");
        report_placed(8, 1, 1, 0, 1, "8 bits");
        report_placed(9, 0, 3, 0, 1, "24 bits");
        report_placed(10, 1, 1, 1, 1, "8 bits top-down");
        report_placed(14, 0, 3, 1, 1, "24 bits top-down");
        report_placed(16, 15, 2, 0, 1, "16 bits");
        report_placed(18, 17, 4, 0, 1, "32 bits");
        report_placed(19, 5, 1, 0, 2, "8 bits doubled");
    }
    proc(c, (HDRVR)1, ICM_USER + 9, 0, 0);
    proc(c, (HDRVR)1, DRV_CLOSE, 0, 0);
    if (dump) {
        /* Windows 98 writes a file to the disk some seconds after it is
         * closed, and the log's last line stops the machine. */
        fclose(dump);
        Sleep(20000);
    }
    fprintf(log_, "done\n");
    fclose(log_);
    return 0;
}
