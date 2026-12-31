/* Original synthetic VST3 ABI fixture for the experimental note input tests.
 * No Steinberg SDK code or third-party binary is used. Linux 64-bit test only.
 * Generates a constant signed test signal while a single note ID is held.
 */
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef int32_t Result;
typedef uint8_t Id[16];
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#define IID(a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p) {d,c,b,a,f,e,h,g,i,j,k,l,m,n,o,p}
#define NO_INTERFACE ((Result)0x80004002u)
#else
#define EXPORT __attribute__((visibility("default")))
#define IID(a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p) {a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p}
#define NO_INTERFACE (-1)
#endif
enum { OK=0, FALSE_RESULT=1 };
static const Id FACTORY2=IID(0x00,0x07,0xb6,0x50,0xf2,0x4b,0x4c,0x0b,0xa4,0x64,0xed,0xb9,0xf0,0x0b,0x2a,0xbb);
static const Id COMPONENT=IID(0xe8,0x31,0xff,0x31,0xf2,0xd5,0x43,0x01,0x92,0x8e,0xbb,0xee,0x25,0x69,0x78,0x02);
static const Id PROCESSOR=IID(0x42,0x04,0x3f,0x99,0xb7,0xda,0x45,0x3c,0xa5,0x69,0xe7,0x9d,0x9a,0xae,0xc3,0x3d);
static const Id EVENTLIST=IID(0x3a,0x2c,0x42,0x14,0x34,0x63,0x49,0xfe,0xb2,0xc4,0xf3,0x97,0xb9,0x69,0x5a,0x44);
static const Id MIDI_MAPPING=IID(0xdf,0x0f,0xf9,0xf7,0x49,0xb7,0x46,0x69,0xb6,0x3a,0xb7,0x32,0x7a,0xdb,0xf5,0xe5);
static const Id CONTROLLER=IID(0xdc,0xd7,0xbb,0xe3,0x77,0x42,0x44,0x8d,0xa8,0x74,0xaa,0xcc,0x97,0x9c,0x75,0x9e);
static const Id CLASS=IID(0x91,0x05,0x22,0x17,0x24,0x49,0x61,0x32,0xc3,0x85,0xc1,0x1b,0x0a,0x71,0xe0,0x50);

typedef struct { Result (*query)(void*,const uint8_t*,void**);uint32_t (*add)(void*);uint32_t (*release)(void*); } Unknown;
typedef struct { uint8_t vendor[64],url[256],email[128];int32_t flags; } FactoryInfo;
typedef struct { Id cid;int32_t cardinality;uint8_t category[32],name[64]; } ClassInfo;
typedef struct { Id cid;int32_t cardinality;uint8_t category[32],name[64];uint32_t flags;uint8_t kinds[128],vendor[64],version[64],sdk[64]; } ClassInfo2;
typedef struct { int32_t media,direction,channels;uint16_t name[128];int32_t kind;uint32_t flags; } BusInfo;
typedef struct { int32_t mode,sample_size,max_block;double rate; } Setup;
typedef struct { int32_t channels;uint64_t silence;float **buffers; } AudioBus;
typedef struct { int16_t channel,pitch;float tuning,velocity;int32_t length,note_id; } NoteOn;
typedef struct { int16_t channel,pitch;float velocity;int32_t note_id;float tuning; } NoteOff;
typedef struct { uint32_t type_id;int32_t id;uint32_t length;const uint16_t *text; } TextLayout;
typedef union { NoteOn on;NoteOff off;TextLayout text; } Payload;
typedef struct { int32_t bus,offset;double ppq;uint16_t flags,type;Payload data; } Event;
typedef struct { Unknown unk;int32_t (*count)(void*);Result (*get)(void*,int32_t,Event*);Result (*add_event)(void*,Event*); } EventTable;
typedef struct { int32_t mode,sample_size,frames,input_count,output_count;AudioBus *inputs,*outputs;void *in_changes,*out_changes,*in_events,*out_events,*context; } ProcessData;
_Static_assert(sizeof(Event)==48 && offsetof(Event,data)==24,"64-bit event ABI");

