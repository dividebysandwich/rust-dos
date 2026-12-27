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

static void check(char *label, DWORD *obj, HWND h) {
  DWORD id, last, direct, directLast;
  if (!obj || obj[8]!=(DWORD)h) ExitProcess(5);
  SetLastError(4242);
  id=call(3089,obj,0);
  last=GetLastError();
  SetLastError(4242);
  direct=GetDlgCtrlID(h);
  directLast=GetLastError();
  line("%s id=%08X last=%u direct=%08X last=%u attached=%d",
       label,id,last,direct,directLast,obj[8]==(DWORD)h);
}

void start(void) {
  DWORD obj[16];
  HWND parent,child;
  HINSTANCE app=GetModuleHandleA(NULL);
  char path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  parent=CreateWindowA("STATIC","frame",WS_OVERLAPPEDWINDOW,
                       80,80,240,240,NULL,NULL,app,NULL);
  child=CreateWindowA("BUTTON","child",WS_CHILD,5,6,40,30,parent,
                      (HMENU)108,app,NULL);
  if (!parent || !child) ExitProcess(6);
  check("parent",(DWORD *)call(2864,NULL,(DWORD)parent),parent);
  check("temporary",(DWORD *)call(2864,NULL,(DWORD)child),child);
  if (call(567,obj,0)!=(DWORD)obj || !call(1651,obj,(DWORD)child))
    ExitProcess(7);
  check("attached",obj,child);
  SetWindowLongA(child,GWL_ID,0x12345);
  check("changed",obj,child);
  SetWindowLongA(child,GWL_ID,-1);
  check("minus one",obj,child);
  SetWindowLongA(child,GWL_ID,0);
  check("zero",obj,child);
  if (call(2463,obj,0)!=(DWORD)child) ExitProcess(8);
  call(692,obj,0);
  DestroyWindow(parent);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
