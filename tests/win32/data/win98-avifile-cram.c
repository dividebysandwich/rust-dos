/*
 * Synthetic reference probe on Microsoft Windows 98 SE, 4.10.2222 A.
 * Run GPWPROBE.EXE next to GPWPROBE.AVI, written by the accompanying
 * Python generator. The entire video is two solid 4-by-4 blocks in one
 * 16-bit CRAM frame: red on the left, green on the right.
 *
 * MSVC x86: cl /O1 /GS- /c win98-avifile-cram.c
 * link /nodefaultlib /entry:start /subsystem:windows /safeseh:no
 *   /dynamicbase:no /nxcompat:no /out:GPWPROBE.EXE win98-avifile-cram.obj
 *   kernel32.lib user32.lib avifil32.lib
 * Set the PE optional header's OS and subsystem versions to 4.0
 * as for win98-statusbar-frame.c.
 */
/* Report AviFile's default format for a synthetic 16-bit CRAM frame. */
#include <windows.h>
#include <vfw.h>

static char results[1024];

static void check(PAVISTREAM stream, const char *label, LPBITMAPINFOHEADER want)
{
    PGETFRAME getter = AVIStreamGetFrameOpen(stream, want);
    LPBITMAPINFOHEADER frame =
        getter ? AVIStreamGetFrame(getter, AVIStreamStart(stream)) : NULL;
    char *tail = results + lstrlenA(results);
    if (frame) {
        const BYTE *p = (const BYTE *)frame + frame->biSize;
        wsprintfA(tail, "%s: %u bits, compression %lu, left %02X %02X %02X\r\n",
                  label, frame->biBitCount, frame->biCompression,
                  p[0], p[1], p[2]);
    } else {
        wsprintfA(tail, "%s: no frame (%s)\r\n", label,
                  getter ? "get" : "open");
    }
    if (getter)
        AVIStreamGetFrameClose(getter);
}

void start(void)
{
    char path[MAX_PATH];
    PAVISTREAM stream;
    BITMAPINFOHEADER request;
    HRESULT opened;
    DWORD size, ignored;
    HANDLE log;
    GetModuleFileNameA(NULL, path, sizeof path);
    size = lstrlenA(path);
    if (size < 3)
        ExitProcess(1);
    lstrcpyA(path + size - 3, "AVI");
    AVIFileInit();
    opened = AVIStreamOpenFromFileA(&stream, path, streamtypeVIDEO, 0,
                                    OF_READ, NULL);
    if (opened == 0) {
        size = sizeof request;
        if (!AVIStreamReadFormat(stream, AVIStreamStart(stream), &request,
                                 (LONG *)&size)) {
            wsprintfA(results, "Source: %u bits, compression %08lX\r\n",
                      request.biBitCount, request.biCompression);
            request.biCompression = BI_RGB;
            request.biSizeImage = 0;
            check(stream, "NULL", NULL);
            check(stream, "Best display", (LPBITMAPINFOHEADER)1);
            request.biBitCount = 16;
            check(stream, "Explicit 16", &request);
            request.biBitCount = 24;
            check(stream, "Explicit 24", &request);
        } else {
            lstrcpyA(results, "Source header unavailable.");
        }
        AVIStreamRelease(stream);
    } else {
        wsprintfA(results, "Open failed: %08lX", opened);
    }
    AVIFileExit();
    log = CreateFileA("C:\\GPWPROBE.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        WriteFile(log, results, lstrlenA(results), &ignored, NULL);
        CloseHandle(log);
    }
    MessageBoxA(NULL, results, "VfW CRAM frame format probe", MB_OK);
    ExitProcess(opened != 0);
}