typedef struct { Unknown unk;Result(*initialize)(void*,void*);Result(*terminate)(void*);Result(*controller)(void*,uint8_t*);Result(*io_mode)(void*,int32_t);int32_t(*bus_count)(void*,int32_t,int32_t);Result(*bus_info)(void*,int32_t,int32_t,int32_t,BusInfo*);Result(*route)(void*,void*,void*);Result(*activate)(void*,int32_t,int32_t,int32_t,uint8_t);Result(*active)(void*,uint8_t);Result(*set_state)(void*,void*);Result(*get_state)(void*,void*); } ComponentTable;
typedef struct { Unknown unk;Result(*arrangements)(void*,uint64_t*,int32_t,uint64_t*,int32_t);Result(*arrangement)(void*,int32_t,int32_t,uint64_t*);Result(*can_process)(void*,int32_t);uint32_t(*latency)(void*);Result(*setup)(void*,Setup*);Result(*processing)(void*,uint8_t);Result(*process)(void*,ProcessData*);uint32_t(*tail)(void*); } ProcessorTable;
typedef struct Fixture Fixture;
typedef struct { const ProcessorTable *table;Fixture *owner; } Processor;
typedef struct { uint32_t id;uint16_t title[128],short_title[128],units[128];int32_t steps;double def;int32_t unit,flags; } RawParam;
typedef struct {Unknown unk;Result(*initialize)(void*,void*);Result(*terminate)(void*);Result(*set_component_state)(void*,void*);Result(*set_state)(void*,void*);Result(*get_state)(void*,void*);int32_t(*count)(void*);Result(*info)(void*,int32_t,RawParam*);Result(*text)(void*,uint32_t,double,uint16_t*);Result(*from_text)(void*,uint32_t,const uint16_t*,double*);double(*plain)(void*,uint32_t,double);double(*norm)(void*,uint32_t,double);double(*get)(void*,uint32_t);Result(*set)(void*,uint32_t,double);Result(*handler)(void*,void*);void*(*view)(void*,const char*);} ControllerTable;
typedef struct {const ControllerTable *table;Fixture*owner;} Controller;
typedef struct {Unknown unk;Result(*assignment)(void*,int32_t,int16_t,int16_t,uint32_t*);} MidiMappingTable;
typedef struct {const MidiMappingTable*table;Fixture*owner;} MidiMapping;
struct Fixture { const ComponentTable *table;Processor processor;Controller controller;MidiMapping mapping;uint32_t refs;bool event_active,audio_active,aux_deactivated,active,processing;int32_t max_block,note_id;float value,gain,controller_gain,pressure; };
static uint32_t retain(Fixture *f){return ++f->refs;}
static uint32_t dispose(Fixture *f){uint32_t n=--f->refs;if(!n)free(f);return n;}
static Result query_component(void *self,const uint8_t *id,void **out){Fixture*f=self;*out=NULL;if(!memcmp(id,PROCESSOR,16)){*out=&f->processor;retain(f);return OK;}if(!memcmp(id,CONTROLLER,16)){*out=&f->controller;retain(f);return OK;}if(!memcmp(id,MIDI_MAPPING,16)){*out=&f->mapping;retain(f);return OK;}if(!memcmp(id,COMPONENT,16)){*out=f;retain(f);return OK;}return NO_INTERFACE;}
static uint32_t add_component(void*self){return retain(self);}static uint32_t release_component(void*self){return dispose(self);}
static Result query_processor(void*self,const uint8_t*id,void**out){return query_component(((Processor*)self)->owner,id,out);}static uint32_t add_processor(void*self){return retain(((Processor*)self)->owner);}static uint32_t release_processor(void*self){return dispose(((Processor*)self)->owner);}
static Result initialize(void*self,void*host){(void)self;(void)host;return OK;}static Result terminate(void*self){(void)self;return OK;}
static Result controller(void*self,uint8_t*out){(void)self;memset(out,0,16);return FALSE_RESULT;}
static Result io_mode(void*self,int32_t mode){(void)self;(void)mode;return OK;}
static int32_t bus_count(void*self,int32_t media,int32_t direction){(void)self;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(media==0&&direction==1)return 2;
#endif
    return (media==1&&direction==0)||(media==0&&direction==1);}

static Result bus_info(void*self,int32_t media,int32_t direction,int32_t index,BusInfo*out){if(index<0||index>=bus_count(self,media,direction))return FALSE_RESULT;memset(out,0,sizeof(*out));out->media=media;out->direction=direction;out->channels=media==1?16:2;out->flags=1;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(index==1){out->kind=1;out->channels=4;}
#endif
    return OK;}
static Result route(void*self,void*a,void*b){(void)self;(void)a;(void)b;return FALSE_RESULT;}
static Result activate(void*self,int32_t media,int32_t direction,int32_t index,uint8_t state){Fixture*f=self;if(index<0||index>=bus_count(self,media,direction))return FALSE_RESULT;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(index==1){if(state||!f->max_block)return FALSE_RESULT;f->aux_deactivated=true;return OK;}
#endif
    if(media==1)f->event_active=state;else f->audio_active=state;return OK;}
