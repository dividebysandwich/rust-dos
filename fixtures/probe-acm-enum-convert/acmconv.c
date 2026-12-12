/* ACM probe (#3999): what Windows 98 SE's acmFormatEnumA lists with
 * ACM_FORMATENUMF_CONVERT and ACM_FORMATENUMF_SUGGEST, alone and with the
 * flags that make the formats match the one at pwfx, for PCM and ADPCM
 * source formats, with no driver and with each of the three drivers that
 * rust-dos builds in opened. Each format the callback gets is logged with
 * its driver, the structure's numbers and the format's fields, and after
 * each call the result and what pwfx then holds. A windowed program with
 * no window, no C runtime. Its log is C:\ACMCONV\ACMCONV.TXT, flushed
 * after each line, ending with "done". */
#include <windows.h>
#include <mmreg.h>
#include <msacm.h>
#include <stdarg.h>

static HANDLE out;

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void *copy(void *d, const void *s, unsigned n)
{
    char *p = d;
    const char *q = s;
    while (n--)
        *p++ = *q++;
    return d;
}

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

/* The format's fields, and its extra bytes as 16-bit words (at most 4). */
static void format_text(char *text, const WAVEFORMATEX *w)
{
    int n = wsprintfA(text, "tag %u ch %u rate %lu avg %lu align %u bits %u cb %u", w->wFormatTag,
                      w->nChannels, w->nSamplesPerSec, w->nAvgBytesPerSec, w->nBlockAlign,
                      w->wBitsPerSample, w->cbSize);
    if (w->wFormatTag != WAVE_FORMAT_PCM && w->cbSize >= 2 && w->cbSize <= 64) {
        const WORD *extra = (const WORD *)(w + 1);
        int i;
        n += wsprintfA(text + n, " [");
        for (i = 0; i < w->cbSize / 2 && i < 4; i++)
            n += wsprintfA(text + n, i ? " %u" : "%u", extra[i]);
        wsprintfA(text + n, "]");
    }
}

static int formats;

static BOOL CALLBACK show_format(HACMDRIVERID id, LPACMFORMATDETAILSA fd, DWORD_PTR instance,
                                 DWORD support)
{
    ACMDRIVERDETAILSA dd;
    char text[256];

    memset(&dd, 0, sizeof dd);
    dd.cbStruct = sizeof dd;
    acmDriverDetailsA(id, &dd, 0);
    format_text(text, fd->pwfx);
    formats++;
    say("      %s: index %lu tag %lu support %lX/%lX cbwfx %lu: %s \"%s\"", dd.szShortName,
        fd->dwFormatIndex, fd->dwFormatTag, fd->fdwSupport, support, fd->cbwfx, text,
        fd->szFormat);
    return TRUE;
}

static BOOL CALLBACK count_w(HACMDRIVERID id, LPACMFORMATDETAILSW fd, DWORD_PTR instance,
                             DWORD support)
{
    formats++;
    return TRUE;
}

/* The source formats. */
static BYTE sources[24][64];
static const char *source_names[24];
static int source_count, full_sources;

static BOOL CALLBACK show_w(HACMDRIVERID id, LPACMFORMATDETAILSW fd, DWORD_PTR instance,
                            DWORD support)
{
    ACMDRIVERDETAILSA dd;
    char text[256], name[128];

    memset(&dd, 0, sizeof dd);
    dd.cbStruct = sizeof dd;
    acmDriverDetailsA(id, &dd, 0);
    format_text(text, fd->pwfx);
    WideCharToMultiByte(CP_ACP, 0, fd->szFormat, -1, name, sizeof name, NULL, NULL);
    formats++;
    say("      %s: index %lu tag %lu support %lX/%lX cbwfx %lu: %s \"%s\"", dd.szShortName,
        fd->dwFormatIndex, fd->dwFormatTag, fd->fdwSupport, support, fd->cbwfx, text, name);
    return TRUE;
}

