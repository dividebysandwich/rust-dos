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
static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i, ctor=0, dtor=0, size=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==559) ctor++;
    if (ord==812) dtor++;
    if (ord==6144) size++;
  }
  line("names ctor=%u dtor=%u resize=%u",ctor,dtor,size);
}
static DWORD invoke(DWORD proc, DWORD *obj) {
  DWORD result, saved, after;
  __asm {
    mov saved, esp
    mov ecx, obj
    call proc
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  if (saved!=after) ExitProcess(8);
  return result;
}
static void describe(DWORD *info) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  DWORD *functions=(DWORD *)(base+exports->AddressOfFunctions);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i,j,count=0;
  for (i=0;i<exports->NumberOfFunctions;i++) {
    if (base+functions[i]!=(BYTE *)info) continue;
    for (j=0;j<exports->NumberOfNames;j++) if (names[j]==i) count++;
    line("descriptor ordinal=%u names=%u",i+exports->Base,count);
  }
  line("base object=%d",info[4] && invoke(info[4],NULL)==fn(1871));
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
  if (saved!=after) ExitProcess(8);
  return result;
}
static DWORD *allocate(DWORD bytes) {
  DWORD *p=((DWORD *(__cdecl *)(DWORD))fn(823))(bytes);
  if (!p) ExitProcess(4);
  return p;
}
static void release(DWORD *p) {
  ((void (__cdecl *)(DWORD *))fn(825))(p);
}
static void resize(DWORD *obj,int count,int growth) {
  DWORD proc=fn(6144),saved,after,i,errors=0;
  DWORD old=obj[2],previous=obj[1],table=obj[0],*data;
  __asm {
    mov saved,esp
    push growth
    push count
    mov ecx,obj
    call proc
    mov after,esp
  }
  if (saved!=after || obj[2]!=count || (count && !obj[1])) ExitProcess(7);
  data=(DWORD *)obj[1];
  for (i=0;i<obj[2];i++) {
    DWORD value=0x80010000+i;
    if (data[i]!=(i<old?value:0)) errors++;
    data[i]=value;
  }
  line("size=%u step=%u capacity=%u data=%s errors=%u table=%d",
       count,obj[4],obj[3],!data?"null":obj[1]==previous?"same":"new",
       errors,table==obj[0]);
}

static DWORD final_table;
static void destroy(int flag) {
  DWORD *obj=allocate(20),*control=allocate(20),*data,*next,*again;
  DWORD result;
  invoke(fn(559),obj);
  resize(obj,64,-1);
  data=(DWORD *)obj[1];
  result=with_arg(((DWORD *)obj[0])[1],obj,flag);
  next=allocate(256);
  again=allocate(20);
  line("flag=%d self=%d control=%d buffer reuse=%d object reuse=%d",
       flag,result==(DWORD)obj,control!=obj,data==next,again==obj);
  if (!flag) {
    line("final table=%d data=%d size=%u capacity=%u step=%u",
         obj[0]==final_table,obj[1]==(DWORD)data,obj[2],obj[3],obj[4]);
    release(obj);
  }
  release(next);
  release(again);
  release(control);
}

void start(void) {
  DWORD obj[5],second[5],ref[5],i,table,*info,kind,old,control,result;
  char path[MAX_PATH];
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  check_names();
  for (i=0;i<5;i++) obj[i]=0x12345678;
  result=invoke(fn(559),obj);
  table=obj[0];
  invoke(fn(559),second);
  line("self=%d shared table=%d empty=%d",result==(DWORD)obj,table==second[0],
       !obj[1] && !obj[2] && !obj[3] && !obj[4]);
  kind=fn(4083);
  info=(DWORD *)invoke(*(DWORD *)table,obj);
  line("class=%s size=%u schema=%u factory=%d",
       (char *)info[0],info[1],info[2],!!info[3]);
  describe(info);
  line("kind self=%d object=%d other=%d next=%d",
       with_arg(kind,obj,(DWORD)info),with_arg(kind,obj,fn(1871)),
       with_arg(kind,obj,fn(1870)),!!info[5]);
  resize(obj,0,-1);
  resize(obj,1,-1);
  resize(obj,2,-1);
  resize(obj,1,-1);
  resize(obj,2,-1);
  resize(obj,2,7);
  resize(obj,6,-1);
  resize(obj,0,-1);
  resize(obj,80,0);
  resize(obj,81,-1);
  resize(obj,0,-1);
  resize(obj,100,0);
  resize(obj,3,-1);
  resize(obj,101,-1);
  resize(obj,9200,-1);
  resize(obj,9201,-1);
  resize(obj,0,0);
  resize(obj,64,-1);
  old=obj[1];
  control=(DWORD)allocate(256);
  resize(obj,128,-1);
  line("growth control=%d reused=%d",control!=old,(DWORD)allocate(256)==old);
  old=obj[1];
  control=(DWORD)allocate(512);
  resize(obj,0,-1);
  line("clear control=%d reused=%d",control!=old,(DWORD)allocate(512)==old);
  invoke(fn(812),obj);
  final_table=obj[0];
  invoke(fn(414),ref);
  if (second[0]==ref[0] || invoke(*(DWORD *)second[0],second)!=fn(1943) ||
      invoke(*(DWORD *)ref[0],ref)!=fn(1870)) ExitProcess(9);
  line("live arrays: distinct tables, uint=1943 object=1870");
  invoke(fn(713),ref);
  line("same final table as CObArray=%d",obj[0]==ref[0]);
  resize(second,64,3);
  old=second[1];
  control=(DWORD)allocate(256);
  invoke(fn(812),second);
  line("dtor control=%d reused=%d final table=%d",control!=old,
       (DWORD)allocate(256)==old,second[0]==final_table);
  line("data=%d size=%u capacity=%u step=%u",
       second[1]==old,second[2],second[3],second[4]);
  destroy(0);
  destroy(1);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
