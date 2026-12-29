#include <windows.h>
#include <dos.h>
#include <string.h>

typedef UINT (FAR PASCAL *CodeAlias)(UINT);

static BYTE image[4096];
static WORD wep_calls;
static WORD wep_arg;
static HFILE output;

static int FAR PASCAL observe_wep(WORD arg)
{
    ++wep_calls;
    wep_arg = arg;
    return 1;
}

static HDC make_dc(void)
{
    BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)image;
    memset(image, 0, sizeof(image));
    h->biSize = sizeof(*h);
    h->biWidth = 32;
    h->biHeight = 32;
    h->biPlanes = 1;
    h->biBitCount = 8;
    h->biSizeImage = 1024;
    h->biClrUsed = 2;
    return CreateDC("DIB", NULL, NULL, image);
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
    int n = wsprintf(line, "%s result=%u refs=%u wep=%u arg=%u\r\n",
                     (LPCSTR)phase, result, lib ? GetModuleUsage(lib) : 0,
                     wep_calls, wep_arg);
    _lwrite(output, line, n);
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HDC a, b;
    HINSTANCE lib;
    FARPROC observer;
    (void)previous; (void)cmd; (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    output = _lcreat("C:\\PRB\\DIBWEP.TXT", 0);
    if (output == HFILE_ERROR)
        return 1;
    a = make_dc();
    b = make_dc();
    lib = GetModuleHandle("DIB.DRV");
    record("two contexts", !!a && !!b);
    observer = MakeProcInstance((FARPROC)observe_wep, current);
    record("observe", watch_wep(lib, observer));
    record("delete first", DeleteDC(a));
    if (DeleteObject((HGDIOBJ)b))
        record("delete object", 1);
    else {
        record("delete object", 0);
        record("delete last DC", DeleteDC(b));
    }
    FreeProcInstance(observer);
    _lwrite(output, "done\r\n", 6);
    _lclose(output);
    return 0;
}
