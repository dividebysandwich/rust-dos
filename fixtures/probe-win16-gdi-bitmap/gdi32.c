/* A 32-bit program's bitmap in GDI's data segment: makes a bitmap, starts
   gdibits.exe with its handle and keeps it until that has ended. */
#include <windows.h>
#include <stdio.h>
int WINAPI WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  STARTUPINFOA start = {sizeof start};
  PROCESS_INFORMATION process;
  char line[100];
  HBITMAP bitmap = CreateBitmap(24, 3, 1, 1, NULL);
  sprintf(line, "C:\\GDIBITS.EXE %lx", (unsigned long)bitmap);
  if (CreateProcessA(NULL, line, 0, 0, FALSE, 0, 0, 0, &start, &process))
    WaitForSingleObject(process.hProcess, INFINITE);
  DeleteObject(bitmap);
  return 0;
}
