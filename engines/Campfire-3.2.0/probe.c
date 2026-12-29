/* Native VM smoke workload. Contains no game files, identifiers or networking. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#define CAMP_CHECK_INTERN 1
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include "luajit.h"

#include "lj_dispatch.h"
#include "lj_str.h"
#ifdef camp_folded
#define PROBE_HASH(g,s) camp_intern_hash((g),(s))
#else
#define PROBE_HASH(g,s) ((s)->hash)
#endif
static void slots(lua_State *L) {
  static const uint32_t sizes[] = {16,24,32,40,48,56,64,72,80,88,96,112,128,160,192,256,320,384,448,512,768,832,1024,1536,1600,200,208,224,240,264,288,352,416,480,520,576,640,704,896,960,1032,1152,1280,1408,
    304,336,368,400,432,464,496,544,608,672,736,800,864,928,992,1088,1216,1344,1472};
  _Static_assert(sizeof(sizes)/sizeof(sizes[0]) >= SJ_SLAB_NCLASSES, "unknown slot sizes");
  global_State *g=G(L);
  GG_State *gg=G2GG(g);
  size_t live=0,parked=0,pages=0,missing=0,shared=0,issued=0;
  for (unsigned i=0;i<SJ_SLAB_NCLASSES;++i) {
#ifdef SJ_SLAB_HOT_CLASSES
    SJSlabBin *bin=i<25?&g->sj_slab.bins[i]:&gg->camp_bins[i-25];
    SJSlabChunk *ch=i<25?gg->sj_slab_chunks[i]:gg->camp_chunks[i-25];
#else
    SJSlabBin *bin=&g->sj_slab.bins[i];
    SJSlabChunk *ch=gg->sj_slab_chunks[i];
#endif
    size_t slots=0,unused=bin->bump?(bin->bump_end-bin->bump)/sizes[i]:0;
    for(;ch;ch=ch->next) {
      slots+=ch->total_slots;
#ifdef CAMP_SPAN_FLAG
      if (ch->chunk_size & CAMP_SPAN_FLAG) {
        unsigned first=(ch->chunk_size>>16)&15u, n=1u+((ch->chunk_size>>20)&15u);
        size_t len=ch->chunk_size&65535u;
        if (first+n>16u || ((uintptr_t)ch&4095)!=(first?0u:72u) ||
            len!=sizeof(*ch)+ch->total_slots*sizes[i] ||
            len+(first?0u:72u)>n*4096u) abort();
        shared+=n;
      }
#endif
    }
    issued+=bin->free_cnt*sizes[i];
#ifdef CAMP_HAS_PARKED_SLAB
    size_t count=0;
    for(CampFreeRun *p=gg->camp_runs[i];p;p=p->next) {
      uintptr_t lo=((uintptr_t)p+sizeof(*p)+4095)&~(uintptr_t)4095;
      uintptr_t hi=(uintptr_t)p->end&~(uintptr_t)4095;
      if(hi<=lo) abort();
      pages+=(hi-lo)/4096;
      count+=(p->end-(char *)p)/sizes[i];
    }
    if(count!=gg->camp_parked[i]) abort();
    unused+=count;
    parked+=count*sizes[i];
#endif
    size_t reachable=0;
    for (void *p=bin->freelist;p;p=*(void **)p) {
      if (++reachable>slots) abort(); /* Cycle or invalid accounting. */
    }
    if (reachable>bin->free_cnt || slots<bin->free_cnt+unused) abort();
    missing+=(bin->free_cnt-reachable)*sizes[i];
    live+=(slots-bin->free_cnt-unused)*sizes[i];
  }
  printf("split_pages=%zu hot_free_bytes=%zu ",shared,issued);
  printf("lost_bytes=%zu cold_slots_bytes=%zu returned_pages=%zu ",missing,parked,pages);
#ifdef CAMP_HAS_PARKED_SLAB
  if (missing) abort();
