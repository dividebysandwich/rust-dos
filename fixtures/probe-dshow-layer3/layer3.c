/* DirectShow Layer-3 decoder between two pins of the program's own.
 * TONE.MP3 is tests/common/cdimage/audio/tone.mp3. */
#define COBJMACROS
#include <windows.h>
#include <dshow.h>
#include <mmreg.h>

void *memcpy(void *dst,const void *src,size_t n)
{
    while (n--) ((BYTE*)dst)[n]=((const BYTE*)src)[n];
    return dst;
}
void *memset(void *dst,int c,size_t n)
{
    while (n--) ((BYTE*)dst)[n]=(BYTE)c;
    return dst;
}
int memcmp(const void *a,const void *b,size_t n)
{
    while (n--) if (((BYTE*)a)[n]!=((BYTE*)b)[n]) return 1;
    return 0;
}

static const GUID decoder = {0x38be3000,0xdbf4,0x11d0,
                             {0x86,0x0e,0,0xa0,0x24,0xcf,0xef,0x6d}};
int _fltused;
static HANDLE log_file;
static IPin source, sink;
static IMemInputPin renderer;
static IMemAllocator *output;
static BYTE data[20000];
static int samples, audible, refusal, notices, reject, lastsize;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list ap;
    va_start(ap,fmt);
    n=wvsprintfA(line,fmt,ap);
    va_end(ap);
    WriteFile(log_file,line,n,&n,NULL);
    FlushFileBuffers(log_file);
}
#define check(label, expr) put(label " %08X\r\n",(expr))

