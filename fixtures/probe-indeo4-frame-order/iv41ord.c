/* Which picture Indeo Video Interactive 4's decoder gives for each packet
   of a film, through ICDecompress.

   C:\X\INTRO.PKT and the others hold a film's packets, as films.py writes
   them: width, height, count, then for each packet its length, its index
   flag (1 for a key frame), a field of its header (9 without one) and its
   data. C:\X\IV41ORD.TXT gets a line for each call, and C:\X\PICTURES.RAW
   each new picture of the first codec in the order they appear, which
   pixels.py compares. */
#include <windows.h>
#include <vfw.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *out, *raw;
static DWORD table[256], count, seen[4096], known;
static BYTE **packet;
static DWORD *length, *key, *field;
static BITMAPINFOHEADER in, o;
static BYTE *px, *work;
#define WORK (1 << 18)
static char path[MAX_PATH];
static jmp_buf next;
static HDRAWDIB draw;
static HDC dc;
static BYTE *section;

/* The cases: a film, and its packets in the order they are decoded. After
   a packet or a range, p is ICDECOMPRESS_PREROLL, h ICDECOMPRESS_HURRYUP,
   k the flags of a key frame, and x ICDecompressEx. q is a preroll with
   ICDecompressEx, n ICDECOMPRESS_NULLFRAME with the packet still there, e
   the same with a biSizeImage of 0, and z that size without the flag. R is ICDecompressEnd
   and ICDecompressBegin on the same handle, and 16 bits stands for an
   output of 16 bits a pixel, in place of 24. DrawDib is DrawDibDraw of the
   packets to a 24-bit DIB section.

   INTRO's groups have 15 packets: 45 is the key frame, 48, 51 and 54 inter
   frames, 57 a null frame, 58 and 59 inter frames that no other is made
   from, the others bidirectional.

   MIX: 0 to 14 are INTRO's 45 to 59. 15 is a null frame of LOGO1's that
   repeats a picture (type 5). 16 to 31 are made from these:
     16 the key frame with its type changed from 0 to 1
     17 the key frame without the inter frame inside its packet
     18 the inter frame 3 damaged from its byte 2000 on
     19, 20, 21 the inter frame 3 with the field 0, 1, and without it
     22 the key frame damaged from its byte 2000 on
     23 the key frame without a start code
     24 the key frame, the inter frame inside its packet damaged
     25 the bidirectional frame 4 damaged
     26 the type 4 frame 13 damaged
     27 the key frame 17 with its own headers and only empty tiles
     28 the inter frame 3 with another picture size in its header
     29 the key frame 17 without the end of its version string
     30 the bidirectional frame 1 with only empty tiles
     31 the key frame 17 with its last band's tiles empty
     32 the inter frame 19, whose field is 0, damaged
     33, 34, 35 the key frame 17 with its type changed to 1, and the field
        0, none and 2
     36, 37, 38 the key frame 17, the bidirectional frame 4 and the type 4
        frame 13 with another picture size in their headers
   LOGO1's 60 is its inter frame 8 with the field 2. */
