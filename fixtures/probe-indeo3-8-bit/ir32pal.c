/* ir32pal.c: what Indeo 3's ir32_32.dll writes to an 8-bit output,
 * with frames it compressed itself. Makes FRAMES pictures of 64x64
 * whose 4x4 cells each have one colour, 512 colours spread over the RGB
 * cube, compresses each with the DLL as a key frame, and decompresses
 * it to 24 bits and to 8 bits three times: with the palette
 * ICM_DECOMPRESS_GET_PALETTE gives in the output's colour table (as A
 * Fork in the Tale does), with a 6x6x6 cube and greys there instead,
 * and with the first again and ICM_DECOMPRESS_SET_PALETTE. Logs whether
 * the three 8-bit pictures are the same. argv[1] is the DLL, argv[2]
 * the log, and argv[3], if given, a file for every picture (tag,
 * length, data records). Without arguments, as WIN.INI's run= line
 * starts it, the DLL is C:\WINDOWS\SYSTEM\IR32_32.DLL and the log
 * C:\IR32PAL.TXT. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define W 64
#define H 64
#define FRAMES 2
#define ICM_USER 0x4000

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
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} BI8;

static FILE *log_, *dump;
static DRVPROC proc;
static BYTE rgb[W * H * 3], packed[W * H * 3], pix[4][W * H * 3];
static BITMAPINFOHEADER in24, cbi;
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

int main(int argc, char **argv)
{
    HMODULE lib;
    const char *dll;
    DWORD c, d, flags, ckid, size;
    BI8 gp, cube, out8;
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
    cube = gp;
    for (i = 0; i < 256; i++) {
        BYTE v = (BYTE)(i < 216 ? 0 : (i - 216) * 255 / 39);
        cube.c[i].rgbRed = i < 216 ? (BYTE)(i / 36 * 51) : v;
        cube.c[i].rgbGreen = i < 216 ? (BYTE)(i / 6 % 6 * 51) : v;
        cube.c[i].rgbBlue = i < 216 ? (BYTE)(i % 6 * 51) : v;
        cube.c[i].rgbReserved = 0;
    }
    out24 = in24;

    for (k = 0; k < FRAMES; k++) {
        make(k);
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
        for (m = 0; m < 4; m++) {
            ICDEC dc;
            LPBITMAPINFOHEADER ob;
            if (m == 0) {
                ob = &out24;
            } else {
                out8 = m == 2 ? cube : gp;
                ob = &out8.h;
                if (m == 3)
                    proc(d, (HDRVR)1, ICM_USER + 29, (LPARAM)&out8, 0);
            }
            proc(d, (HDRVR)1, ICM_USER + 12, (LPARAM)&cbi, (LPARAM)ob);
            memset(&dc, 0, sizeof dc);
            dc.lpbiInput = &cbi;
            dc.lpInput = packed;
            dc.lpbiOutput = ob;
            dc.lpOutput = pix[m];
            fprintf(log_, "  DECOMPRESS to %s: %ld\n",
                    m == 0 ? "24 bits" : m == 1 ? "8 bits, GET_PALETTE's colours"
                    : m == 2 ? "8 bits, a 6x6x6 cube" : "8 bits, SET_PALETTE",
                    (long)proc(d, (HDRVR)1, ICM_USER + 13, (LPARAM)&dc, sizeof dc));
            proc(d, (HDRVR)1, ICM_USER + 14, 0, 0);
            {
                char t[5];
                sprintf(t, "%c%03X", '0' + m, k);
                rec(t, pix[m], m == 0 ? W * H * 3 : W * H);
            }
        }
        {
            long diff2 = 0, diff3 = 0, low = 0;
            for (i = 0; i < W * H; i++) {
                diff2 += pix[1][i] != pix[2][i];
                diff3 += pix[1][i] != pix[3][i];
                low += pix[1][i] < 10 || pix[1][i] > 245;
            }
            fprintf(log_, "  8-bit pixels that differ from GET_PALETTE's output: cube %ld, SET_PALETTE %ld; outside 10..245: %ld\n",
                    diff2, diff3, low);
        }
    }
    proc(c, (HDRVR)1, ICM_USER + 9, 0, 0);
    proc(c, (HDRVR)1, DRV_CLOSE, 0, 0);
    proc(d, (HDRVR)1, DRV_CLOSE, 0, 0);
    fprintf(log_, "done\n");
    fclose(log_);
    if (dump) fclose(dump);
    return 0;
}
