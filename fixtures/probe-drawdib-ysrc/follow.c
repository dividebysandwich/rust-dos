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

typedef struct {
    BITMAPINFOHEADER header;
    RGBQUAD palette[256];
} Image;

static const COLORREF colors[] = {
    RGB(255, 0, 0), RGB(0, 255, 0), RGB(0, 0, 255),
    RGB(255, 255, 0), RGB(255, 255, 255)
};
static const unsigned short cram_colors[] = {0xFC00, 0x83E0, 0x801F, 0xFFE0};
static const char symbols[] = "RGBYW";
static FILE *log_file;
static OpenDraw draw_open;
static CloseDraw draw_close;
static DrawFrame draw_frame;
static HDC screen, dc;
static HBITMAP bitmap, previous;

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
    unsigned i;
    for (i = 0; i < sizeof(colors) / sizeof(colors[0]); ++i)
        if (value == colors[i])
            return symbols[i];
    return value == CLR_INVALID ? '?' : 'O';
}

static void sample(const char *label, BOOL ok)
{
    fprintf(log_file, "%s ok=%d pixels=%c%c%c%c%c%c%c%c%c\n", label, (int)ok,
            pixel(2, 2), pixel(6, 6), pixel(12, 12), pixel(10, 2),
            pixel(2, 10), pixel(5, 7), pixel(9, 9), pixel(14, 8),
            pixel(15, 11));
}

static int quadrant(int x, int y)
{
    return (y >= 8 ? 0 : 2) + (x >= 8);
}

static void init_image(Image *image, unsigned bits, DWORD compression)
{
    unsigned i;
    memset(image, 0, sizeof(*image));
    image->header.biSize = sizeof(image->header);
    image->header.biWidth = image->header.biHeight = 16;
    image->header.biPlanes = 1;
    image->header.biBitCount = bits;
    image->header.biCompression = compression;
    if (bits == 8) {
        image->header.biClrUsed = 256;
        for (i = 0; i < sizeof(colors) / sizeof(colors[0]); ++i) {
            image->palette[i].rgbRed = GetRValue(colors[i]);
            image->palette[i].rgbGreen = GetGValue(colors[i]);
            image->palette[i].rgbBlue = GetBValue(colors[i]);
        }
    }
}

static void defaults(Image *image, unsigned char *bits)
{
    static const int sizes[][4] = {
        {-1, -1, 8, 8}, {-1, 8, 8, 8}, {8, -1, 8, 8},
        {8, 8, -1, 8}, {8, 8, 8, -1}
    };
    static const char *names[] = {
        "default_dest_both", "default_dest_x", "default_dest_y",
        "default_source_x", "default_source_y"
    };
    unsigned i;
    for (i = 0; i < sizeof(sizes) / sizeof(sizes[0]); ++i) {
        HDRAWDIB draw = draw_open();
        clear_target();
        sample(names[i], draw_frame(draw, dc, 0, 0, sizes[i][0], sizes[i][1],
                                    &image->header, bits, 0, 0,
                                    sizes[i][2], sizes[i][3], 0));
        draw_close(draw);
    }
}

static void replay(Image *image, unsigned char *bits, int compressed)
{
    HDRAWDIB draw = draw_open();
    clear_target();
    if (!draw_frame(draw, dc, 0, 0, 8, 8, &image->header, bits, 0, 0, 8, 8, 0))
        fprintf(log_file, "initial_draw_failed compressed=%d\n", compressed);
    clear_target();
    sample(compressed ? "cram_update_big" : "rgb_update_big",
           draw_frame(draw, dc, 0, 0, 16, 16, NULL, NULL, 0, 0, 16, 16, DDF_UPDATE));

    clear_target();
    sample(compressed ? "cram_dontdraw" : "rgb_dontdraw",
           draw_frame(draw, dc, 0, 0, 12, 4, &image->header, bits,
                      8, 0, 8, 8, DDF_DONTDRAW));
    clear_target();
    sample(compressed ? "cram_after_dontdraw" : "rgb_after_dontdraw",
           draw_frame(draw, dc, 4, 6, 8, 8, NULL, NULL, 0, 0, 8, 8, DDF_UPDATE));
    draw_close(draw);
}

static void indexed_replay(Image *image, unsigned char *bits)
{
    DEVMODEA mode;
    LONG mode_result = DISP_CHANGE_SUCCESSFUL;
    int depth, b;
    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    if (GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES) != 8) {
        if (!EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, &mode))
            mode_result = DISP_CHANGE_FAILED;
        else {
            mode.dmFields = DM_BITSPERPEL;
            mode.dmBitsPerPel = 8;
            detach_target();
            mode_result = ChangeDisplaySettingsA(&mode, 0);
            if (!attach_target())
                return;
        }
    }
    depth = GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES);
    fprintf(log_file, "indexed_depth=%d mode_result=%ld\n", depth, (long)mode_result);
    if (depth != 8)
        return;
    for (b = 0; b < 2; ++b) {
        UINT flags = b ? DDF_BUFFER : 0;
        HDRAWDIB draw = draw_open();
        clear_target();
        sample(b ? "indexed_buffer_draw" : "indexed_draw",
               draw_frame(draw, dc, 0, 0, 8, 8, &image->header, bits,
                          8, 0, 8, 8, flags));
        clear_target();
        sample(b ? "indexed_buffer_update" : "indexed_update",
               draw_frame(draw, dc, 0, 0, 16, 16, NULL, NULL, 0, 0, 16, 16,
                          DDF_UPDATE | flags));
        draw_close(draw);
    }
    if (mode.dmFields & DM_BITSPERPEL) {
        detach_target();
        ChangeDisplaySettingsA(NULL, 0);
    }
}

