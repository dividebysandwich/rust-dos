/* ACM probe (C2, Wine's msacm32 msacm.c): the order in which Windows 98
 * SE's acmDriverDetailsA and W check its handle, its structure and its flags,
 * and how much room for the format acmFormatEnumA wants with a driver
 * opened and with none. A windowed program with no window, no C runtime.
 * Its log is C:\ACMORD\ACMORD.TXT, flushed after each line, ending with
 * "done". */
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

static HACMDRIVERID first_id;
static int formats;

static BOOL CALLBACK first_driver(HACMDRIVERID id, DWORD_PTR instance, DWORD support)
{
    if (!first_id)
        first_id = id;
    return TRUE;
}

static BOOL CALLBACK count_format(HACMDRIVERID id, LPACMFORMATDETAILSA fd, DWORD_PTR instance,
                                  DWORD support)
{
    formats++;
    return TRUE;
}

static void details(const char *what, HACMDRIVERID id, BOOL pointer, DWORD cb, DWORD flags)
{
    ACMDRIVERDETAILSA dd;
    ACMDRIVERDETAILSW dw;
    MMRESULT a, w;

    memset(&dd, 0, sizeof dd);
    memset(&dw, 0, sizeof dw);
    dd.cbStruct = cb;
    dw.cbStruct = cb;
    a = acmDriverDetailsA(id, pointer ? &dd : NULL, flags);
    w = acmDriverDetailsW(id, pointer ? &dw : NULL, flags);
    if (pointer)
        say("  acmDriverDetails(%s, cbStruct %lu, flags %lu): A %lu, W %lu", what, cb, flags,
            a, w);
    else
        say("  acmDriverDetails(%s, NULL, flags %lu): A %lu, W %lu", what, flags, a, w);
}

static BOOL CALLBACK count_format_w(HACMDRIVERID id, LPACMFORMATDETAILSW fd,
                                    DWORD_PTR instance, DWORD support)
{
    formats++;
    return TRUE;
}

/* acmFormatEnumA or W with `room` bytes for the format, for the formats
 * of tag `tag` with `flags` (WAVE_FORMAT_UNKNOWN and 0 for any). */
/* A structure at an address that can't be read (1), and one whose
 * cbStruct runs past the end of a committed page, with a bad handle and
 * with bad flags. */
static void bad_pointers(void)
{
    BYTE *page = VirtualAlloc(NULL, 8192, MEM_RESERVE, PAGE_NOACCESS);
    DWORD *edge;
    HACMDRIVERID ids[2] = {(HACMDRIVERID)1, first_id};
    const char *names[2] = {"bad", "good"};
    int i;

    VirtualAlloc(page, 4096, MEM_COMMIT, PAGE_READWRITE);
    edge = (DWORD *)(page + 4096 - 8);
    for (i = 0; i < 2; i++) {
        say("  acmDriverDetails(%s, address 1, flags 0): A %lu, W %lu", names[i],
            acmDriverDetailsA(ids[i], (void *)1, 0), acmDriverDetailsW(ids[i], (void *)1, 0));
        say("  acmDriverDetails(%s, address 1, flags 1): A %lu, W %lu", names[i],
            acmDriverDetailsA(ids[i], (void *)1, 1), acmDriverDetailsW(ids[i], (void *)1, 1));
        *edge = sizeof(ACMDRIVERDETAILSW);
        say("  acmDriverDetails(%s, cbStruct past the page, flags 0): A %lu",
            names[i], acmDriverDetailsA(ids[i], (void *)edge, 0));
        *edge = sizeof(ACMDRIVERDETAILSW);
        say("  acmDriverDetails(%s, cbStruct past the page, flags 0): W %lu",
            names[i], acmDriverDetailsW(ids[i], (void *)edge, 0));
        *edge = sizeof(ACMDRIVERDETAILSW);
        say("  acmDriverDetails(%s, cbStruct past the page, flags 1): A %lu",
            names[i], acmDriverDetailsA(ids[i], (void *)edge, 1));
        *edge = sizeof(ACMDRIVERDETAILSW);
        say("  acmDriverDetails(%s, cbStruct past the page, flags 1): W %lu",
            names[i], acmDriverDetailsW(ids[i], (void *)edge, 1));
    }
}

static void enum_tag(const char *what, HACMDRIVER had, DWORD room, WORD tag, DWORD flags,
                     BOOL wide)
{
    BYTE format[1024];
    ACMFORMATDETAILSA fd;
    ACMFORMATDETAILSW fw;
    WAVEFORMATEX *wfx = (WAVEFORMATEX *)format;
    MMRESULT r;

    memset(format, 0, sizeof format);
    memset(&fd, 0, sizeof fd);
    memset(&fw, 0, sizeof fw);
    wfx->wFormatTag = tag;
    if (tag == WAVE_FORMAT_PCM) {
        wfx->nChannels = 1;
        wfx->nSamplesPerSec = 11025;
        wfx->nAvgBytesPerSec = 11025;
        wfx->nBlockAlign = 1;
        wfx->wBitsPerSample = 8;
    } else {
        wfx->cbSize = room >= sizeof(WAVEFORMATEX) ? (WORD)(room - sizeof(WAVEFORMATEX)) : 0;
    }
    formats = 0;
    if (wide) {
        fw.cbStruct = sizeof fw;
        fw.pwfx = wfx;
        fw.cbwfx = room;
        fw.dwFormatTag = tag;
        r = acmFormatEnumW(had, &fw, count_format_w, 0, flags);
    } else {
        fd.cbStruct = sizeof fd;
        fd.pwfx = wfx;
        fd.cbwfx = room;
        fd.dwFormatTag = tag;
        r = acmFormatEnumA(had, &fd, count_format, 0, flags);
    }
    say("    %s, %s, tag %u, flags %lX, room %lu: %lu, %d formats", what, wide ? "W" : "A",
        tag, flags, room, r, formats);
}