static const char *const cases[] = {
    "LOGO1 0-59",
    "LOGO2 0-59",
    "BAB1 0-59",
    "WONDER00 0-59",
    "INTRO 0-104",
    "INTRO 0-49 75-89",
    "INTRO 45-52p 53-59",
    "INTRO 45-52h 53-59",
    "INTRO 45-50 57-59",
    "INTRO 45-47 57-59",
    "INTRO 45 57-59",
    "INTRO 45-53 57",
    "INTRO 45 48 51 54 57-59",
    "INTRO 45-57 57-58 57 59",
    "INTRO 45-50 60-64",
    "INTRO 45-50 45-50",
    "INTRO 45-54 45 57-59",
    "INTRO 45-59 48-51",
    "INTRO 45-59 49 48",
    "INTRO 45-47 58 48-51",
    "INTRO 46 48 57-58 45-47",
    "INTRO 45-50 R 51-59",
    "INTRO 45-57x 57x 45x",
    "INTRO 16 bits 45-57 57 45",
    "INTRO 16 bits 45-57x 57x",
    "MIX 0 15 1-2 15 3 15 4-12 15 13",
    "MIX 15 0",
    "MIX 17 3 15 4",
    "MIX 0-12 12 15 0",
    "MIX 0-2 16 4 12-13",
    "MIX 0-2 16k 1 3 12",
    "MIX 17 1 3",
    "MIX 17 3-7 12-13",
    "MIX 17 3 6 9",
    "MIX 17 3 12 6 12",
    "MIX 17 12-13 0-1",
    "MIX 17 13-14 3 12-13",
    "MIX 0-2 18 4-7 12-13 0-1",
    "MIX 0-2 18 12-13 0-1",
    "MIX 0-2 18 6-7 12",
    "MIX 0-2 13 12 14 0-1",
    "MIX 0-12 12 3-4 6 12",
    "MIX 0-12 12 0-1",
    "MIX 0-12 1 13 3-4 6",
    "MIX 0-2 19 4-7 12-13",
    "MIX 0-2 20 4-7 12-13",
    "MIX 0-2 21 4-7 12-13",
    "LOGO1 0 60 9-11",
    "MIX 0-2 22 4 3 12-13 0-1",
    "MIX 0-2 23 4-7 12-13",
    "MIX 24 1 3-4 12-13",
    "MIX 0-3 25 5-7 12-13",
    "MIX 0-2 26 1 3-4 12-13",
    "MIX 27 13",
    "MIX 0-2 27 1 3-4",
    "MIX 0-3 27 13",
    "MIX 0-2 22 27 13",
    "MIX 0-2 28 4 3 0-1",
    "MIX 0-2 29 1 3-4 12",
    "MIX 0 30",
    "MIX 0-3 30 4",
    "MIX 31 13",
    "MIX 0-2 31 1 13",
    "MIX 0-3 31 13",
    "MIX 0-2 32 4 12-13",
    "MIX 0-2 32 13 3 4",
    "INTRO 45-47 48n 49-51",
    "INTRO 45-47 48e 49-51",
    "INTRO 45-47 48z 49-51",
    "INTRO 45-47q 48-50",
    "MIX 0-2p 15 3-4",
    "MIX 0-12p 13p 14",
    "MIX 0-2 18p 6",
    "MIX 0 15p 1 12p 15",
    "MIX 0-2 33 1 3-4",
    "MIX 0-2 34 4 3 12-13",
    "MIX 0-2 35 4 12-13",
    "MIX 0-2 36 1 3-4",
    "MIX 0-2 37 1 3-4",
    "MIX 0-2 38 1 3-4",
    "MIX 17 12 28 0",
    "MIX 22 0",
    "MIX DrawDib 0-3 27 4",
    "MIX DrawDib 17 1 3 13",
    "INTRO DrawDib 45-57 57 45",
    "WONDER00 DrawDib 0-8",
};

static DWORD crc(const BYTE *p, DWORD n)
{
    DWORD c = ~0u;
    while (n--) c = table[(c ^ *p++) & 255] ^ c >> 8;
    return ~c;
}

static void version(void)
{
    static BYTE v[8192];
    DWORD h, n = GetFileVersionInfoSizeA(path, &h), m, l;
    VS_FIXEDFILEINFO *f;
    UINT len;
    if (!n || n > sizeof v || !GetFileVersionInfoA(path, 0, n, v) ||
        !VerQueryValueA(v, "\\", (void **)&f, &len))
        return;
    m = f->dwFileVersionMS;
    l = f->dwFileVersionLS;
    fprintf(out, " version %u.%u.%u.%u", HIWORD(m), LOWORD(m), HIWORD(l), LOWORD(l));
}

static void back(void)
{
    longjmp(next, 1);
}

/* A codec that crashes on a damaged packet ends the case, and the thread
   goes on with the next one. */
