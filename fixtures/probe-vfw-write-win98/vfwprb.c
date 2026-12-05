/* VfW writing probe (issue 2925): what Windows 98's AVIFIL32 and MSVFW32
 * give for writing an AVI file and for sequence compression, the calls
 * a game uses to record its own movies. A windowed program with no
 * window.
 *
 * It writes C:\VFWPRB\A.AVI (uncompressed frames) and C:\VFWPRB\B.AVI
 * (frames from ICSeqCompressFrame with Microsoft Video 1), logs every
 * call's result, then reads each file back and logs its chunks: the
 * header chunks' bytes in full, and each data chunk's id, place and
 * size. The log is C:\VFWPRB\LOG.TXT, flushed after each line.
 */
#include <windows.h>
#include <vfw.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>

/* Watcom's vfw.h calls COMPVARS's lpBitsOut (at 1Ch) lpBitsIn. */

#define W 32
#define H 16
#define FRAME24 (W * H * 3)
#define FRAME16 (W * H * 2)

static FILE *out;
static BYTE frame24[3][FRAME24];
static BYTE frame16[3][FRAME16];
static BYTE file[65536];

static void say(const char *text, ...)
{
    va_list args;

    va_start(args, text);
    vfprintf(out, text, args);
    va_end(args);
    fputc('\n', out);
    fflush(out);
}

static void hex(const char *what, const BYTE *p, DWORD n)
{
    char line[80];
    DWORD i, j;

    for (i = 0; i < n; i += 16) {
        int at = sprintf(line, "  %s+%03lX:", what, i);
        for (j = i; j < n && j < i + 16; j++)
            at += sprintf(line + at, " %02X", p[j]);
        say("%s", line);
    }
}

static DWORD rd32(const BYTE *p)
{
    return p[0] | (p[1] << 8) | ((DWORD)p[2] << 16) | ((DWORD)p[3] << 24);
}

static void fourcc(char *s, DWORD v)
{
    int i;

    for (i = 0; i < 4; i++) {
        BYTE c = (BYTE)(v >> (8 * i));
        s[i] = c >= 32 && c < 127 ? c : '?';
    }
    s[4] = 0;
}

/* Logs the chunks from `at` to `end`, going into RIFF and LIST. */
static void walk(DWORD at, DWORD end, int depth)
{
    char id[5], kind[5];

    while (at + 8 <= end) {
        DWORD size = rd32(file + at + 4);
        fourcc(id, rd32(file + at));
        if (!memcmp(id, "RIFF", 4) || !memcmp(id, "LIST", 4)) {
            fourcc(kind, rd32(file + at + 8));
            say("%*s%s '%s' at %lX size %lX", depth * 2, "", id, kind, at, size);
            walk(at + 12, at + 8 + size, depth + 1);
        } else {
            say("%*s%s at %lX size %lX", depth * 2, "", id, at, size);
            if (memcmp(id, "00db", 4) && memcmp(id, "00dc", 4) && memcmp(id, "JUNK", 4))
                hex(id, file + at + 8, size + 8 > end - at ? end - at - 8 : size);
            else if (!memcmp(id, "00dc", 4) || !memcmp(id, "00db", 4))
                hex(id, file + at + 8, size > 16 ? 16 : size);
        }
        at += 8 + size + (size & 1);
    }
}

static void dump(const char *name)
{
    HANDLE f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD n = 0, crc = 0xFFFFFFFF, i;
    int b;

    if (f == INVALID_HANDLE_VALUE) {
        say("%s: can't open (%lu)", name, GetLastError());
        return;
    }
    ReadFile(f, file, sizeof file, &n, NULL);
    CloseHandle(f);
    for (i = 0; i < n; i++) {
        crc ^= file[i];
        for (b = 0; b < 8; b++)
            crc = (crc >> 1) ^ (0xEDB88320 & (0 - (crc & 1)));
    }
    say("%s: %lu bytes, crc32 %08lX", name, n, ~crc);
    walk(0, n, 1);
}