static void enum_with(const char *what, HACMDRIVER had, DWORD room)
{
    enum_tag(what, had, room, WAVE_FORMAT_UNKNOWN, 0, FALSE);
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
    r = acmDriverOpen(&had, id, 0);
    if (r != MMSYSERR_NOERROR) {
        say("  %s: acmDriverOpen %lu", dd.szShortName, r);
        return TRUE;
    }
    r = acmMetrics((HACMOBJ)had, ACM_METRIC_MAX_SIZE_FORMAT, &max);
    say("  %s: largest format %lu (%lu)", dd.szShortName, max, r);
    enum_with("opened", had, max);
    if (max > 0)
        enum_with("opened", had, max - 1);
    enum_with("opened", had, max + 1);
    enum_tag("opened", had, max, WAVE_FORMAT_UNKNOWN, 0, TRUE);
    if (max > 0)
        enum_tag("opened", had, max - 1, WAVE_FORMAT_UNKNOWN, 0, TRUE);
    if (max == 50) {
        static const DWORD rooms[] = {16, 17, 49, 50};
        static const DWORD flags[] = {ACM_FORMATENUMF_WFORMATTAG, ACM_FORMATENUMF_CONVERT,
                                      ACM_FORMATENUMF_SUGGEST};
        int i, j;
        for (i = 0; i < 3; i++)
            for (j = 0; j < 4; j++)
                enum_tag("opened", had, rooms[j], WAVE_FORMAT_PCM, flags[i], FALSE);
    }
    acmDriverClose(had, 0);
    return TRUE;
}

void start(void)
{
    OSVERSIONINFOA v;
    DWORD max = 0;

    CreateDirectoryA("C:\\ACMORD", NULL);
    out = CreateFileA("C:\\ACMORD\\ACMORD.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu, MSACM %08lX", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, acmGetVersion());

    acmDriverEnum(first_driver, 0, 0);
    say("acmDriverDetailsA and W, the first driver as the good handle and 1 as the bad one:");
    details("bad", (HACMDRIVERID)1, FALSE, 0, 0);
    details("bad", (HACMDRIVERID)1, FALSE, 0, 1);
    details("good", first_id, FALSE, 0, 1);
    details("bad", (HACMDRIVERID)1, TRUE, 0, 0);
    details("bad", (HACMDRIVERID)1, TRUE, 0, 1);
    details("good", first_id, TRUE, 0, 1);
    details("bad", (HACMDRIVERID)1, TRUE, sizeof(ACMDRIVERDETAILSA), 1);
    details("good", first_id, TRUE, 3, 0);
    details("bad", (HACMDRIVERID)1, TRUE, 3, 0);
    details("good", first_id, TRUE, 3, 1);
    details("good", first_id, TRUE, 4, 0);
    details("bad", (HACMDRIVERID)1, TRUE, 4, 0);
    details("good", first_id, TRUE, 4, 1);
    details("good", first_id, TRUE, sizeof(ACMDRIVERDETAILSA), 1);
    details("NULL", NULL, TRUE, sizeof(ACMDRIVERDETAILSA), 0);

    acmMetrics(NULL, ACM_METRIC_MAX_SIZE_FORMAT, &max);
    say("acmFormatEnumA, any format (WAVE_FORMAT_UNKNOWN, flags 0):");
    say("  no driver: largest format %lu", max);
    enum_with("no driver", NULL, max);
    enum_with("no driver", NULL, max - 1);
    enum_with("no driver", NULL, 20);
    enum_with("no driver", NULL, 18);
    enum_with("no driver", NULL, 16);
    {
        static const DWORD rooms[] = {16, 17, 49, 50};
        static const DWORD flags[] = {ACM_FORMATENUMF_WFORMATTAG, ACM_FORMATENUMF_CONVERT,
                                      ACM_FORMATENUMF_SUGGEST};
        int i, j;
        for (i = 0; i < 3; i++)
            for (j = 0; j < 4; j++)
                enum_tag("no driver", NULL, rooms[j], WAVE_FORMAT_PCM, flags[i], FALSE);
        enum_tag("no driver", NULL, 50, WAVE_FORMAT_UNKNOWN, 0, TRUE);
        enum_tag("no driver", NULL, 49, WAVE_FORMAT_UNKNOWN, 0, TRUE);
    }
    say("  each driver:");
    acmDriverEnum(each_driver, 0, 0);

    say("acmDriverDetailsA and W with bad addresses:");
    bad_pointers();
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
