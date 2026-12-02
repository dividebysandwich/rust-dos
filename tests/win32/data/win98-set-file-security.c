/* Probe: what Windows 98 SE's ADVAPI32 does with SetFileSecurityA and
 * SetFileSecurityW (issue 2765): whether it exports them, what they
 * return and set as the last error, and whether they change the first
 * byte of the descriptor they are given (64 bytes of CCh).
 *
 * Built with OpenWatcom:
 *   wcl386 -bt=nt -l=nt win98-set-file-security.c -fe=SFS.EXE
 *
 * Windows 98 SE (booted in rust-dos), started from the Run dialog as
 * "D:\SFS.EXE D:\SFS.TXT", wrote:
 *   GetVersion C0000A04
 *   ADVAPI32 BFE80000
 *   SetFileSecurityA(file, CC bytes): 0 error 120 first CC
 *   SetFileSecurityW(file, CC bytes): 0 error 120 first CC
 *   SetFileSecurityA(file, NULL): 0 error 120 first 00
 *   SetFileSecurityW(file, NULL): 0 error 120 first 00
 *   done
 * Both are exported, return FALSE, set ERROR_CALL_NOT_IMPLEMENTED and
 * leave the descriptor's first byte as it was. The test
 * set_file_security_fails_as_windows_98_stubs_do in win32_tests.rs
 * checks these answers.
 */
#include <windows.h>
#include <stdio.h>

typedef BOOL(WINAPI *F3)(const void *, DWORD, void *);
static FILE *o;
static HMODULE adv;

static void t(const char *name, const void *file, void *sd, const char *what)
{
    F3 f = (F3)GetProcAddress(adv, name);
    BOOL r;
    if (!f) {
        fprintf(o, "%s: no export, error %lu\n", name,
                (unsigned long)GetLastError());
        fflush(o);
        return;
    }
    SetLastError(0x1234);
    r = f(file, DACL_SECURITY_INFORMATION, sd);
    fprintf(o, "%s(%s): %d error %lu first %02X\n", name, what, r,
            (unsigned long)GetLastError(), sd ? ((BYTE *)sd)[0] : 0);
    fflush(o);
}

int main(int argc, char **argv)
{
    static BYTE sd[64];
    static const WCHAR wfile[] = L"C:\\AUTOEXEC.BAT";
    o = fopen(argc > 1 ? argv[1] : "SFS.TXT", "w");
    fprintf(o, "GetVersion %08lX\n", GetVersion());
    adv = LoadLibraryA("ADVAPI32.DLL");
    fprintf(o, "ADVAPI32 %08lX\n", (unsigned long)adv);
    memset(sd, 0xCC, sizeof sd);
    t("SetFileSecurityA", "C:\\AUTOEXEC.BAT", sd, "file, CC bytes");
    t("SetFileSecurityW", wfile, sd, "file, CC bytes");
    t("SetFileSecurityA", "C:\\AUTOEXEC.BAT", 0, "file, NULL");
    t("SetFileSecurityW", wfile, 0, "file, NULL");
    fprintf(o, "done\n");
    fclose(o);
    return 0;
}
