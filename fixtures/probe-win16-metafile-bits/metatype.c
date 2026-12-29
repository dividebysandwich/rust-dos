#include <windows.h>
#include <stdio.h>
#include <string.h>

static const char path[] = "C:\\W16PIC.WMF";
static WORD picture[] = {
    1, 9, 0x0300, 19, 0, 0, 7, 0, 0,
    7, 0, 0x041f, 0x00ff, 0, 4, 3,
    3, 0, 0
};

static BOOL write_picture(void)
{
    FILE *disk = fopen(path, "wb");
    size_t written;
    int closed;
    if (!disk)
        return FALSE;
    written = fwrite(picture, sizeof picture, 1, disk);
    closed = fclose(disk);
    return written == 1 && closed == 0;
}

static void play(FILE *out, const char *label, HMETAFILE file)
{
    HDC screen = GetDC(NULL);
    HDC dc = CreateCompatibleDC(screen);
    HBITMAP image = CreateCompatibleBitmap(screen, 10, 10);
    HBITMAP saved = SelectObject(dc, image);
    BOOL result;
    DWORD pixel;

    PatBlt(dc, 0, 0, 10, 10, WHITENESS);
    result = PlayMetaFile(dc, file);
    pixel = GetPixel(dc, 3, 4);
    fprintf(out, "%s play=%u pixel=%06lX\n", label, result, pixel);
    SelectObject(dc, saved);
    DeleteDC(dc);
    DeleteObject(image);
    ReleaseDC(NULL, screen);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *out = fopen("C:\\METATYPE.TXT", "wt");
    HGLOBAL memory;
    WORD FAR *bits;
    if (!out || !write_picture())
        return 1;

    memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 192);
    bits = (WORD FAR *)GlobalLock(memory);
    if (!bits)
        return 1;
    _fmemcpy(bits, picture, 18);
    bits[0] = 2;
    _fstrcpy((char FAR *)bits + 32, path);
    GlobalUnlock(memory);
    play(out, "disk type 1", (HMETAFILE)memory);
    picture[0] = 2;
    if (!write_picture())
        return 1;
    play(out, "disk type 2", (HMETAFILE)memory);
    fflush(out);
    picture[0] = 3;
    if (!write_picture())
        return 1;
    fprintf(out, "disk type 3 ready\n");
    fflush(out);
    play(out, "disk type 3", (HMETAFILE)memory);
    fflush(out);
    picture[0] = 0;
    if (!write_picture())
        return 1;
    fprintf(out, "disk type 0 ready\n");
    fflush(out);
    play(out, "disk type 0", (HMETAFILE)memory);
    picture[0] = 0x0102;
    picture[12] = 0xff00;
    if (!write_picture())
        return 1;
    play(out, "disk type 0102", (HMETAFILE)memory);
    picture[0] = 0xffff;
    picture[12] = 0;
    picture[13] = 0x00ff;
    if (!write_picture())
        return 1;
    play(out, "disk type FFFF", (HMETAFILE)memory);
    remove(path);
    DeleteMetaFile((HMETAFILE)memory);
    fprintf(out, "done\n");
    fclose(out);
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    return 0;
}
