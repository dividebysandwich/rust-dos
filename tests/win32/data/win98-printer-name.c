/* Windows 98 SE in 86Box 6.0 (AX6BC, Pentium II, 128 MB).
 *
 * Set up Generic / Text Only on LPT1: as the default printer, using
 * the original Windows 98 SE driver. The printer in the measured run
 * was named Probe Generic. Run this from WIN.INI's run= line and read
 * C:\ANAKPROB\RESULT.TXT. win98-printer-name.txt is that file from the
 * measured run.
 *
 * Visual Studio 2019 x86:
 *   cl /O1 /GS- /Zl win98-printer-name.c /link /NODEFAULTLIB
 *      /ENTRY:entry /SUBSYSTEM:WINDOWS kernel32.lib user32.lib
 *      advapi32.lib winspool.lib
 * Use fixtures/probe-kernel32-win98/subsys.py to set the PE's OS and
 * subsystem versions to 4.0 before running the probe. The probe removes
 * the test printer after checking it, then queries the empty list. Run
 * on a copy of the reference system. */
#include <windows.h>

static const char printer_name[] = "Probe Generic";
static const char printer_list[] =
    "SYSTEM\\CurrentControlSet\\Control\\Print\\Printers";
static HANDLE output;

static void line(const char *text)
{
    DWORD written;
    WriteFile(output, text, lstrlenA(text), &written, NULL);
}

static void printer_keys(void)
{
    char text[768], value[256];
    HKEY list, printer;
    DWORD size = sizeof(value);
    LONG status = RegOpenKeyA(HKEY_CURRENT_CONFIG, printer_list, &list);
    wsprintfA(text, "HKCC printer list: %ld\r\n", status);
    line(text);
    if (status != ERROR_SUCCESS)
        return;
    value[0] = '\0';
    status = RegQueryValueExA(list, "Default", NULL, NULL, (BYTE *)value, &size);
    wsprintfA(text, "HKCC Default: %ld '%s'\r\n", status, value);
    line(text);
    status = RegOpenKeyA(list, printer_name, &printer);
    wsprintfA(text, "HKCC printer: %ld\r\n", status);
    line(text);
    if (status == ERROR_SUCCESS)
        RegCloseKey(printer);
    RegCloseKey(list);

    wsprintfA(text, "%s\\%s", printer_list, printer_name);
    value[0] = '\0';
    status = RegOpenKeyA(HKEY_LOCAL_MACHINE, text, &printer);
    if (status == ERROR_SUCCESS) {
        size = sizeof(value);
        status = RegQueryValueExA(
            printer, "Printer Driver", NULL, NULL, (BYTE *)value, &size);
        RegCloseKey(printer);
    }
    wsprintfA(text, "HKLM Printer Driver: %ld '%s'\r\n", status, value);
    line(text);
}

static void document_properties(void)
{
    char text[160];
    static DWORD buffer[2048];
    const char *names[] = {printer_name, "Missing Printer", NULL};
    HANDLE handles[] = {NULL, (HANDLE)0x1234};
    unsigned handle, name, mode;
    for (handle = 0; handle < 2; ++handle) {
        for (name = 0; name < 3; ++name) {
            for (mode = 0; mode <= DM_OUT_BUFFER; mode += DM_OUT_BUFFER) {
                LONG result;
                DWORD error;
                SetLastError(4242);
                result = DocumentPropertiesA(NULL, handles[handle],
                    (LPSTR)names[name], mode ? (PDEVMODEA)buffer : NULL,
                    NULL, mode);
                error = GetLastError();
                wsprintfA(text, "DocumentPropertiesA(%lu, %s, %u): %ld error=%lu\r\n",
                    (DWORD)handles[handle], names[name] ? names[name] : "NULL",
                    mode, result, error);
                line(text);
            }
        }
    }
}

void WINAPI entry(void)
{
    char text[64];
    output = CreateFileA(
        "C:\\ANAKPROB\\RESULT.TXT", GENERIC_WRITE, FILE_SHARE_READ,
        NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (output == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    wsprintfA(text, "GetVersion: %08lX\r\n", GetVersion());
    line(text);
    printer_keys();
    document_properties();
    {
        HANDLE printer;
        if (OpenPrinterA((LPSTR)printer_name, &printer, NULL)) {
            BOOL deleted = DeletePrinter(printer);
            DWORD error = deleted ? 0 : GetLastError();
            ClosePrinter(printer);
            wsprintfA(text, "DeletePrinter: %u error=%lu\r\n", deleted, error);
            line(text);
            printer_keys();
        }
    }
    line("done\r\n");
    FlushFileBuffers(output);
    CloseHandle(output);
    ExitProcess(0);
}
