/* SPDX-License-Identifier: MIT
 * The unchanged full inverse is the oracle. Check the 32 output words,
 * including signed zeros, on consecutive moves and after a basis change.
 * Optional native check. No game files, game process or network required.
 */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <math.h>

extern void sj_transform_compute_trs_inv(const float *,const float *,float,float *,float *);
extern void camp_test_root_matrix(const float *,const float *,float,float *);
extern float *sj_mat4_inv(float *,const float *);

static void full(const float *p,const float *s,float rad,float *m,float *inv) {
    float angle=rad/0.017453292519943295f, u,v;
    sincosf((angle*3.141592653589793f)/180.0f,&u,&v);
    memset(m,0,16*sizeof(float));
    m[0]=s[0]*v; m[2]=s[0]*u; m[3]=p[0]; m[5]=s[1]; m[7]=p[1];
    m[8]=-s[2]*u; m[10]=s[2]*v; m[11]=p[2]; m[15]=1;
    sj_mat4_inv(inv,m);
}
static uint32_t rnd=7537;
static float noise(void) {
    rnd=rnd*1664525u+1013904223u;
    return (float)((rnd>>8)+1u)/16777216.0f;
}
int main(void) {
    float a[32],b[64];
    const float common[]={0.0f,-0.0f,0.5f,-0.5f,1.0f,1.57079633f,3.14159265f};
    unsigned n=0;
    for(unsigned i=0;i<512;++i) {
        float s[3]={1,1,1};
        if(i%4!=0) for(int k=0;k<3;++k) s[k]=(i&(8u<<k)?-1.0f:1.0f)*(0.1f+3.5f*noise());
        if(i%53==17)s[1]=0;
        float r=(i%8<7)?common[i%8]:6.28f*noise();
        float y=(i%3==0)?0.0f:((i%3==1)?-0.0f:-noise());
        for(unsigned j=0;j<16;++j) for(unsigned t=0;t<4;++t) {
            float x=(j&1?-1.0f:1.0f)*(j&4?0.0f:noise()*256.0f);
            float z=(j&2?-1.0f:1.0f)*(j&8?0.0f:noise()*256.0f);
            float p[3]={x,y,z};
            full(p,s,r,a,a+16);
            if (t&1u) sj_transform_compute_trs_inv(p,s,r,b,b+16);
            else {
                camp_test_root_matrix(p,s,r,b);
                if(memcmp(a,b+32,sizeof(a))) {
                    printf("WORLD BAD %u %u %u\n",i,j,t);
                    return 1;
                }
            }
            ++n;
            if(memcmp(a,b,sizeof(a))) {
                for(int k=0;k<32;++k) if(memcmp(a+k,b+k,4)){
                    printf("MOTION BAD %u %u %u word %d expected %a got %a\n",i,j,t,k,a[k],b[k]);
                    break;
                }
                return 1;
            }
        }
    }
    printf("MOTION OK %u\n",n);
    return 0;
}