static HRESULT WINAPI qi(void *self, REFIID iid, void **out)
{
    *out=NULL;
    if (IsEqualIID(iid,&IID_IUnknown) || IsEqualIID(iid,&IID_IPin))
        *out=self==&source ? &source : &sink;
    if (refusal!=5 && self!=&source && IsEqualIID(iid,&IID_IMemInputPin)) *out=&renderer;
    return *out ? S_OK : E_NOINTERFACE;
}
static ULONG WINAPI ref(void *self) { return 2; }
static HRESULT WINAPI direction(IPin *p, PIN_DIRECTION *d)
{
    *d=p==&source ? PINDIR_OUTPUT : PINDIR_INPUT;
    return S_OK;
}
static HRESULT WINAPI sink_accept(IPin *p, IPin *peer, const AM_MEDIA_TYPE *t)
{
    WAVEFORMATEX *w=(WAVEFORMATEX*)t->pbFormat;
    if(!w) return E_FAIL;
    put("sink connect %x/%x/%x %d/%d/%d cb %d wave %x %d %d %d %d %d\r\n",
        t->majortype.Data1,t->subtype.Data1,t->formattype.Data1,
        t->bFixedSizeSamples,t->bTemporalCompression,t->lSampleSize,t->cbFormat,
        w->wFormatTag,w->nChannels,w->nSamplesPerSec,w->nAvgBytesPerSec,
        w->nBlockAlign,w->wBitsPerSample);
    return S_OK;
}
static HRESULT WINAPI types(IPin *p,IEnumMediaTypes **out)
{
    *out=NULL;
    return E_NOTIMPL;
}
static HRESULT WINAPI disconnect(IPin *p) { put("disconnect\r\n"); return S_OK; }
static HRESULT WINAPI eos(IPin *p) { put("sink eos\r\n"); return S_OK; }
static HRESULT WINAPI begin(IPin *p) { put("sink begin\r\n"); return S_OK; }
static HRESULT WINAPI end(IPin *p) { put("sink end\r\n"); return S_OK; }
static HRESULT WINAPI segment(IPin *p, REFERENCE_TIME a, REFERENCE_TIME b, double rate)
{
    put("sink segment %d %d\r\n",(int)a,(int)b);
    return S_OK;
}
static IMemAllocator custom;
static int mode;
static HRESULT WINAPI setprops(IMemAllocator *p,ALLOCATOR_PROPERTIES *want,ALLOCATOR_PROPERTIES *got)
{
    ALLOCATOR_PROPERTIES request=*want;
    if(mode==10) request.cbBuffer=9216;
    if(mode==11) request.cbBuffer=65536;
    if(mode==12) request.cBuffers=20;
    if(mode==13) request.cbAlign=4;
    if(mode==14) request.cbPrefix=8;
    if(mode==6) request.cbBuffer=256;
    if(mode==7) request.cBuffers=1;
    {
        HRESULT hr=IMemAllocator_SetProperties(output,&request,got);
        put("properties %d %d requested %d %d actual %d %d hr %08X\r\n",
            mode,p==&custom,want->cBuffers,want->cbBuffer,got->cBuffers,got->cbBuffer,hr);
        return hr;
    }
}
static HRESULT WINAPI getprops(IMemAllocator *p,ALLOCATOR_PROPERTIES *got)
{
    return IMemAllocator_GetProperties(output,got);
}
static HRESULT WINAPI commit(IMemAllocator *p)
{
    HRESULT hr=mode==8?E_FAIL:IMemAllocator_Commit(output);
    put("custom commit %d %08X\r\n",mode,hr);
    return hr;
}
static HRESULT WINAPI decommit(IMemAllocator *p)
{
    HRESULT hr=IMemAllocator_Decommit(output);
    if(mode==9) hr=E_FAIL;
    put("custom decommit %d %08X\r\n",mode,hr);
    return hr;
}
static HRESULT WINAPI buffer(IMemAllocator *p,IMediaSample **s,
    REFERENCE_TIME *a,REFERENCE_TIME *b,DWORD flags)
{
    return IMemAllocator_GetBuffer(output,s,a,b,flags);
}
static HRESULT WINAPI giveback(IMemAllocator *p,IMediaSample *s)
{
    return IMemAllocator_ReleaseBuffer(output,s);
}
static IMemAllocatorVtbl alloc_methods={
    (void*)qi,(void*)ref,(void*)ref,setprops,getprops,commit,decommit,buffer,giveback
};
static HRESULT WINAPI get(IMemInputPin *p,IMemAllocator **out)
{
    put("get allocator\r\n");
    if(refusal==1){*out=NULL;return VFW_E_NO_ALLOCATOR;}
    if(mode) {
        custom.lpVtbl=&alloc_methods;
        *out=&custom;
        return S_OK;
    }
    *out=output;
    IMemAllocator_AddRef(output);
    return S_OK;
}
static HRESULT WINAPI requirements(IMemInputPin *p,ALLOCATOR_PROPERTIES *prop)
{
    put("requirements\r\n");
    if(refusal==4) {
        prop->cBuffers=20;
        prop->cbBuffer=8192;
        prop->cbAlign=4;
        prop->cbPrefix=8;
        return S_OK;
    }
    return E_NOTIMPL;
}
static HRESULT WINAPI notify(IMemInputPin *p,IMemAllocator *a,BOOL ro)
{
    ALLOCATOR_PROPERTIES actual;
    IMemAllocator_GetProperties(a,&actual);
    put("allocator %d ro %d count %d size %d align %d prefix %d\r\n",
        a==output,ro,actual.cBuffers,actual.cbBuffer,actual.cbAlign,actual.cbPrefix);
    if(mode) put("notify custom %d\r\n",a==&custom);
    notices++;
    if (refusal==2 && a==output) return E_FAIL;
    if (refusal==3) return E_FAIL;
    return S_OK;
}
static HRESULT WINAPI receive(IMemInputPin *p,IMediaSample *s)
{
    REFERENCE_TIME a=-1,b=-1;
    BYTE *data;
    int i, size=lastsize=IMediaSample_GetActualDataLength(s);
    HRESULT hr=IMediaSample_GetTime(s,&a,&b);
    IMediaSample_GetPointer(s,&data);
    for(i=0;i<size;i++) if (data[i]) { audible++; break; }
    if (samples++ < 3)
        put("sample %d time %x %d %d sync %d preroll %d disc %d\r\n",
            size,hr,(int)a,(int)b,IMediaSample_IsSyncPoint(s),
            IMediaSample_IsPreroll(s),IMediaSample_IsDiscontinuity(s));
    return reject ? E_FAIL : S_OK;
}
static IPinVtbl pin_methods={
    (void*)qi,(void*)ref,(void*)ref,NULL,sink_accept,disconnect,NULL,NULL,
    NULL,direction,NULL,NULL,types,NULL,eos,begin,end,segment
};
static IMemInputPinVtbl methods={
    (void*)qi,(void*)ref,(void*)ref,get,notify,requirements,receive
};

static void formats(IPin *pin)
{
    IEnumMediaTypes *e=NULL;
    AM_MEDIA_TYPE *t;
    HRESULT hr;
    ULONG n;
    check("types",IPin_EnumMediaTypes(pin,&e));
    if(!e) return;
    while ((hr=IEnumMediaTypes_Next(e,1,&t,&n))==0) {
        WAVEFORMATEX *w=(WAVEFORMATEX*)t->pbFormat;
        put("type %x/%x/%x %d/%d/%d cb %d rate %d ch %d bits %d\r\n",
            t->majortype.Data1,t->subtype.Data1,t->formattype.Data1,
            t->bFixedSizeSamples,t->bTemporalCompression,t->lSampleSize,
            t->cbFormat,w?w->nSamplesPerSec:0,w?w->nChannels:0,w?w->wBitsPerSample:0);
        CoTaskMemFree(t->pbFormat);
        CoTaskMemFree(t);
    }
    check("end types",hr);
    IEnumMediaTypes_Release(e);
}

