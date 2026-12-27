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
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD with_arg(DWORD proc,DWORD *obj,DWORD arg) {
  DWORD result, saved, after;
  __asm {
    mov saved, esp
    mov ecx, obj
    push arg
    call proc
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  if (saved!=after) line("unbalanced");
  return result;
}
static DWORD base(void) {
  return fn(1871);
}
static DWORD first[]={ (DWORD)"First",4,0xffff,0,(DWORD)base,0 };
static DWORD second[]={ (DWORD)"Second",4,0xffff,0,(DWORD)base,0 };
static DWORD third[]={ (DWORD)"Third",4,0xffff,0,(DWORD)base,0 };
static DWORD a[4],b[4],c[4];
static struct {
  BOOL initialized;
  HMODULE module, resource;
  DWORD *classes, *factories;
} ext;

static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i,count=0;
  for (i=0;i<exports->NumberOfNames;i++)
    if (exports->Base+names[i]==1182) count++;
  line("names=%u",count);
}

static void attach(HMODULE self, int populated) {
  DWORD *state, proc, result, saved, after;
  char path[MAX_PATH];
  mfc=GetModuleHandleA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  check_names();
  proc=fn(1182);
  if (!fn(266) || !fn(1871) || !fn(1168) || !proc) ExitProcess(2);
  state=((DWORD *(WINAPI *)(void))fn(1168))();
  line("start empty=%d",!state[8]);
  if (populated) {
    with_arg(fn(266),a,(DWORD)first);
    with_arg(fn(266),b,(DWORD)second);
  }
  line("before third=%d",state[8]==(DWORD)third);
  line("before empty=%d second=%d",!state[8],state[8]==(DWORD)second);
  __asm {
    mov saved,esp
    push self
    lea eax,ext
    push eax
    call proc
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  line("result=%d cleaned=%d initialized=%d",result,saved==after,
       ext.initialized);
  line("module=self %d resource=self %d factories=null %d",
       ext.module==self,ext.resource==self,!ext.factories);
  line("classes null=%d second=%d next first=%d",
       !ext.classes,ext.classes==second,second[5]==(DWORD)first);
  line("first tail null=%d after third=%d",!first[5],state[8]==(DWORD)third);
  line("after empty=%d second=%d",!state[8],state[8]==(DWORD)second);
}

BOOL WINAPI entry(HINSTANCE self,DWORD why,LPVOID unused) {
  if (why==DLL_PROCESS_ATTACH) {
    file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,OPEN_ALWAYS,0,NULL);
    if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
    SetFilePointer(file,0,NULL,FILE_END);
    attach(self,GetModuleHandleA("CLASS.DLL")!=NULL);
    if (GetModuleHandleA("CLASS.DLL"))
        with_arg(fn(266),c,(DWORD)third);
    line("again");
    attach(self,0);
    CloseHandle(file);
  }
  return TRUE;
}

void start(void) {
  if (!LoadLibraryA("MFC42.DLL")) ExitProcess(1);
  if (!LoadLibraryA("EMPTY.DLL") || !LoadLibraryA("CLASS.DLL"))
    ExitProcess(3);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,OPEN_EXISTING,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(7);
  SetFilePointer(file,0,NULL,FILE_END);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
