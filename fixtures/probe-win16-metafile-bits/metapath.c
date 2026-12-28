#include <windows.h>
#include <direct.h>
#include <stdio.h>
#include <string.h>

static char path[224];
static WORD picture[] = {
    1, 9, 0x0300, 19, 0, 0, 7, 0, 0,
    7, 0, 0x041f, 0x00ff, 0, 4, 3,
    3, 0, 0
};

static BOOL write_picture(void)
{
    FILE *disk = fopen(path, "wb");
    if (!disk)
        return FALSE;
    fwrite(picture, sizeof picture, 1, disk);
    fclose(disk);
    return TRUE;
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
    FILE *out = fopen("C:\\METAPATH.TXT", "wt");
    HGLOBAL memory;
    WORD FAR *bits;
    static char directory[216] = "C:\\WPATH";
    UINT i;
    if (!out)
        return 1;
    if (_mkdir(directory) != 0) {
        fprintf(out, "first directory could not be created\ndone\n");
        fclose(out);
        return 0;
    }
    for (i = 0; i < 16; i++) {
        strcat(directory, "\\DEPTH123");
        if (_mkdir(directory) != 0) {
            fprintf(out, "directory length=%u could not be created\ndone\n",
                    strlen(directory));
            fclose(out);
            return 0;
        }
    }
    strcpy(path, directory);
    strcat(path, "\\W16.WMF");
    fprintf(out, "path length=%u\n", strlen(path));
    if (!write_picture()) {
        fprintf(out, "file could not be created\ndone\n");
        fclose(out);
        return 0;
    }
    fprintf(out, "file exists\n");
    fflush(out);

    memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 224);
    bits = (WORD FAR *)GlobalLock(memory);
    if (!bits)
        return 1;
    _fmemcpy(bits, picture, 18);
    bits[0] = 2;
    _fstrcpy((char FAR *)bits + 32, path);
    GlobalUnlock(memory);
    play(out, "caller descriptor with long path", (HMETAFILE)memory);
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
