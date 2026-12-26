/* Authored DrawDib crop and deferred-frame reference for the Windows
 * multimedia calls used by Air Commanders (1995). All samples are
 * within the initialized 32x32 target and reported symbolically.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <vfw.h>

typedef HDRAWDIB (WINAPI *OpenDraw)(void);
typedef BOOL (WINAPI *CloseDraw)(HDRAWDIB);
typedef BOOL (WINAPI *DrawFrame)(
    HDRAWDIB, HDC, int, int, int, int,
    LPBITMAPINFOHEADER, LPVOID, int, int, int, int, UINT);

static FILE *log_file;
static OpenDraw draw_open;
static CloseDraw draw_close;
static DrawFrame draw_frame;
static HDC screen, dc;
static HBITMAP bitmap, previous;

/* One key strip with two uniform V1 codewords and 16 complete blocks.
 * The first two 4-pixel block rows are dark and the last two light. */
static BYTE cinepak[] = {
    0, 0, 0, 58, 0, 16, 0, 16, 0, 1,
    0x10, 0, 0, 48, 0, 0, 0, 0, 0, 16, 0, 16,
    0x22, 0, 0, 16, 24, 24, 24, 24, 0, 0, 176, 176, 176, 176, 0, 0,
    0x32, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1
};

static int attach_target(void)
{
    screen = GetDC(NULL);
    if (!screen)
        return 0;
    dc = CreateCompatibleDC(screen);
    bitmap = CreateCompatibleBitmap(screen, 32, 32);
    if (!dc || !bitmap)
        return 0;
    previous = (HBITMAP)SelectObject(dc, bitmap);
    return previous != 0;
}

static void detach_target(void)
{
    if (previous)
        SelectObject(dc, previous);
    if (bitmap)
        DeleteObject(bitmap);
    if (dc)
        DeleteDC(dc);
    if (screen)
        ReleaseDC(NULL, screen);
    screen = dc = NULL;
    bitmap = previous = NULL;
}

static void clear_target(void)
{
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
}

static char pixel(int x, int y)
{
    COLORREF value = GetPixel(dc, x, y);
    int r = GetRValue(value), g = GetGValue(value), b = GetBValue(value);
    if (value == CLR_INVALID)
        return '?';
    if (r >= 224 && g >= 224 && b >= 224)
        return 'W';
    if (r >= 160 && g <= 96 && b <= 96)
        return 'R';
    if (g >= 160 && r <= 96 && b <= 96)
        return 'G';
    if (r <= 76 && g <= 76 && b <= 76)
        return 'D';
    if (r >= 116 && g >= 116 && b >= 116)
        return 'L';
    return 'O';
}

static void sample(const char *label, BOOL ok)
{
    fprintf(log_file, "%s ok=%d pixels=%c%c%c%c\n", label, (int)ok,
            pixel(2, 2), pixel(6, 6), pixel(10, 2), pixel(2, 10));
}

static BITMAPINFOHEADER image(DWORD codec, WORD bits, DWORD length)
{
    BITMAPINFOHEADER info;
    memset(&info, 0, sizeof(info));
    info.biSize = sizeof(info);
    info.biWidth = info.biHeight = 16;
    info.biPlanes = 1;
    info.biBitCount = bits;
    info.biCompression = codec;
    info.biSizeImage = length;
    return info;
}

static void probe_cinepak(void)
{
    BITMAPINFOHEADER info = image(mmioFOURCC('c','v','i','d'), 24,
                                  sizeof(cinepak));
    HDRAWDIB draw = draw_open();
    clear_target();
    sample("cinepak_crop_top", draw_frame(draw, dc, 0, 0, 8, 8, &info,
           cinepak, 0, 0, 8, 8, 0));
    clear_target();
    sample("cinepak_update_bottom", draw_frame(draw, dc, 0, 0, 16, 8,
           NULL, NULL, 0, 8, 16, 8, DDF_UPDATE));
    draw_close(draw);
}

static void probe_cram(void)
{
    BYTE red[34] = {0}, green[34] = {0};
    BITMAPINFOHEADER info = image(mmioFOURCC('C','R','A','M'), 16, sizeof(red));
    HDRAWDIB draw = draw_open();
    unsigned i;
    for (i = 0; i < 32; i += 2) {
        red[i] = 0x00;
        red[i + 1] = 0xFC;
        green[i] = 0xE0;
        green[i + 1] = 0x83;
    }
    clear_target();
    sample("cram_initial_red", draw_frame(draw, dc, 0, 0, 8, 8, &info,
           red, 0, 0, 8, 8, 0));
    clear_target();
    sample("cram_dontdraw_green", draw_frame(draw, dc, 0, 0, 8, 8, &info,
           green, 0, 0, 8, 8, DDF_DONTDRAW));
    sample("cram_update", draw_frame(draw, dc, 0, 0, 8, 8, NULL, NULL,
           0, 0, 8, 8, DDF_UPDATE));
    draw_close(draw);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE library = LoadLibraryA("MSVFW32.DLL");
    DEVMODEA mode;
    LONG mode_result = DISP_CHANGE_FAILED;
    int depth;
    (void)inst; (void)prev; (void)cmd; (void)show;
    log_file = fopen("C:\\PRB\\DDCODEC.TXT", "w");
    if (!log_file || !library)
        return 1;
    draw_open = (OpenDraw)GetProcAddress(library, "DrawDibOpen");
    draw_close = (CloseDraw)GetProcAddress(library, "DrawDibClose");
    draw_frame = (DrawFrame)GetProcAddress(library, "DrawDibDraw");
    if (!draw_open || !draw_close || !draw_frame || !attach_target())
        return 2;

    depth = GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES);
    fprintf(log_file, "initial_depth=%d\n", depth);
    if (depth == 8) {
        probe_cinepak();
        probe_cram();
    }

    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    if (EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, &mode)) {
        mode.dmFields = DM_BITSPERPEL;
        mode.dmBitsPerPel = 16;
        detach_target();
        mode_result = ChangeDisplaySettingsA(&mode, 0);
        if (!attach_target())
            return 3;
    }
    depth = GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES);
    fprintf(log_file, "second_depth=%d mode_result=%ld\n", depth, (long)mode_result);
    if (depth == 16)
        probe_cinepak();
    detach_target();
    if (mode_result == DISP_CHANGE_SUCCESSFUL)
        ChangeDisplaySettingsA(NULL, 0);
    fprintf(log_file, "done\n");
    fclose(log_file);
    return 0;
}
