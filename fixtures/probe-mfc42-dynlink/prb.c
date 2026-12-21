#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static DWORD allocated;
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
static DWORD a[4],b[4];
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
    if (exports->Base+names[i]==342 || exports->Base+names[i]==1828 ||
        exports->Base+names[i]==1253) count++;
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
  line("after empty=%d second=%d",!state[8],state[8]==(DWORD)second);
}

static void construct(HMODULE self, DWORD system) {
  DWORD *state, *obj, *cls, *previous, proc, result, saved, after, i;
  state=((DWORD *(WINAPI *)(void))fn(1168))();
  previous=(DWORD *)state[4168/4];
  proc=fn(342);
  if (!proc || !fn(823) || !fn(1828) || !fn(1799) || !previous) ExitProcess(3);
  obj=((DWORD *(__cdecl *)(DWORD))fn(823))(64);
  if (!obj) ExitProcess(4);
  allocated=(DWORD)obj;
  for (i=0;i<16;i++) obj[i]=0x12345678;
  __asm {
    mov saved,esp
    push system
    lea eax,ext
    push eax
    mov ecx,obj
    call proc
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  line("system=%d self=%d cleaned=%d",system,result==(DWORD)obj,saved==after);
  for (i=0;i<16;i++) {
    DWORD v=obj[i];
    if (v==(DWORD)self) line("%d=module",4*i);
    else if (v==(DWORD)ext.resource) line("%d=resource",4*i);
    else if (v==(DWORD)state) line("%d=state",4*i);
    else if (v==(DWORD)second) line("%d=second",4*i);
    else if (v==0x12345678) line("%d=unchanged",4*i);
    else if (v<=64) line("%d=%d",4*i,v);
    else line("%d=other",4*i);
  }
  line("head=%d link offset=%d previous=%d",
       state[4168/4]==(DWORD)obj,state[4172/4],obj[15]==(DWORD)previous);
  __asm {
    mov ecx,obj
    mov eax,[ecx]
    call dword ptr [eax]
    mov cls,eax
  }
  line("runtime=%s size=%d schema=%u create=%d next=%d",cls[0],cls[1],
       cls[2],!!cls[3],!!cls[5]);
  line("class 1828=%d",fn(1828)==(DWORD)cls);
  line("base target=%d",((DWORD (*)(void))cls[4])()==fn(1799));
  line("next module=mfc %d first %d same table=%d",
       previous[8]==(DWORD)mfc,
       previous[8]==(DWORD)GetModuleHandleA("EMPTY.DLL"),
       previous[0]==obj[0]);
  if (previous[8]==(DWORD)mfc) {
    DWORD *record=(DWORD *)previous[10];
    DWORD seen=0;
    for (i=0;i<64 && record;i++,record=(DWORD *)record[5]) {
      if ((DWORD)record==fn(1870)) seen=10*seen+1;
      if ((DWORD)record==fn(1872)) seen=10*seen+2;
    }
    line("serial order (array=1 list=2)=%d",seen);
    line("MFC resource=%d class list=%d factories=%d system=%d tail=%d",
         previous[9]==(DWORD)mfc,!!previous[10],!!previous[12],
         previous[14],!previous[15]);
  }
  line("source stays=%d",ext.classes==
       (self==GetModuleHandleA("CLASS.DLL")?second:NULL));
}

static DWORD finish(DWORD all_libraries) {
  DWORD proc=fn(1253),saved,after,error;
  if (!proc) ExitProcess(12);
  SetLastError(4242);
  __asm {
    mov saved,esp
    push all_libraries
    lea eax,ext
    push eax
    call proc
    mov after,esp
  }
  error=GetLastError();
  if (saved!=after) ExitProcess(13);
  return error;
}

static void terminate(HMODULE self) {
  DWORD *state=((DWORD *(WINAPI *)(void))fn(1168))();
  DWORD error,head=state[4168/4];
  DWORD all_libraries=self==GetModuleHandleA("EMPTY.DLL")?2:0;
  DWORD *links[8],count=0,i;
  HMODULE resource=ext.resource;
  DWORD *classes=ext.classes;
  DWORD *node,control,replacement,other;
  DWORD (__cdecl *allocate)(DWORD)=(void *)fn(823);
  void (__cdecl *release)(DWORD)=(void *)fn(825);
  if (!allocate || !release) ExitProcess(12);
  if (!head) {
    error=finish(0);
    line("empty cleanup last=%u empty=%d",error,!state[4168/4]);
    return;
  }
  control=allocate(64);
  if (!control) ExitProcess(16);
  error=finish(all_libraries);
  replacement=allocate(64);
  other=allocate(64);
  if (!replacement || !other) ExitProcess(17);
  line("control distinct=%d slot reused in pair=%d",
       control!=allocated,replacement==allocated || other==allocated);
  release(other);
  release(replacement);
  release(control);
  line("term all=%d cleaned=1 initialized=%d last=%u",
       all_libraries,ext.initialized,error);
  line("module=self %d null=%d resource=same %d null=%d",
       ext.module==self,!ext.module,ext.resource==resource,!ext.resource);
  line("classes=same %d null=%d factories=null %d",
       ext.classes==classes,!ext.classes,!ext.factories);
  node=(DWORD *)state[4168/4];
  line("list empty=%d",!node);
  while (node) {
    if (count>=8) ExitProcess(20);
    links[count++]=node;
    line("remaining mfc=%d own=%d class=%d empty=%d",
         node[8]==(DWORD)mfc,node[8]==(DWORD)self,
         node[8]==(DWORD)GetModuleHandleA("CLASS.DLL"),
         node[8]==(DWORD)GetModuleHandleA("EMPTY.DLL"));
    node=(DWORD *)node[15];
  }
  if (!all_libraries) {
    error=finish(0);
    node=(DWORD *)state[4168/4];
    for (i=0;i<count && node==links[i];i++) node=(DWORD *)node[15];
    line("repeat last=%u same chain=%d length=%u",
         error,i==count && !node,count);
  }
}

BOOL WINAPI entry(HINSTANCE self,DWORD why,LPVOID unused) {
  if (why==DLL_PROCESS_ATTACH) {
    file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,OPEN_ALWAYS,0,NULL);
    if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
    SetFilePointer(file,0,NULL,FILE_END);
    attach(self,GetModuleHandleA("CLASS.DLL")!=NULL);
    if (GetModuleHandleA("CLASS.DLL"))
      ext.resource=GetModuleHandleA("EMPTY.DLL");
    construct(self,GetModuleHandleA("CLASS.DLL")==NULL);
    if (self==GetModuleHandleA("MIDDLE.DLL")) construct(self,0);
    CloseHandle(file);
  } else if (why==DLL_PROCESS_DETACH && !unused) {
    file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,OPEN_EXISTING,0,NULL);
    if (file==INVALID_HANDLE_VALUE) ExitProcess(14);
    SetFilePointer(file,0,NULL,FILE_END);
    terminate(self);
    CloseHandle(file);
  }
  return TRUE;
}

void start(void) {
  HMODULE one,middle,two;
  if (!LoadLibraryA("MFC42.DLL")) ExitProcess(1);
  one=LoadLibraryA("EMPTY.DLL");
  middle=LoadLibraryA("MIDDLE.DLL");
  two=LoadLibraryA("CLASS.DLL");
  if (!one || !middle || !two) ExitProcess(3);
  if (!FreeLibrary(middle)) ExitProcess(18);
  if (!FreeLibrary(two)) ExitProcess(15);
  middle=LoadLibraryA("MIDDLE.DLL");
  if (!middle || !FreeLibrary(one) || !FreeLibrary(middle)) ExitProcess(19);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,OPEN_EXISTING,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(7);
  SetFilePointer(file,0,NULL,FILE_END);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
