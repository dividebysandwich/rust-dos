/* A library for loadlib.exe, with a data segment of its own. */
#include <windows.h>
static int kept = 1234;
WORD FAR PASCAL __export LmData(void) { return (WORD)(((DWORD)(void FAR *)&kept) >> 16); }
int FAR PASCAL LibMain(HINSTANCE inst, WORD data, WORD heap, LPSTR cmd) {
  if (heap) UnlockData(0);
  return 1;
}
