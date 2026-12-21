#include <windows.h>
static HMODULE mfc, app, one, two, sys;
static HANDLE log_file;
static DWORD ext[5];

static FARPROC fn(WORD n) {
  return GetProcAddress(mfc,MAKEINTRESOURCEA(n));
}

BOOL WINAPI entry(HINSTANCE self,DWORD why,LPVOID unused) {
  DWORD *obj,ctor,system;
  if (why!=DLL_PROCESS_ATTACH) return TRUE;
  mfc=GetModuleHandleA("MFC42.DLL");
  if (!mfc || !fn(1182) || !fn(823) || !fn(342)) return FALSE;
  if (!((BOOL(WINAPI *)(DWORD *,HMODULE))fn(1182))(ext,self)) return FALSE;
  obj=((DWORD *(__cdecl *)(DWORD))fn(823))(64);
  if (!obj) return FALSE;
  system=self==GetModuleHandleA("SYS.DLL");
  ctor=(DWORD)fn(342);
  __asm {
    push system
    lea eax,ext
    push eax
    mov ecx,obj
    call ctor
  }
  return TRUE;
}

static void lookup(char *label,char *name,char *kind) {
  typedef HMODULE (WINAPI *Find)(LPCSTR,LPCSTR);
  Find find=(Find)fn(1146);
  HMODULE h;
  DWORD error,n,saved,after;
  char text[128];
  if (!find) ExitProcess(3);
  SetLastError(12345);
  __asm mov saved,esp
  h=find(name,kind);
  __asm mov after,esp
  __asm mov esp,saved
  if (saved!=after) ExitProcess(8);
  error=GetLastError();
  wsprintfA(text,"%s = %s error=%u\r\n",label,
            !h?"null":h==app?"app":h==one?"one":h==two?"two":
            h==sys?"sys":h==mfc?"mfc":"other",error);
  WriteFile(log_file,text,lstrlenA(text),&n,NULL);
  FlushFileBuffers(log_file);
}

static DWORD object[256], methods[41];

static DWORD __fastcall init(DWORD *self) {
  DWORD n;
  if (self!=object) ExitProcess(6);
  lookup("before",MAKEINTRESOURCEA(30101),RT_RCDATA);
  one=LoadLibraryA("ONE.DLL");
  two=LoadLibraryA("TWO.DLL");
  sys=LoadLibraryA("SYS.DLL");
  if (!one || !two || !sys) ExitProcess(4);
  lookup("app and one",MAKEINTRESOURCEA(30100),RT_RCDATA);
  lookup("one only",MAKEINTRESOURCEA(30101),RT_RCDATA);
  lookup("one and two",MAKEINTRESOURCEA(30102),RT_RCDATA);
  lookup("one and sys",MAKEINTRESOURCEA(30103),RT_RCDATA);
  lookup("two only",MAKEINTRESOURCEA(30104),RT_RCDATA);
  lookup("sys only",MAKEINTRESOURCEA(30105),RT_RCDATA);
  lookup("missing",MAKEINTRESOURCEA(30106),RT_RCDATA);
  lookup("named kind","NAMED","KIND");
  lookup("named other","NAMED","OTHER");
  lookup("unknown kind","NAMED","NOMATCH");
  WriteFile(log_file,"done\r\n",6,&n,NULL);
  FlushFileBuffers(log_file);
  return FALSE;
}

void start(void) {
  DWORD n,i,ctor;
  char cmd[]="res";
  char path[MAX_PATH];
  app=GetModuleHandleA(NULL);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  log_file=CreateFileA("C:\\RES.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (log_file==INVALID_HANDLE_VALUE) ExitProcess(2);
  lstrcatA(path,"\r\n");
  WriteFile(log_file,path,lstrlenA(path),&n,NULL);
  if (!fn(561) || !fn(1576)) ExitProcess(7);
  lookup("raw",MAKEINTRESOURCEA(30100),RT_RCDATA);
  ctor=(DWORD)fn(561);
  __asm {
    push 0
    lea ecx,object
    call ctor
  }
  lookup("constructed",MAKEINTRESOURCEA(30100),RT_RCDATA);
  for (i=0;i<41;i++) methods[i]=((DWORD *)object[0])[i];
  methods[22]=(DWORD)init;
  object[0]=(DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE,DWORD,char *,DWORD))fn(1576))(app,0,cmd,7);
  CloseHandle(log_file);
  ExitProcess(0);
}
