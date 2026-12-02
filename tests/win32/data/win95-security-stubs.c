/* Probe: what Windows 9x's ADVAPI32 returns from its one-argument
 * security functions (issue 2696): for a buffer of 0xCC bytes, a zeroed
 * buffer, and NULL (last, in case it faults), and from
 * IsValidSecurityDescriptor for a descriptor that
 * InitializeSecurityDescriptor set up.
 *
 * Built with OpenWatcom:
 *   wcl386 -bt=nt -l=nt win95-security-stubs.c -fe=SEC.EXE
 *
 * Windows 95 OSR 2.5 (in 86Box), started from WIN.INI's run= line,
 * wrote:
 *   GetVersion C0000004
 *   ADVAPI32 BFEC0000
 *   IsValidSecurityDescriptor(CC bytes): 1 error 120
 *   IsValidSid(CC bytes): 0 error 120
 *   IsValidAcl(CC bytes): 0 error 120
 *   GetSecurityDescriptorLength(CC bytes): 0 error 120
 *   GetLengthSid(CC bytes): 0 error 120
 *   IsValidSecurityDescriptor(zeros): 1 error 120
 *   IsValidSid(zeros): 0 error 120
 *   IsValidAcl(zeros): 0 error 120
 *   GetSecurityDescriptorLength(zeros): 0 error 120
 *   GetLengthSid(zeros): 0 error 120
 *   InitializeSecurityDescriptor: 1 error 120 first CC
 *   IsValidSecurityDescriptor(after InitializeSecurityDescriptor): 1 error 120
 *   IsValidSecurityDescriptor(NULL): 1 error 120
 *   IsValidSid(NULL): 0 error 120
 *   IsValidAcl(NULL): 0 error 120
 *   GetSecurityDescriptorLength(NULL): 0 error 120
 *   GetLengthSid(NULL): 0 error 120
 *   done
 * IsValidSecurityDescriptor says every descriptor is valid, NULL
 * included, and the other four return 0; all of them set
 * ERROR_CALL_NOT_IMPLEMENTED. The test
 * security_checks_answer_as_windows_9x_stubs_do in win32_tests.rs
 * checks these answers.
 */
#include <windows.h>
#include <stdio.h>

typedef DWORD(WINAPI *F1)(void *);
static FILE *o;
static HMODULE adv;

static void t(const char *name, void *arg, const char *what)
{
    F1 f = (F1)GetProcAddress(adv, name);
    DWORD r;
    if (!f) {
        fprintf(o, "%s: no export\n", name);
        return;
    }
    SetLastError(0x1234);
    r = f(arg);
    fprintf(o, "%s(%s): %lu error %lu\n", name, what, (unsigned long)r,
            (unsigned long)GetLastError());
    fflush(o);
}

static const char *names[] = {
    "IsValidSecurityDescriptor", "IsValidSid", "IsValidAcl",
    "GetSecurityDescriptorLength", "GetLengthSid", 0
};

int main(void)
{
    static BYTE cc[256], zero[256];
    int i;
    o = fopen("C:\\PROBE\\SEC.TXT", "w");
    fprintf(o, "GetVersion %08lX\n", GetVersion());
    adv = LoadLibraryA("ADVAPI32.DLL");
    fprintf(o, "ADVAPI32 %08lX\n", (unsigned long)adv);
    memset(cc, 0xCC, sizeof cc);
    for (i = 0; names[i]; i++) t(names[i], cc, "CC bytes");
    for (i = 0; names[i]; i++) t(names[i], zero, "zeros");
    {
        BYTE sd[64];
        BOOL r;
        memset(sd, 0xCC, sizeof sd);
        SetLastError(0x1234);
        r = InitializeSecurityDescriptor(sd, SECURITY_DESCRIPTOR_REVISION);
        fprintf(o, "InitializeSecurityDescriptor: %d error %lu first %02X\n",
                r, (unsigned long)GetLastError(), sd[0]);
        t("IsValidSecurityDescriptor", sd, "after InitializeSecurityDescriptor");
    }
    for (i = 0; names[i]; i++) t(names[i], 0, "NULL");
    fprintf(o, "done\n");
    fclose(o);
    return 0;
}
