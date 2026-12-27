/* AVI probe (issue 3844): what AVIStreamRead does with
 * AVISTREAMREAD_CONVENIENT (-1 samples), and with no buffer or no
 * plBytes and plSamples, in a video stream of one frame a chunk, a video
 * stream of fixed-size samples and two audio streams read by blocks,
 * and in two of them again with a dwStart of 3. A windowed program with
 * no window.
 *
 * It makes its own AVI files in C:\AVICNV with its own code, reads each
 * one's header back, and opens no codec. Its log is C:\AVICNV\AVICNV.TXT,
 * flushed after each line, and ends with "done".
 *
 * Each stream's data is a slice of `pattern`, which starts at its first
 * byte. In it, any two bytes in a row come only once, and no byte is EE.
 * The buffer is filled with EE before each read, so the log shows where
 * a read's data starts in the stream (place) and how many bytes it wrote
 * (wrote: the last byte that isn't EE, and one).
 */
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>

#define DATA 16384
#define BUFFER 0x10047
#define VIDS 0x73646976UL
#define AUDS 0x73647561UL
#define CONVENIENT (-1L)
#define UNSET 0x5A5A5A5AL

typedef struct {
    DWORD fccType, fccHandler, dwFlags, dwCaps;
    WORD wPriority, wLanguage;
    DWORD dwScale, dwRate, dwStart, dwLength, dwInitialFrames;
    DWORD dwSuggestedBufferSize, dwQuality, dwSampleSize;
    RECT rcFrame;
    DWORD dwEditCount, dwFormatChangeCount;
    char szName[64];
} STREAMINFO; /* AVISTREAMINFOA, 140 bytes */

typedef void (WINAPI *INIT)(void);
typedef HRESULT (WINAPI *OPENFILE)(void **, LPCSTR, DWORD, LONG, UINT, void *);
typedef HRESULT (WINAPI *INFO)(void *, STREAMINFO *, LONG);
typedef HRESULT (WINAPI *READ)(void *, LONG, LONG, void *, LONG, LONG *, LONG *);
typedef ULONG (WINAPI *RELEASE)(void *);

static FILE *out;
static BYTE pattern[DATA];
static BYTE file[DATA + 2048];
static BYTE buffer[BUFFER];
static DWORD used;
static READ rd;

static void say(const char *text, ...)
{
    va_list args;

    va_start(args, text);
    vfprintf(out, text, args);
    va_end(args);
    fputc('\n', out);
    fflush(out);
}

static void put(const void *data, DWORD size)
{
    memcpy(file + used, data, size);
    used += size;
}

static void put32(DWORD value)
{
    put(&value, 4);
}

static void put16(WORD value)
{
    put(&value, 2);
}

/* A chunk's or a list's ID and a size that `end_chunk` sets. */
static DWORD begin(const char *id)
{
    put(id, 4);
    put32(0);
    return used;
}

static void end_chunk(DWORD start)
{
    DWORD size = used - start;

    memcpy(file + start - 4, &size, 4);
    if (size & 1)
        used++; /* chunks start at even offsets */
}

typedef struct {
    const char *name, *file;
    DWORD type;        /* VIDS or AUDS */
    DWORD sample;      /* dwSampleSize */
    DWORD length;      /* dwLength */
    DWORD first;       /* dwStart */
    WORD align;        /* nBlockAlign of an audio stream */
    int count;         /* chunks */
    DWORD sizes[8];    /* their sizes */
} CASE;

