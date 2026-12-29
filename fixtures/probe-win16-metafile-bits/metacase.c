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

static void play_pixels(FILE *out, const char *name, HMETAFILE file,
                        BOOL inspect_extra_pixels)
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
    fprintf(out, "%s play=%u pixel=%06lX", name, result, pixel);
    if (inspect_extra_pixels)
        fprintf(out, " second=%06lX after_eof=%06lX",
                GetPixel(dc, 4, 4), GetPixel(dc, 5, 4));
    fputc('\n', out);
    fflush(out);
    SelectObject(dc, saved);
    DeleteObject(image);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

static void play(FILE *out, const char *name, HMETAFILE file)
{
    play_pixels(out, name, file, FALSE);
}

static void record_bounds(FILE *out)
{
    static const WORD sequence[] = {
        1, 9, 0x0300, 15, 0, 0, 7, 0, 0,
        7, 0, 0x041f, 0x00ff, 0, 4, 3,
        7, 0, 0x041f, 0xff00, 0, 4, 4,
        3, 0, 0,
        7, 0, 0x041f, 0, 0x00ff, 4, 5
    };
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof sequence);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    if (!bits)
        return;
    _fmemcpy(bits, sequence, sizeof sequence);
    GlobalUnlock(memory);
    play_pixels(out, "records beyond mtSize and EOF", (HMETAFILE)memory,
                TRUE);
    DeleteMetaFile((HMETAFILE)memory);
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

static void all_aliases(FILE *out, const char *name, SetBits set)
{
    UINT i;
    for (i = 0; i < 8; i++) {
        HGLOBAL selector;
        HGLOBAL memory = make_picture(1, 19, &selector);
        HGLOBAL alias = (HGLOBAL)(((WORD)selector & 0xFFF8) | i);
        HMETAFILE result = set(alias);
        HGLOBAL raw = GetMetaFileBits((HMETAFILE)alias);
        BOOL deleted;
        fprintf(out, "%s low_bits=%u set_same=%u get_same=%u\n",
                name, i, result == (HMETAFILE)alias, raw == alias);
        play(out, "alias", (HMETAFILE)alias);
        deleted = DeleteMetaFile((HMETAFILE)alias);
        fprintf(out, "alias delete=%u freed=%u\n",
                deleted, GlobalSize(memory) == 0);
        if (!deleted)
            GlobalFree(memory);
    }
}

static void locked(FILE *out, unsigned call, BOOL discardable, BOOL wire,
                   SetBits better)
{
    UINT flags = GMEM_MOVEABLE | (discardable ? GMEM_DISCARDABLE : 0);
    HGLOBAL memory = GlobalAlloc(flags, sizeof picture);
    LPVOID bits = wire ? GlobalWire(memory) : GlobalLock(memory);
    UINT before, after;
    BOOL success;
    if (!bits)
        return;
    _fmemcpy(bits, picture, sizeof picture);
    before = GlobalFlags(memory) & 0xff;
    switch (call) {
    case 0:
        success = SetMetaFileBits(memory) == (HMETAFILE)memory;
        break;
    case 1:
        success = better && better(memory) == (HMETAFILE)memory;
        break;
    case 2:
        success = GetMetaFileBits((HMETAFILE)memory) == memory;
        break;
    default:
        success = DeleteMetaFile((HMETAFILE)memory);
    }
    after = GlobalSize(memory) ? GlobalFlags(memory) & 0xff : 0;
    fprintf(out, "locked call=%u discardable=%u wire=%u"
            " before=%u after=%u success=%u freed=%u\n", call,
            discardable, wire, before, after, success, GlobalSize(memory) == 0);
    if (GlobalSize(memory)) {
        if (wire)
            GlobalUnWire(memory);
        else
            GlobalUnlock(memory);
        GlobalFree(memory);
    }
}

