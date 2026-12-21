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

static void check(DWORD finalTable, int mode) {
  DWORD obj[4], liveTable, last;
  HDC dc=NULL;
  HBITMAP image=NULL;
  if (call(323,obj,0)!=(DWORD)obj) ExitProcess(5);
  liveTable=obj[0];
  if (mode) {
    dc=mode==4 ? GetDC(NULL) : CreateCompatibleDC(NULL);
    if (!dc || !call(1640,obj,(DWORD)dc)) ExitProcess(6);
    if (((DWORD(WINAPI *)(HDC))fn(2859))(dc)!=(DWORD)obj) ExitProcess(7);
    if (mode==1) {
      image=CreateBitmap(4,4,1,1,NULL);
      if (!image || !SelectObject(dc,image)) ExitProcess(8);
    } else if (mode==2 && call(2450,obj,0)!=(DWORD)dc) ExitProcess(9);
  }
  SetLastError(4242);
  call(640,obj,0);
  last=GetLastError();
  line("case=%d base=%d changed=%d output=%u attribute=%u printing=%u last=%u",
       mode,obj[0]==finalTable,obj[0]!=liveTable,obj[1],obj[2],obj[3],last);
  if (mode==4) {
    DWORD type=GetObjectType(dc);
    DWORD mapped=type==OBJ_DC ? ((DWORD(WINAPI *)(HDC))fn(2859))(dc) : 0;
    line("screen DC live=%d new wrapper=%d",type==OBJ_DC,
         mapped && mapped!=(DWORD)obj);
    if (type==OBJ_DC) ReleaseDC(NULL,dc);
  } else if (dc) {
    DWORD type=GetObjectType(dc);
    line("memory DC live=%d",type==OBJ_MEMDC);
    if (type==OBJ_MEMDC) {
      DWORD mapped=((DWORD(WINAPI *)(HDC))fn(2859))(dc);
      line("detached new wrapper=%d",mapped && mapped!=(DWORD)obj);
      DeleteDC(dc);
    }
  }
  if (image) {
    HDC other=CreateCompatibleDC(NULL);
    if (!other) ExitProcess(10);
    line("bitmap reusable=%d",!!SelectObject(other,image));
    DeleteDC(other);
    DeleteObject(image);
  }
}

void start(void) {
  DWORD array[5];
  char path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  call(559,array,0);
  call(812,array,0);
  check(array[0],0);
  check(array[0],1);
  check(array[0],2);
  check(array[0],3);
  check(array[0],4);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