/* Write the AVI file of `c`. */
static int make(const CASE *c)
{
    DWORD riff, hdrl, strl, at, movi, offset[8], data = 0, largest = 0;
    const char *id = c->type == VIDS ? "00db" : "00wb";
    FILE *f;
    int i;

    for (i = 0; i < c->count; i++)
        if (c->sizes[i] > largest)
            largest = c->sizes[i];
    memset(file, 0, sizeof file);
    used = 0;
    riff = begin("RIFF");
    put("AVI ", 4);
    hdrl = begin("LIST");
    put("hdrl", 4);
    at = begin("avih");
    put32(66667);          /* dwMicroSecPerFrame */
    put32(44100);          /* dwMaxBytesPerSec */
    put32(0);              /* dwPaddingGranularity */
    put32(0x10);           /* dwFlags: AVIF_HASINDEX */
    put32(c->count);       /* dwTotalFrames */
    put32(0);              /* dwInitialFrames */
    put32(1);              /* dwStreams */
    put32(largest);        /* dwSuggestedBufferSize */
    put32(8);              /* dwWidth */
    put32(8);              /* dwHeight */
    used += 16;            /* reserved */
    end_chunk(at);
    strl = begin("LIST");
    put("strl", 4);
    at = begin("strh");
    put32(c->type);
    put32(0);              /* fccHandler */
    put32(0);              /* dwFlags */
    put32(0);              /* wPriority and wLanguage */
    put32(0);              /* dwInitialFrames */
    put32(1);              /* dwScale */
    put32(15);             /* dwRate */
    put32(c->first);       /* dwStart */
    put32(c->length);
    put32(largest);        /* dwSuggestedBufferSize */
    put32(0);              /* dwQuality */
    put32(c->sample);      /* dwSampleSize */
    used += 8;             /* rcFrame */
    end_chunk(at);
    at = begin("strf");
    if (c->type == VIDS) {
        put32(40);         /* BITMAPINFOHEADER: biSize */
        put32(8);          /* biWidth */
        put32(8);          /* biHeight */
        put16(1);          /* biPlanes */
        put16(24);         /* biBitCount */
        put32(0);          /* biCompression: BI_RGB */
        put32(8 * 8 * 3);  /* biSizeImage */
        used += 16;        /* resolution and colours */
    } else {
        put16(1);          /* PCM */
        put16(c->align / 2);
        put32(22050);
        put32(22050UL * c->align);
        put16(c->align);
        put16(16);
        put16(0);          /* cbSize */
    }
    end_chunk(at);
    end_chunk(strl);
    end_chunk(hdrl);
    movi = begin("LIST");
    put("movi", 4);
    for (i = 0; i < c->count; i++) {
        offset[i] = used - movi;
        at = begin(id);
        put(pattern + data, c->sizes[i]);
        data += c->sizes[i];
        end_chunk(at);
    }
    end_chunk(movi);
    at = begin("idx1");
    for (i = 0; i < c->count; i++) {
        put(id, 4);
        put32(0x10);       /* AVIIF_KEYFRAME */
        put32(offset[i]);
        put32(c->sizes[i]);
    }
    end_chunk(at);
    end_chunk(riff);

    f = fopen(c->file, "wb");
    if (f == NULL) {
        say("  can't make the file");
        return 0;
    }
    i = fwrite(file, 1, used, f) == used;
    if (fclose(f) != 0)
        i = 0;
    if (!i)
        say("  can't write the file");
    return i;
}

/* Where the `got` bytes at the start of the buffer are in `pattern`, or
 * -1. */
static long place(long got)
{
    long at;

    if (got <= 0)
        return -1;
    if (got > 16)
        got = 16;
    for (at = 0; at + got <= DATA; at++)
        if (memcmp(pattern + at, buffer, got) == 0)
            return at;
    return -1;
}

/* One read. `to` is 1 for the buffer, 0 for none; `outs` has 1 for
 * plBytes and 2 for plSamples. The log gives the result, the values of
 * the pointers given (UNSET if the read left them), how many bytes of
 * the buffer it wrote, and where they came from. */
static void try_read(void *stream, LONG start, LONG samples, int to,
                     LONG size, int outs)
{
    LONG got = UNSET, count = UNSET;
    long wrote, at;
    char bytes[64], pointers[64];
    HRESULT r;

    memset(buffer, 0xEE, sizeof buffer);
    r = rd(stream, start, samples, to ? buffer : NULL, size,
           outs & 1 ? &got : NULL, outs & 2 ? &count : NULL);
    for (wrote = BUFFER; wrote > 0 && buffer[wrote - 1] == 0xEE; wrote--)
        ;
    at = place(wrote);
    pointers[0] = 0;
    if (outs & 1)
        sprintf(pointers, " bytes %ld", got);
    else
        strcat(pointers, " bytes NULL");
    if (outs & 2)
        sprintf(pointers + strlen(pointers), " samples %ld", count);
    else
        strcat(pointers, " samples NULL");
    sprintf(bytes, "wrote %ld place %ld", wrote, at);
    say("  read start %ld samples %ld buffer %s size %ld: %08lX%s %s",
        start, samples, to ? "yes" : "NULL", size, (DWORD)r, pointers,
        bytes);
}

static void version(void)
{
    static BYTE data[4096];
    char path[MAX_PATH];
    VS_FIXEDFILEINFO *info;
    DWORD ignored, size;
    UINT len;
    HMODULE dll = GetModuleHandleA("AVIFIL32.DLL");

    path[0] = 0;
    GetModuleFileNameA(dll, path, sizeof path);
    size = GetFileVersionInfoSizeA(path, &ignored);
    if (size == 0 || size > sizeof data
        || !GetFileVersionInfoA(path, 0, size, data)
        || !VerQueryValueA(data, "\\", (void **)&info, &len)) {
        say("AVIFIL32: no version");
        return;
    }
    say("AVIFIL32: version %u.%u.%u.%u",
        HIWORD(info->dwFileVersionMS), LOWORD(info->dwFileVersionMS),
        HIWORD(info->dwFileVersionLS), LOWORD(info->dwFileVersionLS));
}