static void make_frames(void)
{
    int f, x, y;

    for (f = 0; f < 3; f++)
        for (y = 0; y < H; y++)
            for (x = 0; x < W; x++) {
                BYTE r = (BYTE)(x * 8), g = (BYTE)(y * 16), b = (BYTE)(f * 100);
                BYTE *p = frame24[f] + (y * W + x) * 3;
                WORD v = (WORD)(((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3));
                p[0] = b;
                p[1] = g;
                p[2] = r;
                frame16[f][(y * W + x) * 2] = (BYTE)v;
                frame16[f][(y * W + x) * 2 + 1] = (BYTE)(v >> 8);
            }
}

static void header(BITMAPINFOHEADER *bi, int bits)
{
    memset(bi, 0, sizeof *bi);
    bi->biSize = sizeof *bi;
    bi->biWidth = W;
    bi->biHeight = H;
    bi->biPlanes = 1;
    bi->biBitCount = (WORD)bits;
    bi->biCompression = BI_RGB;
    bi->biSizeImage = W * H * bits / 8;
}

static void stream_info(PAVISTREAM s, const char *what)
{
    AVISTREAMINFOA si;
    HRESULT hr;

    memset(&si, 0xCC, sizeof si);
    hr = AVIStreamInfoA(s, &si, sizeof si);
    say("%s AVIStreamInfoA = %08lX: type %08lX handler %08lX flags %lX caps %lX"
        " scale %lu rate %lu start %lu length %lu initial %lu buffer %lu quality %ld"
        " samplesize %lu rect %ld,%ld,%ld,%ld edits %lu formatchanges %lu name '%s'",
        what, hr, si.fccType, si.fccHandler, si.dwFlags, si.dwCaps, si.dwScale,
        si.dwRate, si.dwStart, si.dwLength, si.dwInitialFrames, si.dwSuggestedBufferSize,
        si.dwQuality, si.dwSampleSize, si.rcFrame.left, si.rcFrame.top,
        si.rcFrame.right, si.rcFrame.bottom, si.dwEditCount, si.dwFormatChangeCount,
        si.szName);
    say("%s AVIStreamLength = %ld, AVIStreamStart = %ld", what, AVIStreamLength(s),
        AVIStreamStart(s));
}

static void file_info(PAVIFILE f, const char *what)
{
    AVIFILEINFOA fi;
    HRESULT hr;

    memset(&fi, 0xCC, sizeof fi);
    hr = AVIFileInfoA(f, &fi, sizeof fi);
    say("%s AVIFileInfoA = %08lX: maxbytes %lu flags %lX caps %lX streams %lu buffer %lu"
        " %lux%lu scale %lu rate %lu length %lu edits %lu type '%s'", what, hr,
        fi.dwMaxBytesPerSec, fi.dwFlags, fi.dwCaps, fi.dwStreams, fi.dwSuggestedBufferSize,
        fi.dwWidth, fi.dwHeight, fi.dwScale, fi.dwRate, fi.dwLength, fi.dwEditCount,
        fi.szFileType);
}

static void info_for(AVISTREAMINFOA *si, DWORD handler)
{
    memset(si, 0, sizeof *si);
    si->fccType = streamtypeVIDEO;
    si->fccHandler = handler;
    si->dwScale = 1;
    si->dwRate = 15;
    si->dwQuality = (DWORD)-1;
    SetRect(&si->rcFrame, 0, 0, W, H);
    strcpy(si->szName, "probe video");
}

/* Uncompressed frames, and the error cases around them. */
static void case_a(void)
{
    PAVIFILE f = NULL, g = NULL;
    PAVISTREAM s = NULL, t = NULL;
    AVISTREAMINFOA si;
    BITMAPINFOHEADER bi;
    LONG samples, bytes;
    HRESULT hr;
    int i;

    say("== A: uncompressed");
    DeleteFileA("C:\\VFWPRB\\A.AVI");
    hr = AVIFileOpenA(&f, "C:\\VFWPRB\\MISSING.AVI", OF_WRITE, NULL);
    say("AVIFileOpenA(missing, OF_WRITE) = %08lX, file %s", hr, f ? "set" : "NULL");
    if (f)
        say("AVIFileRelease = %lu", AVIFileRelease(f));
    f = NULL;
    hr = AVIFileOpenA(&f, "C:\\VFWPRB\\A.AVI", OF_CREATE | OF_WRITE, NULL);
    say("AVIFileOpenA(OF_CREATE|OF_WRITE) = %08lX, file %s", hr, f ? "set" : "NULL");
    if (!f)
        return;
    file_info(f, "new");
    info_for(&si, mmioFOURCC('D', 'I', 'B', ' '));
    si.dwScale = 0;
    hr = AVIFileCreateStream(f, &s, &si);
    say("AVIFileCreateStreamA(scale 0) = %08lX, stream %s", hr, s ? "set" : "NULL");
    if (s)
        say("AVIStreamRelease = %lu", AVIStreamRelease(s));
    s = NULL;
    info_for(&si, mmioFOURCC('D', 'I', 'B', ' '));
    hr = AVIFileCreateStream(f, &s, &si);
    say("AVIFileCreateStreamA = %08lX, stream %s", hr, s ? "set" : "NULL");
    if (!s)
        return;
    stream_info(s, "created");
    file_info(f, "with stream");
    header(&bi, 24);
    hr = AVIStreamWrite(s, 0, 1, frame24[0], FRAME24, AVIIF_KEYFRAME, &samples, &bytes);
    say("AVIStreamWrite before SetFormat = %08lX", hr);
    hr = AVIStreamSetFormat(s, 0, &bi, sizeof bi - 1);
    say("AVIStreamSetFormat(size 39) = %08lX", hr);
    hr = AVIStreamSetFormat(s, 0, &bi, sizeof bi);
    say("AVIStreamSetFormat = %08lX", hr);
    hr = AVIStreamSetFormat(s, 0, &bi, sizeof bi);
    say("AVIStreamSetFormat again, same = %08lX", hr);
    for (i = 0; i < 3; i++) {
        samples = bytes = -7;
        hr = AVIStreamWrite(s, i, 1, frame24[i], FRAME24, i == 0 ? AVIIF_KEYFRAME : 0,
                            &samples, &bytes);
        say("AVIStreamWrite(%d) = %08lX, samples %ld bytes %ld", i, hr, samples, bytes);
    }
    samples = bytes = -7;
    hr = AVIStreamWrite(s, -1, 1, frame24[0], FRAME24, AVIIF_KEYFRAME, &samples, &bytes);
    say("AVIStreamWrite(-1) = %08lX, samples %ld bytes %ld", hr, samples, bytes);
    samples = bytes = -7;
    hr = AVIStreamWrite(s, 6, 1, frame24[1], FRAME24, AVIIF_KEYFRAME, &samples, &bytes);
    say("AVIStreamWrite(6, past the end) = %08lX, samples %ld bytes %ld", hr, samples, bytes);
    samples = bytes = -7;
    hr = AVIStreamWrite(s, 2, 1, frame24[2], FRAME24, 0, &samples, &bytes);
    say("AVIStreamWrite(2, again) = %08lX, samples %ld bytes %ld", hr, samples, bytes);
    hr = AVIStreamWrite(s, 8, 1, frame24[2], FRAME24, 0, NULL, NULL);
    say("AVIStreamWrite(8, no outs) = %08lX", hr);
    hr = AVIStreamWrite(s, 9, 1, frame24[2], 0, 0, NULL, NULL);
    say("AVIStreamWrite(9, 0 bytes) = %08lX", hr);
    header(&bi, 16);
    hr = AVIStreamSetFormat(s, 3, &bi, sizeof bi);
    say("AVIStreamSetFormat(other format, after frames) = %08lX", hr);
    header(&bi, 24);
    hr = AVIStreamSetFormat(s, 10, &bi, sizeof bi);
    say("AVIStreamSetFormat(same format, after frames) = %08lX", hr);
    info_for(&si, mmioFOURCC('D', 'I', 'B', ' '));
    hr = AVIFileCreateStream(f, &t, &si);
    say("AVIFileCreateStreamA after frames = %08lX, stream %s", hr, t ? "set" : "NULL");
    if (t)
        say("AVIStreamRelease = %lu", AVIStreamRelease(t));
    stream_info(s, "written");
    file_info(f, "written");
    say("AVIStreamRelease = %lu", AVIStreamRelease(s));
    say("AVIFileRelease = %lu", AVIFileRelease(f));
    dump("C:\\VFWPRB\\A.AVI");

    hr = AVIFileOpenA(&g, "C:\\VFWPRB\\A.AVI", OF_READ, NULL);
    say("AVIFileOpenA(A, OF_READ) = %08lX", hr);
    if (!g)
        return;
    hr = AVIFileGetStream(g, &t, 0, 0);
    say("AVIFileGetStream = %08lX", hr);
    if (t) {
        stream_info(t, "reread");
        hr = AVIStreamWrite(t, 11, 1, frame24[0], FRAME24, 0, &samples, &bytes);
        say("AVIStreamWrite on a file opened to read = %08lX", hr);
        hr = AVIStreamSetFormat(t, 0, &bi, sizeof bi);
        say("AVIStreamSetFormat on a file opened to read = %08lX", hr);
        say("AVIStreamRelease = %lu", AVIStreamRelease(t));
    }
    hr = AVIFileCreateStream(g, &t, &si);
    say("AVIFileCreateStreamA on a file opened to read = %08lX", hr);
    say("AVIFileRelease = %lu", AVIFileRelease(g));
}

static void compvars(const COMPVARS *cv, const char *what)
{
    say("%s COMPVARS: size %ld flags %08lX hic %s type %08lX handler %08lX in %s out %s"
        " bitsout %s bitsprev %s frame %ld key %ld rate %ld q %ld keycount %ld state %s"
        " cbstate %ld", what, cv->cbSize, cv->dwFlags, cv->hic ? "set" : "NULL",
        cv->fccType, cv->fccHandler, cv->lpbiIn ? "set" : "NULL",
        cv->lpbiOut ? "set" : "NULL", cv->lpBitsIn ? "set" : "NULL",
        cv->lpBitsPrev ? "set" : "NULL", cv->lFrame, cv->lKey, cv->lDataRate, cv->lQ,
        cv->lKeyCount, cv->lpState ? "set" : "NULL", cv->cbState);
}

static const char *where(const COMPVARS *cv, const void *p, const void *in)
{
    if (!p)
        return "NULL";
    if (p == in)
        return "the input";
    if (p == cv->lpBitsIn)
        return "lpBitsOut (offset 1Ch)";
    if (p == cv->lpBitsPrev)
        return "lpBitsPrev";
    return "elsewhere";
}

/* Sequence compression into B.AVI. */
static void case_b(DWORD handler, int bits, const char *name)
{
    COMPVARS cv;
    ICINFO ii;
    BITMAPINFOHEADER bi;
    AVISTREAMINFOA si;
    PAVIFILE f = NULL;
    PAVISTREAM s = NULL;
    HIC hic;
    BOOL ok, key;
    LONG size, samples, bytes;
    LPVOID p;
    HRESULT hr;
    int i;
    char fcc[5];

    fourcc(fcc, handler);
    say("== B: %s, %d-bit input, %s", fcc, bits, name);
    hic = ICOpen(ICTYPE_VIDEO, handler, ICMODE_COMPRESS);
    say("ICOpen(vidc, %s, ICMODE_COMPRESS) = %s", fcc, hic ? "set" : "NULL");
    if (!hic)
        return;
    memset(&ii, 0, sizeof ii);
    say("ICGetInfo = %ld", ICGetInfo(hic, &ii, sizeof ii));
    say("  size %lu type %08lX handler %08lX flags %lX version %lX icm %lX", ii.dwSize,
        ii.fccType, ii.fccHandler, ii.dwFlags, ii.dwVersion, ii.dwVersionICM);
    header(&bi, bits);
    say("ICCompressQuery = %ld", ICCompressQuery(hic, &bi, NULL));
    say("ICCompressGetFormatSize = %ld", ICCompressGetFormatSize(hic, &bi));
    memset(&cv, 0, sizeof cv);
    cv.cbSize = sizeof cv;
    cv.dwFlags = ICMF_COMPVARS_VALID;
    cv.hic = hic;
    cv.fccType = ICTYPE_VIDEO;
    cv.fccHandler = handler;
    cv.lKey = 2;
    cv.lQ = ICQUALITY_DEFAULT;
    ok = ICSeqCompressFrameStart(&cv, (LPBITMAPINFO)&bi);
    say("ICSeqCompressFrameStart = %d", ok);
    compvars(&cv, "started");
    if (!ok) {
        ICCompressorFree(&cv);
        return;
    }
    if (cv.lpbiOut)
        hex("lpbiOut", (BYTE *)cv.lpbiOut, cv.lpbiOut->bmiHeader.biSize);
    DeleteFileA("C:\\VFWPRB\\B.AVI");
    hr = AVIFileOpenA(&f, "C:\\VFWPRB\\B.AVI", OF_CREATE | OF_WRITE, NULL);
    say("AVIFileOpenA(B) = %08lX", hr);
    info_for(&si, handler);
    if (f) {
        hr = AVIFileCreateStream(f, &s, &si);
        say("AVIFileCreateStreamA = %08lX", hr);
    }
    if (s) {
        hr = AVIStreamSetFormat(s, 0, cv.lpbiOut, cv.lpbiOut->bmiHeader.biSize +
                                cv.lpbiOut->bmiHeader.biClrUsed * sizeof(RGBQUAD));
        say("AVIStreamSetFormat(lpbiOut) = %08lX", hr);
    }
    for (i = 0; i < 3; i++) {
        void *in = bits == 16 ? (void *)frame16[i] : (void *)frame24[i];
        key = 7;
        size = -7;
        p = ICSeqCompressFrame(&cv, 0, in, &key, &size);
        say("ICSeqCompressFrame(%d) = %s, key %d size %ld, frame %ld keycount %ld", i,
            where(&cv, p, in), key, size, cv.lFrame, cv.lKeyCount);
        if (p && size > 0)
            hex("data", (BYTE *)p, size > 32 ? 32 : size);
        if (p && s) {
            samples = bytes = -7;
            hr = AVIStreamWrite(s, i, 1, p, size, key ? AVIIF_KEYFRAME : 0, &samples,
                                &bytes);
            say("AVIStreamWrite(%d) = %08lX, samples %ld bytes %ld", i, hr, samples, bytes);
        }
    }
    ICSeqCompressFrameEnd(&cv);
    compvars(&cv, "ended");
    ICCompressorFree(&cv);
    compvars(&cv, "freed");
    if (s) {
        stream_info(s, "B");
        say("AVIStreamRelease = %lu", AVIStreamRelease(s));
    }
    if (f) {
        say("AVIFileRelease = %lu", AVIFileRelease(f));
        dump("C:\\VFWPRB\\B.AVI");
    }
}

/* COMPVARS with no compressor, as ICCompressorChoose leaves it for
 * "Full Frames (Uncompressed)". */
static void case_c(void)
{
    COMPVARS cv;
    BITMAPINFOHEADER bi;
    BOOL ok, key;
    LONG size;
    LPVOID p;

    say("== C: no compressor ('DIB ', hic NULL)");
    header(&bi, 24);
    memset(&cv, 0, sizeof cv);
    cv.cbSize = sizeof cv;
    cv.dwFlags = ICMF_COMPVARS_VALID;
    cv.fccType = ICTYPE_VIDEO;
    cv.fccHandler = mmioFOURCC('D', 'I', 'B', ' ');
    cv.lQ = ICQUALITY_DEFAULT;
    _try {
        ok = ICSeqCompressFrameStart(&cv, (LPBITMAPINFO)&bi);
        say("ICSeqCompressFrameStart = %d", ok);
        compvars(&cv, "started");
        key = 7;
        size = -7;
        p = ICSeqCompressFrame(&cv, 0, frame24[0], &key, &size);
        say("ICSeqCompressFrame = %s, key %d size %ld", where(&cv, p, frame24[0]), key, size);
        ICSeqCompressFrameEnd(&cv);
        compvars(&cv, "ended");
        ICCompressorFree(&cv);
        compvars(&cv, "freed");
    } _except (EXCEPTION_EXECUTE_HANDLER) {
        say("fault %08lX", GetExceptionCode());
    }
}

#pragma off (unreferenced)
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OSVERSIONINFOA v;

    CreateDirectoryA("C:\\VFWPRB", NULL);
    out = fopen("C:\\VFWPRB\\LOG.TXT", "w");
    if (!out)
        return 1;
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF);
    make_frames();
    AVIFileInit();
    case_a();
    case_b(mmioFOURCC('M', 'S', 'V', 'C'), 16, "lKey 2");
    case_b(mmioFOURCC('M', 'S', 'V', 'C'), 24, "lKey 2");
    case_b(mmioFOURCC('m', 's', 'v', 'c'), 16, "lower case");
    case_c();
    AVIFileExit();
    say("done");
    fclose(out);
    return 0;
}
