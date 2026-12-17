/* What a program sees of the desktop's size on Windows 95: the screen's
   size, what Windows derives from it, the registry's display settings, a
   CW_USEDEFAULT window and a maximized one, and the same from a Win16
   program (DSIZE16.EXE). Then it changes the screen to 800x600 with
   CDS_UPDATEREGISTRY, as the Display control panel does, and logs it all
   again. Writes C:\PRB\PRB.TXT, `done` at the end. */
#include <windows.h>

static HANDLE out;

/* ZeroMemory needs it, and there is no C library. */
void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list args;
    va_start(args, fmt);
    n = wvsprintfA(line, fmt, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static void reg(const char *label, HKEY root, const char *key, const char *name)
{
    HKEY k;
    char data[64];
    DWORD type = 0, size = sizeof(data);
    LONG r = RegOpenKeyExA(root, key, 0, KEY_READ, &k);
    if (r != ERROR_SUCCESS) {
        put("%s %s: open %ld", label, name, r);
        return;
    }
    r = RegQueryValueExA(k, name, NULL, &type, (BYTE *)data, &size);
    if (r == ERROR_SUCCESS && type == REG_SZ)
        put("%s %s: REG_SZ \"%s\"", label, name, data);
    else
        put("%s %s: %ld type %lu size %lu", label, name, r, type, size);
    RegCloseKey(k);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProcA(w, m, a, b);
}

static void win16(const char *stage, const char *file)
{
    char cmd[64], buf[1024];
    HANDLE f;
    DWORD n = 0;
    int i;
    UINT r;
    DeleteFileA(file);
    wsprintfA(cmd, "C:\\PRB\\DSIZE16.EXE %s", file);
    r = WinExec(cmd, SW_SHOWNORMAL);
    put("%s win16: WinExec %u", stage, r);
    for (i = 0; i < 100; i++) {
        Sleep(200);
        f = CreateFileA(file, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                        OPEN_EXISTING, 0, NULL);
        if (f == INVALID_HANDLE_VALUE)
            continue;
        ReadFile(f, buf, sizeof(buf) - 1, &n, NULL);
        CloseHandle(f);
        buf[n] = 0;
        if (n >= 6 && lstrcmpA(buf + n - 6, "done\r\n") == 0)
            break;
    }
    if (i == 100) {
        put("%s win16: no complete log", stage);
        return;
    }
    {
        char *p = buf, *e;
        while (*p) {
            e = p;
            while (*e && *e != '\r')
                e++;
            if (*e)
                *e++ = 0;
            if (*e == '\n')
                e++;
            if (*p && lstrcmpA(p, "done") != 0)
                put("%s win16: %s", stage, p);
            p = e;
        }
    }
}

static void state(const char *stage)
{
    static const struct { int i; const char *n; } m[] = {
        {SM_CXSCREEN, "SM_CXSCREEN"}, {SM_CYSCREEN, "SM_CYSCREEN"},
        {SM_CXFULLSCREEN, "SM_CXFULLSCREEN"}, {SM_CYFULLSCREEN, "SM_CYFULLSCREEN"},
        {SM_CXMAXIMIZED, "SM_CXMAXIMIZED"}, {SM_CYMAXIMIZED, "SM_CYMAXIMIZED"},
        {SM_CXMAXTRACK, "SM_CXMAXTRACK"}, {SM_CYMAXTRACK, "SM_CYMAXTRACK"},
    };
    int i;
    RECT r;
    HDC dc;
    DEVMODEA dm;
    HWND w;
    for (i = 0; i < (int)(sizeof(m) / sizeof(m[0])); i++)
        put("%s GetSystemMetrics(%s) = %d", stage, m[i].n, GetSystemMetrics(m[i].i));
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &r, 0);
    put("%s SPI_GETWORKAREA = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    dc = GetDC(NULL);
    put("%s GetDeviceCaps HORZRES %d VERTRES %d BITSPIXEL %d", stage,
        GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(NULL, dc);
    ZeroMemory(&dm, sizeof(dm));
    dm.dmSize = sizeof(dm);
    i = EnumDisplaySettingsA(NULL, ENUM_REGISTRY_SETTINGS, &dm);
    put("%s EnumDisplaySettings(ENUM_REGISTRY_SETTINGS) = %d: %lux%lu %lu bits", stage, i,
        dm.dmPelsWidth, dm.dmPelsHeight, dm.dmBitsPerPel);
    reg(stage, HKEY_CURRENT_CONFIG, "Display\\Settings", "Resolution");
    reg(stage, HKEY_CURRENT_CONFIG, "Display\\Settings", "BitsPerPixel");
    reg(stage, HKEY_LOCAL_MACHINE, "Config\\0001\\Display\\Settings", "Resolution");
    w = CreateWindowExA(0, "DSIZE", "dsize", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT,
                        CW_USEDEFAULT, CW_USEDEFAULT, NULL, NULL, GetModuleHandleA(NULL), NULL);
    GetWindowRect(w, &r);
    put("%s CW_USEDEFAULT window = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    ShowWindow(w, SW_SHOWMAXIMIZED);
    GetWindowRect(w, &r);
    put("%s maximized window = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    DestroyWindow(w);
}

void start(void)
{
    WNDCLASSA c;
    DEVMODEA dm;
    LONG r;
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    ZeroMemory(&c, sizeof(c));
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = "DSIZE";
    RegisterClassA(&c);
    put("GetVersion = %08lx", GetVersion());
    state("start");
    win16("start", "C:\\PRB\\P16A.TXT");
    ZeroMemory(&dm, sizeof(dm));
    dm.dmSize = sizeof(dm);
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    dm.dmPelsWidth = 800;
    dm.dmPelsHeight = 600;
    r = ChangeDisplaySettingsA(&dm, CDS_UPDATEREGISTRY);
    put("ChangeDisplaySettings(800x600, CDS_UPDATEREGISTRY) = %ld", r);
    Sleep(3000);
    state("800x600");
    win16("800x600", "C:\\PRB\\P16B.TXT");
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}
