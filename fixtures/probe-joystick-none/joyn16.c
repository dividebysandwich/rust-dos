/* JOYN16.EXE: MMSYSTEM's joystick calls on Windows 98 SE with no joystick,
   for a 16-bit program: joyGetNumDevs, then for each id joyGetDevCaps,
   joyGetPos, joyGetThreshold, joySetThreshold, joySetCapture and
   joyReleaseCapture. It fills what the calls get with 5Ah first and logs
   what they left there. Writes C:\PRB\JOYN16.TXT.
   Built with OpenWatcom: wcl -zq -bt=windows -l=windows -ms joyn16.c
   mmsystem.lib */
#include <windows.h>
#include <mmsystem.h>
#include <string.h>

static HFILE file;
static char text[400];

/* The bytes that a call left other than 5Ah, by their place. */
static void changed(const char *name, void *at, unsigned size)
{
    BYTE *b = at;
    unsigned i;
    _lwrite(file, text, wsprintf(text, "  %s:", (LPCSTR)name));
    for (i = 0; i < size; i++)
        if (b[i] != 0x5A)
            _lwrite(file, text, wsprintf(text, " %u=%02X", i, b[i]));
    _lwrite(file, "\r\n", 2);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int show)
{
    UINT count, id;
    HWND window = CreateWindow("STATIC", "joyn16", WS_OVERLAPPED, 0, 0, 90, 90,
                               0, 0, self, 0);

    file = _lcreat("C:\\PRB\\JOYN16.TXT", 0);
    count = joyGetNumDevs();
    _lwrite(file, text, wsprintf(text, "joyGetNumDevs: %u\r\n", count));
    for (id = 0; id < 17; id++) {
        BYTE caps[80], info[12];
        UINT threshold[2], c, p, t, s, k, r;
        memset(caps, 0x5A, sizeof caps);
        memset(info, 0x5A, sizeof info);
        memset(threshold, 0x5A, sizeof threshold);
        c = joyGetDevCaps(id, (JOYCAPS FAR *)caps, sizeof(JOYCAPS));
        p = joyGetPos(id, (JOYINFO FAR *)info);
        t = joyGetThreshold(id, threshold);
        s = joySetThreshold(id, 5);
        k = joySetCapture(window, id, 1000, FALSE);
        r = joyReleaseCapture(id);
        _lwrite(file, text,
                wsprintf(text, "id %u: joyGetDevCaps %u, joyGetPos %u, joyGetThreshold %u, "
                               "joySetThreshold %u, joySetCapture %u, joyReleaseCapture %u\r\n",
                         id, c, p, t, s, k, r));
        changed("JOYCAPS", caps, sizeof caps);
        changed("JOYINFO", info, sizeof info);
        changed("threshold", threshold, sizeof threshold);
    }
    _lwrite(file, "done\r\n", 6);
    _lclose(file);
    return 0;
}