/* The reads of one stream, whose last sample is `last`. */
static void reads(void *stream, LONG last, LONG little)
{
    /* Grom's read, and the same with the pointers. */
    try_read(stream, 0, CONVENIENT, 1, BUFFER, 0);
    try_read(stream, 0, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, 0, CONVENIENT, 1, BUFFER, 1);
    try_read(stream, 0, CONVENIENT, 1, BUFFER, 2);
    try_read(stream, 1, CONVENIENT, 1, BUFFER, 0);
    try_read(stream, 1, CONVENIENT, 1, BUFFER, 3);
    /* No buffer. */
    try_read(stream, 0, CONVENIENT, 0, 0, 0);
    try_read(stream, 0, CONVENIENT, 0, 0, 3);
    try_read(stream, 0, CONVENIENT, 0, BUFFER, 3);
    try_read(stream, 1, CONVENIENT, 0, 0, 1);
    /* A buffer with no room, and one smaller than a sample. */
    try_read(stream, 0, CONVENIENT, 1, 0, 3);
    try_read(stream, 0, CONVENIENT, 1, little, 3);
    try_read(stream, 0, CONVENIENT, 1, little, 0);
    /* The last sample, the end and past it. */
    try_read(stream, last, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, last, CONVENIENT, 1, BUFFER, 0);
    try_read(stream, last + 1, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, last + 1, CONVENIENT, 1, BUFFER, 0);
    try_read(stream, last + 1, CONVENIENT, 0, 0, 3);
    try_read(stream, last + 5, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, last + 5, CONVENIENT, 1, BUFFER, 0);
    /* Counts other than CONVENIENT, without the pointers. */
    try_read(stream, 0, 1, 1, BUFFER, 0);
    try_read(stream, 0, 2, 1, BUFFER, 0);
    try_read(stream, 0, 1, 0, 0, 0);
    try_read(stream, 0, 0, 1, BUFFER, 0);
    try_read(stream, 0, 0, 1, BUFFER, 3);
    try_read(stream, last + 5, 1, 1, BUFFER, 0);
    try_read(stream, last + 5, 1, 1, BUFFER, 3);
    /* Other negative counts. */
    try_read(stream, 0, -2, 1, BUFFER, 3);
    try_read(stream, 0, -2, 1, BUFFER, 0);
}

/* More reads of the same stream, run after `reads`: what the first run
 * of the probe left open. `chunks` is the last sample that has a chunk
 * of its own in a video stream, and `mid` a buffer between one sample
 * and all of them. */
static void more(void *stream, LONG last, LONG little, LONG chunks,
                 LONG mid)
{
    /* The errors past the end, with a buffer of no room and no buffer. */
    try_read(stream, last + 1, CONVENIENT, 1, 0, 3);
    try_read(stream, last + 1, CONVENIENT, 0, BUFFER, 3);
    try_read(stream, last + 1, 1, 0, 0, 3);
    try_read(stream, last + 1, 0, 1, BUFFER, 3);
    /* 0 and other counts that aren't CONVENIENT. */
    try_read(stream, 0, 0, 1, mid, 3);
    try_read(stream, 0, 0, 0, 0, 3);
    try_read(stream, 0, -2, 0, 0, 3);
    try_read(stream, 1, 0, 1, BUFFER, 3);
    try_read(stream, 1, 1000, 1, BUFFER, 3);
    try_read(stream, 1, 1000, 1, mid, 3);
    try_read(stream, 1, 1000, 0, 0, 3);
    try_read(stream, 0, 3, 1, little, 3);
    try_read(stream, 0, 1, 1, little, 3);
    try_read(stream, last, 5, 1, BUFFER, 3);
    try_read(stream, last, 5, 0, 0, 3);
    /* The last chunk, and the samples of the header after it. */
    try_read(stream, chunks, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, chunks + 1, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, chunks + 1, CONVENIENT, 0, 0, 3);
    try_read(stream, chunks + 1, 1, 1, BUFFER, 3);
}

/* Reads of a stream whose dwStart is `first`, around its start and its
 * end. */
