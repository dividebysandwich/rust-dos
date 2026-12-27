/* A module with a different expected Windows version from its caller. */
#include <windows.h>
#ifdef _WIN32
BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID data)
#else
int FAR PASCAL LibMain(HINSTANCE inst, WORD data, WORD heap, LPSTR cmd)
#endif
{
    return 1;
}