static Result active(void*self,uint8_t state){Fixture*f=self;if(state&&(!f->event_active||!f->audio_active||!f->max_block))return FALSE_RESULT;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(state&&!f->aux_deactivated)return FALSE_RESULT;
#endif
    f->active=state;return OK;}
typedef struct {Unknown unk;Result(*read)(void*,void*,int32_t,int32_t*);Result(*write)(void*,const void*,int32_t,int32_t*);} StreamTable;
static Result set_state(void*self,void*stream){Fixture*f=self;const StreamTable*t=*(const StreamTable**)stream;int32_t n=0;float gain=0.;if(t->read(stream,&gain,4,&n)!=OK||n!=4||!(gain>=0.&&gain<=1.))return FALSE_RESULT;f->gain=gain;f->controller_gain=gain;return OK;}
static Result get_state(void*self,void*stream){Fixture*f=self;const StreamTable*t=*(const StreamTable**)stream;int32_t n=0;return t->write(stream,&f->gain,4,&n)==OK&&n==4?OK:FALSE_RESULT;}
static Result query_ctl(void*self,const uint8_t*id,void**out){return query_component(((Controller*)self)->owner,id,out);}static uint32_t add_ctl(void*self){return retain(((Controller*)self)->owner);}static uint32_t release_ctl(void*self){return dispose(((Controller*)self)->owner);}
static Result ctl_state(void*self,void*stream){(void)self;(void)stream;return FALSE_RESULT;}
static int32_t ctl_count(void*self){(void)self;return 3;}
static Result ctl_info(void*self,int32_t i,RawParam*p){(void)self;if(i<0||i>2)return FALSE_RESULT;memset(p,0,sizeof(*p));p->id=42+(uint32_t)i;const char*name=i==0?"Gain":i==1?"Hidden pressure":"Read only";for(int j=0;name[j];++j)p->title[j]=(uint16_t)name[j];p->def=1.;p->flags=i==1?(1<<4):i==2?(1<<1):0;return OK;}
static Result query_mapping(void*self,const uint8_t*id,void**out){return query_component(((MidiMapping*)self)->owner,id,out);}static uint32_t add_mapping(void*self){return retain(((MidiMapping*)self)->owner);}static uint32_t release_mapping(void*self){return dispose(((MidiMapping*)self)->owner);}
static Result map_assignment(void*self,int32_t bus,int16_t channel,int16_t number,uint32_t*out){(void)self;if(bus!=0||channel!=3||!out)return FALSE_RESULT;switch(number){case 1:case 7:case 129:*out=42;return OK;case 128:*out=43;return OK;case 8:*out=44;return OK;case 9:*out=999;return OK;default:return FALSE_RESULT;}}
static const MidiMappingTable mapping_table={{query_mapping,add_mapping,release_mapping},map_assignment};
static Result ctl_text(void*self,uint32_t i,double value,uint16_t*out){(void)self;(void)i;(void)value;(void)out;return FALSE_RESULT;}
static Result ctl_parse(void*self,uint32_t i,const uint16_t*x,double*out){(void)self;(void)i;(void)x;(void)out;return FALSE_RESULT;}
static double ctl_identity(void*self,uint32_t id,double value){(void)self;(void)id;return value;}
static double ctl_get(void*self,uint32_t id){return id==42?((Controller*)self)->owner->controller_gain:(id==43||id==44)?1.:0.;}
static Result ctl_set(void*self,uint32_t id,double v){if(id!=42||!(v>=0.&&v<=1.))return FALSE_RESULT;((Controller*)self)->owner->controller_gain=(float)v;return OK;}
static Result ctl_handler(void*self,void*handler){(void)self;(void)handler;return OK;}
static void* ctl_view(void*self,const char*kind){(void)self;(void)kind;return NULL;}
static const ControllerTable controller_table={{query_ctl,add_ctl,release_ctl},initialize,terminate,ctl_state,ctl_state,ctl_state,ctl_count,ctl_info,ctl_text,ctl_parse,ctl_identity,ctl_identity,ctl_get,ctl_set,ctl_handler,ctl_view};
static const ComponentTable component_table={{query_component,add_component,release_component},initialize,terminate,controller,io_mode,bus_count,bus_info,route,activate,active,set_state,get_state};
static Result arrangements(void*self,uint64_t*in,int32_t ni,uint64_t*out,int32_t no){(void)self;(void)in;(void)out;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    return ni==0&&no==2?OK:FALSE_RESULT;
#else
    return ni==0&&no==1?OK:FALSE_RESULT;
#endif
}
static Result arrangement(void*self,int32_t dir,int32_t bus,uint64_t*out){(void)self;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(dir==1&&bus==1){*out=0x33;return OK;}
#endif
    if(dir!=1||bus!=0)return FALSE_RESULT;
    *out=3;return OK;}