static LONG WINAPI crash(EXCEPTION_POINTERS *e)
{
    fprintf(out, "crash %08lX\n", e->ExceptionRecord->ExceptionCode);
    e->ContextRecord->Eip = (DWORD)back;
    e->ContextRecord->Esp = ((e->ContextRecord->Esp - 64) & ~15u) - 4;
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void begin(HIC ic)
{
    LONG query = ICDecompressQuery(ic, &in, &o);
    fprintf(out, "query %ld begin %ld\n", query, (LONG)ICDecompressBegin(ic, &in, &o));
}

/* Decodes the packet i and logs the picture after it. */
static void decode(HIC ic, DWORD i, char how)
{
    DWORD flags = key[i] || how == 'k' ? 0 : ICDECOMPRESS_NOTKEYFRAME, type = 9, sum, k;
    BYTE *d = work;
    LONG r;
    /* The codec reads past the end of a damaged packet, here to zeros. */
    memset(work, 0, WORK);
    memcpy(work, packet[i], length[i]);
    if (length[i] == 0) flags = ICDECOMPRESS_NULLFRAME;
    if (length[i] >= 3) type = d[2] >> 2 & 7;
    if (how == 'h') flags |= ICDECOMPRESS_HURRYUP;
    if (how == 'p' || how == 'q') flags |= ICDECOMPRESS_PREROLL;
    if (how == 'n' || how == 'e') flags |= ICDECOMPRESS_NULLFRAME;
    in.biSizeImage = how == 'e' || how == 'z' ? 0 : length[i];
    memset(px, 0x55, o.biSizeImage);
    if (draw) {
        memset(section, 0x55, o.biSizeImage);
        r = DrawDibDraw(draw, dc, 0, 0, in.biWidth, in.biHeight, &in, d, 0, 0, in.biWidth,
                        in.biHeight, flags & ICDECOMPRESS_NOTKEYFRAME ? DDF_NOTKEYFRAME : 0);
        GdiFlush();
        memcpy(px, section, o.biSizeImage);
    } else if (how == 'x' || how == 'q')
        r = ICDecompressEx(ic, flags, &in, d, 0, 0, in.biWidth, in.biHeight, &o, px, 0, 0,
                           in.biWidth, in.biHeight);
    else
        r = ICDecompress(ic, flags, &in, d, &o, px);
    sum = crc(px, o.biSizeImage);
    fprintf(out, "%lu%c type %lu field %lu len %lu ret %ld crc %08lX\n", i, how, type, field[i],
            length[i], r, sum);
    for (k = 0; k < known && seen[k] != sum; k++);
    if (k == known && known < 4096) {
        seen[known++] = sum;
        if (raw) fwrite(px, 1, o.biSizeImage, raw);
    }
}

static int load(const char *name)
{
    static char now[16];
    static DWORD *film;
    static HANDLE f;
    DWORD size, got, k;
    BYTE *p;
    char file[64];
    if (strcmp(name, now)) {
        sprintf(file, "C:\\X\\%s.PKT", name);
        f = CreateFileA(file, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
        if (f == INVALID_HANDLE_VALUE) return 0;
        strcpy(now, name);
        size = GetFileSize(f, 0);
        film = VirtualAlloc(0, size + 64, MEM_COMMIT, PAGE_READWRITE);
        ReadFile(f, film, size, &got, 0);
        CloseHandle(f);
        count = film[2];
        packet = calloc(count, sizeof *packet);
        length = calloc(count, 4);
        key = calloc(count, 4);
        field = calloc(count, 4);
        for (k = 0, p = (BYTE *)(film + 3); k < count; k++) {
            length[k] = ((DWORD *)p)[0];
            key[k] = ((DWORD *)p)[1];
            field[k] = ((DWORD *)p)[2];
            packet[k] = p + 12;
            p += 12 + ((length[k] + 3) & ~3u);
        }
    }
    memset(&in, 0, sizeof in);
    in.biSize = sizeof in;
    in.biWidth = film[0];
    in.biHeight = film[1];
    in.biPlanes = 1;
    in.biBitCount = 24;
    in.biCompression = mmioFOURCC('I','V','4','1');
    return 1;
}

/* Decodes the packets that a case lists. */
static void packets(HIC ic, const char *text)
{
    DWORD first, last;
    char how;
    int used;
    while (*text) {
        text++;
        if (*text == 'R') {
            fprintf(out, "end %ld ", (LONG)ICDecompressEnd(ic));
            begin(ic);
            text++;
            continue;
        }
        sscanf(text, "%lu%n", &first, &used);
        text += used;
        last = first;
        if (*text == '-') { sscanf(text + 1, "%lu%n", &last, &used); text += used + 1; }
        how = *text && *text != ' ' ? *text++ : ' ';
        for (; first <= last && first < count; first++) decode(ic, first, how);
    }
}

static void run(const char *text)
{
    char name[16];
    int used, bits = 24;
    HIC ic;
    draw = 0;
    sscanf(text, "%15s%n", name, &used);
    fprintf(out, "== %s: ", text);
    if (!load(name)) { fprintf(out, "no file\n"); return; }
    text += used;
    if (!strncmp(text, " 16 bits", 8)) { bits = 16; text += 8; }
    o = in;
    o.biBitCount = bits;
    o.biCompression = BI_RGB;
    o.biSizeImage = ((o.biWidth * bits / 8 + 3) & ~3) * o.biHeight;
    memset(px, 0x55, o.biSizeImage);
    fprintf(out, "unwritten %08lX ", crc(px, o.biSizeImage));
    if (!strncmp(text, " DrawDib", 8)) {
        text += 8;
        dc = CreateCompatibleDC(0);
        SelectObject(dc, CreateDIBSection(dc, (BITMAPINFO *)&o, DIB_RGB_COLORS, (void **)&section,
                                          0, 0));
        draw = DrawDibOpen();
        fprintf(out, "\n");
        packets(0, text);
        DrawDibClose(draw);
        draw = 0;
        return;
    }
    ic = ICOpen(ICTYPE_VIDEO, in.biCompression, ICMODE_DECOMPRESS);
    if (!ic) { fprintf(out, "no codec\n"); return; }
    begin(ic);
    packets(ic, text);
    ICDecompressEnd(ic);
    ICClose(ic);
}

static void all(const char *driver)
{
    HMODULE lib = 0;
    DWORD i;
    if (driver) {
        WritePrivateProfileStringA("drivers32", "VIDC.IV41", driver, "SYSTEM.INI");
        lib = LoadLibraryA(driver);
    }
    fprintf(out, "codec %s:", driver ? driver : "built in");
    if (lib) { GetModuleFileNameA(lib, path, sizeof path); version(); }
    fprintf(out, "\n");
    known = 0;
    for (i = 0; i < sizeof cases / sizeof *cases; i++) {
        if (!setjmp(next)) run(cases[i]);
        fclose(out);
        out = fopen("C:\\X\\IV41ORD.TXT", "a");
    }
    if (raw) { fclose(raw); raw = 0; }
    if (lib) FreeLibrary(lib);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR line, int d)
{
    DWORD k, r;
    int j;
    for (k = 0; k < 256; k++) {
        for (r = k, j = 0; j < 8; j++) r = r & 1 ? 0xEDB88320 ^ r >> 1 : r >> 1;
        table[k] = r;
    }
    SetUnhandledExceptionFilter(crash);
    px = VirtualAlloc(0, 1 << 22, MEM_COMMIT, PAGE_READWRITE);
    work = VirtualAlloc(0, WORK, MEM_COMMIT, PAGE_READWRITE);
    out = fopen("C:\\X\\IV41ORD.TXT", "w");
    raw = fopen("C:\\X\\PICTURES.RAW", "wb");
    /* Windows 98 SE has ir41_32.ax but lists no IV41 driver, so the probe
       lists one in SYSTEM.INI, as a game's setup does. rust-dos's built-in
       MSVFW32 has no ICOpenFunction, and its ICOpen gives its own codec. */
    if (GetProcAddress(GetModuleHandleA("MSVFW32.DLL"), "ICOpenFunction")) {
        /* The game's own, under another name: a second DLL of the name of
           one that is loaded isn't loaded from another folder. */
        all("C:\\X\\GAME41.AX");
        all("IR41_32.AX");
        all("C:\\X\\IR41_32.DLL");
    } else all(0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
