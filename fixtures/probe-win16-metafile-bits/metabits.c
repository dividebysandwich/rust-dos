#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HMETAFILE (FAR PASCAL *SetBits)(HGLOBAL);

/* A memory metafile with SetPixel(3, 4, red) and an end record. */
static const WORD picture[] = {
    1, 9, 0x0300, 19, 0, 0, 7, 0, 0,
    7, 0, 0x041f, 0x00ff, 0, 4, 3,
    3, 0, 0
};

static DWORD play(HMETAFILE file, BOOL *okay)
{
    HDC screen = GetDC(NULL);
    HDC dc = CreateCompatibleDC(screen);
    HBITMAP image = CreateCompatibleBitmap(screen, 12, 12);
    HBITMAP old = SelectObject(dc, image);
    DWORD colour;

    PatBlt(dc, 0, 0, 12, 12, WHITENESS);
    *okay = PlayMetaFile(dc, file);
    colour = GetPixel(dc, 3, 4);
    SelectObject(dc, old);
    DeleteObject(image);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
    return colour;
}

static void check(FILE *out, const char *name, SetBits set, UINT flags,
                  WORD type, WORD header, WORD version, UINT bytes,
                  BOOL locked, BOOL play_picture)
{
    HGLOBAL memory = GlobalAlloc(flags | GMEM_ZEROINIT, bytes);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    HMETAFILE file;
    HGLOBAL first = 0, second = 0;
    BOOL played = FALSE, deleted = FALSE;
    DWORD colour = 0, input_before, input_after_set, input_after_get;
    DWORD first_size = 0, first_size_after_delete = 0;
    WORD flags_after_set, flags_after_get;
    BOOL content = FALSE, still_plays = FALSE;

    if (!bits) {
        fprintf(out, "%s allocation failed\n", name);
        return;
    }
    if (bytes >= sizeof picture) {
        _fmemcpy(bits, picture, sizeof picture);
        bits[0] = type;
        bits[1] = header;
        bits[2] = version;
    }
    if (!locked)
        GlobalUnlock(memory);
    input_before = GlobalSize(memory);
    file = set(memory);
    input_after_set = GlobalSize(memory);
    flags_after_set = GlobalFlags(memory);
    if (file) {
        if (play_picture)
            colour = play(file, &played);
        first = GetMetaFileBits(file);
        second = GetMetaFileBits(file);
        if (first) {
            first_size = GlobalSize(first);
            bits = (WORD FAR *)GlobalLock(first);
            if (bits && first_size >= sizeof picture)
                content = bits[0] == type && bits[1] == header
                    && bits[2] == version && bits[9] == 7
                    && bits[11] == 0x041f && bits[18] == 0;
            if (bits)
                GlobalUnlock(first);
        }
        if (play_picture)
            play(file, &still_plays);
    }
    input_after_get = GlobalSize(memory);
    flags_after_get = GlobalFlags(memory);
    if (file)
        deleted = DeleteMetaFile(file);
    if (first)
        first_size_after_delete = GlobalSize(first);

    fprintf(out, "%s set=%u same=%u input=%lu/%lu/%lu/%lu locks=%u/%u\n",
            name, file != 0, file && file == (HMETAFILE)memory,
            input_before, input_after_set, input_after_get,
            GlobalSize(memory), flags_after_set & 255, flags_after_get & 255);
    fprintf(out, "  play=%u pixel=%06lX get=%u same_input=%u same_file=%u"
            " second=%u repeat=%u size=%lu/%lu contents=%u"
            " still_plays=%u delete=%u\n",
            played, colour, first != 0, first && first == memory,
            first && first == (HGLOBAL)file, second != 0,
            first && second == first, first_size, first_size_after_delete,
            content, still_plays, deleted);
    fflush(out);

    if (second && second != first && second != memory && GlobalSize(second))
        GlobalFree(second);
    if (first && first != memory && GlobalSize(first))
        GlobalFree(first);
    if (GlobalSize(memory)) {
        if (locked)
            GlobalUnlock(memory);
        GlobalFree(memory);
    }
}

