/* SPDX-License-Identifier: MIT */
/* Synthetic 5 x 5 ordinary 24-entity cells, same centre with changing
 * radius. Verify the exact result order against a non-indexed scan. */
#define main original_suite
#include "tests/c_api/dst_linux/test_dst_opt_linux_r17.c"
#undef main
#include <time.h>
#include <stdio.h>
#include <assert.h>
extern void camp_test_note_move(int32_t,int32_t,const void *);
enum { SIDE=5, N=24, COUNT=SIDE*SIDE*N };
static FakeEnt512 actors[COUNT];
static void *refs[COUNT];
static SjFindEntItem out[COUNT];
static SjSpatialCell cells[SIDE*SIDE];
static uint32_t tags[COUNT][2];
static double micros(void) {struct timespec t; clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);return t.tv_sec*1e6+t.tv_nsec*.001;}
static unsigned probe(unsigned j,int check) {
  float x=j%64<32?80:78,z=79, r=33+5*(j%8);
  uint32_t wanted=201;
  int tagged=(j&8)!=0;
  size_t n=sj_find_ent_scan_cells_raw(cells,cells+SIDE*SIDE,32,x,0,z,r,
     tagged?&wanted:NULL,tagged,NULL,0,NULL,0,out,COUNT);
  if(check) {
    size_t used=0;
    for(unsigned i=0;i<COUNT;i++){
      float dx=x-*(float*)(actors[i].raw+0x1e8),dy=*(float*)(actors[i].raw+0x1ec),dz=z-*(float*)(actors[i].raw+0x1f0);
      float d=dx*dx+dy*dy+dz*dz;
      if(d<=r*r && (!tagged || tags[i][0]==wanted)) {
         assert(used<n && out[used].guid==5000+i && out[used].dist2==d); ++used;
      }
    }
    assert(n==used);
  }
  return (unsigned)n*65599u+(n?out[n-1].guid:0);
}
int main(void){
  for(unsigned c=0;c<SIDE*SIDE;c++){
    unsigned x=c/SIDE,z=c%SIDE;
    cells[c]=(SjSpatialCell){x,z,refs+c*N,refs+(c+1)*N,refs+(c+1)*N};
    for(unsigned i=c*N;i<(c+1)*N;i++){
      tags[i][0]=(i%3==0)?201:202; tags[i][1]=211; refs[i]=actors+i;
      init_fake_ent(actors+i,5000+i,x*32+(i*13)%31+.5f,i%3,z*32+(i*7)%31+.5f,0,tags[i],2);
    }
  }
  sj_fe_test_snapshots(1);
  for (unsigned i=0;i<64;i++)probe(i,1);
  unsigned k=7*N+1;
  *(float *)(actors[k].raw+0x1e8)=32.25f;
  camp_test_note_move(1,2,actors+k);
  for (unsigned i=0;i<64;i++)probe(i,1);
  unsigned sum=0;
  double elapsed[5];
  for(unsigned w=0;w<5;w++){
    double start=micros();
    for(unsigned j=0;j<4096;j++)sum=sum*33u+probe(j,0);
    elapsed[w]=micros()-start;
  }
  printf("RANGE checked=128 us=%.0f,%.0f,%.0f,%.0f,%.0f fingerprint=%u\n",elapsed[0],elapsed[1],elapsed[2],elapsed[3],elapsed[4],sum);
  return 0;
}
