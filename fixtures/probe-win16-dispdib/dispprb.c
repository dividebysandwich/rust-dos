#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <conio.h>

extern DWORD WINAPI LoadLibrary16(LPCSTR);
extern DWORD WINAPI GetProcAddress16(DWORD, LPCSTR);
extern void WINAPI FreeLibrary16(DWORD);
typedef void *(WINAPI *MapSLProc)(DWORD);
typedef DWORD (WINAPI *MapLSProc)(void *);

static FARPROC qt;
static HANDLE log_file;

static WORD call_word(DWORD entry, WORD value);
#pragma aux call_word = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push ax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] value [ax] modify [ecx edx];

static WORD call_dib(DWORD entry, WORD flags);
#pragma aux call_dib = \
    "push ebp" "mov ebp,esp" "sub esp,64" "push 0" "push 0" "push ax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] value [ax] modify [ecx edx];

static WORD call_dib_info(DWORD entry, WORD flags, DWORD info);
#pragma aux call_dib_info = \
    "push ebp" "mov ebp,esp" "sub esp,64" \
    "push ecx" "push 0" "push ax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] [ecx] value [ax] modify [ecx edx];

static WORD call_dib_ex(DWORD entry, WORD flags);
#pragma aux call_dib_ex = \
    "push ebp" "mov ebp,esp" "sub esp,64" \
    "push 0" "push 0x000a0014" "push 0" "push ax" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] value [ax] modify [ecx edx];

static WORD get_selector(DWORD entry, WORD module, WORD ordinal);
#pragma aux get_selector = \
    "push ebp" "mov ebp,esp" "sub esp,64" \
    "push ax" "movzx ecx,cx" "push ecx" \
    "call dword ptr [qt]" "mov esp,ebp" "pop ebp" \
    parm [edx] [ax] [cx] value [ax] modify [ecx edx];

static void record(const char *line)
{
    DWORD written;
    WriteFile(log_file, line, lstrlenA(line), &written, NULL);
}

static unsigned indexed(unsigned port, unsigned index)
{
    unsigned old = inp(port);
    unsigned value;
    outp(port, index);
    value = inp(port + 1);
    outp(port, old);
    return value;
}

static unsigned long dac_checksum(void)
{
    unsigned n;
    unsigned long checksum = 0;
    outp(0x3c7, 0);
    for (n = 0; n != 256 * 3; ++n)
        checksum = (checksum << 5) - checksum + inp(0x3c9);
    return checksum;
}

static void mode(const char *phase)
{
    char line[120];
    unsigned crtc = (inp(0x3cc) & 1) != 0 ? 0x3d4 : 0x3b4;
    unsigned overflow = indexed(crtc, 0x07);
    unsigned repeat = (indexed(crtc, 0x09) & 31) + 1;
    unsigned scanlines = (indexed(crtc, 0x12) | (overflow & 0x02) << 7
                        | (overflow & 0x40) << 3) + 1;
    wsprintfA(line, "%s: chain4=%u repeat=%u scanlines=%u DAC=%08lX\r\n",
              phase, (indexed(0x3c4, 4) >> 3) & 1, repeat, scanlines,
              dac_checksum());
    record(line);
}

static void aperture(volatile unsigned char *vga)
{
    unsigned seq = inp(0x3c4), graph = inp(0x3ce);
    unsigned mask = indexed(0x3c4, 2), plane = indexed(0x3ce, 4);
    unsigned first, second;
    char line[80];

    outp(0x3c4, 2);
    outp(0x3c5, 1);
    vga[80] = 0x31;
    outp(0x3c5, 2);
    vga[80] = 0x62;
    outp(0x3ce, 4);
    outp(0x3cf, 0);
    first = vga[80];
    outp(0x3cf, 1);
    second = vga[80];
    outp(0x3cf, plane);
    outp(0x3ce, graph);
    outp(0x3c5, mask);
    outp(0x3c4, seq);
    wsprintfA(line, "MapSL plane 0=%02X plane 1=%02X\r\n", first, second);
    record(line);
}

static void change_palette(void)
{
    outp(0x3c8, 255);
    outp(0x3c9, 0x12);
    outp(0x3c9, 0x27);
    outp(0x3c9, 0x34);
}

static void check_end(DWORD dib, WORD flags, DWORD info)
{
    char line[120];
    WORD begin_result = call_dib(dib, 0x8215);
    WORD result = begin_result == 0 ? call_dib_info(dib, flags, info) : 65535;
    wsprintfA(line, "end %04X header=%u begin=%u result=%u\r\n",
              flags, info != 0, begin_result, result);
    record(line);
    mode("after end");
    if (begin_result == 0)
        call_dib(dib, 0x4000);
}

