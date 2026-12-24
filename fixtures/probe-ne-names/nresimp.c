/* A program that imports NONRES from NRESDLL.DLL, by ordinal or, with
 * BYNAME, by name. nresprb.c starts it and reads what it writes. */
#include <windows.h>

int FAR PASCAL NONRES(void);

#ifdef BYNAME
#define EXPORT "NONRES"
#else
#define EXPORT MAKEINTRESOURCE(2)
#endif

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR line, int show) {
    char text[40];
    HFILE out = _lcreat("C:\\PRB\\NRESIMP.TXT", 0);
    (void)instance, (void)previous, (void)line, (void)show;
    /* A call of an import that Windows couldn't resolve would end the
     * program with a message. */
    if (GetProcAddress(GetModuleHandle("NRESDLL"), EXPORT))
        wsprintf(text, "starts, its import gives %d", NONRES());
    else
        lstrcpy(text, "starts without its import");
    _lwrite(out, text, lstrlen(text));
    _lclose(out);
    return 0;
}
