#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HMETAFILE (FAR PASCAL *SetBits)(HGLOBAL);

static const WORD picture[] = {
    1, 9, 0x0300, 19, 0, 0, 7, 0, 0,
    7, 0, 0x041f, 0x00ff, 0, 4, 3,
    3, 0, 0
};

static HGLOBAL make_picture(WORD type, WORD size, HGLOBAL *selector)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 64);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    if (!bits)
        return 0;
    _fmemcpy(bits, picture, sizeof picture);
    bits[0] = type;
    bits[3] = size;
    if (selector)
        *selector = (HGLOBAL)HIWORD((DWORD)bits);
    GlobalUnlock(memory);
    return memory;
}

static void play(FILE *out, const char *name, HMETAFILE file)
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
    fprintf(out, "%s play=%u pixel=%06lX\n", name, result, pixel);
    fflush(out);
    SelectObject(dc, saved);
    DeleteObject(image);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

static void aliases(FILE *out, const char *name, SetBits set)
{
    HGLOBAL selector;
    HGLOBAL memory = make_picture(1, 19, &selector);
    HGLOBAL alias = (HGLOBAL)(((WORD)selector & 0xFFF8) | 4);
    HGLOBAL inputs[3];
    const char *names[] = {"handle", "selector", "other low bits"};
    UINT i;

    inputs[0] = memory;
    inputs[1] = selector;
    inputs[2] = alias;
    for (i = 0; i < 3; i++) {
        HMETAFILE result = set(inputs[i]);
        HGLOBAL raw = GetMetaFileBits((HMETAFILE)inputs[i]);
        fprintf(out, "%s %s set=%u input=%u canonical=%u"
                " get=%u raw_input=%u raw_canonical=%u\n",
                name, names[i], result != 0,
                result && result == (HMETAFILE)inputs[i],
                result && result == (HMETAFILE)memory,
                raw != 0, raw && raw == inputs[i], raw && raw == memory);
        fflush(out);
    }
    play(out, "selector playback", (HMETAFILE)selector);
    play(out, "other low bits playback", (HMETAFILE)alias);
    i = DeleteMetaFile((HMETAFILE)alias);
    fprintf(out, "other low bits delete=%u freed=%u\n", i,
            GlobalSize(memory) == 0);
    if (!i)
        DeleteMetaFile((HMETAFILE)memory);
}

static void file_backed(FILE *out)
{
    const char *path = "C:\\W16PIC.WMF";
    FILE *disk = fopen(path, "wb");
    HMETAFILE file;
    HGLOBAL raw;
    WORD FAR *data;
    UINT i, length, path_at = 0xFFFF;

    if (!disk)
        return;
    fwrite(picture, sizeof picture, 1, disk);
    fclose(disk);
    file = GetMetaFile(path);
    raw = GetMetaFileBits(file);
    data = (WORD FAR *)GlobalLock(raw);
    length = (UINT)GlobalSize(raw);
    if (data) {
        char FAR *bytes = (char FAR *)data;
        for (i = 0; i + 10 <= length; i++) {
            if (_fmemcmp(bytes + i, "W16PIC.WMF", 10) == 0) {
                path_at = i;
                break;
            }
        }
        fprintf(out, "file-backed get=%u same=%u type=%u header=%u"
                " words=%lu filename_offset=%u\n", raw != 0,
                raw == (HGLOBAL)file, data[0], data[1],
                (DWORD)data[2 + 1] + ((DWORD)data[4] << 16), path_at);
        fprintf(out, "descriptor path=%u path_start=%u size=%u\n",
                path_at >= 3 && _fmemcmp(bytes + path_at - 3, path,
                                        strlen(path) + 1) == 0,
                path_at >= 3 ? path_at - 3 : 0, length);
        GlobalUnlock(raw);
    }
    if (file) {
        play(out, "file-backed", file);
        remove(path);
        play(out, "file-backed after removal", file);
        DeleteMetaFile(file);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *out = fopen("C:\\METACASE.TXT", "wt");
    HGLOBAL memory;
    HDC recorder;
    HMETAFILE recorded;
    SetBits better = (SetBits)GetProcAddress(GetModuleHandle("GDI"),
                                             MAKEINTRESOURCE(196));

    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!out)
        return 1;

    aliases(out, "SetMetaFileBits", SetMetaFileBits);
    if (better)
        aliases(out, "SetMetaFileBitsBetter", better);
    memory = make_picture(1, 19, NULL);
    fprintf(out, "null dc=%u invalid dc=%u\n",
            PlayMetaFile(NULL, (HMETAFILE)memory),
            PlayMetaFile((HDC)0xFFFF, (HMETAFILE)memory));
    fflush(out);
    recorder = CreateMetaFile(NULL);
    fprintf(out, "recording created=%u play=%u\n", recorder != 0,
            recorder && PlayMetaFile(recorder, (HMETAFILE)memory));
    recorded = recorder ? CloseMetaFile(recorder) : 0;
    if (recorded) {
        play(out, "recorded copy", recorded);
        DeleteMetaFile(recorded);
    }
    DeleteMetaFile((HMETAFILE)memory);

    memory = make_picture(2, 19, NULL);
    play(out, "disk type without filename", (HMETAFILE)memory);
    DeleteMetaFile((HMETAFILE)memory);
    memory = make_picture(3, 19, NULL);
    play(out, "invalid header", (HMETAFILE)memory);
    GlobalFree(memory);
    memory = make_picture(1, 15, NULL);
    play(out, "declared inside record", (HMETAFILE)memory);
    DeleteMetaFile((HMETAFILE)memory);
    memory = make_picture(1, 23, NULL);
    play(out, "declared after EOF", (HMETAFILE)memory);
    DeleteMetaFile((HMETAFILE)memory);
    file_backed(out);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