static void pins(IBaseFilter *f)
{
    IEnumPins *e=NULL,*copy=NULL;
    IPin *p=NULL;
    PIN_INFO info;
    LPWSTR id;
    FILTER_INFO fi;
    GUID id_class;
    FILTER_STATE state;
    IReferenceClock *clock=NULL;
    ULONG n;
    check("class",IBaseFilter_GetClassID(f,&id_class));
    put("matching %d\r\n",IsEqualGUID(&id_class,&decoder));
    check("filter info",IBaseFilter_QueryFilterInfo(f,&fi));
    put("name length %d graph %d\r\n",lstrlenW(fi.achName),!!fi.pGraph);
    check("state",IBaseFilter_GetState(f,0,&state));
    put("initial state %d\r\n",state);
    check("clock",IBaseFilter_GetSyncSource(f,&clock));
    put("clock present %d\r\n",!!clock);
    check("pins",IBaseFilter_EnumPins(f,&e));
    if(!e) return;
    check("skip",IEnumPins_Skip(e,1));
    check("copy",IEnumPins_Clone(e,&copy));
    if(copy) {
        PIN_DIRECTION dir;
        check("copy next",IEnumPins_Next(copy,1,&p,&n));
        if(p) {
            IPin_QueryDirection(p,&dir);
            put("copy direction %d\r\n",dir);
            IPin_Release(p);
        }
        IEnumPins_Release(copy);
    }
    check("reset",IEnumPins_Reset(e));
    while(IEnumPins_Next(e,1,&p,&n)==S_OK) {
        IPin *other=NULL;
        PIN_DIRECTION dir;
        check("id",IPin_QueryId(p,&id));
        check("info",IPin_QueryPinInfo(p,&info));
        check("direction",IPin_QueryDirection(p,&dir));
        put("pin %d same %d filter %d name %d\r\n",dir,dir==info.dir,
            info.pFilter==f,!lstrcmpW(id,info.achName));
        check("connection",IPin_ConnectedTo(p,&other));
        CoTaskMemFree(id);
        if(info.pFilter) IBaseFilter_Release(info.pFilter);
        IPin_Release(p);
    }
    IEnumPins_Release(e);
}

static void offered(IPin *in,AM_MEDIA_TYPE *t)
{
    check("accept",IPin_QueryAccept(in,t));
    check("attach",IPin_ReceiveConnection(in,&source,t));
    check("detach",IPin_Disconnect(in));
}

static void explicit_pcm(IPin *out,AM_MEDIA_TYPE *t)
{
    check("PCM accept",IPin_QueryAccept(out,t));
    check("PCM connect",IPin_Connect(out,&sink,t));
    check("PCM disconnect",IPin_Disconnect(out));
}

static void send_file(IMemInputPin *input,IMediaSample *s,const char *name)
{
    HANDLE file;
    DWORD size=0;
    BYTE *buf;
    samples=audible=lastsize=0;
    IMediaSample_GetPointer(s,&buf);
    if(name) {
        file=CreateFileA(name,GENERIC_READ,FILE_SHARE_READ,NULL,OPEN_EXISTING,0,NULL);
        ReadFile(file,buf,IMediaSample_GetSize(s),&size,NULL);
        CloseHandle(file);
    } else {
        size=1024;
        ZeroMemory(buf,size);
    }
    IMediaSample_SetActualDataLength(s,size);
    check("receive",IMemInputPin_Receive(input,s));
    put("length %d samples %d audible %d last %d\r\n",size,samples,audible>0,lastsize);
}

