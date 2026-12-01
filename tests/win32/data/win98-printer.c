/* PRNPRB: what Windows 98's GDI32 answers a program that prints, on
 * the default printer: WIN.INI's lines for it, the DC's GetDeviceCaps,
 * the printing escapes, and what StartDoc, StartPage, EndPage, EndDoc
 * and AbortDoc return in and out of order. A document prints to a file
 * (the DOCINFO's output) so no port is used. The results go to the
 * file named on the command line, a line each.
 *
 * win98-printer.txt has what it wrote on Windows 98 SE, booted in
 * rust-dos, with the HP LaserJet 4 driver from Windows' CD installed
 * as the default printer on LPT1:. The odd GetDeviceCaps indices but
 * 111, 113 and 115 are none Windows defines: they give what lies
 * beside the values in the driver's tables.
 *
 * Built with Open Watcom: wcl386 -bt=nt -l=nt_win prnprb.c */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <stdarg.h>

/* The results' file, written through, so that a fault leaves the lines
 * before it on the disk. */
static HANDLE file;

static void say(const char *format, ...)
{
    char line[512];
    va_list args;
    DWORD n;
    va_start(args, format);
    n = (DWORD)wvsprintf(line, format, args);
    va_end(args);
    WriteFile(file, line, n, &n, NULL);
}
static int abort_calls;

static BOOL CALLBACK abort_proc(HDC hdc, int error)
{
    (void)hdc;
    (void)error;
    abort_calls++;
    return TRUE;
}

/* The key=value lines of a WIN.INI section. */
static void section(const char *name)
{
    char keys[1024], value[256], *k;
    GetProfileString(name, NULL, "", keys, sizeof keys);
    for (k = keys; *k; k += strlen(k) + 1) {
        GetProfileString(name, k, "", value, sizeof value);
        say("[%s] %s=%s\n", name, k, value);
    }
}

