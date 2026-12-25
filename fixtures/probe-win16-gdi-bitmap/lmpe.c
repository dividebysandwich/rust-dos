/* A Win32 program that leaves C:\LM\STARTED.TXT. */
#include <windows.h>
int WINAPI WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  HANDLE f = CreateFileA("C:\\LM\\STARTED.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
  CloseHandle(f);
  return 0;
}