static Result can_process(void*self,int32_t size){(void)self;return size==0?OK:FALSE_RESULT;}
static uint32_t zero(void*self){(void)self;return 0;}
static Result setup(void*self,Setup*s){Fixture*f=((Processor*)self)->owner;if(s->sample_size!=0||s->max_block<=0||s->rate<8000)return FALSE_RESULT;f->max_block=s->max_block;return OK;}
static Result processing(void*self,uint8_t enabled){Fixture*f=((Processor*)self)->owner;if(enabled&&!f->active)return FALSE_RESULT;f->processing=enabled;if(!enabled){f->note_id=-1;f->value=0;}return OK;}
typedef struct {Unknown unk;uint32_t(*id)(void*);int32_t(*count)(void*);Result(*point)(void*,int32_t,int32_t*,double*);Result(*add)(void*,int32_t,double,int32_t*);} QueueTable;
typedef struct {Unknown unk;int32_t(*count)(void*);void*(*data)(void*,int32_t);void*(*add)(void*,const uint32_t*,int32_t*);} ChangesTable;
/* Small synthetic processor implementing VST3 parameter-point linear interpolation. This
   deliberately makes a missing old-value point before a new hardware CC visible as a ramp. */
typedef struct {void*q;const QueueTable*t;int32_t count,index,prev_off,next_off;double prev,next;bool valid;} Cursor;
static bool cursor_advance(Cursor*c,int32_t frames){if(c->index>=c->count){c->valid=false;return true;}int32_t offset=0;double v=0.;if(c->t->point(c->q,c->index++,&offset,&v)!=OK||offset<0||offset>=frames||offset<=c->prev_off||!(v>=0.&&v<=1.))return false;c->next_off=offset;c->next=v;c->valid=true;return true;}
static bool cursor_bind(Cursor*c,void*q,int32_t frames){if(c->q)return false;c->q=q;c->t=*(const QueueTable**)q;c->count=c->t->count(q);if(c->count<=0||c->count>640)return false;return cursor_advance(c,frames);}
static bool cursor_at(Cursor*c,int32_t frame,int32_t frames,float*out){while(c->valid&&c->next_off<=frame){c->prev_off=c->next_off;c->prev=c->next;if(!cursor_advance(c,frames))return false;}*out=(float)(c->valid?c->prev+(c->next-c->prev)*(double)(frame-c->prev_off)/(double)(c->next_off-c->prev_off):c->prev);return true;}
static Result process(void*self,ProcessData*d){Fixture*f=((Processor*)self)->owner;if(!f->processing||d->input_count!=0||d->inputs!=NULL||d->frames>f->max_block||d->outputs[0].channels!=2||!d->in_events)return FALSE_RESULT;
#ifdef PROWAVE_VST3_TEST_AUX_OUTPUT
    if(!f->aux_deactivated||d->output_count!=2||d->outputs[1].channels!=4||!d->outputs[1].buffers)return FALSE_RESULT;
    for(int i=0;i<4;i++){if(d->outputs[1].buffers[i]!=NULL)return FALSE_RESULT;}
#else
    if(d->output_count!=1)return FALSE_RESULT;
#endif
    Cursor gain={.prev_off=-1,.prev=f->gain}, pressure={.prev_off=-1,.prev=f->pressure};
    if(d->in_changes){const ChangesTable*c=*(const ChangesTable**)d->in_changes;for(int i=0;i<c->count(d->in_changes);++i){void*q=c->data(d->in_changes,i);if(!q)return FALSE_RESULT;const QueueTable*t=*(const QueueTable**)q;uint32_t id=t->id(q);Cursor*cursor=id==42?&gain:id==43?&pressure:NULL;if(!cursor||!cursor_bind(cursor,q,d->frames))return FALSE_RESULT;}}
    void *list=d->in_events;const EventTable *t=*(const EventTable**)list;void *queried=NULL;if(t->unk.query(list,EVENTLIST,&queried)!=OK||queried!=list)return FALSE_RESULT;t->unk.release(queried);
    int32_t count=t->count(list),i=0;Event e={0};if(count<0||count>256)return FALSE_RESULT;if(count&&t->get(list,0,&e)!=OK)return FALSE_RESULT;
    for(int32_t frame=0;frame<d->frames;++frame){if(!cursor_at(&gain,frame,d->frames,&f->gain)||!cursor_at(&pressure,frame,d->frames,&f->pressure))return FALSE_RESULT;while(i<count&&e.offset==frame){if(e.bus!=0||e.offset<0||e.offset>=d->frames)return FALSE_RESULT;if(e.type==0){if(e.data.on.note_id==7777)abort();if(e.data.on.note_id==7778){clock_t start=clock();while(clock()-start<CLOCKS_PER_SEC/3){}}if(e.data.on.channel!=3||e.data.on.pitch!=61)return FALSE_RESULT;f->value=e.data.on.velocity;f->note_id=e.data.on.note_id;}else if(e.type==1&&e.data.off.note_id==f->note_id){f->value=0;f->note_id=-1;}else if(e.type!=1)return FALSE_RESULT;++i;if(i<count&&t->get(list,i,&e)!=OK)return FALSE_RESULT;}d->outputs[0].buffers[0][frame]=f->value*f->gain*f->pressure;d->outputs[0].buffers[1][frame]=-f->value*f->gain*f->pressure;}
    return i==count&&!gain.valid&&!pressure.valid?OK:FALSE_RESULT;
}
static const ProcessorTable processor_table={{query_processor,add_processor,release_processor},arrangements,arrangement,can_process,zero,setup,processing,process,zero};