static DOCINFO doc(const char *name)
{
    DOCINFO di;
    memset(&di, 0, sizeof di);
    di.cbSize = sizeof di;
    di.lpszDocName = name;
    di.lpszOutput = "C:\\PRNPRB.PRN";
    return di;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char device[256], *driver, *port;
    HDC dc, ic, screen;
    POINT pt;
    RECT r;
    DOCINFO di;
    int i, n, code, copies;
    (void)inst;
    (void)prev;
    (void)show;

    file = CreateFile(cmd[0] ? cmd : "PRNPRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                      FILE_FLAG_WRITE_THROUGH, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 1;
    GetProfileString("windows", "device", "", device, sizeof device);
    say("[windows] device=%s\n", device);
    section("devices");
    section("PrinterPorts");
    driver = strchr(device, ',');
    if (!driver) {
        say("no default printer\n");
        CloseHandle(file);
        return 2;
    }
    *driver++ = 0;
    port = strchr(driver, ',');
    if (port)
        *port++ = 0;

    dc = CreateDC(driver, device, port, NULL);
    say("CreateDC(driver, device, port) %s\n", dc ? "ok" : "0");
    if (!dc) {
        CloseHandle(file);
        return 3;
    }
    {
        HDC d2, d3, d4;
        say("CreateDC(WINSPOOL, device): ");
        d2 = CreateDC("WINSPOOL", device, NULL, NULL);
        say("%s\n", d2 ? "ok" : "0");
        say("CreateDC(NULL, device): ");
        d3 = CreateDC(NULL, device, NULL, NULL);
        say("%s\n", d3 ? "ok" : "0");
        /* CreateDC(driver, "No Such Printer") faults in UNIDRV.DLL (the
         * first boot), so it isn't asked. */
        d4 = NULL;
        if (d2)
            DeleteDC(d2);
        if (d3)
            DeleteDC(d3);
        if (d4)
            DeleteDC(d4);
    }
    say("GetObjectType %d\n", (int)GetObjectType(dc));
    for (i = 0; i <= 120; i++)
        say("caps %d = %d\n", i, GetDeviceCaps(dc, i));
    ic = CreateIC(driver, device, port, NULL);
    say("CreateIC %s", ic ? "ok" : "0");
    if (ic) {
        say(" TECHNOLOGY %d HORZRES %d\n", GetDeviceCaps(ic, TECHNOLOGY),
                GetDeviceCaps(ic, HORZRES));
        DeleteDC(ic);
    } else {
        say("\n");
    }

    for (code = 1; code <= 40; code++) {
        say("QUERYESCSUPPORT %d: ", code);
        n = code;
        say("%d\n", Escape(dc, QUERYESCSUPPORT, sizeof n, (LPCSTR)&n, NULL));
    }
    pt.x = pt.y = -7;
    n = Escape(dc, GETPHYSPAGESIZE, 0, NULL, &pt);
    say("GETPHYSPAGESIZE %d (%ld, %ld)\n", n, pt.x, pt.y);
    pt.x = pt.y = -7;
    n = Escape(dc, GETPRINTINGOFFSET, 0, NULL, &pt);
    say("GETPRINTINGOFFSET %d (%ld, %ld)\n", n, pt.x, pt.y);
    pt.x = pt.y = -7;
    n = Escape(dc, GETSCALINGFACTOR, 0, NULL, &pt);
    say("GETSCALINGFACTOR %d (%ld, %ld)\n", n, pt.x, pt.y);
    copies = 3;
    n = -7;
    i = Escape(dc, SETCOPYCOUNT, sizeof copies, (LPCSTR)&copies, &n);
    say("SETCOPYCOUNT 3: %d, out %d\n", i, n);
    copies = 1;
    Escape(dc, SETCOPYCOUNT, sizeof copies, (LPCSTR)&copies, &n);
    n = Escape(dc, NEWFRAME, 0, NULL, NULL);
    say("NEWFRAME with no document %d\n", n);

    say("SetAbortProc %d\n", SetAbortProc(dc, abort_proc));
    say("StartPage with no document %d\n", StartPage(dc));
    say("EndPage with no document %d\n", EndPage(dc));
    say("EndDoc with no document %d\n", EndDoc(dc));
    say("AbortDoc with no document %d\n", AbortDoc(dc));

    di = doc("PRNPRB 1");
    n = StartDoc(dc, &di);
    say("StartDoc %s\n", n > 0 ? "> 0" : "<= 0");
    say("StartDoc again %d\n", StartDoc(dc, &di));
    say("StartPage %d\n", StartPage(dc));
    PatBlt(dc, 0, 0, 100, 100, BLACKNESS);
    say("EndPage %d (abort proc called %d times)\n", EndPage(dc), abort_calls);
    say("EndPage again %d\n", EndPage(dc));
    say("StartPage %d\n", StartPage(dc));
    say("StartPage again %d\n", StartPage(dc));
    PatBlt(dc, 200, 0, 100, 100, BLACKNESS);
    say("EndPage %d\n", EndPage(dc));
    say("EndDoc %d (abort proc called %d times)\n", EndDoc(dc), abort_calls);

    di = doc("PRNPRB 2");
    n = StartDoc(dc, &di);
    say("StartDoc %s\n", n > 0 ? "> 0" : "<= 0");
    say("StartPage %d\n", StartPage(dc));
    say("AbortDoc %d\n", AbortDoc(dc));
    say("EndPage after AbortDoc %d\n", EndPage(dc));
    say("EndDoc after AbortDoc %d\n", EndDoc(dc));

    /* Windows 3.0's way: STARTDOC, the page in bands, ENDDOC. */
    n = Escape(dc, STARTDOC, 9, "PRNPRB 3", NULL);
    say("STARTDOC %s\n", n > 0 ? "> 0" : "<= 0");
    for (i = 0; i < 400; i++) {
        r.left = r.top = r.right = r.bottom = -7;
        n = Escape(dc, NEXTBAND, 0, NULL, &r);
        if (i < 3 || IsRectEmpty(&r))
            say("NEXTBAND %d: %d (%ld, %ld, %ld, %ld)\n", i, n, r.left, r.top,
                    r.right, r.bottom);
        if (n <= 0 || IsRectEmpty(&r))
            break;
        PatBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, WHITENESS);
    }
    say("bands %d\n", i);
    r.left = -7;
    n = Escape(dc, NEXTBAND, 0, NULL, &r);
    say("NEXTBAND after the empty band %d (%ld, %ld, %ld, %ld)\n", n, r.left, r.top,
            r.right, r.bottom);
    say("NEWFRAME %d\n", Escape(dc, NEWFRAME, 0, NULL, NULL));
    say("ENDDOC %d\n", Escape(dc, ENDDOC, 0, NULL, NULL));
    say("abort proc called %d times in all\n", abort_calls);
    say("DeleteDC %d\n", DeleteDC(dc));

    screen = GetDC(NULL);
    di = doc("PRNPRB screen");
    say("screen: StartDoc %d\n", StartDoc(screen, &di));
    say("screen: StartPage %d\n", StartPage(screen));
    say("screen: EndPage %d\n", EndPage(screen));
    say("screen: EndDoc %d\n", EndDoc(screen));
    n = NEXTBAND;
    say("screen: QUERYESCSUPPORT NEXTBAND %d\n",
            Escape(screen, QUERYESCSUPPORT, sizeof n, (LPCSTR)&n, NULL));
    say("screen: TECHNOLOGY %d\n", GetDeviceCaps(screen, TECHNOLOGY));
    ReleaseDC(NULL, screen);
    say("done\n");
    CloseHandle(file);
    return 0;
}
