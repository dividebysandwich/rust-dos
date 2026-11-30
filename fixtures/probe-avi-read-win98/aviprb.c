/* AVI probe (issue 2448): the sample size that AVIFIL32 gives an audio
 * stream, and where its reads start. A windowed program with no window.
 *
 * It makes its own AVI files in C:\AVIPRB, with its own code, so that a
 * dwSampleSize of 0 stays 0. It reads each header back from the file
 * before it opens it. It opens no codec. Adds its results to D:\AVIPRB.TXT
 * (C:\AVIPRB.TXT if that can't be opened), and flushes each line.
 *
 * In the sound's bytes, any two in a row come only once, so two or more
 * bytes show exactly where a read started. (Word w is w & 127, then
 * 128 + w / 128.) Each read logs the first place that has its bytes and
 * how many places have them. A read of one byte can't show its place.
 */
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>

#define CHUNKS 4
#define CHUNK 2940
#define SOUND (CHUNKS * CHUNK)
#define AUDS 0x73647561UL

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
static BYTE sound[SOUND];
static BYTE file[SOUND + 1024];
static BYTE buffer[SOUND];
static DWORD used;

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
}

/* Write the AVI file `name`. */
static int make(const char *name, WORD tag, WORD channels, WORD align,
                WORD bits, DWORD scale, DWORD rate, DWORD length,
                DWORD sample)
{
    DWORD riff, hdrl, strl, at, movi, offset[CHUNKS];
    FILE *f;
    int i;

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
    put32(CHUNKS);         /* dwTotalFrames */
    put32(0);              /* dwInitialFrames */
    put32(1);              /* dwStreams */
    put32(CHUNK);          /* dwSuggestedBufferSize */
    used += 24;            /* width, height and reserved */
    end_chunk(at);
    strl = begin("LIST");
    put("strl", 4);
    at = begin("strh");
    put("auds", 4);
    put32(0);              /* fccHandler */
    put32(0);              /* dwFlags */
    put32(0);              /* wPriority and wLanguage */
    put32(0);              /* dwInitialFrames */
    put32(scale);
    put32(rate);
    put32(0);              /* dwStart */
    put32(length);
    put32(CHUNK);          /* dwSuggestedBufferSize */
    put32(0);              /* dwQuality */
    put32(sample);         /* dwSampleSize */
    used += 8;             /* rcFrame */
    end_chunk(at);
    at = begin("strf");
    put16(tag);
    put16(channels);
    put32(22050);          /* nSamplesPerSec */
    put32(tag == 1 ? 22050UL * align : 8000UL); /* nAvgBytesPerSec */
    put16(align);          /* nBlockAlign */
    put16(bits);
    put16(0);              /* cbSize */
    end_chunk(at);
    end_chunk(strl);
    end_chunk(hdrl);
    movi = begin("LIST");
    put("movi", 4);
    for (i = 0; i < CHUNKS; i++) {
        offset[i] = used - movi;
        at = begin("00wb");
        put(sound + i * CHUNK, CHUNK);
        end_chunk(at);
    }
    end_chunk(movi);
    at = begin("idx1");
    for (i = 0; i < CHUNKS; i++) {
        put("00wb", 4);
        put32(0x10);       /* AVIIF_KEYFRAME */
        put32(offset[i]);
        put32(CHUNK);
    }
    end_chunk(at);
    end_chunk(riff);

    f = fopen(name, "wb");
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

/* Log the stream's header as it is in the file. */
static int header(const char *name)
{
    static BYTE head[512];
    DWORD size, v[12];
    WORD format[8];
    DWORD i, strh = 0, strf = 0;
    FILE *f = fopen(name, "rb");

    if (f == NULL) {
        say("  can't read the file back");
        return 0;
    }
    size = fread(head, 1, sizeof head, f);
    fclose(f);
    for (i = 0; i + 80 <= size; i++) {
        if (strh == 0 && memcmp(head + i, "strh", 4) == 0)
            strh = i + 8;
        if (strf == 0 && memcmp(head + i, "strf", 4) == 0)
            strf = i + 8;
    }
    if (strh == 0 || strf == 0) {
        say("  no strh or strf in the file");
        return 0;
    }
    memcpy(v, head + strh, sizeof v);
    memcpy(format, head + strf, sizeof format);
    say("  in the file: type %08lX fccHandler %08lX scale %lu rate %lu "
        "start %lu length %lu dwSampleSize %lu",
        v[0], v[1], v[5], v[6], v[7], v[8], v[11]);
    say("  in the file: tag %04X channels %u block align %u bits %u",
        format[0], format[1], format[6], format[7]);
    return 1;
}

/* How many places in the sound have the `got` bytes of `buffer`, and the
 * first. */
static long places(long got, long *first)
{
    long at, n = 0;

    *first = -1;
    if (got <= 0 || got > SOUND)
        return 0;
    for (at = 0; at + got <= SOUND; at++)
        if (memcmp(sound + at, buffer, got) == 0 && n++ == 0)
            *first = at;
    return n;
}

static void try_read(READ fn, void *stream, LONG start, LONG samples)
{
    LONG got = -1, count = -1, i;
    long first, n;
    char bytes[16 * 3 + 1];
    HRESULT r;

    memset(buffer, 0xEE, sizeof buffer);
    r = fn(stream, start, samples, buffer, sizeof buffer, &got, &count);
    bytes[0] = 0;
    for (i = 0; i < got && i < 16; i++)
        sprintf(bytes + 3 * i, "%02X ", buffer[i]);
    n = places(got, &first);
    say("  read start %ld samples %ld: %08lX bytes %ld samples %ld "
        "place %ld (of %ld): %s",
        start, samples, (DWORD)r, got, count, first, n, bytes);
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
        say("AVIFIL32: %s, no version", path);
        return;
    }
    say("AVIFIL32: %s, version %u.%u.%u.%u", path,
        HIWORD(info->dwFileVersionMS), LOWORD(info->dwFileVersionMS),
        HIWORD(info->dwFileVersionLS), LOWORD(info->dwFileVersionLS));
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    static const struct {
        const char *name, *file;
        WORD tag, channels, align, bits;
        DWORD scale, rate, length, sample;
    } cases[] = {
        /* The case of the game: one block is a sample in the header. */
        { "1 pcm16 mono, size 0", "C:\\AVIPRB\\1.AVI",
          1, 1, 2, 16, 1, 22050, SOUND / 2, 0 },
        { "2 pcm16 mono, size 2 (control)", "C:\\AVIPRB\\2.AVI",
          1, 1, 2, 16, 1, 22050, SOUND / 2, 2 },
        { "3 pcm16 mono, size 4 in the header", "C:\\AVIPRB\\3.AVI",
          1, 1, 2, 16, 1, 22050, SOUND / 2, 4 },
        { "4 mp3 header, block align 1152, size 0", "C:\\AVIPRB\\4.AVI",
          0x55, 1, 1152, 0, 576, 22050, CHUNKS, 0 },
        { "5 mp3 header, block align 1, size 0", "C:\\AVIPRB\\5.AVI",
          0x55, 1, 1, 0, 576, 22050, CHUNKS, 0 }
    };
    OSVERSIONINFOA os;
    HMODULE dll;
    INIT start, finish;
    OPENFILE open_stream;
    INFO info;
    READ rd;
    RELEASE release;
    int i;

    (void)inst;
    (void)prev;
    (void)line;
    (void)show;
    out = fopen("D:\\AVIPRB.TXT", "a");
    if (out == NULL)
        out = fopen("C:\\AVIPRB.TXT", "a");
    if (out == NULL)
        return 1;
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    say("== AVIPRB on Windows %lu.%lu platform %lu build %lu",
        os.dwMajorVersion, os.dwMinorVersion, os.dwPlatformId,
        os.dwBuildNumber & 0xFFFF);
    say("structure %u bytes", (unsigned)sizeof(STREAMINFO));
    for (i = 0; i < SOUND; i++)
        sound[i] = (BYTE)(i & 1 ? 128 + i / 256 : i / 2 & 127);
    CreateDirectoryA("C:\\AVIPRB", NULL);

    dll = LoadLibraryA("AVIFIL32.DLL");
    if (dll == NULL) {
        say("no AVIFIL32.DLL: error %lu", GetLastError());
        say("== end");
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
        say("a function is missing: %p %p %p %p %p %p", (void *)start,
            (void *)finish, (void *)open_stream, (void *)info, (void *)rd,
            (void *)release);
        say("== end");
        fclose(out);
        return 3;
    }
    start();
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        void *stream = NULL;
        STREAMINFO s;
        HRESULT r;

        say("case %s", cases[i].name);
        if (!make(cases[i].file, cases[i].tag, cases[i].channels,
                  cases[i].align, cases[i].bits, cases[i].scale,
                  cases[i].rate, cases[i].length, cases[i].sample)
            || !header(cases[i].file))
            continue;
        r = open_stream(&stream, cases[i].file, AUDS, 0,
                        OF_READ | OF_SHARE_DENY_NONE, NULL);
        if (r != 0 || stream == NULL) {
            say("  open: %08lX", (DWORD)r);
            continue;
        }
        memset(&s, 0xEE, sizeof s);
        r = info(stream, &s, sizeof s);
        say("  info: %08lX fccHandler %08lX scale %lu rate %lu "
            "dwStart %lu dwLength %lu dwSampleSize %lu",
            (DWORD)r, s.fccHandler, s.dwScale, s.dwRate, s.dwStart,
            s.dwLength, s.dwSampleSize);
        try_read(rd, stream, 0, 1);
        try_read(rd, stream, 1, 1);
        try_read(rd, stream, 1, 4);
        try_read(rd, stream, 2, 1);
        try_read(rd, stream, 3, 1);
        try_read(rd, stream, CHUNKS, 1);
        /* The first sample after the first chunk's blocks, as the game
         * asks for, and a read of the last one before it and the next. */
        try_read(rd, stream, CHUNK / cases[i].align, 1);
        try_read(rd, stream, CHUNK / cases[i].align - 1, 2);
        release(stream);
    }
    finish();
    say("== end");
    fclose(out);
    return 0;
}
