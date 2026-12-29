/* The module that cut.py makes the variants of. NONRES has its name in
 * the table of non-resident names, RESIDENT in the table of resident
 * ones. */
#include <windows.h>

int PASCAL LibMain(HINSTANCE instance, WORD data, WORD heap, LPSTR line) {
    (void)instance, (void)data, (void)heap, (void)line;
    return 1;
}

int FAR PASCAL __loadds NONRES(void) { return 7; }

int FAR PASCAL __loadds RESIDENT(void) { return 8; }
