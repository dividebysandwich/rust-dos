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
static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i, ctor=0, dtor=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==414) ctor++;
    if (ord==713) dtor++;
  }
  line("names ctor=%u dtor=%u",ctor,dtor);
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
  if (saved!=after) line("unbalanced");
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
  if (saved!=after) line("unbalanced");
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
static void populated(DWORD *info,DWORD flag,DWORD *element) {
  DWORD *obj=(DWORD *)invoke(info[3],NULL);
  DWORD *control=(DWORD *)invoke(info[3],NULL);
  DWORD *data=allocate(256), *spare=allocate(256), *next, *again;
  DWORD destroy, result, table=element[0];
  if (!obj || !control) ExitProcess(5);
  destroy=((DWORD *)obj[0])[1];
  data[0]=(DWORD)element;
  obj[1]=(DWORD)data;
  obj[2]=1;
  obj[3]=64;
  result=with_arg(destroy,obj,flag);
  next=allocate(256);
  again=(DWORD *)invoke(info[3],NULL);
  if (!again) ExitProcess(6);
  line("flag=%u self=%d controls distinct=%d buffer reused=%d object reused=%d",
       flag,result==(DWORD)obj,control!=obj && spare!=data,next==data,
       again==obj);
  line("element unchanged=%d",element[0]==table);
  if (!flag) {
    line("retained fields=%d",obj[1]==(DWORD)data && obj[2]==1 &&
         obj[3]==64 && !obj[4]);
    release(obj);
  }
  release(next);
  release(spare);
  with_arg(destroy,control,1);
  with_arg(destroy,again,1);
}
static void verify_class(DWORD *info,DWORD *obj) {
  DWORD *direct=(DWORD *)invoke(info[3],NULL);
  DWORD kind=fn(4083);
  if (!direct || !kind) ExitProcess(7);
  line("direct table=%d fields empty=%d",direct[0]==obj[0],
       !direct[1] && !direct[2] && !direct[3] && !direct[4]);
  line("kind array=%d object=%d list=%d",
       with_arg(kind,obj,(DWORD)info),with_arg(kind,obj,fn(1871)),
       with_arg(kind,obj,fn(1872)));
  with_arg(((DWORD *)direct[0])[1],direct,1);
  populated(info,0,obj);
  populated(info,1,obj);
}
static void compare_tables(DWORD final) {
  DWORD ob[64], ptr[64];
  with_arg(fn(415),ob,10);
  with_arg(fn(501),ptr,10);
  invoke(fn(715),ob);
  invoke(fn(773),ptr);
  line("final same as object list=%d pointer list=%d",
       ob[0]==final,ptr[0]==final);
}
static DWORD a[64], b[64];
void start(void) {
  DWORD i, result, table, ctor, dtor;
  DWORD *info, *other;
  char path[MAX_PATH];
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  check_names();
  ctor=fn(414);
  dtor=fn(713);
  if (!ctor || !dtor) ExitProcess(2);
  for (i=0;i<64;i++) a[i]=0x12345678;
  result=invoke(ctor,a);
  table=a[0];
  invoke(ctor,b);
  line("self=%d shared table=%d",result==(DWORD)a,table==b[0]);
  info=(DWORD *)invoke(*(DWORD *)table,a);
  other=(DWORD *)invoke(*(DWORD *)b[0],b);
  line("class=%s shared=%d size=%u schema=%u factory=%d",
       (char *)info[0],info==other,info[1],info[2],!!info[3]);
  for (i=1;i<64;i++) {
    if (a[i]!=0x12345678) line("offset=%u zero=%d",i*4,!a[i]);
  }
  describe(info);
  verify_class(info,a);
  other=(DWORD *)invoke(fn(2233),info);
  line("factory created=%d shared table=%d empty=%d",
       !!other,other && other[0]==table,other && !other[1] &&
       !other[2] && !other[3] && !other[4]);
  if (other) {
    DWORD destroy=((DWORD *)table)[1];
    DWORD *again, *control=(DWORD *)invoke(fn(2233),info);
    __asm {
      mov ecx, other
      push 1
      call destroy
    }
    again=(DWORD *)invoke(fn(2233),info);
    line("factory control distinct=%d destroyed slot reused=%d",
         control && control!=other,again==other);
    __asm {
      mov ecx, control
      push 1
      call destroy
      mov ecx, again
      push 1
      call destroy
    }
  }
  result=((DWORD (__cdecl *)(DWORD))fn(823))(8);
  if (!result) ExitProcess(3);
  ((DWORD *)result)[0]=(DWORD)b;
  ((DWORD *)result)[1]=0;
  a[1]=result;
  a[2]=1;
  a[3]=2;
  a[4]=7;
  i=((DWORD (__cdecl *)(DWORD))fn(823))(8);
  invoke(dtor,a);
  other=(DWORD *)((DWORD (__cdecl *)(DWORD))fn(823))(8);
  line("buffer control distinct=%d destroyed slot reused=%d",
       i && i!=result,(DWORD)other==result);
  ((void (__cdecl *)(DWORD))fn(825))(i);
  ((void (__cdecl *)(DWORD))fn(825))((DWORD)other);
  line("element untouched=%d",b[0]==table);
  line("destroy changed=%d nonzero=%d empty=%d growth retained=%d",
       a[0]!=table,!!a[0],!a[1] && !a[2] && !a[3],a[4]==7);
  line("data retained=%d count retained=%d capacity retained=%d",
       a[1]==result,a[2]==1,a[3]==2);
  invoke(dtor,b);
  compare_tables(a[0]);
  line("destroy shared=%d",a[0]==b[0]);
  invoke(ctor,b);
  __asm {
    mov ecx, offset b
    mov edx, table
    push 0
    call dword ptr [edx+4]
    mov result,eax
  }
  line("scalar retained=%d table changed=%d",result==(DWORD)b,b[0]==a[0]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
