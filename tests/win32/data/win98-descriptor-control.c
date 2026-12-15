/* Observe GetSecurityDescriptorControl in Windows 98 SE. Only test
 * data and equality flags go into the output. See the adjacent notes. */
#include <windows.h>

typedef BOOL (WINAPI *Control)(PSECURITY_DESCRIPTOR,
                               PSECURITY_DESCRIPTOR_CONTROL, LPDWORD);

static HANDLE log_file;
static Control named, numbered;

static void line(char *s) {
    DWORD n;
    WriteFile(log_file, s, lstrlenA(s), &n, NULL);
    FlushFileBuffers(log_file);
}

static void test(int i, int nulls) {
    DWORD descriptor[5], before[5], revision = 123456;
    SECURITY_DESCRIPTOR_CONTROL control = 2345;
    char s[120];
    int k, same = 1;
    DWORD error;
    BOOL ret;
    for (k = 0; k < 5; ++k)
        before[k] = descriptor[k] = i == 2 ? 0xcccccccc : 0;
    if (i == 0) before[0] = descriptor[0] = SECURITY_DESCRIPTOR_REVISION;
    SetLastError(1234);
    ret = (i == 1 ? numbered : named)(nulls & 1 ? NULL : descriptor,
                                     nulls & 2 ? NULL : &control,
                                     nulls & 4 ? NULL : &revision);
    error = GetLastError();
    for (k = 0; k < 5; ++k)
        if (descriptor[k] != before[k]) same = 0;
    wsprintfA(s, "case=%d nulls=%d ret=%lu err=%lu same=%d control=%d revision=%d\r\n",
              i, nulls, ret, error, same, control == 2345, revision == 123456);
    line(s);
}

void start(void) {
    HMODULE dll;
    DWORD v = GetVersion();
    char s[120];
    int n;
    log_file = CreateFileA("C:\\PRB\\CONTROL.TXT", GENERIC_WRITE, 0,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    dll = LoadLibraryA("ADVAPI32.DLL");
    named = (Control)GetProcAddress(dll, "GetSecurityDescriptorControl");
    numbered = (Control)GetProcAddress(dll, MAKEINTRESOURCEA(131));
    wsprintfA(s, "version=%u.%u build=%u named=%d ordinal=%d equal=%d\r\n",
              LOBYTE(v), HIBYTE(v), HIWORD(v), named != NULL, numbered != NULL,
              named == numbered);
    line(s);
    if (named && numbered) {
        for (n = 0; n < 8; ++n) test(0, n);
        test(1, 0);
        test(2, 0);
    }
    line("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
