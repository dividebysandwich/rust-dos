/* The same dialog with an EXE and a DLL of different versions. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
#ifdef _WIN32
#pragma pack(push,2)
static struct {
    DLGTEMPLATE header;
    WORD menu, cls, title, size;
    WCHAR face[32];
} spec = {{WS_POPUP|WS_CAPTION|DS_SETFONT,0,0,10,10,227,174},
          0,0,0,8,L"Helv"};
#ifdef EXTRA
static struct {
    WORD ver,mark;
    DWORD help,ex,style;
    WORD count,x,y,w,h,menu,cls,title,size,weight;
    BYTE italic,charset;
    WCHAR face[32];
} ext = {1,65535,0,0,WS_POPUP|WS_CAPTION|DS_SETFONT,0,10,10,227,174,
         0,0,0,8,400,0,204,L"Arial Cyr"};
#endif
#pragma pack(pop)
#else
#pragma pack(push,1)
static struct {
    DWORD style;
    BYTE count;
    WORD x,y,w,h;
    BYTE menu,cls,caption;
    WORD size;
    char face[32];
} spec = {WS_POPUP|WS_CAPTION|DS_SETFONT,0,10,10,227,174,
          0,0,0,8,"Helv"};
#pragma pack(pop)
#endif

static void describe(HDC dc, const char *label, HFONT f)
{
    LOGFONT lf;
    HFONT old;
    TEXTMETRIC m;
    SIZE one, two, many;
    char name[64];
    char letters[]="ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    GetObject(f,sizeof(lf),&lf);
    old=SelectObject(dc,f);
    GetTextMetrics(dc,&m);
    GetTextFace(dc,sizeof(name),name);
    GetTextExtentPoint(dc,"A",1,&one);
    GetTextExtentPoint(dc,"AA",2,&two);
    GetTextExtentPoint(dc,letters,52,&many);
    fprintf(out,"%s lf=%s,%d,%d,%u,%u,%u,%u,%u,%u face=%s,%d,%u,%u",
            label,lf.lfFaceName,lf.lfHeight,lf.lfWeight,lf.lfCharSet,
            lf.lfOutPrecision,lf.lfClipPrecision,lf.lfQuality,
            lf.lfPitchAndFamily,lf.lfItalic,name,m.tmWeight,
            m.tmItalic,m.tmCharSet);
    fprintf(out," overhang=%d point=%d,%d,%d",m.tmOverhang,
            one.cx,two.cx,many.cx);
#ifndef _WIN32
    fprintf(out," extent=%u,%u,%u",LOWORD(GetTextExtent(dc,"A",1)),
            LOWORD(GetTextExtent(dc,"AA",2)),LOWORD(GetTextExtent(dc,letters,52)));
#endif
    fprintf(out," stock=%s\n",f==GetStockObject(SYSTEM_FONT) ? "system" :
            f==GetStockObject(17) ? "gui" : "other");
    SelectObject(dc,old);
}

#ifdef _WIN32
static BOOL CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp)
#else
BOOL FAR PASCAL __export dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp)
#endif
{
    return FALSE;
}

static void check(HINSTANCE instance, DLGPROC proc, char *label, char *name)
{
    int i;
    HWND dlg;
    RECT r;
    HDC dc;
    for(i=0;name[i];i++) spec.face[i]=name[i];
    spec.face[i]=0;
#ifdef EXTRA
    if(!strcmp(label,"extended")){
        for(i=0;name[i];i++) ext.face[i]=name[i];
        ext.face[i]=0;
        dlg=CreateDialogIndirect(instance,(void FAR *)&ext,0,proc);
    } else
#endif
    dlg=CreateDialogIndirect(instance,(void FAR *)&spec,0,proc);
    if (!dlg) {fprintf(out,"%s failed\n",label);return;}
    SetRect(&r,0,0,158,25);
    MapDialogRect(dlg,&r);
    fprintf(out,"%s %dx%d ",label,r.right,r.bottom);
    dc=GetDC(dlg);
    describe(dc,name,(HFONT)SendMessage(dlg,WM_GETFONT,0,0));
    ReleaseDC(dlg,dc);
    DestroyWindow(dlg);
}

int PASCAL WinMain(HINSTANCE inst,HINSTANCE prev,LPSTR cmd,int show)
{
#ifdef EXTRA
    HINSTANCE dll=LoadLibraryEx("C:\\TYPE\\OTHER.DLL",0,LOAD_LIBRARY_AS_DATAFILE);
    DWORD error=GetLastError();
    static struct { char *name; BYTE charset; } choices[]={
        {"Arial Cyr",204},{"Arial",204},{"Arial CE",238},{"Arial Greek",161},
        {"Arial Tur",162},{"Arial Baltic",186},{"Times New Roman Cyr",204},
        {"Courier New Cyr",204},{"Arial Cyr",1}
    };
#else
    HINSTANCE dll=LoadLibrary("C:\\TYPE\\OTHER.DLL");
#endif
    HDC dc=CreateCompatibleDC(0);
    HFONT f;
    int i;
    static struct {char *face; int weight,italic;} direct[]={
        {"MS Sans Serif",400,0},{"MS Sans Serif",700,0},
        {"MS Sans Serif",300,1},{"Arial",300,0},{"Arial",700,1},
        {"Arial",900,1},{"System",400,1},{"Arial Cyr",400,0}
    };
#ifdef _WIN32
    DLGPROC proc=dialog;
#else
    DLGPROC proc=(DLGPROC)MakeProcInstance((FARPROC)dialog,inst);
#endif
    out=fopen("C:\\TYPE\\RESULT.TXT","wt");
    check(inst,proc,"exe","Helv");
    if((UINT)dll>32){
        check(dll,proc,"dll","Helv");
        FreeLibrary(dll);
    }
#ifdef EXTRA
    else fprintf(out,"datafile failed error=%lu\n",error);
    dll=LoadLibrary("C:\\TYPE\\OTHER.DLL");
    if (dll){
        check(dll,proc,"normal", "Helv");
        FreeLibrary(dll);
    } else fprintf(out,"normal load failed\n");
    for(i=0;i<sizeof(choices)/sizeof(choices[0]);i++){
        char *name=choices[i].name;
        ext.charset=choices[i].charset;
        check(inst,proc,"extended",name);
        f=CreateFont(-11,0,0,0,400,0,0,0,ext.charset,0,0,0,0,name);
        describe(dc,"direct",f);
        DeleteObject(f);
    }
#else
    else fprintf(out,"DLL load failed\n");
    check(inst,proc,"exe","Arial Cyr");
    describe(dc,"stock",GetStockObject(SYSTEM_FONT));
    for(i=0;i<sizeof(direct)/sizeof(direct[0]);i++){
        f=CreateFont(direct[i].weight==900?-16:-11,0,0,0,direct[i].weight,
                     direct[i].italic,0,0,0,0,0,0,0,direct[i].face);
        describe(dc,"direct",f);
        DeleteObject(f);
    }
#endif
    DeleteDC(dc);
    fprintf(out,"done\n");
    fclose(out);
#ifndef _WIN32
    FreeProcInstance((FARPROC)proc);
#endif
    return 0;
}
