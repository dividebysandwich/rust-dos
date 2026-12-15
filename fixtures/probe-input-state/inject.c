#include <windows.h>

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    Sleep(200);
    if (*cmd == 'a') {
        keybd_event('A', 30, 0, 0);
    } else if (*cmd == 'b') {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    } else if (*cmd == 'r') {
        keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
        keybd_event('B', 48, KEYEVENTF_KEYUP, 0);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    } else {
        keybd_event('A', 30, 0, 0);
        if (*cmd == 'm')
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        else
            keybd_event('B', 48, 0, 0);
    }
    return 0;
}