static void suite(FILE *out, const char *name, SetBits set)
{
    fprintf(out, "%s available=%u\n", name, set != NULL);
    fflush(out);
    if (!set)
        return;
    check(out, "moveable", set, GMEM_MOVEABLE, 1, 9, 0x0300,
          sizeof picture, FALSE, TRUE);
    check(out, "fixed", set, GMEM_FIXED, 1, 9, 0x0300,
          sizeof picture, FALSE, TRUE);
    check(out, "locked", set, GMEM_MOVEABLE, 1, 9, 0x0300,
          sizeof picture, TRUE, TRUE);
    check(out, "padding", set, GMEM_MOVEABLE, 1, 9, 0x0300,
          sizeof picture + 24, FALSE, TRUE);
    check(out, "old version", set, GMEM_MOVEABLE, 1, 9, 0x0100,
          sizeof picture, FALSE, TRUE);
    check(out, "disk type", set, GMEM_MOVEABLE, 2, 9, 0x0300,
          sizeof picture, FALSE, FALSE);
    check(out, "other type", set, GMEM_MOVEABLE, 3, 9, 0x0300,
          sizeof picture, FALSE, FALSE);
    check(out, "short header size", set, GMEM_MOVEABLE, 1, 8, 0x0300,
          sizeof picture, FALSE, FALSE);
    check(out, "short block", set, GMEM_MOVEABLE, 1, 9, 0x0300,
          8, FALSE, FALSE);
    fprintf(out, "null set=%u\n", set(0) != 0);
}

static void raw_handle(FILE *out, BOOL valid)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof picture);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    HGLOBAL returned;
    BOOL played = FALSE, deleted;
    DWORD colour = 0;

    if (!bits)
        return;
    _fmemcpy(bits, picture, sizeof picture);
    if (!valid)
        bits[0] = 3;
    GlobalUnlock(memory);
    if (valid)
        colour = play((HMETAFILE)memory, &played);
    returned = GetMetaFileBits((HMETAFILE)memory);
    deleted = DeleteMetaFile((HMETAFILE)memory);
    fprintf(out, "raw valid=%u play=%u pixel=%06lX get=%u same=%u"
            " delete=%u remaining=%lu\n", valid, played, colour,
            returned != 0, returned == memory, deleted, GlobalSize(memory));
    if (GlobalSize(memory))
        GlobalFree(memory);
}

static void repeated_lock(FILE *out, SetBits set)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof picture);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    HMETAFILE file;
    HGLOBAL returned;
    UINT before, after_set, after_get;

    if (!bits)
        return;
    _fmemcpy(bits, picture, sizeof picture);
    GlobalLock(memory);
    before = GlobalFlags(memory) & 255;
    file = set(memory);
    after_set = GlobalFlags(memory) & 255;
    GlobalLock(memory);
    returned = GetMetaFileBits(file);
    after_get = GlobalFlags(memory) & 255;
    fprintf(out, "repeated locks set=%u get=%u counts=%u/%u/%u\n",
            file != 0, returned != 0, before, after_set, after_get);
    if (file)
        DeleteMetaFile(file);
    if (GlobalSize(memory))
        GlobalFree(memory);
}
int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *out = fopen("C:\\METABITS.TXT", "wt");
    HMODULE gdi = GetModuleHandle("GDI");

    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!out)
        return 1;
    suite(out, "SetMetaFileBits", SetMetaFileBits);
    suite(out, "SetMetaFileBitsBetter",
          (SetBits)GetProcAddress(gdi, MAKEINTRESOURCE(196)));
    raw_handle(out, TRUE);
    raw_handle(out, FALSE);
    repeated_lock(out, SetMetaFileBits);
    fprintf(out, "null get=%u\n", GetMetaFileBits(0) != 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
