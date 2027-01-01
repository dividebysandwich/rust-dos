/* Which picture Indeo Video Interactive 4's decoder gives for each packet
   of a film, through ICDecompress.

   C:\X\INTRO.PKT and the others hold a film's packets, as films.py writes
   them: width, height, count, then for each packet its length, its index
   flag (1 for a key frame) and its data.
   C:\X\IV41ORD.TXT gets a line for each call, and C:\X\FRAMES.RAW the
   pictures of INTRO's packets from 75 on, which pixels.py compares. */
#include <windows.h>
#include <vfw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *out, *frames;
static DWORD table[256], *film, count;
static BYTE **packet;
static DWORD *length, *key;
static BITMAPINFOHEADER in, o;
static BYTE *px;
static HMODULE lib;
static char path[MAX_PATH];

static DWORD crc(const BYTE *p, DWORD n)
{
    DWORD c = ~0u;
    while (n--) c = table[(c ^ *p++) & 255] ^ c >> 8;
    return ~c;
}

static HIC open_codec(void)
{
    return ICOpen(ICTYPE_VIDEO, mmioFOURCC('I','V','4','1'), ICMODE_DECOMPRESS);
}

/* Decodes the packets first to last - 1, each with `extra` in its flags,
   and logs the picture after each. */
static void play(HIC ic, DWORD first, DWORD last, DWORD extra)
{
    DWORD i;
    for (i = first; i < last && i < count; i++) {
        LRESULT r;
        DWORD type = 9;
        BYTE *d = packet[i];
        in.biSizeImage = length[i];
        if (length[i] >= 3) type = d[2] >> 2 & 7;
        memset(px, 0x55, o.biSizeImage);
        r = ICDecompress(ic, extra | (length[i] == 0 ? ICDECOMPRESS_NULLFRAME : key[i] ? 0 : ICDECOMPRESS_NOTKEYFRAME),
                         &in, d, &o, px);
        fprintf(out, "%lu key %lu type %lu len %lu ret %ld crc %08lX\n", i, key[i], type, length[i], (long)r, crc(px, o.biSizeImage));
        if (frames && i >= 75) fwrite(px, 1, o.biSizeImage, frames);
    }
}

static HIC start(const char *what)
{
    HIC ic = open_codec();
    fprintf(out, "== %s: open %d", what, ic != 0);
    if (ic) fprintf(out, " query %ld begin %ld", (long)ICDecompressQuery(ic, &in, &o), (long)ICDecompressBegin(ic, &in, &o));
    fprintf(out, "\n");
    return ic;
}

static void stop(HIC ic) { if (ic) { ICDecompressEnd(ic); ICClose(ic); } fflush(out); }

static void version(void)
{
    static BYTE v[8192]; DWORD h, n; VS_FIXEDFILEINFO *f; UINT len;
    n = GetFileVersionInfoSizeA(path, &h);
    if (n && n < sizeof v && GetFileVersionInfoA(path, 0, n, v) && VerQueryValueA(v, "\\", (void **)&f, &len))
        fprintf(out, " version %u.%u.%u.%u", HIWORD(f->dwFileVersionMS), LOWORD(f->dwFileVersionMS), HIWORD(f->dwFileVersionLS), LOWORD(f->dwFileVersionLS));
}

static void sequence(const char *what, const int *s, int n)
{
    HIC ic = start(what);
    if (ic) for (; n; n -= 3, s += 3) play(ic, s[0], s[1], s[2]);
    stop(ic);
}
#define SEQ(what, ...) { static const int s[] = {__VA_ARGS__}; sequence(what, s, sizeof s / sizeof *s); }

