#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static void line(char *fmt, ...) {
  char text[512];
  DWORD wrote;
  va_list ap;

  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD ord) {
  DWORD result=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(ord));
  if (!result) ExitProcess(3);
  return result;
}
static DWORD call(WORD ord, DWORD *obj, DWORD arg) {
  DWORD proc=fn(ord), before, after, result;
  __asm {
    mov before,esp
    cmp arg,0
    je do_call
    push arg
  do_call:
    mov ecx,obj
    call proc
    mov result,eax
    mov after,esp
  }
  if (before!=after) ExitProcess(4);
  return result;
}


static DWORD *wrapper(HGDIOBJ h) {
  return ((DWORD *(WINAPI *)(HGDIOBJ))fn(2860))(h);
}
static DWORD *select_raw(HDC dc,HGDIOBJ object) {
  DWORD proc=fn(5785),before,after,last;
  DWORD *previous;
  SetLastError(4242);
  __asm {
    mov before,esp
    push object
    push dc
    call proc
    mov previous,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after || !previous) ExitProcess(5);
  line("last=%u",last);
  return previous;
}
static void check(DWORD kind,HGDIOBJ image) {
  DWORD bound[2]={0,0},*first,*old,*back;
  HDC dc=CreateCompatibleDC(NULL);
  HGDIOBJ original;
  if (!dc || !image || !(original=GetCurrentObject(dc,kind))) ExitProcess(6);
  line("kind=%u",kind);
  first=select_raw(dc,image);
  line("selected=%d original=%d temporary=%d",
       GetCurrentObject(dc,kind)==image,first[1]==(DWORD)original,
       first==wrapper(original));
  if (!call(1641,bound,(DWORD)image)) ExitProcess(7);
  back=select_raw(dc,original);
  line("restored=%d previous=%d permanent=%d",
       GetCurrentObject(dc,kind)==original,back[1]==(DWORD)image,back==bound);
  old=select_raw(dc,image);
  line("repeat=%d",old==first);
  if (!SelectObject(dc,original) || !DeleteDC(dc)) ExitProcess(8);
  if (!call(2414,bound,0)) ExitProcess(9);
}
void start(void) {
  char path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  check(OBJ_BITMAP,CreateBitmap(4,4,1,1,NULL));
  check(OBJ_PEN,CreatePen(PS_SOLID,1,RGB(20,40,60)));
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