#endif
  size_t shapes=0,roots=0;
  size_t protos=0,cells=0,closures=0,reused=0,own=0;
  for(GCobj *o=gcref(g->gc.root);o;o=gcref(o->gch.nextgc)) {
    if (o->gch.gct==(uint8_t)~LJ_TPROTO) protos++;
    if (o->gch.gct==(uint8_t)~LJ_TUPVAL) cells++;
    if (o->gch.gct==(uint8_t)~LJ_TFUNC && isluafunc(&o->fn)) closures++;
#ifdef CAMP_ONE_KEY_VECTOR
    if (o->gch.gct==(uint8_t)~LJ_TTAB && sj_tab_is_shaped(&o->tab)) {
      GCtab *t=&o->tab;
      SJShape *sh=sj_tab_shape(t);
      if (sh->keys!=sh->vector) abort();
      if (sh->order!=sh->small && sh->order!=camp_order_start(sh,sh->nkeys)) {
        size_t prefix=tvref(t->array)==(TValue *)(t+1)?sh->nkeys*8u:0;
        if (sh->id!=SJ_SHAPE_PRIVATE_ID || !sh->parent_id || t->colo>=0 ||
            sh->order!=(uint8_t *)(t+1)+prefix) abort();
      }
      if (t->colo<0 && tvref(t->array)==(TValue *)(t+1)) reused++;
      if (sh->id==SJ_SHAPE_PRIVATE_ID && tabref(t->metatable)) own++;
    }
#endif
  }
  printf("proto_count=%zu proto_size=%zu cells=%zu cell_size=%zu closures=%zu reused_tails=%zu private_mt=%zu ",
         protos,sizeof(GCproto),cells,sizeof(GCupval),closures,reused,own);
  for (unsigned i=1;i<=gg->sj_shape_count;i++) {
    const SJShape *sh=gg->sj_shapes[i];
    size_t hash=sh->nkeys?(size_t)sh->hash_mask+1:0;
#ifdef CAMP_ONE_KEY_VECTOR
    if (sh->keys!=sh->vector || (sh->order!=sh->small &&
        sh->order!=camp_order_start(sh,sh->nkeys))) abort();
    for(unsigned j=sh->nkeys;j<8;j++) if(sh->keys[j]) abort();
    shapes+=((offsetof(SJShape,vector)+8*camp_key_capacity(sh->nkeys)
               +(sh->order==sh->small?0:sh->order_len+sh->nkeys)+7)&~(size_t)7)+hash;
#elif defined(CAMP_COMPACT_ORDER)
    shapes+=((offsetof(SJShape,order)+sh->order_len+sh->nkeys+7)&~(size_t)7)
      + (sh->nkeys>8?sh->nkeys*sizeof(GCstr *):0) + hash;
#elif defined(CAMP_STR_SHAPE_ROOT)
    shapes+=((offsetof(SJShape,rank)+sh->nkeys+7)&~(size_t)7)
      + (sh->nkeys>8?sh->nkeys*sizeof(GCstr *):0) + hash;
#else
    shapes+=sizeof(SJShape)+sh->nkeys*sizeof(GCstr *)+hash;
    roots+=sh->nkeys+sh->ntrans;
#endif
#ifdef SJ_SHAPE_F_CAMP_IMAGE
    if(sh->flags & SJ_SHAPE_F_CAMP_IMAGE)
      shapes+=sh->order_len*sizeof(uint64_t)+((8-(hash&7))&7);
#endif
    shapes+=sh->trans_cap*sizeof(SJShapeTrans);
  }
  shapes+=gg->sj_shape_cap*sizeof(SJShape *);
#ifdef CAMP_STR_SHAPE_ROOT
  roots=gg->camp_root_count;
#ifdef SJ_SHAPE_F_CAMP_IMAGE
  shapes+=gg->camp_root_cap*sizeof(uint32_t);
#else
  shapes+=gg->sj_shape_cap*sizeof(GCstr *);
#endif
#endif
#ifdef SJ_SHAPE_F_CAMP_IMAGE
  printf("images=%u ", (unsigned)gg->camp_image_count);
