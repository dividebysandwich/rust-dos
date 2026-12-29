#include <windows.h>
#include <stdio.h>

static LPCSTR number(WORD n)
{
    return (LPCSTR)MAKELONG(n, 0);
}

static ATOM register_class(HINSTANCE owner, LPCSTR name)
{
    static WNDCLASS wc;
    wc.hInstance = owner;
    wc.lpfnWndProc = DefWindowProc;
    wc.lpszClassName = name;
    return RegisterClass(&wc);
}

int PASCAL WinMain(HINSTANCE owner, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *log = fopen("C:\\PRB\\CLSSYS.TXT", "w");
    WNDCLASS wc;
    UINT message, format;

    (void)previous;
    (void)cmd;
    (void)show;
    if (!log)
        return 1;

    fprintf(log, "menu class window exists=%d\n",
            FindWindow(number(32768), NULL) != NULL);
    fprintf(log, "menu class info=%d\n",
            !!GetClassInfo(0, number(32768), &wc));
    fprintf(log, "unregister menu class=%d\n",
            !!UnregisterClass("#00032768", owner));
    fprintf(log, "menu class retained=%d\n",
            !!GetClassInfo(0, number(32768), &wc));

    fprintf(log, "dialog class window exists=%d\n",
            FindWindow(number(32770), NULL) != NULL);
    fprintf(log, "dialog class info=%d\n",
            !!GetClassInfo(0, number(32770), &wc));
    fprintf(log, "unregister dialog class=%d\n",
            !!UnregisterClass(number(32770), owner));
    fprintf(log, "dialog class retained=%d\n",
            !!GetClassInfo(0, number(32770), &wc));

    message = RegisterWindowMessage("Win16ClassMessageAtom");
    format = RegisterClipboardFormat("Win16ClassClipboardAtom");
    fprintf(log, "message=%04X registration=%04X\n", message,
            register_class(owner, number(message)));
    fprintf(log, "clipboard=%04X registration=%04X\n", format,
            register_class(owner, number(format)));
    fputs("done\n", log);
    fclose(log);
    return 0;
}
