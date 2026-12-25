/* JOYN16.EXE: MMSYSTEM's joystick calls on Windows 98 SE with no joystick,
   for a 16-bit program: joyGetNumDevs, then joyGetDevCaps, joyGetPos and
   joyGetThreshold for each id. Writes C:\PRB\JOYN16.TXT.
   Built with OpenWatcom: wcl -zq -bt=windows -l=windows -ms joyn16.c
   mmsystem.lib */
#include <windows.h>
#include <mmsystem.h>

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int show)
{
    char text[200];
    HFILE file = _lcreat("C:\\PRB\\JOYN16.TXT", 0);
    UINT count = joyGetNumDevs(), id;
    JOYCAPS caps;
    JOYINFO info;
    UINT threshold;

    _lwrite(file, text, wsprintf(text, "joyGetNumDevs: %u\r\n", count));
    for (id = 0; id < 17; id++) {
        UINT c = joyGetDevCaps(id, &caps, sizeof caps);
        UINT p = joyGetPos(id, &info);
        UINT t = joyGetThreshold(id, &threshold);
        _lwrite(file, text,
                wsprintf(text, "id %u: joyGetDevCaps %u, joyGetPos %u, joyGetThreshold %u\r\n",
                         id, c, p, t));
    }
    _lwrite(file, "done\r\n", 6);
    _lclose(file);
    return 0;
}