static void starts(void *stream, LONG first, LONG last)
{
    try_read(stream, first - 1, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, first - 1, CONVENIENT, 0, 0, 3);
    try_read(stream, first - 1, 1, 1, BUFFER, 3);
    try_read(stream, 0, 1, 1, BUFFER, 3);
    try_read(stream, first, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, first + 1, 1, 1, BUFFER, 3);
    try_read(stream, first + last, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, first + last + 1, CONVENIENT, 1, BUFFER, 3);
    try_read(stream, first + last + 1, CONVENIENT, 0, 0, 3);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    static const CASE cases[] = {
        /* Grom's kind: one frame a chunk, of different sizes. */
        { "1 video, a frame a chunk", "C:\\AVICNV\\1.AVI",
          VIDS, 0, 4, 0, 0, 4, { 100, 300, 200, 400 } },
        /* Video of 4-byte samples, four to a chunk. */
        { "2 video, dwSampleSize 4", "C:\\AVICNV\\2.AVI",
          VIDS, 4, 16, 0, 0, 4, { 16, 16, 16, 16 } },
        /* PCM, 16-bit mono, chunks of 300 bytes. */
        { "3 audio, block align 2", "C:\\AVICNV\\3.AVI",
          AUDS, 2, 600, 0, 2, 4, { 300, 300, 300, 300 } },
        /* PCM, 16-bit stereo, chunks of 14 bytes: 3 blocks and 2 bytes. */
        { "4 audio, block align 4, 2 bytes over", "C:\\AVICNV\\4.AVI",
          AUDS, 4, 28, 0, 4, 8, { 14, 14, 14, 14, 14, 14, 14, 14 } },
        /* Cases 1 and 4 with a dwStart of 3. */
        { "5 video, a frame a chunk, dwStart 3", "C:\\AVICNV\\5.AVI",
          VIDS, 0, 4, 3, 0, 4, { 100, 300, 200, 400 } },
        { "6 audio, block align 4, dwStart 3", "C:\\AVICNV\\6.AVI",
          AUDS, 4, 28, 3, 4, 8, { 14, 14, 14, 14, 14, 14, 14, 14 } }
    };
    static const LONG last[] = { 3, 15, 599, 23, 3, 23 };
    static const LONG little[] = { 50, 3, 1, 3 };
    static const LONG chunks[] = { 3, 3, 599, 23 };
    static const LONG mid[] = { 101, 20, 101, 9 };
    OSVERSIONINFOA os;
    HMODULE dll;
    INIT start, finish;
    OPENFILE open_stream;
    INFO info;
    RELEASE release;
    int i;

    (void)inst;
    (void)prev;
    (void)line;
    (void)show;
    CreateDirectoryA("C:\\AVICNV", NULL);
    out = fopen("C:\\AVICNV\\AVICNV.TXT", "w");
    if (out == NULL)
        return 1;
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    say("AVICNV on Windows %lu.%lu platform %lu build %lu",
        os.dwMajorVersion, os.dwMinorVersion, os.dwPlatformId,
        os.dwBuildNumber & 0xFFFF);
    for (i = 0; i < DATA; i++)
        pattern[i] = (BYTE)(i & 1 ? 128 + i / 256 : i / 2 & 127);

    dll = LoadLibraryA("AVIFIL32.DLL");
    if (dll == NULL) {
        say("no AVIFIL32.DLL: error %lu", GetLastError());
        say("done");
        fclose(out);
        return 2;
    }
    version();
    start = (INIT)GetProcAddress(dll, "AVIFileInit");
    finish = (INIT)GetProcAddress(dll, "AVIFileExit");
    open_stream = (OPENFILE)GetProcAddress(dll, "AVIStreamOpenFromFileA");
    info = (INFO)GetProcAddress(dll, "AVIStreamInfoA");
    rd = (READ)GetProcAddress(dll, "AVIStreamRead");
    release = (RELEASE)GetProcAddress(dll, "AVIStreamRelease");
    if (!start || !finish || !open_stream || !info || !rd || !release) {
        say("a function is missing");
        say("done");
        fclose(out);
        return 3;
    }
    start();
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        void *stream = NULL;
        STREAMINFO s;
        HRESULT r;

        say("case %s", cases[i].name);
        if (!make(&cases[i]))
            continue;
        r = open_stream(&stream, cases[i].file, cases[i].type, 0,
                        OF_READ | OF_SHARE_DENY_NONE, NULL);
        if (r != 0 || stream == NULL) {
            say("  open: %08lX", (DWORD)r);
            continue;
        }
        memset(&s, 0xEE, sizeof s);
        r = info(stream, &s, sizeof s);
        say("  info: %08lX dwStart %lu dwLength %lu dwSampleSize %lu "
            "dwSuggestedBufferSize %lu",
            (DWORD)r, s.dwStart, s.dwLength, s.dwSampleSize,
            s.dwSuggestedBufferSize);
        if (cases[i].first != 0) {
            starts(stream, cases[i].first, last[i]);
        } else {
            reads(stream, last[i], little[i]);
            more(stream, last[i], little[i], chunks[i], mid[i]);
        }
        release(stream);
    }
    finish();
    say("done");
    fclose(out);
    return 0;
}
