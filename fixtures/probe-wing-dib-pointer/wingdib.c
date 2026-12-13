/* What WinG's WinGGetDIBPointer writes at pHeader, and what
 * WinGGetDIBColorTable and WinGSetDIBColorTable do, on Windows 98 SE
 * with WinG 1.0 installed (#4160: Eyewitness Virtual Reality Dinosaur
 * Hunter reads biWidth and biBitCount from pHeader).
 *
 * For two 8-bit WinG bitmaps, 37 x -11 (top-down) and 21 x 5
 * (bottom-up), each with a color table of 256 entries whose entry i is
 * (i, 255 - i, i ^ 55h), the probe fills a BITMAPINFO with 0CCh bytes,
 * calls WinGGetDIBPointer with it and logs: whether the pointer is the
 * one WinGCreateBitmap gave, the header's fields, how many bytes past
 * the header were written, and the first color entries there. It also
 * logs WinGGetDIBPointer with a null pHeader and with a handle that
 * isn't a WinG bitmap, then, with the first bitmap selected into the
 * WinG DC, WinGGetDIBColorTable of entries 2 to 5, WinGSetDIBColorTable
 * of entries 2 and 3 and WinGGetDIBColorTable again. Writes WINGDIB.TXT
 * in its own folder, ending with "done".
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

HDC FAR PASCAL WinGCreateDC(void);
HBITMAP FAR PASCAL WinGCreateBitmap(HDC, BITMAPINFO FAR *, void FAR *FAR *);
void FAR *FAR PASCAL WinGGetDIBPointer(HBITMAP, BITMAPINFO FAR *);
UINT FAR PASCAL WinGGetDIBColorTable(HDC, UINT, UINT, RGBQUAD FAR *);
UINT FAR PASCAL WinGSetDIBColorTable(HDC, UINT, UINT, RGBQUAD FAR *);

static char log_name[260];

static void out(const char *text)
{
    FILE *f = fopen(log_name, "a");
    if (f) {
        fputs(text, f);
        fclose(f);
    }
}

typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} Info;

static Info make, got;

static void quad(char *line, const char *what, RGBQUAD FAR *q)
{
    sprintf(line, "%s%02X %02X %02X %02X", what, q->rgbBlue, q->rgbGreen,
            q->rgbRed, q->rgbReserved);
}

static void bitmap(HDC dc, long width, long height, HBITMAP *kept)
{
    char line[300], text[64];
    void FAR *bits = 0;
    void FAR *ptr;
    HBITMAP bm;
    BYTE FAR *after;
    int i, written;

    _fmemset(&make, 0, sizeof(make));
    make.h.biSize = sizeof(BITMAPINFOHEADER);
    make.h.biWidth = width;
    make.h.biHeight = height;
    make.h.biPlanes = 1;
    make.h.biBitCount = 8;
    make.h.biCompression = BI_RGB;
    for (i = 0; i < 256; i++) {
        make.colors[i].rgbRed = (BYTE)i;
        make.colors[i].rgbGreen = (BYTE)(255 - i);
        make.colors[i].rgbBlue = (BYTE)(i ^ 0x55);
    }
    bm = WinGCreateBitmap(dc, (BITMAPINFO FAR *)&make, &bits);
    sprintf(line, "bitmap %ld x %ld: WinGCreateBitmap %s, bits %s\r\n",
            width, height, bm ? "a handle" : "0", bits ? "given" : "null");
    out(line);
    if (!bm)
        return;
    _fmemset(&got, 0xCC, sizeof(got));
    ptr = WinGGetDIBPointer(bm, (BITMAPINFO FAR *)&got);
    sprintf(line, "  WinGGetDIBPointer: %s\r\n",
            ptr == bits ? "the bits" : (ptr ? "another pointer" : "null"));
    out(line);
    sprintf(line,
            "  biSize %lu, biWidth %ld, biHeight %ld, biPlanes %u, "
            "biBitCount %u, biCompression %lu\r\n",
            got.h.biSize, got.h.biWidth, got.h.biHeight, got.h.biPlanes,
            got.h.biBitCount, got.h.biCompression);
    out(line);
    sprintf(line,
            "  biSizeImage %lu, biXPelsPerMeter %ld, biYPelsPerMeter %ld, "
            "biClrUsed %lu, biClrImportant %lu\r\n",
            got.h.biSizeImage, got.h.biXPelsPerMeter, got.h.biYPelsPerMeter,
            got.h.biClrUsed, got.h.biClrImportant);
    out(line);
    after = (BYTE FAR *)got.colors;
    written = 0;
    for (i = 0; i < (int)sizeof(got.colors); i++) {
        if (after[i] != 0xCC)
            written = i + 1;
    }
    sprintf(line, "  bytes written past the header: up to %d\r\n", written);
    out(line);
    for (i = 0; i < 3; i++) {
        sprintf(text, "  color %d: ", i == 2 ? 255 : i);
        quad(line, text, &got.colors[i == 2 ? 255 : i]);
        strcat(line, "\r\n");
        out(line);
    }
    ptr = WinGGetDIBPointer(bm, 0);
    sprintf(line, "  with a null pHeader: %s\r\n",
            ptr == bits ? "the bits" : (ptr ? "another pointer" : "null"));
    out(line);
    if (kept && !*kept)
        *kept = bm;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char line[300];
    char *slash;
    HDC dc;
    HBITMAP first = 0, old;
    HBITMAP plain;
    void FAR *ptr;
    RGBQUAD q[4];
    UINT n;
    int i;
    (void)prev;
    (void)show;
    (void)cmd;

    GetModuleFileName(inst, log_name, sizeof(log_name));
    slash = strrchr(log_name, '\\');
    strcpy(slash ? slash + 1 : log_name, "WINGDIB.TXT");
    sprintf(line, "GetVersion %08lX\r\n", GetVersion());
    out(line);

    dc = WinGCreateDC();
    sprintf(line, "WinGCreateDC: %s\r\n", dc ? "a DC" : "0");
    out(line);
    if (!dc) {
        out("done\r\n");
        return 0;
    }
    bitmap(dc, 37, -11, &first);
    bitmap(dc, 21, 5, &first);

    plain = CreateBitmap(8, 8, 1, 1, 0);
    _fmemset(&got, 0xCC, sizeof(got));
    ptr = WinGGetDIBPointer(plain, (BITMAPINFO FAR *)&got);
    {
        BYTE FAR *b = (BYTE FAR *)&got;
        int written = 0;
        for (i = 0; i < (int)sizeof(got); i++) {
            if (b[i] != 0xCC)
                written = i + 1;
        }
        sprintf(line, "a plain bitmap: %s, bytes written: up to %d\r\n",
                ptr ? "a pointer" : "null", written);
        out(line);
        sprintf(line,
                "  biSize %lu, biWidth %ld, biHeight %ld, biPlanes %u, "
                "biBitCount %u, biSizeImage %lu, biClrUsed %lu\r\n",
                got.h.biSize, got.h.biWidth, got.h.biHeight, got.h.biPlanes,
                got.h.biBitCount, got.h.biSizeImage, got.h.biClrUsed);
        out(line);
    }
    DeleteObject(plain);

    if (first) {
        old = SelectObject(dc, first);
        _fmemset(q, 0xCC, sizeof(q));
        n = WinGGetDIBColorTable(dc, 2, 4, q);
        sprintf(line, "WinGGetDIBColorTable(2, 4): %u\r\n", n);
        out(line);
        for (i = 0; i < 4; i++) {
            char text[32];
            sprintf(text, "  entry %d: ", i + 2);
            quad(line, text, &q[i]);
            strcat(line, "\r\n");
            out(line);
        }
        q[0].rgbRed = 0x11;
        q[0].rgbGreen = 0x22;
        q[0].rgbBlue = 0x33;
        q[0].rgbReserved = 0x44;
        q[1] = q[0];
        n = WinGSetDIBColorTable(dc, 2, 2, q);
        sprintf(line, "WinGSetDIBColorTable(2, 2): %u\r\n", n);
        out(line);
        _fmemset(q, 0xCC, sizeof(q));
        n = WinGGetDIBColorTable(dc, 2, 4, q);
        sprintf(line, "WinGGetDIBColorTable(2, 4): %u\r\n", n);
        out(line);
        for (i = 0; i < 4; i++) {
            char text[32];
            sprintf(text, "  entry %d: ", i + 2);
            quad(line, text, &q[i]);
            strcat(line, "\r\n");
            out(line);
        }
        _fmemset(&got, 0xCC, sizeof(got));
        WinGGetDIBPointer(first, (BITMAPINFO FAR *)&got);
        quad(line, "after the set, pHeader's entry 2: ", &got.colors[2]);
        strcat(line, "\r\n");
        out(line);
        SelectObject(dc, old);
    }
    DeleteDC(dc);
    out("done\r\n");
    return 0;
}
