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
  DWORD i, names_found=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==6141) names_found++;
  }
  line("names for 6141=%u",names_found);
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
static DWORD array[5], item[3][5], table;
static DWORD changes;

static void resize(int count, int grow) {
  DWORD proc=fn(6141), saved, after, prev=array[1], i, errors=0;
  DWORD old=array[2], *data;
  __asm {
    mov saved,esp
    push grow
    push count
    lea ecx,array
    call proc
    mov after,esp
    mov esp,saved
  }
  if (saved!=after || array[2]!=count) ExitProcess(3);
  data=(DWORD *)array[1];
  if (count && !data) ExitProcess(4);
  if (array[0]!=table) changes++;
  for (i=0;i<3;i++) {
    DWORD *p=item[i];
    if (p[0]!=table || p[1] || p[2] || p[3] || p[4]) changes++;
  }
  for (i=0;i<array[2];i++) {
    DWORD expected=(DWORD)item[i%3];
    if (data[i]!=(i<old?expected:0)) errors++;
    data[i]=expected;
  }
  line("size=%u grow=%d capacity=%u step=%u data=%s errors=%u",
       count,grow,array[3],array[4],!data?"null":
       prev==array[1]?"same":"new",errors);
}

void start(void) {
  char path[MAX_PATH];
  int i;
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !fn(414) || !fn(713) || !fn(6141)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  if (!GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(5);
  line("%s",path);
  check_names();
  for (i=0;i<3;i++) invoke(fn(414),item[i]);
  invoke(fn(414),array);
  table=array[0];
  resize(0,-1);
  resize(1,-1);
  resize(2,-1);
  resize(5,-1);
  resize(2,-1);
  resize(4,-1);
  resize(4,7);
  resize(6,-1);
  resize(20,-1);
  resize(0,-1);
  resize(3,-1);
  resize(4,-1);
  resize(0,0);
  resize(39,-1);
  resize(40,-1);
  resize(44,-1);
  resize(0,-1);
  resize(80,-1);
  resize(81,-1);
  resize(89,-1);
  resize(91,-1);
  resize(9152,-1);
  resize(9153,-1);
  resize(0,8);
  resize(2,-1);
  resize(100,-1);
  resize(3,-1);
  resize(101,0);
  resize(0,-1);
  resize(64,-1);
  {
    typedef DWORD (__cdecl *Allocate)(DWORD);
    Allocate allocate=(Allocate)fn(823);
    DWORD address=array[1],second,third;
    if (!allocate) ExitProcess(6);
    second=allocate(256);
    resize(128,-1);
    third=allocate(256);
    line("growth other live=%d released=%d",second && second!=address,
         third==address);
    address=array[1];
    second=allocate(512);
    resize(0,-1);
    third=allocate(512);
    line("clear other live=%d released=%d",second && second!=address,
         third==address);
  }
  invoke(fn(713),array);
  line("array table or element field changes=%u",changes);
  for (i=0;i<3;i++) invoke(fn(713),item[i]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
