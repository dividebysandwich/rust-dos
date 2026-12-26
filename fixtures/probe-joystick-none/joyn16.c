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

/* The fields of JOYCAPS with a known meaning, the name up to its 0, and how
   many bytes the call changed. */
static void changed_caps(BYTE *b, unsigned size)
{
    JOYCAPS *caps = (JOYCAPS *)b;
    unsigned i, n = 0;
    for (i = 0; i < size; i++)
        n += b[i] != 0x5A;
    if (n == 0)
        _lwrite(file, text, wsprintf(text, "  JOYCAPS: as it was\r\n"));
    else
        _lwrite(file, text,
                wsprintf(text, "  JOYCAPS: wMid %u, wPid %u, szPname \"%s\", %u bytes changed in all\r\n",
                         caps->wMid, caps->wPid, (LPCSTR)caps->szPname, n));
}

/* How many bytes a call changed. */
static void changed_bytes(const char *name, BYTE *b, unsigned size)
{
    unsigned i, n = 0;
    for (i = 0; i < size; i++)
        n += b[i] != 0x5A;
    _lwrite(file, text, wsprintf(text, "  %s: %u bytes changed\r\n", (LPCSTR)name, n));
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int show)
{
    static const UINT ids[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 0xFFFE, 0xFFFF};
    UINT count, id, i;
    HWND window = CreateWindow("STATIC", "joyn16", WS_OVERLAPPED, 0, 0, 90, 90,
                               0, 0, self, 0);

    file = _lcreat("C:\\PRB\\JOYN16.TXT", 0);
    count = joyGetNumDevs();
    _lwrite(file, text, wsprintf(text, "joyGetNumDevs: %u\r\n", count));
    for (i = 0; i < sizeof ids / sizeof *ids; i++) {
        BYTE caps[80], info[12];
        UINT threshold[2], c, p, t, s, k, r;
        id = ids[i];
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
        changed_caps(caps, sizeof caps);
        changed_bytes("JOYINFO", info, sizeof info);
        changed("threshold", threshold, sizeof threshold);
    }
    for (i = 0; i < 4; i++) {
        static const UINT some[] = {0, 15, 16, 0xFFFF};
        static BYTE room[80];
        UINT c, p, t, k, b, z;
        id = some[i];
        c = joyGetDevCaps(id, 0, sizeof(JOYCAPS));
        p = joyGetPos(id, 0);
        t = joyGetThreshold(id, 0);
        k = joySetCapture(0, id, 1000, FALSE);
        b = joySetCapture((HWND)0x1234, id, 1000, FALSE);
        _lwrite(file, text,
                wsprintf(text, "id %u: null joyGetDevCaps %u, joyGetPos %u, joyGetThreshold %u, joySetCapture "
                               "without a window %u, with a bad one %u\r\n",
                         id, c, p, t, k, b));
        c = joyGetDevCaps(id, (JOYCAPS FAR *)room, 0);
        p = joyGetDevCaps(id, (JOYCAPS FAR *)room, 4);
        z = joyGetDevCaps(id, 0, 0);
        _lwrite(file, text,
                wsprintf(text, "  joyGetDevCaps with size 0 %u and 4 %u, null with size 0 %u\r\n", c, p, z));
    }
    _lwrite(file, "done\r\n", 6);
    _lclose(file);
    return 0;
}
