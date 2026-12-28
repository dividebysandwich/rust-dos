#include <windows.h>
#include <dos.h>
#include <string.h>

typedef UINT (FAR PASCAL *CodeAlias)(UINT);

static BYTE a_image[4096], b_image[4096];
static WORD wep_calls;
static WORD wep_arg;
static HFILE output;

static int FAR PASCAL observe_wep(WORD arg)
{
    ++wep_calls;
    wep_arg = arg;
    return 1;
}

static HDC make_dc(BYTE *image, BOOL info)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)image;
    memset(image, 0, 4096);
    h->biSize = sizeof(*h);
    h->biWidth = 32;
    h->biHeight = 32;
    h->biPlanes = 1;
    h->biBitCount = 8;
    h->biSizeImage = 1024;
    h->biClrUsed = 2;
    return info ? CreateIC("DIB", NULL, NULL, image)
                : CreateDC("DIB", NULL, NULL, image);
}

static BOOL watch_wep(HINSTANCE lib, FARPROC observer)
{
    FARPROC ep = GetProcAddress(lib, "WEP");
    HINSTANCE kernel = GetModuleHandle("KERNEL");
    CodeAlias data_alias = (CodeAlias)GetProcAddress(kernel, (LPCSTR)170L);
    UINT sel;
    BYTE FAR *code;
    if (!ep || !data_alias || !observer)
        return FALSE;
    sel = data_alias(FP_SEG(ep));
    if (!sel)
        return FALSE;
    code = (BYTE FAR *)MK_FP(sel, FP_OFF(ep));
    code[0] = 0xea;
    code[1] = (BYTE)FP_OFF(observer);
    code[2] = (BYTE)(FP_OFF(observer) >> 8);
    code[3] = (BYTE)FP_SEG(observer);
    code[4] = (BYTE)(FP_SEG(observer) >> 8);
    FreeSelector(sel);
    return TRUE;
}

static void record(const char *phase, WORD result)
{
    char line[160];
    HINSTANCE lib = GetModuleHandle("DIB.DRV");
    int n = wsprintf(line, "%s result=%u loaded=%u refs=%u wep=%u arg=%u\r\n",
                     (LPCSTR)phase, result, !!lib, lib ? GetModuleUsage(lib) : 0,
                     wep_calls, wep_arg);
    _lwrite(output, line, n);
}

static void order(HINSTANCE current, BOOL info)
{
    HDC a = make_dc(a_image, FALSE);
    HDC b = make_dc(b_image, info);
    HINSTANCE lib = GetModuleHandle("DIB.DRV");
    HINSTANCE later;
    FARPROC observer = MakeProcInstance((FARPROC)observe_wep, current);
    wep_calls = wep_arg = 0;
    record(info ? "DC and IC" : "two DCs", !!a && !!b && a != b);
    record("observe", watch_wep(lib, observer));
    later = LoadLibrary("DIB.DRV");
    record("late load", later >= 32 && later == lib);
    record("delete first", DeleteDC(a));
    record("delete object", DeleteObject((HGDIOBJ)b));
    if (later >= 32)
        FreeLibrary(later);
    record("after free", 1);
    FreeProcInstance(observer);
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    (void)previous; (void)cmd; (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    output = _lcreat("C:\\PRB\\DIBWEP.TXT", 0);
    if (output == HFILE_ERROR)
        return 1;
    order(current, FALSE);
    order(current, TRUE);
    _lwrite(output, "done\r\n", 6);
    _lclose(output);
    return 0;
}
