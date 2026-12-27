/* ir32pal.c: what Indeo 3's ir32_32.dll writes to an 8-bit output,
 * with frames it compressed itself. Makes FRAMES pictures of 64x64
 * whose 4x4 cells each have one colour, 256 colours a picture spread
 * over the RGB cube, and compresses each with the DLL as a key frame.
 * Then it decodes each with a decompressor opened for the case, in the
 * cases of `names`: to 24 bits; to 8 bits with the palette
 * ICM_DECOMPRESS_GET_PALETTE gives in the output's colour table (as A
 * Fork in the Tale does); with a 6x6x6 cube and greys there instead;
 * with GET_PALETTE's colours there after ICM_DECOMPRESS_SET_PALETTE of
 * the cube; and with ICM_DECOMPRESSEX at the picture's size and at
 * twice it, with the cube in the colour table. It logs how many pixels
 * of each 8-bit picture differ from those of the second case's, and
 * how many are outside 10..245. argv[1] is the DLL, argv[2] the log,
 * and argv[3], if given, a file for every picture (tag, length, data
 * records). Without arguments, as WIN.INI's run= line starts it, the
 * DLL is C:\WINDOWS\SYSTEM\IR32_32.DLL and the log C:\IR32PAL.TXT. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define W 64
#define H 64
#define FRAMES 2
#define ICM_USER 0x4000
#define CASES 6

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
    op.fccHandler = mmioFOURCC('i', 'v', '3', '2');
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
};

/* Decode the frame in `packed` as case m says (`names`), with a
 * decompressor opened for it, into pix[m]. The answer of the decode. */
static long decode(int m, BI8 *gp, BI8 *cube)
{
    static BI8 out;
    DWORD d = open_codec(2); /* ICMODE_DECOMPRESS */
    int zoom = m == 5 ? 2 : 1;
    long r;
    if (m == 0) {
        out.h = in24;
    } else {
        out = m == 1 || m == 3 ? *gp : *cube;
        out.h.biWidth = zoom * W;
        out.h.biHeight = zoom * H;
        out.h.biSizeImage = zoom * zoom * W * H;
    }
    if (m == 3)
        fprintf(log_, "  SET_PALETTE of the cube: %ld\n",
                (long)proc(d, (HDRVR)1, ICM_USER + 29, (LPARAM)cube, 0));
    if (m < 4) {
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
        ex.dxDst = zoom * W;
        ex.dyDst = zoom * H;
        ex.dxSrc = W;
        ex.dySrc = H;
        proc(d, (HDRVR)1, ICM_USER + 60, (LPARAM)&ex, sizeof ex);
        r = (long)proc(d, (HDRVR)1, ICM_USER + 62, (LPARAM)&ex, sizeof ex);
        proc(d, (HDRVR)1, ICM_USER + 63, 0, 0);
    }
    proc(d, (HDRVR)1, DRV_CLOSE, 0, 0);
    {
        char t[5];
        sprintf(t, "%c%03X", '0' + m, frame_no);
        rec(t, pix[m], m == 0 ? W * H * 3 : zoom * zoom * W * H);
    }
    return r;
}

/* How many of pix[m]'s pixels differ from pix[base]'s, each of which
 * stands for zoom by zoom of them, and how many are outside 10..245. */
static void report(int base, int m, int zoom, const char *what)
{
    long diff = 0, low = 0;
    int x, y;
    for (y = 0; y < zoom * H; y++)
        for (x = 0; x < zoom * W; x++) {
            BYTE p = pix[m][y * zoom * W + x];
            diff += p != pix[base][y / zoom * W + x / zoom];
            low += p < 10 || p > 245;
        }
    fprintf(log_, "  %s: %ld pixels differ from GET_PALETTE's colours' picture, %ld outside 10..245\n",
            what, diff, low);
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

    dll = argc > 1 ? argv[1] : "C:\\WINDOWS\\SYSTEM\\IR32_32.DLL";
    log_ = fopen(argc > 2 ? argv[2] : "C:\\IR32PAL.TXT", "w");
    setvbuf(log_, NULL, _IONBF, 0);
    dump = argc > 3 ? fopen(argv[3], "wb") : NULL;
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
        for (m = 0; m < CASES; m++)
            fprintf(log_, "  %s: %ld\n", names[m], decode(m, &gp, &cube));
        report(1, 2, 1, "8 bits, the cube's colours in the table");
        report(1, 3, 1, "8 bits, after SET_PALETTE of the cube");
        report(1, 4, 1, "ICM_DECOMPRESSEX, the cube's colours in the table");
        report(1, 5, 2, "ICM_DECOMPRESSEX doubled, the cube's colours in the table");
    }
    proc(c, (HDRVR)1, ICM_USER + 9, 0, 0);
    proc(c, (HDRVR)1, DRV_CLOSE, 0, 0);
    fprintf(log_, "done\n");
    fclose(log_);
    if (dump) fclose(dump);
    return 0;
}