/* acmFormatEnumW with no driver from source `s`, each callback logged. */
static void enum_w(int s, DWORD flags)
{
    BYTE format[256];
    ACMFORMATDETAILSW fw;
    WAVEFORMATEX *w = (WAVEFORMATEX *)format;
    char text[256];
    MMRESULT r;

    memset(format, 0xCC, sizeof format);
    copy(format, sources[s], sizeof(WAVEFORMATEX) + ((WAVEFORMATEX *)sources[s])->cbSize);
    memset(&fw, 0, sizeof fw);
    fw.cbStruct = sizeof fw;
    fw.pwfx = w;
    fw.cbwfx = 50;
    fw.dwFormatTag = w->wFormatTag;
    formats = 0;
    say("    W, %s, flags %lX:", source_names[s], flags);
    r = acmFormatEnumW(NULL, &fw, show_w, 0, flags);
    format_text(text, w);
    say("    = %lu, %d formats; after: index %lu tag %lu support %lX cbwfx %lu, pwfx %s", r,
        formats, fw.dwFormatIndex, fw.dwFormatTag, fw.fdwSupport, fw.cbwfx, text);
}

/* Disables or enables every driver but MS-PCM. */
static BOOL CALLBACK set_others(HACMDRIVERID id, DWORD_PTR enable, DWORD support)
{
    ACMDRIVERDETAILSA dd;
    MMRESULT r;

    memset(&dd, 0, sizeof dd);
    dd.cbStruct = sizeof dd;
    acmDriverDetailsA(id, &dd, 0);
    if (!lstrcmpA(dd.szShortName, "MS-PCM"))
        return TRUE;
    r = acmDriverPriority(id, 0,
                          enable ? ACM_DRIVERPRIORITYF_ENABLE : ACM_DRIVERPRIORITYF_DISABLE);
    say("  %s %s: %lu", enable ? "enable" : "disable", dd.szShortName, r);
    return TRUE;
}


static WAVEFORMATEX *add_source(const char *what, WORD tag, WORD channels, DWORD rate,
                                DWORD average, WORD align, WORD bits, WORD extra)
{
    WAVEFORMATEX *w = (WAVEFORMATEX *)sources[source_count];
    source_names[source_count++] = what;
    w->wFormatTag = tag;
    w->nChannels = channels;
    w->nSamplesPerSec = rate;
    w->nAvgBytesPerSec = average;
    w->nBlockAlign = align;
    w->wBitsPerSample = bits;
    w->cbSize = extra;
    return w;
}

static void pcm(const char *what, WORD channels, DWORD rate, WORD bits)
{
    WORD align = (WORD)(channels * bits / 8);
    add_source(what, WAVE_FORMAT_PCM, channels, rate, rate * align, align, bits, 0);
}

static void make_sources(void)
{
    static const short coefficients[14] = {256, 0, 512, -256, 0, 0, 192, 64, 240, 0, 460, -208,
                                           392, -232};
    WAVEFORMATEX *w;
    WORD *extra;

    pcm("PCM 8-bit mono 11025", 1, 11025, 8);
    pcm("PCM 16-bit mono 22050", 1, 22050, 16);
    pcm("PCM 16-bit stereo 44100", 2, 44100, 16);
    pcm("PCM 8-bit stereo 8000", 2, 8000, 8);
    pcm("PCM 16-bit mono 32000", 1, 32000, 16);
    /* MS ADPCM mono 22050, as its codec lists it. */
    w = add_source("MS ADPCM mono 22050", WAVE_FORMAT_ADPCM, 1, 22050, 11155, 512, 4, 32);
    extra = (WORD *)(w + 1);
    extra[0] = 1012;
    extra[1] = 7;
    copy(extra + 2, coefficients, sizeof coefficients);
    /* IMA ADPCM mono 11025, as its codec lists it. */
    w = add_source("IMA ADPCM mono 11025", WAVE_FORMAT_IMA_ADPCM, 1, 11025, 5588, 256, 4, 2);
    extra = (WORD *)(w + 1);
    extra[0] = 505;
    /* Stereo, and a rate no standard format has, with the block sizes
     * the codecs give such formats. */
    w = add_source("MS ADPCM stereo 22050", WAVE_FORMAT_ADPCM, 2, 22050, 22311, 1024, 4, 32);
    extra = (WORD *)(w + 1);
    extra[0] = 1012;
    extra[1] = 7;
    copy(extra + 2, coefficients, sizeof coefficients);
    w = add_source("MS ADPCM mono 32000", WAVE_FORMAT_ADPCM, 1, 32000, 16189, 512, 4, 32);
    extra = (WORD *)(w + 1);
    extra[0] = 1012;
    extra[1] = 7;
    copy(extra + 2, coefficients, sizeof coefficients);
    w = add_source("IMA ADPCM stereo 22050", WAVE_FORMAT_IMA_ADPCM, 2, 22050, 22201, 1024, 4, 2);
    extra = (WORD *)(w + 1);
    extra[0] = 1017;
    w = add_source("IMA ADPCM mono 32000", WAVE_FORMAT_IMA_ADPCM, 1, 32000, 16110, 512, 4, 2);
    extra = (WORD *)(w + 1);
    extra[0] = 1017;
    full_sources = source_count;
    /* Odd ones, tried with no driver only. */
    add_source("PCM 8-bit mono 11025, avg 0", WAVE_FORMAT_PCM, 1, 11025, 0, 1, 8, 0);
    add_source("PCM 8-bit mono 11025, avg 11026", WAVE_FORMAT_PCM, 1, 11025, 11026, 1, 8, 0);
    add_source("PCM 8-bit mono 11025, align 2", WAVE_FORMAT_PCM, 1, 11025, 22050, 2, 8, 0);
    pcm("PCM 8-bit mono 3", 1, 3, 8);
    pcm("PCM 16-bit mono 500", 1, 500, 16);
    pcm("PCM 16-bit mono 1000000", 1, 1000000, 16);
    pcm("PCM 12-bit mono 11025", 1, 11025, 12);
    w = add_source("MS ADPCM mono 22050, avg 0", WAVE_FORMAT_ADPCM, 1, 22050, 0, 512, 4, 32);
    extra = (WORD *)(w + 1);
    extra[0] = 1012;
    extra[1] = 7;
    copy(extra + 2, coefficients, sizeof coefficients);
    w = add_source("IMA ADPCM mono 11025, avg 0", WAVE_FORMAT_IMA_ADPCM, 1, 11025, 0, 256, 4, 2);
    extra = (WORD *)(w + 1);
    extra[0] = 505;
    w = add_source("MS ADPCM mono 22050, align 300", WAVE_FORMAT_ADPCM, 1, 22050, 11155, 300, 4,
                   32);
    extra = (WORD *)(w + 1);
    extra[0] = 1012;
    extra[1] = 7;
    copy(extra + 2, coefficients, sizeof coefficients);
}

