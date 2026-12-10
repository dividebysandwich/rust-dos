/* What MCI's "info" command gives for "version" and the other items on
   Windows 98 SE, for the AVI video device and the others. The log is
   C:\AVI\AVI.TXT; its last line is "done". */
#include <windows.h>
#include <mmsystem.h>

static HANDLE out;

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void mci(const char *command)
{
    char ret[128], line[400], err[128];
    MCIERROR e;
    lstrcpyA(ret, "untouched");
    e = mciSendStringA(command, ret, sizeof ret, NULL);
    err[0] = 0;
    if (e)
        mciGetErrorStringA(e, err, sizeof err);
    wsprintfA(line, "%-36s = %lu \"%s\" %s\r\n", command, e, ret, err);
    put(line);
}

void start(void)
{
    static const char *const commands[] = {
        "info avivideo version",
        "info avivideo product",
        "open avivideo",
        "info avivideo version",
        "info avivideo product",
        "info avivideo file",
        "info avivideo window text",
        "info avivideo usage",
        "info avivideo upc",
        "info avivideo identity",
        "close avivideo",
        "open avivideo alias v",
        "info v version",
        "close v",
        "info digitalvideo version",
        "info waveaudio version",
        "info waveaudio product",
        "info sequencer version",
        "info cdaudio version",
        "info cdaudio product",
    };
    int i;
    out = CreateFileA("C:\\AVI\\AVI.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    for (i = 0; i < sizeof commands / sizeof commands[0]; i++)
        mci(commands[i]);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