static void mixed_indexed_flags(Image *image, unsigned char *bits)
{
    int b;
    for (b = 0; b < 2; ++b) {
        UINT first = b ? DDF_BUFFER : 0;
        UINT second = b ? 0 : DDF_BUFFER;
        HDRAWDIB draw = draw_open();
        clear_target();
        sample(b ? "mixed_initial_buffer" : "mixed_initial_plain",
               draw_frame(draw, dc, 0, 0, 8, 8, &image->header, bits,
                          8, 0, 8, 8, first));
        clear_target();
        sample(b ? "mixed_update_plain" : "mixed_update_buffer",
               draw_frame(draw, dc, 0, 0, 8, 8, NULL, NULL,
                          0, 0, 8, 8, DDF_UPDATE | second));
        draw_close(draw);
    }
    {
        HDRAWDIB draw = draw_open();
        clear_target();
        sample("indexed_dontdraw", draw_frame(draw, dc, 0, 0, 8, 8,
               &image->header, bits, 8, 0, 8, 8, DDF_DONTDRAW));
        draw_close(draw);
    }
}

static void rgb_dontdraw_16(Image *image, unsigned char *bits)
{
    DEVMODEA mode;
    LONG mode_result = DISP_CHANGE_FAILED;
    int depth;
    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    if (EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, &mode)) {
        mode.dmFields = DM_BITSPERPEL;
        mode.dmBitsPerPel = 16;
        detach_target();
        mode_result = ChangeDisplaySettingsA(&mode, 0);
        if (!attach_target())
            return;
    }
    depth = GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES);
    fprintf(log_file, "rgb_depth=%d mode_result=%ld\n", depth, (long)mode_result);
    if (depth == 16) {
        HDRAWDIB draw = draw_open();
        clear_target();
        sample("rgb16_dontdraw", draw_frame(draw, dc, 0, 0, 8, 8,
               &image->header, bits, 8, 0, 8, 8, DDF_DONTDRAW));
        draw_close(draw);
    }
    detach_target();
    if (mode_result == DISP_CHANGE_SUCCESSFUL)
        ChangeDisplaySettingsA(NULL, 0);
}
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE library = LoadLibraryA("MSVFW32.DLL");
    Image rgb, cram, indexed;
    unsigned char rgb_bits[16 * 16 * 3], index_bits[16 * 16], cram_bits[34];
    int x, y;
    (void)inst; (void)prev; (void)cmd; (void)show;
    log_file = fopen("C:\\PRB\\DDMORE.TXT", "w");
    if (!log_file || !library)
        return 1;
    draw_open = (OpenDraw)GetProcAddress(library, "DrawDibOpen");
    draw_close = (CloseDraw)GetProcAddress(library, "DrawDibClose");
    draw_frame = (DrawFrame)GetProcAddress(library, "DrawDibDraw");
    if (!draw_open || !draw_close || !draw_frame || !attach_target())
        return 2;

    init_image(&rgb, 24, BI_RGB);
    init_image(&indexed, 8, BI_RGB);
    init_image(&cram, 16, 0x4D415243UL);
    cram.header.biSizeImage = sizeof(cram_bits);
    for (y = 0; y < 16; ++y) {
        for (x = 0; x < 16; ++x) {
            int q = quadrant(x, y);
            unsigned offset = (y * 16 + x) * 3;
            rgb_bits[offset] = GetBValue(colors[q]);
            rgb_bits[offset + 1] = GetGValue(colors[q]);
            rgb_bits[offset + 2] = GetRValue(colors[q]);
            index_bits[y * 16 + x] = (unsigned char)q;
        }
    }
    for (y = 0; y < 4; ++y) {
        for (x = 0; x < 4; ++x) {
            unsigned short value = cram_colors[quadrant(4 * x, 4 * y)];
            cram_bits[(y * 4 + x) * 2] = (unsigned char)value;
            cram_bits[(y * 4 + x) * 2 + 1] = (unsigned char)(value >> 8);
        }
    }
    cram_bits[32] = cram_bits[33] = 0;
    fprintf(log_file, "initial_depth=%d\n",
            GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES));
#ifdef PROBE_MIXED_FLAGS
    if (GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES) == 8)
        mixed_indexed_flags(&indexed, index_bits);
    rgb_dontdraw_16(&rgb, rgb_bits);
#else
    defaults(&rgb, rgb_bits);
    replay(&rgb, rgb_bits, 0);
    replay(&cram, cram_bits, 1);
    indexed_replay(&indexed, index_bits);
#endif
    detach_target();
    fprintf(log_file, "done\n");
    fclose(log_file);
    return 0;
}
