/* Probes HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts on real
   Windows 98 SE: records whether RegOpenKeyExA(..., KEY_SET_VALUE)
   succeeds, the key's values (name = data), and whether the key exists
   with exact casing. */
#include <windows.h>
#include <stdio.h>

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *path = (cmd && *cmd) ? cmd : "C:\\FONTSREG.TXT";
    FILE *log = fopen(path, "w");
    OSVERSIONINFO version;
    HKEY hk = NULL;
    LONG rc;
    DWORD i;
    DWORD num_values = 0, max_name = 0, max_data = 0;
    char name[256];
    BYTE data[512];
    (void)inst; (void)prev; (void)show;

    if (!log)
        return 1;
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionEx(&version);
    fprintf(log, "Windows %lu.%02lu build %lu platform %lu\n",
            version.dwMajorVersion, version.dwMinorVersion,
            version.dwBuildNumber & 0xFFFF, version.dwPlatformId);

    rc = RegOpenKeyExA(
        HKEY_LOCAL_MACHINE,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Fonts",
        0,
        KEY_READ | KEY_SET_VALUE,
        &hk
    );
    fprintf(log, "RegOpenKeyExA(HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Fonts, KEY_READ|KEY_SET_VALUE) = %ld\n", rc);
    if (rc == ERROR_SUCCESS) {
        DWORD qrc = RegQueryInfoKeyA(hk, NULL, NULL, NULL, NULL, NULL, NULL,
                                     &num_values, &max_name, &max_data, NULL, NULL);
        fprintf(log, "RegQueryInfoKeyA = %ld num_values=%lu max_name=%lu max_data=%lu\n",
                qrc, num_values, max_name, max_data);
        for (i = 0; i < num_values; i++) {
            DWORD nlen = sizeof(name);
            DWORD dlen = sizeof(data);
            DWORD type = 0;
            LONG erc = RegEnumValueA(hk, i, name, &nlen, NULL, &type, data, &dlen);
            if (erc == ERROR_SUCCESS) {
                if (type == REG_SZ) {
                    data[dlen < sizeof(data) ? dlen : sizeof(data) - 1] = 0;
                    fprintf(log, "  [%lu] type=%lu %s = %s\n", i, type, name, (char *)data);
                } else {
                    fprintf(log, "  [%lu] type=%lu %s (len=%lu)\n", i, type, name, dlen);
                }
            } else {
                fprintf(log, "  [%lu] RegEnumValueA = %ld\n", i, erc);
            }
        }
        RegCloseKey(hk);
    }

    fprintf(log, "done\n");
    fclose(log);
    return 0;
}