/* acmFormatEnumA through `had` (NULL for none) from source `s`, with
 * `room` bytes at pwfx and dwFormatTag `tag`. */
static void enum_from(HACMDRIVER had, int s, DWORD flags, DWORD room, DWORD tag, BOOL list)
{
    BYTE format[256];
    ACMFORMATDETAILSA fd;
    WAVEFORMATEX *w = (WAVEFORMATEX *)format;
    char text[256];
    MMRESULT r;

    memset(format, 0xCC, sizeof format);
    copy(format, sources[s], sizeof(WAVEFORMATEX) + ((WAVEFORMATEX *)sources[s])->cbSize);
    memset(&fd, 0, sizeof fd);
    fd.cbStruct = sizeof fd;
    fd.pwfx = w;
    fd.cbwfx = room;
    fd.dwFormatTag = tag;
    formats = 0;
    say("    %s, flags %lX, room %lu, dwFormatTag %lu:", source_names[s], flags, room, tag);
    r = acmFormatEnumA(had, &fd, list ? show_format : (ACMFORMATENUMCBA)count_w, 0, flags);
    format_text(text, w);
    say("    = %lu, %d formats; after: index %lu tag %lu support %lX cbwfx %lu, pwfx %s", r,
        formats, fd.dwFormatIndex, fd.dwFormatTag, fd.fdwSupport, fd.cbwfx, text);
}

static const DWORD flag_sets[] = {
    ACM_FORMATENUMF_CONVERT,
    ACM_FORMATENUMF_SUGGEST,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_NCHANNELS,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_NSAMPLESPERSEC,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_WBITSPERSAMPLE,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_WFORMATTAG,
    ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_NCHANNELS,
    ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_WFORMATTAG,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_SUGGEST,
    ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_NSAMPLESPERSEC,
    ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_WBITSPERSAMPLE,
    ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_NCHANNELS,
};

static void run_all(HACMDRIVER had, DWORD room)
{
    int s, f;
    for (s = 0; s < full_sources; s++)
        for (f = 0; f < (int)(sizeof flag_sets / sizeof flag_sets[0]); f++)
            enum_from(had, s, flag_sets[f], room,
                      ((WAVEFORMATEX *)sources[s])->wFormatTag, TRUE);
}