typedef struct {Unknown unk;Result(*info)(void*,FactoryInfo*);int32_t(*count)(void*);Result(*class_info)(void*,int32_t,ClassInfo*);Result(*create)(void*,const uint8_t*,const uint8_t*,void**);Result(*class_info2)(void*,int32_t,ClassInfo2*);} FactoryTable;
static Result factory_query(void*self,const uint8_t*id,void**out){*out=NULL;if(memcmp(id,FACTORY2,16))return NO_INTERFACE;*out=self;return OK;}
static uint32_t factory_ref(void*self){(void)self;return 1;}
static Result factory_info(void*self,FactoryInfo*out){(void)self;memset(out,0,sizeof(*out));strcpy((char*)out->vendor,"ProWave Tests");return OK;}
static int32_t factory_count(void*self){(void)self;return 1;}
static Result class_info(void*self,int32_t index,ClassInfo*out){(void)self;if(index)return FALSE_RESULT;memset(out,0,sizeof(*out));memcpy(out->cid,CLASS,16);strcpy((char*)out->category,"Audio Module Class");strcpy((char*)out->name,"Instrument ABI Fixture");out->cardinality=INT32_MAX;return OK;}
static Result class_info2(void*self,int32_t index,ClassInfo2*out){(void)self;if(index)return FALSE_RESULT;memset(out,0,sizeof(*out));memcpy(out->cid,CLASS,16);strcpy((char*)out->category,"Audio Module Class");strcpy((char*)out->name,"Instrument ABI Fixture");strcpy((char*)out->kinds,"Instrument|Synth");strcpy((char*)out->vendor,"ProWave Tests");out->cardinality=INT32_MAX;return OK;}
static Result create(void*self,const uint8_t*cid,const uint8_t*iid,void**out){(void)self;*out=NULL;if(memcmp(cid,CLASS,16)||memcmp(iid,COMPONENT,16))return FALSE_RESULT;Fixture*f=calloc(1,sizeof(*f));if(!f)return FALSE_RESULT;f->table=&component_table;f->processor.table=&processor_table;f->processor.owner=f;f->controller.table=&controller_table;f->controller.owner=f;f->mapping.table=&mapping_table;f->mapping.owner=f;f->refs=1;f->note_id=-1;f->gain=1.;f->controller_gain=1.;f->pressure=1.;*out=f;return OK;}
static const FactoryTable factory_table={{factory_query,factory_ref,factory_ref},factory_info,factory_count,class_info,create,class_info2};
static const FactoryTable *factory=&factory_table;
#if defined(_WIN32)
EXPORT bool InitDll(void){
#if defined(_MSC_VER)
_set_abort_behavior(0,_WRITE_ABORT_MSG|_CALL_REPORTFAULT);
#endif
return true;}
#elif defined(__APPLE__)
EXPORT bool bundleEntry(void*handle){(void)handle;return true;}
#else
EXPORT bool ModuleEntry(void*handle){(void)handle;return true;}
#endif
EXPORT void* GetPluginFactory(void){return &factory;}
