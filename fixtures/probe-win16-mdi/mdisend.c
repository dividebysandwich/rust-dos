#define STRICT
#include <windows.h>

#define POST_DONE (WM_USER + 1)

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    HWND frame = FindWindow("MdiPost32Frame", "Probe");
    HWND client;
    HMENU frame_menu, alternate_frame, alternate_window;
    BOOL posted = FALSE;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;

    if (!frame) return 1;
    client = GetWindow(frame, GW_CHILD);
    frame_menu = GetMenu(frame);
    alternate_frame = GetSubMenu(frame_menu, 1);
    alternate_window = GetSubMenu(frame_menu, 2);
    if (client && frame_menu && alternate_frame && alternate_window) {
        LPARAM menus = MAKELPARAM(alternate_frame, alternate_window);
        posted = PostMessage(client, WM_MDISETMENU, 1, menus);
        posted += PostMessage(client, WM_MDISETMENU, 2, menus);
    }
    PostMessage(frame, POST_DONE, posted, 0);
    return 0;
}