static BOOL CALLBACK each_driver(HACMDRIVERID id, DWORD_PTR instance, DWORD support)
{
    ACMDRIVERDETAILSA dd;
    HACMDRIVER had;
    DWORD max = 0;
    MMRESULT r;

    memset(&dd, 0, sizeof dd);
    dd.cbStruct = sizeof dd;
    acmDriverDetailsA(id, &dd, 0);
    if (lstrcmpA(dd.szShortName, "MS-PCM") && lstrcmpA(dd.szShortName, "MS-ADPCM") &&
        lstrcmpA(dd.szShortName, "Microsoft IMA ADPCM"))
        return TRUE;
    r = acmDriverOpen(&had, id, 0);
    if (r != MMSYSERR_NOERROR) {
        say("  %s: acmDriverOpen %lu", dd.szShortName, r);
        return TRUE;
    }
    acmMetrics((HACMOBJ)had, ACM_METRIC_MAX_SIZE_FORMAT, &max);
    say("  %s opened, support %lX, largest format %lu:", dd.szShortName, support, max);
    run_all(had, max);
    /* The room these flags want with this driver: its largest, a byte
     * less, and 50 where that is more. */
    enum_from(had, 0, ACM_FORMATENUMF_CONVERT, max - 1, WAVE_FORMAT_PCM, FALSE);
    enum_from(had, 0, ACM_FORMATENUMF_SUGGEST, max - 1, WAVE_FORMAT_PCM, FALSE);
    if (max < 50) {
        enum_from(had, 0, ACM_FORMATENUMF_CONVERT, 50, WAVE_FORMAT_PCM, FALSE);
        enum_from(had, 0, ACM_FORMATENUMF_SUGGEST, 50, WAVE_FORMAT_PCM, FALSE);
    }
    acmDriverClose(had, 0);
    return TRUE;
}

static BOOL CALLBACK name_driver(HACMDRIVERID id, DWORD_PTR instance, DWORD support)
{
    ACMDRIVERDETAILSA dd;

    memset(&dd, 0, sizeof dd);
    dd.cbStruct = sizeof dd;
    acmDriverDetailsA(id, &dd, 0);
    say("  %s, support %lX, %lu format tags", dd.szShortName, support, dd.cFormatTags);
    return TRUE;
}

