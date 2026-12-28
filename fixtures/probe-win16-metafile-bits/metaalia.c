#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HMETAFILE (FAR PASCAL *SetBits)(HGLOBAL);

static const WORD picture[] = {
    1, 9, 0x0300, 19, 0, 0, 7, 0, 0,
    7, 0, 0x041f, 0x00ff, 0, 4, 3,
    3, 0, 0
};

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *out = fopen("C:\\METAALIA.TXT", "wt");
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, sizeof picture);
    WORD FAR *bits = (WORD FAR *)GlobalLock(memory);
    SetBits better = (SetBits)GetProcAddress(GetModuleHandle("GDI"),
                                            MAKEINTRESOURCE(196));
    UINT i;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!out || !bits || !better)
        return 1;
    _fmemcpy(bits, picture, sizeof picture);
    GlobalUnlock(memory);
    for (i = 0; i < 8; i++) {
        HGLOBAL alias = (HGLOBAL)(((WORD)memory & 0xFFF8) | i);
        HMETAFILE set = SetMetaFileBits(alias);
        HMETAFILE upgraded = better(alias);
        HGLOBAL get = GetMetaFileBits((HMETAFILE)alias);
        fprintf(out, "bits=%u set=%u better=%u get=%u\n", i,
                set != 0, upgraded != 0, get != 0);
    }
    DeleteMetaFile((HMETAFILE)memory);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
