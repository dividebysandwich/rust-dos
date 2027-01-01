#include <windows.h>

static HINSTANCE module;
static HHOOK keyboard_hook;
static HTASK owner;

int FAR PASCAL LibMain(HINSTANCE instance, WORD ds, WORD heap, LPSTR cmd)
{
    (void)ds;
    (void)heap;
    (void)cmd;
    module = instance;
    return 1;
}

LRESULT FAR PASCAL __export observe(int code, WPARAM key, LPARAM bits)
{
    if (code >= 0 && key == VK_F5) {
        char line[120];
        HFILE log = _lopen("C:\\KEYHOOK.TXT", OF_WRITE | OF_SHARE_DENY_NONE);
        if (log != HFILE_ERROR) {
            wsprintf(line, "hook-dll code=%u task=%s key=%08lX\r\n", code,
                    GetCurrentTask() == owner ? "owner" : "other",
                    (unsigned long)bits);
            _llseek(log, 0, 2);
            _lwrite(log, line, lstrlen(line));
            _lclose(log);
        }
    }
    return CallNextHookEx(keyboard_hook, code, key, bits);
}

HHOOK FAR PASCAL __export install_hook(void)
{
    owner = GetCurrentTask();
    keyboard_hook = SetWindowsHookEx(WH_KEYBOARD, (HOOKPROC)observe, module, 0);
    return keyboard_hook;
}
