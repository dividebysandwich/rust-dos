#include <windows.h>
static HMODULE mfc, app, one, two, sys, sysb, data;
static HANDLE log_file;
static DWORD ext[5];

static FARPROC fn(WORD n) {
  return GetProcAddress(mfc,MAKEINTRESOURCEA(n));
}

BOOL WINAPI entry(HINSTANCE self,DWORD why,LPVOID unused) {
  DWORD *obj,ctor,system;
  if (why!=DLL_PROCESS_ATTACH) return TRUE;
  if (self==GetModuleHandleA("DATA.DLL")) return TRUE;
  mfc=GetModuleHandleA("MFC42.DLL");
  if (!mfc || !fn(1182) || !fn(823) || !fn(342)) return FALSE;
  if (!((BOOL(WINAPI *)(DWORD *,HMODULE))fn(1182))(ext,self)) return FALSE;
  obj=((DWORD *(__cdecl *)(DWORD))fn(823))(64);
  if (!obj) return FALSE;
  system=self==GetModuleHandleA("SYS.DLL");
  if (self==GetModuleHandleA("SYSB.DLL")) {
    system=1;
    ext[2]=(DWORD)GetModuleHandleA("DATA.DLL");
    if (!ext[2]) return FALSE;
  }
  ctor=(DWORD)fn(342);
  __asm {
    push system
    lea eax,ext
    push eax
    mov ecx,obj
    call ctor
  }
  if (!fn(4424) || ((DWORD *)obj[0])[5]!=(DWORD)fn(4424)) return FALSE;
  return TRUE;
}

static DWORD visits, *receiver, map[2], empty[6], table[13];
static DWORD WINAPI no_base(void) { return 0; }
static DWORD __fastcall get_map(DWORD *self) {
  if (self==receiver) visits++;
  return (DWORD)map;
}

static void check_command(void) {
  DWORD *state,*obj,target,result,n;
  DWORD original,i;
  char text[64];
  if (!fn(1168) || !fn(4424)) ExitProcess(10);
  state=((DWORD *(WINAPI *)(void))fn(1168))();
  obj=(DWORD *)state[4168/4];
  target=(DWORD)fn(4424);
  if (!obj || ((DWORD *)obj[0])[5]!=target) ExitProcess(11);
  __asm {
    push 0
    push 0
    push 0
    push 30100
    mov ecx,obj
    call target
    mov result,eax
  }
  wsprintfA(text,"slot 5 = 4424, command handled = %u\r\n",result);
  WriteFile(log_file,text,lstrlenA(text),&n,NULL);
  receiver=obj;
  original=obj[0];
  for (i=0;i<13;i++) table[i]=((DWORD *)original)[i];
  map[0]=(DWORD)no_base;
  map[1]=(DWORD)empty;
  table[12]=(DWORD)get_map;
  obj[0]=(DWORD)table;
  __asm {
    push 0
    push 0
    push 0
    push 30100
    mov ecx,obj
    call target
    mov result,eax
  }
  obj[0]=original;
  wsprintfA(text,"slot 12 calls = %u, command handled = %u\r\n",visits,result);
  WriteFile(log_file,text,lstrlenA(text),&n,NULL);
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
            h==sysb?"sysb":h==data?"data":
            h==sys?"sys":h==mfc?"mfc":"other",error);
  WriteFile(log_file,text,lstrlenA(text),&n,NULL);
  FlushFileBuffers(log_file);
}

static DWORD object[256], methods[41];

static DWORD __fastcall init(DWORD *self) {
  DWORD n;
  if (self!=object) ExitProcess(6);
  lookup("app only",MAKEINTRESOURCEA(30107),RT_RCDATA);
  two=LoadLibraryA("TWO.DLL");
  sys=LoadLibraryA("SYS.DLL");
  data=LoadLibraryA("DATA.DLL");
  sysb=LoadLibraryA("SYSB.DLL");
  if (!one || !two || !sys || !data || !sysb) {
    char text[100];
    wsprintfA(text,"load failure %u %u %u %u %u\r\n",
              !!one,!!two,!!sys,!!data,!!sysb);
    WriteFile(log_file,text,lstrlenA(text),&n,NULL);
    FlushFileBuffers(log_file);
    ExitProcess(4);
  }
  check_command();
  lookup("both system resources",MAKEINTRESOURCEA(30108),RT_RCDATA);
  lookup("instance only",MAKEINTRESOURCEA(30109),RT_RCDATA);
  lookup("data only",MAKEINTRESOURCEA(30110),RT_RCDATA);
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
  one=LoadLibraryA("ONE.DLL");
  if (!one) ExitProcess(9);
  lookup("early one only",MAKEINTRESOURCEA(30101),RT_RCDATA);
  lookup("early app and one",MAKEINTRESOURCEA(30100),RT_RCDATA);
  lookup("early missing",MAKEINTRESOURCEA(30106),RT_RCDATA);
  for (i=0;i<41;i++) methods[i]=((DWORD *)object[0])[i];
  methods[22]=(DWORD)init;
  object[0]=(DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE,DWORD,char *,DWORD))fn(1576))(app,0,cmd,7);
  CloseHandle(log_file);
  ExitProcess(0);
}