static void file_backed(FILE *out)
{
    const char *path = "C:\\W16PIC.WMF";
    FILE *disk = fopen(path, "wb");
    HMETAFILE file;
    HGLOBAL raw, caller, large = 0, mirror = 0;
    char FAR *caller_bytes;
    WORD FAR *data;
    UINT i, length, path_at = 0xFFFF;
    WORD revised[sizeof picture / sizeof picture[0]];
    char FAR *copy;

    if (!disk)
        return;
    fwrite(picture, sizeof picture, 1, disk);
    fclose(disk);
    caller = make_picture(2, 19, NULL);
    caller_bytes = (char FAR *)GlobalLock(caller);
    if (caller_bytes) {
        _fstrcpy(caller_bytes + 32, path);
        GlobalUnlock(caller);
        play(out, "caller disk descriptor", (HMETAFILE)caller);
    }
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
        large = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, length);
        copy = (char FAR *)GlobalLock(large);
        if (copy) {
            _fmemcpy(copy, bytes, 18);
            _fstrcpy(copy + 32, path);
            GlobalUnlock(large);
        }
        mirror = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, length);
        copy = (char FAR *)GlobalLock(mirror);
        if (copy) {
            _fmemcpy(copy, bytes, length);
            GlobalUnlock(mirror);
        }
        fprintf(out, "descriptor extra words nonzero:");
        for (i = 9; i < 16; i++)
            fprintf(out, " %u", data[i] != 0);
        fputc('\n', out);
        GlobalUnlock(raw);
    }
    if (file)
        play(out, "file-backed", file);
    if (large) {
        play(out, "caller full-size partial descriptor", (HMETAFILE)large);
        DeleteMetaFile((HMETAFILE)large);
    }
    if (mirror)
        play(out, "caller full descriptor copy", (HMETAFILE)mirror);
    memcpy(revised, picture, sizeof revised);
    revised[12] = 0xff00;
    disk = fopen(path, "wb");
    if (disk) {
        fwrite(revised, sizeof revised, 1, disk);
        fclose(disk);
        if (file)
            play(out, "file-backed after overwrite", file);
        if (caller)
            play(out, "caller disk descriptor after overwrite",
                 (HMETAFILE)caller);
    }
    remove(path);
    if (file) {
        play(out, "file-backed after removal", file);
        DeleteMetaFile(file);
    }
    if (mirror) {
        play(out, "caller full descriptor copy after removal", (HMETAFILE)mirror);
        DeleteMetaFile((HMETAFILE)mirror);
    }
    if (caller) {
        play(out, "caller disk descriptor after removal", (HMETAFILE)caller);
        DeleteMetaFile((HMETAFILE)caller);
    }
}

static void record_object(FILE *out)
{
    static const WORD line[] = {
        1, 9, 0x0300, 34, 0, 1, 8, 0, 0,
        8, 0, 0x02fa, 0, 1, 0, 0x00ff, 0,
        4, 0, 0x012d, 0,
        5, 0, 0x0214, 4, 0,
        5, 0, 0x0213, 4, 8,
        3, 0, 0
    };
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof line);
    LPVOID bits = GlobalLock(memory);
    HDC recorder;
    HPEN pen;
    HMETAFILE copy;
    if (!bits)
        return;
    _fmemcpy(bits, line, sizeof line);
    GlobalUnlock(memory);
    recorder = CreateMetaFile(NULL);
    pen = CreatePen(PS_SOLID, 1, RGB(0, 0, 255));
    SelectObject(recorder, pen);
    fprintf(out, "recording with existing pen play=%u\n",
            PlayMetaFile(recorder, (HMETAFILE)memory));
    copy = CloseMetaFile(recorder);
    if (copy) {
        play(out, "recorded copy with object", copy);
        DeleteMetaFile(copy);
    }
    DeleteObject(pen);
    DeleteMetaFile((HMETAFILE)memory);
}

static void header_case(FILE *out, const char *name, WORD words, WORD version)
{
    HGLOBAL memory = make_picture(1, 19, NULL);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    HMETAFILE regular, upgraded;
    HGLOBAL raw;
    BOOL deleted;
    SetBits better = (SetBits)GetProcAddress(GetModuleHandle("GDI"),
                                             MAKEINTRESOURCE(196));
    if (!bits)
        return;
    bits[1] = words;
    bits[2] = version;
    GlobalUnlock(memory);
    regular = SetMetaFileBits(memory);
    upgraded = better ? better(memory) : 0;
    raw = GetMetaFileBits((HMETAFILE)memory);
    play(out, name, (HMETAFILE)memory);
    deleted = DeleteMetaFile((HMETAFILE)memory);
    fprintf(out, "%s set=%u better=%u get=%u delete=%u freed=%u\n",
            name, regular != 0, upgraded != 0, raw != 0,
            deleted, GlobalSize(memory) == 0);
    if (!deleted)
        GlobalFree(memory);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *out = fopen("C:\\METACASE.TXT", "wt");
    HGLOBAL memory;
    HDC recorder;
    HMETAFILE recorded;
    unsigned call;
    char FAR *path;
    SetBits better = (SetBits)GetProcAddress(GetModuleHandle("GDI"),
                                             MAKEINTRESOURCE(196));

    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!out)
        return 1;

    fprintf(out, "better name found=%u same=%u\n",
            GetProcAddress(GetModuleHandle("GDI"), "SetMetaFileBitsBetter") != 0,
            GetProcAddress(GetModuleHandle("GDI"), "SetMetaFileBitsBetter")
                == (FARPROC)better);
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
    path = (char FAR *)GlobalLock(memory);
    if (path) {
        path[32] = 0;
        GlobalUnlock(memory);
    }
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
    for (call = 0; call < 4; call++) {
        locked(out, call, FALSE, TRUE, better);
        locked(out, call, TRUE, FALSE, better);
    }
    all_aliases(out, "SetMetaFileBits", SetMetaFileBits);
    if (better)
        all_aliases(out, "SetMetaFileBitsBetter", better);
    record_bounds(out);
    record_object(out);
    header_case(out, "long header", 10, 0x0300);
    header_case(out, "unfamiliar version", 9, 0xffff);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