static void probe(void)
{
    IBaseFilter *f=NULL;
    IPin *in=NULL,*out=NULL,*bad=NULL;
    IMemInputPin *input=NULL;
    IMemAllocator *a=NULL;
    IMediaSample *s=NULL;
    ALLOCATOR_PROPERTIES want={2,10000,1,0},got;
    MPEGLAYER3WAVEFORMAT wave;
    AM_MEDIA_TYPE t;
    BYTE *buf;
    DWORD size=0;
    HANDLE file;
    int i;
    REFERENCE_TIME start=1000000,stop=3000000;
    HRESULT hr;
    source.lpVtbl=sink.lpVtbl=&pin_methods;
    renderer.lpVtbl=&methods;
    check("create",CoCreateInstance(&decoder,NULL,CLSCTX_INPROC_SERVER,
                                    &IID_IBaseFilter,(void**)&f));
    if(!f) return;
    pins(f);
    check("wrong name",IBaseFilter_FindPin(f,L"Input",&bad));
    check("lowercase",IBaseFilter_FindPin(f,L"in",&bad));
    check("In",IBaseFilter_FindPin(f,L"In",&in));
    check("Out",IBaseFilter_FindPin(f,L"Out",&out));
    if(!in || !out) return;
    check("Out memory",IPin_QueryInterface(out,&IID_IMemInputPin,(void**)&input));
    check("In memory",IPin_QueryInterface(in,&IID_IMemInputPin,(void**)&input));
    if(!input) return;
    {
        IUnknown *a=NULL,*b=NULL,*c=NULL,*d=NULL;
        ULONG n=0;
        LPWSTR name=NULL;
        IBaseFilter_QueryInterface(f,&IID_IUnknown,(void**)&a);
        IPin_QueryInterface(in,&IID_IUnknown,(void**)&b);
        IPin_QueryInterface(out,&IID_IUnknown,(void**)&c);
        IMemInputPin_QueryInterface(input,&IID_IUnknown,(void**)&d);
        put("identity f=in %d f=out %d in=out %d in=mem %d\r\n",a==b,a==c,b==c,b==d);
        if(d) IUnknown_Release(d);
        if(c) IUnknown_Release(c);
        if(b) IUnknown_Release(b);
        if(a) IUnknown_Release(a);
        check("internal",IPin_QueryInternalConnections(in,NULL,&n));
        check("vendor",IBaseFilter_QueryVendorInfo(f,&name));
        check("idle eos",IPin_EndOfStream(in));
        check("idle begin",IPin_BeginFlush(in));
        check("idle end",IPin_EndFlush(in));
        check("idle segment",IPin_NewSegment(in,0,100,1.0));
    }
    {
        IReferenceClock *clock=NULL,*back=NULL;
        IFilterGraph *graph=NULL;
        FILTER_INFO info;
        CoCreateInstance(&CLSID_SystemClock,NULL,CLSCTX_INPROC_SERVER,
                         &IID_IReferenceClock,(void**)&clock);
        if(clock) {
            check("set clock",IBaseFilter_SetSyncSource(f,clock));
            check("get clock",IBaseFilter_GetSyncSource(f,&back));
            put("clock same %d\r\n",clock==back);
            if(back) IReferenceClock_Release(back);
            check("clear clock",IBaseFilter_SetSyncSource(f,NULL));
            IReferenceClock_Release(clock);
        }
        CoCreateInstance(&CLSID_FilterGraph,NULL,CLSCTX_INPROC_SERVER,
                         &IID_IFilterGraph,(void**)&graph);
        if(graph) {
            check("join",IBaseFilter_JoinFilterGraph(f,graph,L"Probe"));
            check("joined",IBaseFilter_QueryFilterInfo(f,&info));
            put("same graph %d name %d\r\n",info.pGraph==graph,
                !lstrcmpW(info.achName,L"Probe"));
            if(info.pGraph) IFilterGraph_Release(info.pGraph);
            check("leave",IBaseFilter_JoinFilterGraph(f,NULL,NULL));
            IFilterGraph_Release(graph);
        }
    }
    {
        AM_MEDIA_TYPE pcm={0};
        pcm.majortype=MEDIATYPE_Audio;
        pcm.subtype=MEDIASUBTYPE_PCM;
        check("PCM no source",IPin_QueryAccept(out,&pcm));
    }
    check("can block",IMemInputPin_ReceiveCanBlock(input));
    check("requirements",IMemInputPin_GetAllocatorRequirements(input,&got));
    check("disconnected",IPin_Disconnect(in));
    formats(in);
    formats(out);
    check("early connect",IPin_Connect(out,&sink,NULL));
    ZeroMemory(&wave,sizeof wave);
    ZeroMemory(&t,sizeof t);
    t.majortype=MEDIATYPE_Audio;
    t.subtype=MEDIASUBTYPE_PCM;
    t.formattype=FORMAT_WaveFormatEx;
    t.cbFormat=sizeof wave;
    t.pbFormat=(BYTE*)&wave;
    wave.wfx.wFormatTag=0x55;
    wave.wfx.nChannels=2;
    wave.wfx.nSamplesPerSec=44100;
    wave.wfx.nAvgBytesPerSec=16000;
    wave.wfx.nBlockAlign=1;
    wave.wfx.cbSize=12;
    wave.wID=1;
    wave.nBlockSize=417;
    wave.nFramesPerBlock=1;
    t.majortype=MEDIATYPE_Video;
    check("video",IPin_QueryAccept(in,&t));
    t.majortype=MEDIATYPE_Audio;
    check("PCM subtype",IPin_QueryAccept(in,&t));
    t.subtype.Data1=0x55;
    check("MP3 subtype",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=1;
    check("mono",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=3;
    check("three",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=2;
    wave.wfx.wFormatTag=1;
    check("PCM tag",IPin_QueryAccept(in,&t));
    check("reject",IPin_ReceiveConnection(in,&source,&t));
    wave.wfx.wFormatTag=0x55;
    t.cbFormat=16;
    put("16 "); offered(in,&t);
    t.cbFormat=17;
    put("17 "); offered(in,&t);
    t.cbFormat=18;
    t.formattype=FORMAT_VideoInfo;
    put("format "); offered(in,&t);
    t.formattype=FORMAT_WaveFormatEx;
    t.majortype=MEDIATYPE_Video;
    put("major "); offered(in,&t);
    t.majortype=MEDIATYPE_Audio;
    check("short",IPin_QueryAccept(in,&t));
    t.cbFormat=sizeof wave;
    check("sink as source",IPin_ReceiveConnection(in,&sink,&t));
    check("undo",IPin_Disconnect(in));
    check("accept",IPin_ReceiveConnection(in,&source,&t));
    check("again",IPin_ReceiveConnection(in,&source,&t));
    formats(out);
    check("get",IMemInputPin_GetAllocator(input,&a));
    if(!a) return;
    check("size",IMemAllocator_SetProperties(a,&want,&got));
    check("notify",IMemInputPin_NotifyAllocator(input,a,FALSE));
    check("commit",IMemAllocator_Commit(a));
    CoCreateInstance(&CLSID_MemoryAllocator,NULL,CLSCTX_INPROC_SERVER,
                     &IID_IMemAllocator,(void**)&output);
    {
        IEnumMediaTypes *e=NULL;
        AM_MEDIA_TYPE *pcm=NULL;
        WAVEFORMATEX *w;
        IPin_EnumMediaTypes(out,&e);
        IEnumMediaTypes_Next(e,1,&pcm,NULL);
        IEnumMediaTypes_Release(e);
        if(!pcm) return;
        w=(WAVEFORMATEX*)pcm->pbFormat;
        put("exact "); explicit_pcm(out,pcm);
        {
            AM_MEDIA_TYPE partial={0};
            partial.majortype=MEDIATYPE_Audio;
            partial.subtype=MEDIASUBTYPE_PCM;
            put("partial "); explicit_pcm(out,&partial);
            partial.majortype=GUID_NULL;
            put("wild major "); explicit_pcm(out,&partial);
            partial.majortype=MEDIATYPE_Audio;
            partial.subtype=GUID_NULL;
            put("wild subtype "); explicit_pcm(out,&partial);
        }
        w->nSamplesPerSec=22050;
        w->nAvgBytesPerSec=88200;
        put("other rate "); explicit_pcm(out,pcm);
        w->nSamplesPerSec=44100;
        w->wBitsPerSample=8;
        w->nBlockAlign=2;
        put("8 bits "); explicit_pcm(out,pcm);
        w->nAvgBytesPerSec=176400;
        w->wBitsPerSample=16;
        w->nBlockAlign=4;
        pcm->subtype.Data1=0x55;
        put("bad subtype "); explicit_pcm(out,pcm);
        pcm->subtype.Data1=1;
        w->wFormatTag=0x55;
        put("other tag "); explicit_pcm(out,pcm);
        w->wFormatTag=1;
        pcm->formattype=FORMAT_VideoInfo;
        put("other format "); explicit_pcm(out,pcm);
        pcm->formattype=FORMAT_WaveFormatEx;
        pcm->majortype=MEDIATYPE_Video;
        put("other major "); explicit_pcm(out,pcm);
        CoTaskMemFree(pcm->pbFormat);
        CoTaskMemFree(pcm);
    }
    for(refusal=1;refusal<=5;refusal++) {
        notices=0;
        put("refusal %d\r\n",refusal);
        check("connect fallback",IPin_Connect(out,&sink,NULL));
        put("notices %d\r\n",notices);
        check("disconnect fallback",IPin_Disconnect(out));
    }
    refusal=0;

    check("connect",IPin_Connect(out,&sink,NULL));
    check("again",IPin_Connect(out,&sink,NULL));
    check("get sample",IMemAllocator_GetBuffer(a,&s,NULL,NULL,0));
    if(!s) return;
    IMediaSample_GetPointer(s,&buf);
    file=CreateFileA("C:\\PRB\\TONE.MP3",GENERIC_READ,FILE_SHARE_READ,
                     NULL,OPEN_EXISTING,0,NULL);
    ReadFile(file,data,sizeof data,&size,NULL);
    CloseHandle(file);
    put("bytes %d\r\n",size);
    IMediaSample_SetTime(s,&start,&stop);
    IMediaSample_SetActualDataLength(s,0);
    check("stopped",IMemInputPin_Receive(input,s));
    {
        IPin *p=NULL;
        AM_MEDIA_TYPE mt;
        check("source",IPin_ConnectedTo(in,&p));
        put("source match %d\r\n",p==&source);
        check("sink",IPin_ConnectedTo(out,&p));
        put("sink match %d\r\n",p==&sink);
        check("input type",IPin_ConnectionMediaType(in,&mt));
        put("input format %x\r\n",mt.subtype.Data1);
        check("output type",IPin_ConnectionMediaType(out,&mt));
        put("output format %x\r\n",mt.subtype.Data1);
        check("accept output",IPin_QueryAccept(out,&mt));
    }
    check("pause",IBaseFilter_Pause(f));
    check("active In",IPin_ReceiveConnection(in,&source,&t));
    check("active Out",IPin_Connect(out,&sink,NULL));
    check("active disconnect",IPin_Disconnect(out));
    check("run",IBaseFilter_Run(f,0));
    check("segment",IPin_NewSegment(in,100,200,1.0));
    check("begin",IPin_BeginFlush(in));
    CopyMemory(buf,data,1000);
    IMediaSample_SetActualDataLength(s,1000);
    check("flushing",IMemInputPin_Receive(input,s));
    put("count flushing %d\r\n",samples);
    check("end",IPin_EndFlush(in));
    samples=audible=lastsize=0;
    for(i=0;i<(int)size;i+=1000) {
        int n=(int)size-i>1000?1000:(int)size-i;
        CopyMemory(buf,data+i,n);
        IMediaSample_SetActualDataLength(s,n);
        IMediaSample_SetDiscontinuity(s,i==0);
        if(i) IMediaSample_SetTime(s,NULL,NULL);
        hr=IMemInputPin_Receive(input,s);
        put("receive %x count %d\r\n",hr,samples);
    }
    {
        LONG done=0;
        IMediaSample_SetActualDataLength(s,0);
        check("multiple",IMemInputPin_ReceiveMultiple(input,&s,1,&done));
        put("processed %d\r\n",done);
    }
    put("first audible %d\r\n",audible>0);
    for(i=0;i<2;i++) {
        CopyMemory(buf,data,size);
        IMediaSample_SetActualDataLength(s,size);
        check("whole tone",IMemInputPin_Receive(input,s));
        put("count %d\r\n",samples);
    }
    check("eos",IPin_EndOfStream(in));
    put("samples %d audible %d\r\n",samples,audible>0);
    check("stop",IBaseFilter_Stop(f));
    {
        IMediaSample *s2=NULL;
        check("stopped allocator",IMemAllocator_GetBuffer(a,&s2,NULL,NULL,AM_GBF_NOWAIT));
        if(s2) IMediaSample_Release(s2);
    }
    check("restart",IBaseFilter_Run(f,0));
    {
        IMediaSample *list[2]={s,s};
        LONG done=0;
        samples=audible=lastsize=0;
        CopyMemory(buf,data,1000);
        IMediaSample_SetActualDataLength(s,1000);
        IMediaSample_SetPreroll(s,TRUE);
        IMediaSample_SetTime(s,NULL,NULL);
        check("multiple data",IMemInputPin_ReceiveMultiple(input,list,2,&done));
        put("processed %d samples %d\r\n",done,samples);
        IMediaSample_SetPreroll(s,FALSE);
        IMediaSample_SetTime(s,&start,&stop);
        reject=1;
        done=0;
        samples=0;
        check("multiple refused",IMemInputPin_ReceiveMultiple(input,list,2,&done));
        put("processed %d samples %d\r\n",done,samples);
        reject=0;
    }
    check("second stop",IBaseFilter_Stop(f));
    put("input disc %08X\r\n",IMediaSample_IsDiscontinuity(s));
    for(i=0;i<5;i++) {
        put("split case %d\r\n",i);
        check("restart",IBaseFilter_Run(f,0));
        samples=0;
        CopyMemory(buf,data+44,100);
        IMediaSample_SetActualDataLength(s,100);
        check("partial",IMemInputPin_Receive(input,s));
        if(i==1) {
            check("stop",IBaseFilter_Stop(f));
            check("run",IBaseFilter_Run(f,0));
        }
        if(i==0 || i==3) check("begin",IPin_BeginFlush(in));
        if(i==0 || i==4) check("end",IPin_EndFlush(in));
        CopyMemory(buf,data+144,317);
        IMediaSample_SetActualDataLength(s,317);
        check("suffix",IMemInputPin_Receive(input,s));
        put("split samples %d\r\n",samples);
        CopyMemory(buf,data+461,4);
        IMediaSample_SetActualDataLength(s,4);
        check("next header",IMemInputPin_Receive(input,s));
        put("header samples %d\r\n",samples);
        CopyMemory(buf,data+465,413);
        IMediaSample_SetActualDataLength(s,413);
        check("next body",IMemInputPin_Receive(input,s));
        put("body samples %d\r\n",samples);
        CopyMemory(buf,data+878,1000);
        IMediaSample_SetActualDataLength(s,1000);
        check("rest",IMemInputPin_Receive(input,s));
        put("rest samples %d\r\n",samples);
        if(i==3) check("end",IPin_EndFlush(in));
        check("stop",IBaseFilter_Stop(f));
    }
    check("disconnect In",IPin_Disconnect(in));
    {
        IPin *p=NULL;
        AM_MEDIA_TYPE mt={0};
        check("still connected",IPin_ConnectedTo(out,&p));
        put("still sink %d\r\n",p==&sink);
        check("retained type",IPin_ConnectionMediaType(out,&mt));
        if(mt.pbFormat) put("retained rate %d\r\n",
            ((WAVEFORMATEX*)mt.pbFormat)->nSamplesPerSec);
        formats(out);
        wave.wfx.nSamplesPerSec=24000;
        check("change rate",IPin_ReceiveConnection(in,&source,&t));
        mt.pbFormat=NULL;
        check("changed type",IPin_ConnectionMediaType(out,&mt));
        if(mt.pbFormat) put("changed rate %d\r\n",
            ((WAVEFORMATEX*)mt.pbFormat)->nSamplesPerSec);
        check("changed accept",IPin_QueryAccept(out,&mt));
        formats(out);
        {
            IEnumMediaTypes *e=NULL;
            AM_MEDIA_TYPE *pcm=NULL;
            IPin_EnumMediaTypes(out,&e);
            IEnumMediaTypes_Next(e,1,&pcm,NULL);
            IEnumMediaTypes_Release(e);
            check("new accept",IPin_QueryAccept(out,pcm));
            if(pcm) {CoTaskMemFree(pcm->pbFormat);CoTaskMemFree(pcm);}
        }
        check("changed pause",IBaseFilter_Pause(f));
        check("changed run",IBaseFilter_Run(f,0));
        put("changed "); send_file(input,s,"C:\\PRB\\TONE.MP3");
        check("changed stop",IBaseFilter_Stop(f));
        check("disconnect changed",IPin_Disconnect(in));
        wave.wfx.nSamplesPerSec=44100;
        check("same rate",IPin_ReceiveConnection(in,&source,&t));
        check("disconnect again",IPin_Disconnect(in));
    }
    check("disconnect Out",IPin_Disconnect(out));
    wave.wfx.nChannels=1;
    wave.wfx.nSamplesPerSec=22050;
    {
        static DWORD rates[]={8000,11025,12000,16000,22050,24000,32000,44100,48000,12345,24001,31999,0};
        for(i=0;i<13;i++) {
            wave.wfx.nSamplesPerSec=rates[i];
            put("rate %d ",rates[i]);
            check("accept",IPin_QueryAccept(in,&t));
            check("attach",IPin_ReceiveConnection(in,&source,&t));
            formats(out);
            check("detach",IPin_Disconnect(in));
        }
    }
    wave.wfx.nSamplesPerSec=44100;
    wave.wfx.nChannels=3;
    check("three attach",IPin_ReceiveConnection(in,&source,&t));
    formats(out);
    check("three detach",IPin_Disconnect(in));
    wave.wfx.nChannels=0;
    check("zero channels",IPin_ReceiveConnection(in,&source,&t));
    formats(out);
    check("zero detach",IPin_Disconnect(in));
    for(i=0;i<9;i++) {
        wave.wfx.nChannels=i==0?1:2;
        wave.wfx.nSamplesPerSec=i==0?22050:i==1?24000:44100;
        wave.wfx.nAvgBytesPerSec=i==0?4000:i==1?1000:16000;
        wave.nBlockSize=i==0?104:i==1?24:417;
        put("test %d\r\n",i);
        check("attach",IPin_ReceiveConnection(in,&source,&t));
        if(i>=4) {
            IEnumMediaTypes *e=NULL;
            AM_MEDIA_TYPE *pcm=NULL;
            WAVEFORMATEX *w;
            IPin_EnumMediaTypes(out,&e);
            IEnumMediaTypes_Next(e,1,&pcm,NULL);
            IEnumMediaTypes_Release(e);
            if(!pcm) return;
            w=(WAVEFORMATEX*)pcm->pbFormat;
            if(i==4 || i==6) {
                w->wBitsPerSample=8;
                w->nBlockAlign=2;
                w->nAvgBytesPerSec=88200;
            }
            pcm->lSampleSize=i<=5?2304:i==6?4608:i==7?9216:65536;
            check("explicit",IPin_Connect(out,&sink,pcm));
            CoTaskMemFree(pcm->pbFormat);
            CoTaskMemFree(pcm);
        } else check("connect",IPin_Connect(out,&sink,NULL));
        check("run",IBaseFilter_Run(f,0));
        send_file(input,s,i==1?"C:\\PRB\\LOW.MP3":i==3?NULL:i>=4?"C:\\PRB\\TONE.MP3":"C:\\PRB\\MONO.MP3");
        if(i==2) {
            send_file(input,s,"C:\\PRB\\TONE.MP3");
            send_file(input,s,"C:\\PRB\\LOW.MP3");
        }
        check("stop",IBaseFilter_Stop(f));
        check("disconnect Out",IPin_Disconnect(out));
        check("disconnect In",IPin_Disconnect(in));
    }
    for(i=0;i<5;i++) {
        IEnumMediaTypes *e=NULL;
        AM_MEDIA_TYPE *pcm=NULL;
        wave.wfx.nChannels=2;
        wave.wfx.nSamplesPerSec=i==0?44100:i==1?24000:i==2?32000:i==3?48000:44100;
        put("timebase %d\r\n",wave.wfx.nSamplesPerSec);
        check("attach",IPin_ReceiveConnection(in,&source,&t));
        IPin_EnumMediaTypes(out,&e);
        IEnumMediaTypes_Next(e,1,&pcm,NULL);
        IEnumMediaTypes_Release(e);
        if(!pcm) return;
        pcm->lSampleSize=4608;
        if(i==4) {
            WAVEFORMATEX *w=(WAVEFORMATEX*)pcm->pbFormat;
            w->nSamplesPerSec=32000;
            w->nAvgBytesPerSec=128000;
        }
        check("connect",IPin_Connect(out,&sink,pcm));
        CoTaskMemFree(pcm->pbFormat);
        CoTaskMemFree(pcm);
        check("run",IBaseFilter_Run(f,0));
        if(i==0) send_file(input,s,"C:\\PRB\\LOW.MP3");
        send_file(input,s,"C:\\PRB\\TONE.MP3");
        send_file(input,s,"C:\\PRB\\LOW.MP3");
        check("stop",IBaseFilter_Stop(f));
        check("disconnect Out",IPin_Disconnect(out));
        check("disconnect In",IPin_Disconnect(in));
    }
    wave.wfx.nChannels=2;
    wave.wfx.nSamplesPerSec=44100;
    for(mode=10;mode<=14;mode++) {
        put("large allocator %d\r\n",mode);
        check("attach",IPin_ReceiveConnection(in,&source,&t));
        check("connect",IPin_Connect(out,&sink,NULL));
        check("run",IBaseFilter_Run(f,0));
        send_file(input,s,"C:\\PRB\\TONE.MP3");
        check("stop",IBaseFilter_Stop(f));
        check("disconnect Out",IPin_Disconnect(out));
        check("disconnect In",IPin_Disconnect(in));
    }
    IMediaSample_Release(s);
    for(i=0;i<4;i++) {
        FILTER_STATE state;
        mode=i==2?9:i==3?8:i+6;
        check("attach",IPin_ReceiveConnection(in,&source,&t));
        put("allocator test %d\r\n",mode);
        check("connect",IPin_Connect(out,&sink,NULL));
        check("pause",IBaseFilter_Pause(f));
        IBaseFilter_GetState(f,0,&state);
        put("state %d\r\n",state);
        check("stop",IBaseFilter_Stop(f));
        IBaseFilter_GetState(f,0,&state);
        put("state %d\r\n",state);
        mode=0;
        check("retry stop",IBaseFilter_Stop(f));
        check("disconnect",IPin_Disconnect(out));
        check("detach",IPin_Disconnect(in));
    }
    mode=0;
    IMemAllocator_Release(a);
    IMemAllocator_Release(output);
    IMemInputPin_Release(input);
    {
        IEnumPins *e=NULL;
        IPin *p=NULL;
        PIN_DIRECTION dir;
        IBaseFilter_EnumPins(f,&e);
        IBaseFilter_Release(f);
        check("pin alive",IPin_QueryDirection(in,&dir));
        IPin_Release(in);
        IPin_Release(out);
        check("enum alive",IEnumPins_Next(e,1,&p,NULL));
        if(p) IPin_Release(p);
        IEnumPins_Release(e);
    }
}

void start(void)
{
    log_file=CreateFileA("C:\\PRB\\LAYER3.TXT",GENERIC_WRITE,FILE_SHARE_READ,
                         NULL,CREATE_ALWAYS,0,NULL);
    CoInitialize(NULL);
    probe();
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
