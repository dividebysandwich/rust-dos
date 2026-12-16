#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef DWORD (WINAPI *get_title_a)(LPSTR, DWORD);
typedef DWORD (WINAPI *get_title_w)(LPWSTR, DWORD);
typedef BOOL (WINAPI *set_title_w)(LPCWSTR);

static void read_a(FILE *out, get_title_a get, const char *label, DWORD size)
{
    char buffer[12];
    DWORD result, error;
    unsigned i;

    memset(buffer, '.', sizeof(buffer));
    SetLastError(4660);
    result = get(buffer, size);
    error = GetLastError();
    fprintf(out, "%s get A %lu: %lu %lu", label, size, result, error);
    for (i = 0; i < sizeof(buffer); ++i)
        fprintf(out, " %02x", (unsigned char)buffer[i]);
    fputc('\n', out);
}

static void read_w(FILE *out, get_title_w get, DWORD size)
{
    WCHAR buffer[8];
    DWORD result, error;
    unsigned i;

    for (i = 0; i < sizeof(buffer) / sizeof(*buffer); ++i)
        buffer[i] = '.';
    SetLastError(4660);
    result = get(buffer, size);
    error = GetLastError();
    fprintf(out, "get W %lu: %lu %lu", size, result, error);
    for (i = 0; i < sizeof(buffer) / sizeof(*buffer); ++i)
        fprintf(out, " %04x", buffer[i]);
    fputc('\n', out);
}

static void log_call(FILE *out, const char *label, DWORD result)
{
    DWORD error = GetLastError();
    fprintf(out, "%s: %lu %lu\n", label, result, error);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *out = fopen("C:\\TITLE\\TITLE.TXT", "w");
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    get_title_a get_a = (get_title_a)GetProcAddress(kernel, "GetConsoleTitleA");
    get_title_w get_w = (get_title_w)GetProcAddress(kernel, "GetConsoleTitleW");
    set_title_w set_w = (set_title_w)GetProcAddress(kernel, "SetConsoleTitleW");
    static char long_title[65537];
    static char long_buffer[65537];
    static const WCHAR wide_title[] = {'W', 'i', 'd', 'e', 0};

    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!out)
        return 1;
    fprintf(out, "exports get A/W and set W: %d %d %d\n",
            get_a != NULL, get_w != NULL, set_w != NULL);
    if (get_a) {
        read_a(out, get_a, "detached", 12);
        read_a(out, get_a, "detached", 0);
    }
    SetLastError(4660);
    log_call(out, "set A detached", SetConsoleTitleA("Detach"));
    SetLastError(4660);
    log_call(out, "alloc", AllocConsole());
    if (get_a)
        read_a(out, get_a, "default", 12);
    SetLastError(4660);
    log_call(out, "set A", SetConsoleTitleA("TitleProbe"));
    if (get_a) {
        read_a(out, get_a, "attached", 12);
        read_a(out, get_a, "attached", 11);
        read_a(out, get_a, "attached", 10);
        read_a(out, get_a, "attached", 5);
        read_a(out, get_a, "attached", 1);
        read_a(out, get_a, "attached", 0);
    }
    if (get_w)
        read_w(out, get_w, 8);
    if (set_w) {
        SetLastError(4660);
        log_call(out, "set W", set_w(wide_title));
        if (get_a)
            read_a(out, get_a, "after set W", 12);
    }
    SetLastError(4660);
    log_call(out, "set A empty", SetConsoleTitleA(""));
    if (get_a)
        read_a(out, get_a, "empty", 12);
    memset(long_title, 'L', sizeof(long_title) - 1);
    long_title[1024] = 0;
    SetLastError(4660);
    log_call(out, "set A 1024", SetConsoleTitleA(long_title));
    if (get_a)
        read_a(out, get_a, "after long title", 12);
    long_title[1024] = 'L';
    long_title[65535] = 0;
    SetLastError(4660);
    log_call(out, "set A 65535", SetConsoleTitleA(long_title));
    long_title[65535] = 'L';
    SetLastError(4660);
    log_call(out, "set A 65536", SetConsoleTitleA(long_title));
    if (get_a) {
        read_a(out, get_a, "after overlong title", 12);
        SetLastError(4660);
        log_call(out, "get A large buffer", get_a(long_buffer, sizeof(long_buffer)));
    }
    SetLastError(4660);
    log_call(out, "free", FreeConsole());
    if (get_a)
        read_a(out, get_a, "freed", 12);
    fputs("done\n", out);
    fclose(out);
    return 0;
}
