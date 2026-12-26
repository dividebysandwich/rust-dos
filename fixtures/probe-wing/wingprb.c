/* What WinG's WinGRecommendDIBFormat answers on Windows 98 (issue
 * 2578). Writes its results to WINGPRB.TXT, in its own folder.
 *
 * It logs the display's depth (GetDeviceCaps BITSPIXEL and PLANES), the
 * display driver in SYSTEM.INI's [boot] section and every key of WIN.INI's
 * [WinG] section, then
 * loads WING.DLL, looks up WinGRecommendDIBFormat by its ordinal (1002)
 * and calls it with a BITMAPINFOHEADER filled with 55h bytes, so that
 * every field the call doesn't write shows as 55555555. It logs the
 * return and the whole header, then the same for a second call, and
 * WIN.INI's [WinG] section again. It looks for no particular result.
 */
#include <windows.h>
#include <string.h>

typedef BOOL(FAR PASCAL *RECOMMEND)(BITMAPINFO FAR *);

static char log_name[260];
static char text[300];
static char scratch[260];

static void say(void)
{
    OFSTRUCT of;
    HFILE file = OpenFile(log_name, &of, OF_WRITE);

    if (file == HFILE_ERROR)
        return;
    _llseek(file, 0L, 2);
    lstrcat(text, "\r\n");
    _lwrite(file, text, lstrlen(text));
    _lclose(file);
}

static void profile(const char *when)
{
    static char keys[1024];
    static char value[200];
    char *k;

    wsprintf(text, "WIN.INI [WinG] %s:", (LPSTR)when);
    say();
    keys[0] = 0;
    GetProfileString("WinG", NULL, "", keys, sizeof(keys));
    for (k = keys; *k; k += lstrlen(k) + 1) {
        GetProfileString("WinG", k, "", value, sizeof(value));
        wsprintf(text, "  %s=%s", (LPSTR)k, (LPSTR)value);
        say();
    }
}

static void ask(RECOMMEND recommend, int pass)
{
    static struct {
        BITMAPINFOHEADER h;
        RGBQUAD colors[256];
    } info;
    BOOL ok;

    _fmemset(&info, 0x55, sizeof(info));
    ok = recommend((BITMAPINFO FAR *)&info);
    wsprintf(text, "call %d: returned %d", pass, ok);
    say();
    wsprintf(text, "  biSize %08lX biWidth %08lX biHeight %08lX (%ld)",
             info.h.biSize, info.h.biWidth, info.h.biHeight, info.h.biHeight);
    say();
    wsprintf(text, "  biPlanes %04X biBitCount %04X biCompression %08lX",
             info.h.biPlanes, info.h.biBitCount, info.h.biCompression);
    say();
    wsprintf(text, "  biSizeImage %08lX biXPels %08lX biYPels %08lX",
             info.h.biSizeImage, info.h.biXPelsPerMeter,
             info.h.biYPelsPerMeter);
    say();
    wsprintf(text, "  biClrUsed %08lX biClrImportant %08lX color0 %08lX",
             info.h.biClrUsed, info.h.biClrImportant,
             *(DWORD *)&info.colors[0]);
    say();
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    HFILE file;
    OFSTRUCT of;
    HDC screen;
    HINSTANCE wing;
    RECOMMEND recommend;
    DWORD version;
    int end;

    (void)previous;
    (void)command;
    (void)show;
    end = GetModuleFileName(instance, log_name, sizeof(log_name) - 12);
    while (end > 0 && log_name[end - 1] != '\\')
        end--;
    lstrcpy(log_name + end, "WINGPRB.TXT");
    /* Each run adds to the log, so the runs in one boot stay together. */
    if (OpenFile(log_name, &of, OF_EXIST) == HFILE_ERROR) {
        file = _lcreat(log_name, 0);
        if (file == HFILE_ERROR) {
            MessageBox(NULL, "WINGPRB.TXT can't be made.", "WINGPRB", MB_OK);
            return 2;
        }
        _lclose(file);
    }

    version = GetVersion();
    wsprintf(text, "== start, GetVersion %04X%04X", HIWORD(version),
             LOWORD(version));
    say();
    screen = GetDC(NULL);
    wsprintf(text, "display: BITSPIXEL %d PLANES %d RASTERCAPS %04X",
             GetDeviceCaps(screen, BITSPIXEL), GetDeviceCaps(screen, PLANES),
             GetDeviceCaps(screen, RASTERCAPS));
    say();
    ReleaseDC(NULL, screen);
    GetPrivateProfileString("boot", "display.drv", "(none)", scratch,
                            sizeof(scratch), "SYSTEM.INI");
    wsprintf(text, "SYSTEM.INI [boot] display.drv=%s", (LPSTR)scratch);
    say();
    profile("before");

    wing = LoadLibrary("WING.DLL");
    if ((UINT)wing < 32) {
        wsprintf(text, "LoadLibrary(WING.DLL) gave %u", (UINT)wing);
        say();
    } else {
        GetModuleFileName(wing, scratch, sizeof(scratch));
        wsprintf(text, "WING.DLL loaded from %s", (LPSTR)scratch);
        say();
        recommend = (RECOMMEND)GetProcAddress(wing, MAKEINTRESOURCE(1002));
        wsprintf(text, "ordinal 1002 at %08lX", (DWORD)recommend);
        say();
        if (recommend != NULL) {
            ask(recommend, 1);
            ask(recommend, 2);
        }
        FreeLibrary(wing);
    }
    profile("after");
    lstrcpy(text, "== end");
    say();
    MessageBox(NULL, "Done.", "WINGPRB", MB_OK);
    return 0;
}