void start(void)
{
    OSVERSIONINFOA v;
    ACMFORMATDETAILSW fw;
    BYTE format[64];
    DWORD max = 0;
    MMRESULT r;

    CreateDirectoryA("C:\\ACMCONV", NULL);
    out = CreateFileA("C:\\ACMCONV\\ACMCONV.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu, MSACM %08lX", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, acmGetVersion());
    make_sources();
    say("drivers, in acmDriverEnum's order:");
    acmDriverEnum(name_driver, 0, 0);
    acmMetrics(NULL, ACM_METRIC_MAX_SIZE_FORMAT, &max);
    say("no driver, largest format %lu:", max);
    run_all(NULL, max);
    /* A dwFormatTag other than the source's with WFORMATTAG. */
    enum_from(NULL, 0, ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_WFORMATTAG, max,
              WAVE_FORMAT_ADPCM, TRUE);
    enum_from(NULL, 0, ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_WFORMATTAG, max,
              WAVE_FORMAT_ADPCM, TRUE);
    /* dwFormatTag 0 without WFORMATTAG. */
    enum_from(NULL, 0, ACM_FORMATENUMF_CONVERT, max, 0, FALSE);
    enum_from(NULL, 0, ACM_FORMATENUMF_SUGGEST, max, 0, FALSE);
    /* The wave device flags, for #3999's record. */
    enum_from(NULL, 0, ACM_FORMATENUMF_INPUT, max, WAVE_FORMAT_PCM, FALSE);
    enum_from(NULL, 0, ACM_FORMATENUMF_OUTPUT, max, WAVE_FORMAT_PCM, FALSE);
    enum_from(NULL, 0, ACM_FORMATENUMF_HARDWARE | ACM_FORMATENUMF_OUTPUT, max, WAVE_FORMAT_PCM,
              FALSE);
    /* acmFormatEnumW with CONVERT and SUGGEST, counted. */
    memset(format, 0, sizeof format);
    copy(format, sources[0], sizeof(WAVEFORMATEX));
    memset(&fw, 0, sizeof fw);
    fw.cbStruct = sizeof fw;
    fw.pwfx = (WAVEFORMATEX *)format;
    fw.cbwfx = max;
    fw.dwFormatTag = WAVE_FORMAT_PCM;
    formats = 0;
    r = acmFormatEnumW(NULL, &fw, count_w, 0, ACM_FORMATENUMF_CONVERT);
    say("    W, %s, CONVERT: %lu, %d formats", source_names[0], r, formats);
    copy(format, sources[0], sizeof(WAVEFORMATEX));
    formats = 0;
    r = acmFormatEnumW(NULL, &fw, count_w, 0, ACM_FORMATENUMF_SUGGEST);
    say("    W, %s, SUGGEST: %lu, %d formats", source_names[0], r, formats);
    say("second part:");
    /* WFORMATTAG alone, which driver lists PCM with no driver. */
    enum_from(NULL, 0, ACM_FORMATENUMF_WFORMATTAG, max, WAVE_FORMAT_PCM, TRUE);
    /* A nonzero dwFormatTag that isn't the source's, without WFORMATTAG. */
    enum_from(NULL, 0, ACM_FORMATENUMF_CONVERT, max, WAVE_FORMAT_ADPCM, TRUE);
    enum_from(NULL, 0, ACM_FORMATENUMF_SUGGEST, max, WAVE_FORMAT_ADPCM, TRUE);
    /* The odd sources, with no driver. */
    {
        int s;
        for (s = full_sources; s < source_count; s++) {
            WORD tag = ((WAVEFORMATEX *)sources[s])->wFormatTag;
            enum_from(NULL, s, ACM_FORMATENUMF_CONVERT, max, tag, TRUE);
            enum_from(NULL, s, ACM_FORMATENUMF_SUGGEST, max, tag, TRUE);
        }
    }
    /* acmFormatEnumW, each with a structure of its own. */
    enum_w(0, ACM_FORMATENUMF_CONVERT);
    enum_w(0, ACM_FORMATENUMF_SUGGEST);
    enum_w(4, ACM_FORMATENUMF_CONVERT);
    enum_w(4, ACM_FORMATENUMF_SUGGEST);
    enum_w(5, ACM_FORMATENUMF_CONVERT);
    enum_w(5, ACM_FORMATENUMF_SUGGEST);
    /* A structure reused after CONVERT left a suggestion's cbwfx, with
     * fdwSupport cleared and the source copied in again. */
    {
        BYTE f2[256];
        ACMFORMATDETAILSA fd;
        MMRESULT r2;
        char text[256];

        memset(f2, 0xCC, sizeof f2);
        copy(f2, sources[4], sizeof(WAVEFORMATEX));
        memset(&fd, 0, sizeof fd);
        fd.cbStruct = sizeof fd;
        fd.pwfx = (WAVEFORMATEX *)f2;
        fd.cbwfx = max;
        fd.dwFormatTag = WAVE_FORMAT_PCM;
        formats = 0;
        r2 = acmFormatEnumA(NULL, &fd, show_format, 0, ACM_FORMATENUMF_CONVERT);
        say("    reuse, first: %lu, %d formats, cbwfx %lu", r2, formats, fd.cbwfx);
        copy(f2, sources[4], sizeof(WAVEFORMATEX));
        fd.fdwSupport = 0;
        formats = 0;
        r2 = acmFormatEnumA(NULL, &fd, show_format, 0, ACM_FORMATENUMF_CONVERT);
        format_text(text, fd.pwfx);
        say("    reuse, again: %lu, %d formats, cbwfx %lu, pwfx %s", r2, formats, fd.cbwfx, text);
    }
    /* With every driver but MS-PCM disabled. */
    acmDriverEnum(set_others, 0, ACM_DRIVERENUMF_DISABLED);
    enum_from(NULL, 0, ACM_FORMATENUMF_WFORMATTAG, max, WAVE_FORMAT_PCM, FALSE);
    enum_from(NULL, 0, ACM_FORMATENUMF_CONVERT | ACM_FORMATENUMF_WFORMATTAG, max,
              WAVE_FORMAT_PCM, FALSE);
    enum_from(NULL, 0, ACM_FORMATENUMF_SUGGEST | ACM_FORMATENUMF_WFORMATTAG, max,
              WAVE_FORMAT_PCM, FALSE);
    acmDriverEnum(set_others, 1, ACM_DRIVERENUMF_DISABLED);
    say("each driver of rust-dos's three, opened:");
    acmDriverEnum(each_driver, 0, 0);
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
