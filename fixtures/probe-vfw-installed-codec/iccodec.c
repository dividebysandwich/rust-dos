/* PRBCODEC.DLL and its copies: a video codec of our own that logs every
   message its DriverProc gets. It takes frames whose biCompression is its
   FourCC, PRB1 as PRBCODEC.DLL and PRB2 as PRBCODE2.DLL, and gives 24-bit
   DIBs, each filled with the frame's first byte. What it refuses is in
   C:\PRB\MODE.TXT: L fails DRV_LOAD, E DRV_ENABLE, O DRV_OPEN, V DRV_OPEN
   with dwError set, Q ICM_DECOMPRESS_QUERY, B ICM_DECOMPRESS_BEGIN. */
#include "iclog.h"

#define KEEP 0xFFFFFFFF
static HMODULE self;
static DWORD mine, opened;

static char mode(void)
{
    char c = 0;
    DWORD got = 0;
    HANDLE f = CreateFileA("C:\\PRB\\MODE.TXT", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (f == INVALID_HANDLE_VALUE)
        return 0;
    ReadFile(f, &c, 1, &got, 0);
    CloseHandle(f);
    return got ? c : 0;
}

static const char *name(UINT m)
{
    switch (m) {
    case DRV_LOAD: return "DRV_LOAD";
    case DRV_ENABLE: return "DRV_ENABLE";
    case DRV_OPEN: return "DRV_OPEN";
    case DRV_CLOSE: return "DRV_CLOSE";
    case DRV_DISABLE: return "DRV_DISABLE";
    case DRV_FREE: return "DRV_FREE";
    case ICM_GETINFO: return "ICM_GETINFO";
    case ICM_GETSTATE: return "ICM_GETSTATE";
    case ICM_SETSTATE: return "ICM_SETSTATE";
    case ICM_ABOUT: return "ICM_ABOUT";
    case ICM_DECOMPRESS_QUERY: return "ICM_DECOMPRESS_QUERY";
    case ICM_DECOMPRESS_GET_FORMAT: return "ICM_DECOMPRESS_GET_FORMAT";
    case ICM_DECOMPRESS_BEGIN: return "ICM_DECOMPRESS_BEGIN";
    case ICM_DECOMPRESS: return "ICM_DECOMPRESS";
    case ICM_DECOMPRESS_END: return "ICM_DECOMPRESS_END";
    case ICM_DECOMPRESS_GET_PALETTE: return "ICM_DECOMPRESS_GET_PALETTE";
    case ICM_DECOMPRESS_SET_PALETTE: return "ICM_DECOMPRESS_SET_PALETTE";
    case ICM_DECOMPRESSEX_QUERY: return "ICM_DECOMPRESSEX_QUERY";
    case ICM_DECOMPRESSEX_BEGIN: return "ICM_DECOMPRESSEX_BEGIN";
    case ICM_DECOMPRESSEX: return "ICM_DECOMPRESSEX";
    case ICM_DECOMPRESSEX_END: return "ICM_DECOMPRESSEX_END";
    case ICM_COMPRESS_QUERY: return "ICM_COMPRESS_QUERY";
    case ICM_DRAW_QUERY: return "ICM_DRAW_QUERY";
    case ICM_DRAW_BEGIN: return "ICM_DRAW_BEGIN";
    case ICM_DRAW_WINDOW: return "ICM_DRAW_WINDOW";
    case ICM_DRAW_SUGGESTFORMAT: return "ICM_DRAW_SUGGESTFORMAT";
    case ICM_GETDEFAULTQUALITY: return "ICM_GETDEFAULTQUALITY";
    }
    return "?";
}

static void format(const char *what, BITMAPINFOHEADER *b)
{
    char c[8];
    if (!b || (DWORD)b == KEEP) {
        put("      %s %08lX\r\n", what, (DWORD)b);
        return;
    }
    put("      %s size %lu %ldx%ld planes %u bits %u comp %s image %lu used %lu\r\n", what, b->biSize,
        b->biWidth, b->biHeight, b->biPlanes, b->biBitCount, four(b->biCompression, c),
        b->biSizeImage, b->biClrUsed);
}

static DWORD takes(BITMAPINFOHEADER *in, BITMAPINFOHEADER *out)
{
    if (!in || in->biCompression != mine)
        return (DWORD)ICERR_BADFORMAT;
    if (out && (out->biCompression != BI_RGB || out->biBitCount != 24 ||
                out->biWidth != in->biWidth || out->biHeight != in->biHeight))
        return (DWORD)ICERR_BADFORMAT;
    return ICERR_OK;
}

static void fill(BYTE *bits, BITMAPINFOHEADER *b, BYTE value)
{
    DWORD i, n = ((b->biWidth * 3 + 3) & ~3) * (b->biHeight < 0 ? -b->biHeight : b->biHeight);
    for (i = 0; i < n; i++)
        bits[i] = value;
}

static DWORD answer(DWORD id, UINT m, LPARAM a, LPARAM b)
{
    char x[8], y[8], how = mode();
    switch (m) {
    case DRV_LOAD:
        return how != 'L';
    case DRV_ENABLE:
        return how != 'E';
    case DRV_DISABLE:
    case DRV_FREE:
    case DRV_CLOSE:
        return 1;
    case DRV_OPEN:
        if (a) {
            /* The text at lParam1, in either character set. */
            char *t = (char *)a;
            if (!t[0])
                put("      lParam1 is empty\r\n");
            else
                put(t[1] ? "      lParam1 '%s'\r\n" : "      lParam1 '%ls' (wide)\r\n", t);
        }
        if (b) {
            ICOPEN *o = (ICOPEN *)b;
            put("      ICOPEN size %lu type %s handler %s version %lX flags %lX error %ld "
                "reserved %lX %lX node %lX\r\n",
                o->dwSize, four(o->fccType, x), four(o->fccHandler, y), o->dwVersion, o->dwFlags,
                (LONG)o->dwError, (DWORD)o->pV1Reserved, (DWORD)o->pV2Reserved, o->dnDevNode);
            if (how == 'V') {
                o->dwError = (DWORD)ICERR_MEMORY;
                return 0;
            }
        }
        if (how == 'O')
            return 0;
        return 0x5000 + ++opened;
    case ICM_GETINFO: {
        ICINFO *i = (ICINFO *)a;
        if (!i)
            return sizeof(ICINFO);
        put("      ICINFO size %lu, cb %lu, driver %d\r\n", i->dwSize, (DWORD)b, (int)i->szDriver[0]);
        if (b < sizeof(ICINFO))
            return 0;
        i->dwSize = sizeof(ICINFO);
        i->fccType = ICTYPE_VIDEO;
        i->fccHandler = mine;
        i->dwFlags = 0;
        i->dwVersion = 0x12345678;
        i->dwVersionICM = ICVERSION;
        MultiByteToWideChar(CP_ACP, 0, "Probe", -1, i->szName, 16);
        MultiByteToWideChar(CP_ACP, 0, "Probe codec", -1, i->szDescription, 128);
        return sizeof(ICINFO);
    }
    case ICM_DECOMPRESS_QUERY:
    case ICM_DECOMPRESS_BEGIN:
        format("in ", (BITMAPINFOHEADER *)a);
        format("out", (BITMAPINFOHEADER *)b);
        if (how == (m == ICM_DECOMPRESS_QUERY ? 'Q' : 'B'))
            return (DWORD)ICERR_BADFORMAT;
        return takes((BITMAPINFOHEADER *)a, (BITMAPINFOHEADER *)b);
    case ICM_DECOMPRESS_GET_FORMAT: {
        BITMAPINFOHEADER *in = (BITMAPINFOHEADER *)a, *out = (BITMAPINFOHEADER *)b;
        format("in ", in);
        if (takes(in, 0))
            return (DWORD)ICERR_BADFORMAT;
        if (!out)
            return sizeof *out;
        *out = *in;
        out->biSize = sizeof *out;
        out->biBitCount = 24;
        out->biCompression = BI_RGB;
        out->biSizeImage = ((in->biWidth * 3 + 3) & ~3) * in->biHeight;
        out->biClrUsed = out->biClrImportant = 0;
        return sizeof *out;
    }
    case ICM_DECOMPRESS: {
        ICDECOMPRESS *d = (ICDECOMPRESS *)a;
        put("      ICDECOMPRESS flags %lX ckid %s cb %lu data %02X\r\n", d->dwFlags,
            four(d->ckid, x), (DWORD)b, d->lpInput ? *(BYTE *)d->lpInput : 0);
        format("in ", d->lpbiInput);
        format("out", d->lpbiOutput);
        if (!(d->dwFlags & (ICDECOMPRESS_NULLFRAME | ICDECOMPRESS_HURRYUP)))
            fill(d->lpOutput, d->lpbiOutput, *(BYTE *)d->lpInput);
        return ICERR_OK;
    }
    case ICM_DECOMPRESSEX_QUERY:
    case ICM_DECOMPRESSEX_BEGIN:
    case ICM_DECOMPRESSEX: {
        ICDECOMPRESSEX *d = (ICDECOMPRESSEX *)a;
        put("      ICDECOMPRESSEX flags %lX cb %lu src %d,%d %dx%d dst %d,%d %dx%d\r\n", d->dwFlags,
            (DWORD)b, d->xSrc, d->ySrc, d->dxSrc, d->dySrc, d->xDst, d->yDst, d->dxDst, d->dyDst);
        format("in ", d->lpbiSrc);
        format("out", d->lpbiDst);
        return (DWORD)ICERR_UNSUPPORTED;
    }
    case ICM_DECOMPRESS_END:
        return ICERR_OK;
    }
    return m < DRV_USER ? 1 : (DWORD)ICERR_UNSUPPORTED;
}

LRESULT WINAPI DriverProc(DWORD id, HDRVR h, UINT m, LPARAM a, LPARAM b)
{
    DWORD r;
    char x[8];
    put("    [%s] %s %04X id %lX driver %s, %s, %s\r\n", four(mine, x), name(m), m, id,
        h ? "set" : "0", a ? "set" : "0", b ? "set" : "0");
    r = answer(id, m, a, b);
    if (m == ICM_GETINFO || m == DRV_OPEN || (LONG)r < 0)
        put("      answers %ld\r\n", (LONG)r);
    return r;
}

BOOL WINAPI entry(HINSTANCE h, DWORD why, void *p)
{
    char file[MAX_PATH], x[8];
    if (why == DLL_PROCESS_ATTACH || why == DLL_PROCESS_DETACH) {
        self = h;
        GetModuleFileNameA(h, file, sizeof file);
        mine = lstrlenA(file) > 5 && file[lstrlenA(file) - 5] == '2' ? mmioFOURCC('P', 'R', 'B', '2')
                                                                      : mmioFOURCC('P', 'R', 'B', '1');
        put("    [%s] DLL %s\r\n", four(mine, x), why == DLL_PROCESS_ATTACH ? "attach" : "detach");
    }
    return TRUE;
}