#endif
#ifdef CAMP_STR_TAIL
  /* Count live entries, not successful calls to the interner. Only
     report lengths and aggregate bytes, never a key or its payload. */
  size_t packed=0,saved=0,seen=0,side=0,side_bytes=0;
  for (MSize b=0;b<=g->str.mask;b++) {
    GCobj *o=(GCobj *)(camp_head(g->str.tab,b)&~(uintptr_t)1);
    while (o) {
      if (++seen>g->str.num || o->gch.gct != (uint8_t)~LJ_TSTR ||
          (PROBE_HASH(g,&o->str)&g->str.mask)!=b || strdata(&o->str)[o->str.len]!=0) abort();
      if (o->str.hashalg&CAMP_STR_TAIL) {
        size_t sz=sizeof(GCstr)+((o->str.len+4u)&~3u),lo=SIZE_MAX,hi=SIZE_MAX;
        if (sz>SJ_SLAB_MAX_SIZE) abort();
        for (unsigned i=0;i<SJ_SLAB_NCLASSES;i++) {
          if (sizes[i]>=sz && sizes[i]<hi) hi=sizes[i];
          if (sizes[i]>=sz-4u && sizes[i]<lo) lo=sizes[i];
        }
#ifdef CAMP_STRING_PAGES
#ifdef camp_folded
        if (camp_folded(&o->str)) {
          if (sz<32 || (sz>104 && sz<=256) || (sz&7u) ||
              camp_link_word(&o->str)!=(char *)&o->str.hash) abort();
          lo=sz-8;
        } else
#endif
        if (!(sz&4u)) {
          uintptr_t p=(uintptr_t)&o->str, start=p&~(uintptr_t)4095;
          size_t offset=(p&4095)-64u, stride=sz-8u;
          size_t index=offset/stride;
          if (sz>256 || offset%stride ||
              index>=(4096u-72u)/(stride+4u) ||
              (uintptr_t)camp_link_word(&o->str)!=start+4092u-4u*index) abort();
          lo=sz-4u;
          side++;
          side_bytes+=lo;
        } else if (gg->camp_string_tail[sz>>3]&8u) {
          size_t offset=((uintptr_t)&o->str&4095u)-64u;
          if (sz>256u || offset%(sz-4u) || offset+sz-4u>4024u ||
              (char *)&o->str+sz!=camp_link_word(&o->str)) abort();
          lo=sz-4u;
          side_bytes+=lo;
        }
#endif
        if (hi==SIZE_MAX || lo>=hi) abort();
        saved+=hi-lo;
        packed++;
      }
      o=camp_str_next(g,o);
    }
  }
  if (seen!=g->str.num) abort();
  /* Charge both body and link as live slots. Page slack and block
     headers are included in PSS, not estimated from the occupancy. */
  live+=side_bytes;
#ifdef CAMP_STRING_PAGES
  if(side_bytes>gg->camp_page_blocks*65536ull) abort();
  printf("sidelinks=%zu page_blocks=%u unique_rows=%u row_bytes_saved=%zu ",
         side,gg->camp_page_blocks,gg->camp_private_count,gg->camp_private_saved);
#endif
  printf("packed=%zu str_slot_saved=%zu ",packed,saved);
#endif
  printf("str_count=%u heads_bytes=%zu ", (unsigned)G(L)->str.num,
#ifdef CAMP_REGION_HEADS
         ((size_t)G(L)->str.mask + 1u) * camp_head_bytes(G(L)));
#else
         ((size_t)G(L)->str.mask + 1u) * sizeof(*G(L)->str.tab));
#endif
  printf("slots_bytes=%zu shapes=%u shape_bytes=%zu shape_marks=%zu ",
         live,(unsigned)gg->sj_shape_count,shapes,roots);
}
static int live_guid(lua_State *L) {
  const char *fields[]={"enabled"};
  uint32_t id=(uint32_t)luaL_checknumber(L,2);
  lua_pushinteger(L,starvejit_table_has_any_nonzero_field(L,1,id,fields,1));
  return 1;
}
static int gather(lua_State *L) {
  const uint32_t ids[] = {0,1,7,17,4097,0x80000001u,0xffffffffu,8,
                          65537,1,7,2,1234567,4098,4097,4096,4999};
  starvejit_table_gather_ints(L,1,ids,(int)(sizeof(ids)/sizeof(ids[0])));
  return 1;
}

static int native_field(lua_State *L) {
  const char *k=luaL_checkstring(L,2);
  lua_getfield(L,1,k);
  return 1;
}