static void load(const char *name)
{
    DWORD size, got, k; BYTE *p; char file[64]; HANDLE f;
    sprintf(file, "C:\\X\\%s.PKT", name);
    f = CreateFileA(file, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    count = 0;
    if (f == INVALID_HANDLE_VALUE) { fprintf(out, "film %s: no file\n", name); return; }
    size = GetFileSize(f, 0);
    film = VirtualAlloc(0, size + 64, MEM_COMMIT, PAGE_READWRITE);
    ReadFile(f, film, size, &got, 0); CloseHandle(f);
    count = film[2];
    packet = calloc(count, sizeof *packet); length = calloc(count, 4); key = calloc(count, 4);
    for (k = 0, p = (BYTE *)(film + 3); k < count; k++) {
        length[k] = ((DWORD *)p)[0]; key[k] = ((DWORD *)p)[1]; packet[k] = p + 8; p += 8 + ((length[k] + 3) & ~3u);
    }
    in.biSize = sizeof in; in.biWidth = film[0]; in.biHeight = film[1]; in.biPlanes = 1; in.biBitCount = 24;
    in.biCompression = mmioFOURCC('I','V','4','1');
    o = in; o.biCompression = BI_RGB; o.biSizeImage = ((o.biWidth * 3 + 3) & ~3) * o.biHeight;
    px = VirtualAlloc(0, o.biSizeImage + 65536, MEM_COMMIT, PAGE_READWRITE);
    fprintf(out, "film %s: %lu by %lu, %lu packets\n", name, film[0], film[1], count);
    memset(px, 0x55, o.biSizeImage);
    fprintf(out, "unwritten %08lX\n", crc(px, o.biSizeImage));
}

static void all(const char *driver)
{
    static const char *const films[] = {"LOGO1", "LOGO2", "BAB1", "INTRO"};
    static int dumped;
    int i;
    lib = 0;
    if (driver) {
        WritePrivateProfileStringA("drivers32", "VIDC.IV41", driver, "SYSTEM.INI");
        lib = LoadLibraryA(driver);
    }
    fprintf(out, "codec %s:", driver ? driver : "built in");
    if (lib) { GetModuleFileNameA(lib, path, sizeof path); version(); }
    fprintf(out, "\n");
    for (i = 0; i < 4; i++) {
        load(films[i]);
        /* The pictures of the first codec. */
        if (i == 3 && !dumped) frames = fopen("C:\\X\\FRAMES.RAW", "wb");
        SEQ("all packets in order", 0, 100000, 0);
        if (frames) { fclose(frames); frames = 0; dumped = 1; }
    }
    /* INTRO's groups of 15: 45 is the key frame, 48, 51 and 54 inter
       frames, 57 a null frame, 58 and 59 droppable inter frames, the
       others bidirectional. */
    SEQ("0 to 49, then 75 to 89", 0, 50, 0, 75, 90, 0);
    SEQ("from the key frame 45", 45, 60, 0);
    SEQ("45 to 52 as preroll, then 53 to 59", 45, 53, ICDECOMPRESS_PREROLL, 53, 60, 0);
    SEQ("45 to 52 hurried, then 53 to 59", 45, 53, ICDECOMPRESS_HURRYUP, 53, 60, 0);
    SEQ("45 to 50, then from the null frame 57", 45, 51, 0, 57, 60, 0);
    SEQ("45 to 47, then from the null frame 57", 45, 48, 0, 57, 60, 0);
    SEQ("the key frame 45, then from the null frame 57", 45, 46, 0, 57, 60, 0);
    SEQ("45, 48, 51, 54 and from 57", 45, 46, 0, 48, 49, 0, 51, 52, 0, 54, 55, 0, 57, 60, 0);
    SEQ("45 to 57, 57 again, 58, 57, 59", 45, 58, 0, 57, 59, 0, 57, 58, 0, 59, 60, 0);
    SEQ("45 to 50, 60 to 64", 45, 51, 0, 60, 65, 0);
    SEQ("45 to 50, then 45 to 50 again", 45, 51, 0, 45, 51, 0);
    SEQ("45 to 54, then the key frame 45, then from 57", 45, 55, 0, 45, 46, 0, 57, 60, 0);
    SEQ("45 to 59, then 48 to 51", 45, 60, 0, 48, 52, 0);
    SEQ("45 to 59, then 49, 48", 45, 60, 0, 49, 50, 0, 48, 49, 0);
    SEQ("45 to 47, 58, then from 48", 45, 48, 0, 58, 59, 0, 48, 52, 0);
    SEQ("46, 48, 57 and 58 before any key frame, then 45 to 47", 46, 47, 0, 48, 49, 0, 57, 59, 0, 45, 48, 0);
    /* MIX: 0 to 14 are INTRO's 45 to 59, 15 a null frame of LOGO1's that
       repeats a picture (type 5), 16 the key frame with its type changed
       from 0 to 1, 17 the key frame without the inter frame inside its
       packet, 18 the inter frame 3 with FFh from its byte 2000 on. */
    load("MIX");
    SEQ("0, null 15, 1, 2, null 15, 3, null 15, 4 to 12, null 15, 13", 0, 1, 0, 15, 16, 0, 1, 3, 0, 15, 16, 0, 3, 4, 0, 15, 16, 0, 4, 13, 0, 15, 16, 0, 13, 14, 0);
    SEQ("0 to 2, type 1, 4, 12, 13", 0, 3, 0, 16, 17, 0, 4, 5, 0, 12, 14, 0);
    SEQ("17, 1, 3", 17, 18, 0, 1, 2, 0, 3, 4, 0);
    SEQ("17, 3 to 5, 12, 13", 17, 18, 0, 3, 6, 0, 12, 14, 0);
    SEQ("17, 3, 6, 9", 17, 18, 0, 3, 4, 0, 6, 7, 0, 9, 10, 0);
    SEQ("17, 13, 14, 3, 12, 13", 17, 18, 0, 13, 15, 0, 3, 4, 0, 12, 14, 0);
    SEQ("0 to 2, damaged 18, 4 to 7, 12, 13, 0, 1", 0, 3, 0, 18, 19, 0, 4, 8, 0, 12, 14, 0, 0, 2, 0);
    SEQ("0 to 12, 12, 3, 4, 6, 12", 0, 13, 0, 12, 13, 0, 3, 5, 0, 6, 7, 0, 12, 13, 0);
    SEQ("0 to 12, 1, 13, 3, 4, 6", 0, 13, 0, 1, 2, 0, 13, 14, 0, 3, 5, 0, 6, 7, 0);
    if (lib) FreeLibrary(lib);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR line, int d)
{
    DWORD k, r; int j;
    for (k = 0; k < 256; k++) { r = k; for (j = 0; j < 8; j++) r = r & 1 ? 0xEDB88320 ^ r >> 1 : r >> 1; table[k] = r; }
    out = fopen("C:\\X\\IV41ORD.TXT", "w");
    /* Windows 98 SE has ir41_32.ax but lists no IV41 driver, so the probe
       lists one in SYSTEM.INI, as a game's setup does. A codec opened with
       ICOpenFunction refuses every frame. rust-dos's built-in MSVFW32 has
       no ICOpenFunction, and its ICOpen gives its own codec. */
    if (GetProcAddress(GetModuleHandleA("MSVFW32.DLL"), "ICOpenFunction")) {
        all("IR41_32.AX");
        all("C:\\X\\IR41_32.DLL");
    } else all(0);
    fprintf(out, "done\n"); fclose(out);
    return 0;
}
