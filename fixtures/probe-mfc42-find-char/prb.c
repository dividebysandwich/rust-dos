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
    cmp ord,800
    je do_call
    cmp ord,540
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

static DWORD emptyData;
static void check(char *label, char *text, char needle) {
  DWORD value, data, proc=fn(2763), before, after, last;
  unsigned i;
  int result, arg=needle;
  if (text) {
    call(537,&value,(DWORD)text);
  } else {
    call(540,&value,0);
    if (emptyData) {
      char *buffer=(char *)call(2915,&value,8);
      if (!buffer) ExitProcess(8);
      buffer[0]=0;
      call(5572,&value,0);
    } else {
      emptyData=value;
    }
    text="";
  }
  data=value;
  if (!text[0])
    line("empty shared=%d length=%d capacity=%d",data==emptyData,
         ((int *)data)[-2],((int *)data)[-1]);
  SetLastError(4242);
  __asm {
    mov before,esp
    push arg
    lea ecx,value
    call proc
    mov result,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(5);
  for (i=0;text[i] && text[i]==((char *)value)[i];i++) {}
  line("%s offset=%d last=%u same=%d",label,result,last,
       data==value && !text[i] && !((char *)value)[i]);
  call(800,&value,0);
}

void start(void) {
  char path[MAX_PATH];
  HMODULE crt;
  int (__cdecl *page)(int);
  char pair[]={0x81,0x5c,'b',0x5c,0};
  char accent[]={'x',0xe9,'x',0};
  char suffix[]={'x',0x81,0};
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  crt=LoadLibraryA("MSVCRT.DLL");
  if (!crt) ExitProcess(6);
  page=(int (__cdecl *)(int))GetProcAddress(crt,"_setmbcp");
  if (!page || page(0)) ExitProcess(6);
  check("default end",NULL,0);
  check("buffer end",NULL,0);
  check("empty","",'x');
  check("empty end","",0);
  check("first","abaca",'a');
  check("repeated","baaca",'a');
  check("middle","abaca",'c');
  check("case","abaca",'A');
  check("end","abaca",0);
  check("accent",accent,(char)0xe9);
  check("single",pair,0x5c);
  if (page(932)) ExitProcess(7);
  check("double",pair,0x5c);
  check("lead",pair,(char)0x81);
  check("after pair",pair,'b');
  check("double end",pair,0);
  check("suffix lead",suffix,(char)0x81);
  check("suffix end",suffix,0);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