static int filters(lua_State *L) {
  static const char *const keys[]={"move_dirty","absent_event","health_dirty",NULL};
  uint8_t mask[4];
  int result=starvejit_filter_dirty_events(L,1,1,0,NULL,NULL,NULL,NULL,NULL,0,
                                            keys,NULL,4,mask);
  int missing=starvejit_check_components_no_field(L,1,1,"OnUpdate",8,NULL,NULL,NULL,0);
  lua_pushinteger(L,result);
  lua_pushinteger(L,mask[0]+2*mask[1]+4*mask[2]+8*mask[3]);
  lua_pushinteger(L,missing);
  return 3;
}

static long resident(void) {
  long rss=-1;
  FILE *f=fopen("/proc/self/smaps_rollup","r");
  if(f) {
    char buf[240];
    while(fgets(buf,sizeof buf,f))
      if(sscanf(buf,"Rss: %ld",&rss)==1) break;
    fclose(f);
  }
  return rss;
}
/* mincore reports residency of all VM reserve mappings, including idle
   blocks. Neither this read nor smaps_rollup asks the VM to fault pages. */
static long pool_kib(lua_State *L) {
  size_t pages=0;
  for(SJSlabSuper *s=G2GG(G(L))->sj_slab_res_supers;s;s=s->next) {
    unsigned char vec[256];
    for(size_t off=0;off<s->size;) {
      size_t len=s->size-off;
      if(len>sizeof(vec)*4096) len=sizeof(vec)*4096;
      if(mincore((char *)s->base+off,len,vec)!=0) return -1;
      for(size_t i=0;i<len/4096;i++) pages+=vec[i]&1;
      off+=len;
    }
  }
  return (long)pages*4;
}
static int sample(lua_State *L) {
  long passive=resident(),pool=pool_kib(L);
  size_t ready=starvejit_prefault_reserve(L,16u<<20);
  SJRuntimeSnapshot stats={0};
  starvejit_get_runtime_snapshot(L,&stats);
  printf("methods=%llu mcode=%llu ",(unsigned long long)stats.mjit_compiled_funcs,
         (unsigned long long)stats.mjit_mcode_bytes);
  slots(L);
  printf("passive_kib=%ld pool_kib=%ld ",passive,pool);
  printf("%s rss_kib=%ld ready_kib=%zu heap_kib=%d\n",luaL_checkstring(L,1),resident(),ready/1024,lua_gc(L,LUA_GCCOUNT,0));
  return 0;
}
static int ref_length(lua_State *L) {
  lua_pushinteger(L, (lua_Integer)lua_objlen(L, 1));
  return 1;
}

static int tick(lua_State *L) {
  starvejit_jit_frame_reset(L);
  starvejit_gc_step_budget(L,0.001f);
  return 0;
}
int main(int argc,char **argv) {
  setbuf(stdout,NULL);
  lua_State *L=luaL_newstate();
  if(!L) return 2;
  luaL_openlibs(L);
  luaJIT_setmode(L,0,LUAJIT_MODE_ENGINE|LUAJIT_MODE_ON);
  lua_register(L,"sample",sample);
  lua_register(L,"tick",tick);
  lua_register(L,"ref_length",ref_length);
  lua_register(L,"native_field",native_field);
  lua_register(L,"gather",gather);
  lua_register(L,"live_guid",live_guid);
  lua_register(L,"filters",filters);
  if(luaL_loadfile(L,argc>=2?argv[1]:"workload.lua")||lua_pcall(L,0,1,0)) {
    fprintf(stderr,"workload error: %s\n",lua_tostring(L,-1));return 3;
  }
  SJRuntimeSnapshot stats={0};
  starvejit_get_runtime_snapshot(L,&stats);
  printf("checksum=%d baseline=%llu failed=%llu traces=%llu\n",(int)lua_tointeger(L,-1),
    (unsigned long long)stats.mjit_compiled_funcs,(unsigned long long)stats.mjit_failed_funcs,
    (unsigned long long)stats.traces_compiled);
  int ok=lua_tointeger(L,-1)==76507500 && stats.mjit_compiled_funcs>0;
  lua_close(L);
  return ok?0:4;
}
