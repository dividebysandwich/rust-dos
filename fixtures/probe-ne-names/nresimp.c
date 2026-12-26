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
    char text[120];
    FARPROC import = (FARPROC)NONRES;
    HFILE out = _lcreat("C:\\PRB\\NRESIMP.TXT", 0);
    (void)instance, (void)previous, (void)line, (void)show;
    /* An import that Windows couldn't resolve isn't called. */
    if (GetProcAddress(GetModuleHandle("NRESDLL"), EXPORT))
        wsprintf(text, "starts, its import gives %d", NONRES());
    else
        wsprintf(text, "starts, GetProcAddress doesn't find its import, which is %s",
                 (LPSTR)(import ? "an address" : "null"));
    _lwrite(out, text, lstrlen(text));
    _lclose(out);
    return 0;
}
