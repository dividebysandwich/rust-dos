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

static void enum_with(const char *what, HACMDRIVER had, DWORD room)
{
    BYTE format[1024];
    ACMFORMATDETAILSA fd;
    WAVEFORMATEX *wfx = (WAVEFORMATEX *)format;
    MMRESULT r;

    memset(format, 0, sizeof format);
    memset(&fd, 0, sizeof fd);
    wfx->wFormatTag = WAVE_FORMAT_UNKNOWN;
    wfx->cbSize = room >= sizeof(WAVEFORMATEX) ? (WORD)(room - sizeof(WAVEFORMATEX)) : 0;
    fd.cbStruct = sizeof fd;
    fd.pwfx = wfx;
    fd.cbwfx = room;
    fd.dwFormatTag = WAVE_FORMAT_UNKNOWN;
    formats = 0;
    r = acmFormatEnumA(had, &fd, count_format, 0, 0);
    say("    %s, room %lu: %lu, %d formats", what, room, r, formats);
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
    say("  each driver:");
    acmDriverEnum(each_driver, 0, 0);

    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
