/* DeviceCapabilitiesA on Windows 98 SE. See README.md. */
#include <windows.h>
#include <winspool.h>
#include <stdarg.h>
#include <stdio.h>

static BYTE out[8192];

static void put(const char *form, ...)
{
    static char line[3000];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA("C:\\PRB\\DEVCAP.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &n, 0);
    CloseHandle(f);
}

static void ask(const char *dev, const char *port, int cap, DEVMODEA *dm)
{
    char hex[1500];
    int at = 0, i, last, r, r0;
    DWORD e;
    SetLastError(4242);
    r0 = DeviceCapabilitiesA(dev, port, cap, 0, dm);
    e = GetLastError();
    memset(out, 0xEE, sizeof out);
    r = DeviceCapabilitiesA(dev, port, cap, (char *)out, dm);
    for (last = sizeof out; last && out[last - 1] == 0xEE; last--)
        ;
    hex[0] = 0;
    for (i = 0; i < last && i < 400; i++)
        at += sprintf(hex + at, "%02X%s", out[i], (i & 3) == 3 ? " " : "");
    put("%d: %d (%08X) error %lu, with a buffer %d, %d bytes: %s", cap, r0, r0, e, r,
        last, hex);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE p, LPSTR line, int show)
{
    static char name[] = "Probe printer";
    DRIVER_INFO_3A drv;
    PRINTER_INFO_2A pi;
    HANDLE h;
    BYTE *b;
    DWORD n;
    DEVMODEA *dm;
    int i;
    DeleteFileA("C:\\PRB\\DEVCAP.TXT");
    memset(&drv, 0, sizeof drv);
    drv.pName = "HP LaserJet Series II";
    drv.pDriverPath = drv.pDataFile = drv.pConfigFile = "HPPCL.DRV";
    drv.pHelpFile = "UNIDRV.HLP";
    drv.pDependentFiles = "UNIDRV.DLL\0ICONLIB.DLL\0FINSTALL.DLL\0FINSTALL.HLP\0";
    drv.pDefaultDataType = "RAW";
    put("AddPrinterDriver %d", AddPrinterDriverA(0, 3, (BYTE *)&drv));
    memset(&pi, 0, sizeof pi);
    pi.pPrinterName = name;
    pi.pPortName = "LPT1:";
    pi.pDriverName = "HP LaserJet Series II";
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    h = AddPrinterA(0, 2, (BYTE *)&pi);
    put("AddPrinter %d", h != 0);
    ClosePrinter(h);
    OpenPrinterA(name, &h, 0);
    n = DocumentPropertiesA(0, h, name, 0, 0, 0);
    dm = GlobalAlloc(GPTR, n);
    i = DocumentPropertiesA(0, h, name, dm, 0, DM_OUT_BUFFER);
    put("DocumentProperties %d, size %d extra %d version %04X fields %08lX", i,
        dm->dmSize, dm->dmDriverExtra, dm->dmSpecVersion, dm->dmFields);
    b = (BYTE *)dm;
    {
        char hex[1200];
        int at = 0;
        for (i = 32; i < 156 && i < (int)n; i++)
            at += sprintf(hex + at, "%02X%s", b[i], (i & 3) == 3 ? " " : "");
        put("DEVMODE from 32: %s", hex);
    }
    put("== the printer, LPT1:, no DEVMODE");
    for (i = 0; i <= 30; i++)
        ask(name, "LPT1:", i, 0);
    put("== with its DEVMODE");
    for (i = 0; i <= 30; i++)
        ask(name, "LPT1:", i, dm);
    put("== landscape, copies 3, 150 dots");
    dm->dmFields |= DM_ORIENTATION | DM_COPIES | DM_PRINTQUALITY;
    dm->dmOrientation = 2;
    dm->dmCopies = 3;
    dm->dmPrintQuality = 150;
    for (i = 1; i <= 18; i++)
        ask(name, "LPT1:", i, dm);
    put("== no port");
    ask(name, 0, DC_ENUMRESOLUTIONS, 0);
    ask(name, 0, DC_COPIES, 0);
    put("== port FILE:");
    ask(name, "FILE:", DC_ENUMRESOLUTIONS, 0);
    put("== a wrong port");
    ask(name, "NOPORT:", DC_ENUMRESOLUTIONS, 0);
    put("== a wrong printer");
    ask("No printer", "LPT1:", DC_ENUMRESOLUTIONS, 0);
    put("== the driver's name");
    ask("HP LaserJet Series II", "LPT1:", DC_ENUMRESOLUTIONS, 0);
    put("== no printer");
    ask(0, "LPT1:", DC_ENUMRESOLUTIONS, 0);
    put("== an empty name");
    ask("", "LPT1:", DC_ENUMRESOLUTIONS, 0);
    put("done");
    return 0;
}