static void check_popup(DWORD dib, HINSTANCE instance)
{
    HMENU menu = CreateMenu();
    HWND popup;
    RECT outer = {0, 0, 320, 240}, client;
    char line[160];
    int width, height;

    AppendMenuA(menu, MF_STRING, 1, "&File");
    popup = CreateWindowExA(0, "STATIC", "Popup geometry probe",
                            WS_POPUP | WS_VISIBLE, 0, -19, 640, 499,
                            NULL, menu, instance, NULL);
    if (!popup) {
        DestroyMenu(menu);
        return;
    }
    SetActiveWindow(popup);
    if (call_dib(dib, 0x8215) == 0) {
        width = GetSystemMetrics(SM_CXSCREEN);
        height = GetSystemMetrics(SM_CYSCREEN);
        AdjustWindowRect(&outer, WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, TRUE);
        SetWindowPos(popup, NULL, 0, -19, outer.right - outer.left,
                     outer.bottom - outer.top, SWP_NOZORDER);
        GetClientRect(popup, &client);
        call_dib(dib, 0x4000);
        wsprintfA(line, "popup outer=%ldx%ld client=%ldx%ld screen=%dx%d\r\n",
                  outer.right - outer.left, outer.bottom - outer.top,
                  client.right, client.bottom, width, height);
        record(line);
    }
    DestroyWindow(popup);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR args, int show)
{
    static const WORD begin_cases[] = {0x8215, 0x8241, 0x8242, 0x8245, 0x8255};
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    MapSLProc map = (MapSLProc)GetProcAddress(kernel, "MapSL");
    MapLSProc map_back = (MapLSProc)GetProcAddress(kernel, "MapLS");
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 320, 240, 1, 8};
    DWORD dib16, dib, dib_ex, wep, kernel16, find;
    volatile unsigned char *vga;
    HWND window;
    WORD i, selector;
    char line[120];

    log_file = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        return 1;
    qt = GetProcAddress(kernel, "QT_Thunk");
    dib16 = LoadLibrary16("DISPDIB.DLL");
    dib = dib16 >= 32 ? GetProcAddress16(dib16, "DisplayDib") : 0;
    dib_ex = dib16 >= 32 ? GetProcAddress16(dib16, "DisplayDibEx") : 0;
    wep = dib16 >= 32 ? GetProcAddress16(dib16, "WEP") : 0;
    wsprintfA(line, "load=%u DisplayDib=%u DisplayDibEx=%u WEP=%u\r\n",
              dib16 >= 32, dib != 0, dib_ex != 0, wep != 0);
    record(line);
    if (!qt || !dib || !dib_ex || !wep)
        goto done;
    wsprintfA(line, "ordinals 1=%u 2=%u 3=%u\r\n",
              dib == GetProcAddress16(dib16, (LPCSTR)1),
              dib_ex == GetProcAddress16(dib16, (LPCSTR)2),
              wep == GetProcAddress16(dib16, (LPCSTR)3));
    record(line);

    kernel16 = LoadLibrary16("KRNL386.EXE");
    find = kernel16 >= 32 ? GetProcAddress16(kernel16, "GetProcAddress") : 0;
    selector = find ? get_selector(find, (WORD)kernel16, 174) : 0;
    vga = map && selector ? map((DWORD)selector << 16) : NULL;
    wsprintfA(line, "VGA flat address=%u\r\n", vga != NULL);
    record(line);

    window = CreateWindowExA(0, "STATIC", "Win16 display probe",
                             WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                             30, 30, 320, 240, NULL, NULL, instance, NULL);
    SetActiveWindow(window);
    wsprintfA(line, "caller window active=%u\r\n",
              window != NULL && GetActiveWindow() == window);
    record(line);
    mode("desktop");
    wsprintfA(line, "idle end=%u\r\n", call_dib(dib, 0x4000));
    record(line);
    for (i = 0; i != sizeof(begin_cases) / sizeof(begin_cases[0]); ++i) {
        WORD flags = begin_cases[i];
        WORD result = call_dib(dib, flags);
        wsprintfA(line, "begin %04X=%u\r\n", flags, result);
        record(line);
        if (result != 0)
            continue;
        mode("raw");
        if (flags == 0x8215 && vga != NULL) {
            aperture(vga);
            change_palette();
            mode("raw after DAC write");
        }
        if (flags == 0x8242) {
            wsprintfA(line, "begin 8215 while active=%u\r\n",
                      call_dib(dib, 0x8215));
            record(line);
            mode("repeated begin");
            wsprintfA(line, "nested end=%u\r\n", call_dib(dib, 0x4000));
            record(line);
            mode("after nested end");
        }
        wsprintfA(line, "end=%u\r\n", call_dib(dib, 0x4000));
        record(line);
        mode("restored");
    }

    wsprintfA(line, "begin Ex at (10,20)=%u\r\n", call_dib_ex(dib_ex, 0x8215));
    record(line);
    mode("raw Ex");
    wsprintfA(line, "end Ex at (10,20)=%u\r\n", call_dib_ex(dib_ex, 0x4000));
    record(line);
    check_end(dib, 0x4040, 0);
    if (map_back)
        check_end(dib, 0x4000, map_back(&header));
    check_popup(dib, instance);
    SetActiveWindow(window);

    wsprintfA(line, "begin before WEP=%u\r\n", call_dib(dib, 0x8215));
    record(line);
    wsprintfA(line, "WEP(0)=%u\r\n", call_word(wep, 0));
    record(line);
    mode("after WEP");

    DestroyWindow(window);
    wsprintfA(line, "no window: begin 8215=%u\r\n", call_dib(dib, 0x8215));
    record(line);
    wsprintfA(line, "no window: begin 8255=%u\r\n", call_dib(dib, 0x8255));
    record(line);
    i = call_dib(dib, 0x8245);
    wsprintfA(line, "no window: begin 8245=%u\r\n", i);
    record(line);
    if (i == 0)
        call_dib(dib, 0x4000);
    window = CreateWindowExA(0, "STATIC", "Win16 display unload probe",
                             WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                             30, 30, 320, 240, NULL, NULL, instance, NULL);
    SetActiveWindow(window);
    wsprintfA(line, "begin before FreeLibrary16=%u\r\n", call_dib(dib, 0x8215));
    record(line);
    FreeLibrary16(dib16);
    mode("after FreeLibrary16");
    DestroyWindow(window);
    if (kernel16 >= 32)
        FreeLibrary16(kernel16);

done:
    record("done\r\n");
    CloseHandle(log_file);
    return 0;
}
