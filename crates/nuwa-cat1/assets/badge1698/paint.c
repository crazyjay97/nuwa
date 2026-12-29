#include "badge.h"

uint16_t badge_pixels[SIDE * SIDE] __attribute__((aligned(32)));

static uint16_t rgb565(Ink c)
{
    return ((c >> 8) & 0xf800) | ((c >> 5) & 0x07e0) | ((c >> 3) & 31);
}

Ink mix(Ink a, Ink b, int t, int n)
{
    int r = ((int)(a>>16)*(n-t) + (int)(b>>16)*t)/n;
    int g = (((a>>8)&255)*(n-t) + ((b>>8)&255)*t)/n;
    int blue = ((a&255)*(n-t) + (b&255)*t)/n;
    return (r<<16) | (g<<8) | blue;
}

void box(int x,int y,int w,int h,Ink c)
{
    int end = min2(SIDE,x+w), bottom = min2(SIDE,y+h);
    uint16_t p = rgb565(c);
    x = max2(0,x);
    if (x>=end) return;
    for (int j=max2(0,y);j<bottom;++j) {
        uint16_t *row = &badge_pixels[j*SIDE];
        for (int i=x;i<end;i++) row[i]=p;
    }
}

void gradient(int start,int end,Ink a,Ink b)
{
    for (int i=start;i<end;i++) box(0,i,SIDE,1,mix(a,b,i-start,max2(1,end-start-1)));
}

void oval(int x,int y,int rx,int ry,Ink c)
{
    if (rx<1 || ry<1) return;
    int half=rx;
    for (int i=0;i<=ry;i++) {
        while (half>0 && half*half*ry*ry > (ry*ry-i*i)*rx*rx) half--;
        box(x-half,y+i,half*2+1,1,c);
        if (i) box(x-half,y-i,half*2+1,1,c);
    }
}

void disc(int x,int y,int r,Ink c) { oval(x,y,r,r,c); }

void line(int x,int y,int ex,int ey,int w,Ink c)
{
    int dx=mag(ex-x), sx=x<ex?1:-1, dy=-mag(ey-y), sy=y<ey?1:-1, e=dx+dy;
    for (;;) {
        box(x-w/2,y-w/2,w,w,c);
        if (x==ex && y==ey) break;
        int e2=2*e;
        if (e2>=dy) {e+=dy;x+=sx;}
        if (e2<=dx) {e+=dx;y+=sy;}
    }
}

void ring(int cx,int cy,int r,int width,Ink c)
{
    int outer=r, inner=max2(0,r-width), ri=inner;
    for (int y=0;y<=r;y++) {
        while (outer*outer+y*y>r*r) outer--;
        while (inner>0 && inner*inner+y*y>ri*ri) inner--;
        for (int k=0;k<(y?2:1);k++) {
            int j=k?cy-y:cy+y;
            if (y>=ri) box(cx-outer,j,outer*2+1,1,c);
            else {
                box(cx-outer,j,outer-inner,1,c);
                box(cx+inner+1,j,outer-inner,1,c);
            }
        }
    }
}

/* Antialiased text is rasterized once on the host, two pixels per byte. */
void label(const Label *s,int cx,int cy,Ink c)
{
    for(int y=0;y<s->h;y++) for(int x=0;x<s->w;x++) {
        int i=x+y*s->w, a=(s->a4[i/2]>>((i&1)*4))&15;
        int px=cx+x-s->w/2, py=cy+y-s->h/2;
        if (!a || (unsigned)px>=SIDE || (unsigned)py>=SIDE) continue;
        uint16_t *p=&badge_pixels[py*SIDE+px];
        Ink bg=((*p&0xf800u)<<8)|((*p&0x7e0u)<<5)|((*p&31u)<<3);
        *p=rgb565(a==15?c:mix(bg,c,a,15));
    }
}

int wave(int degrees,int amplitude)
{
    static const int16_t q[] = {0,18,36,54,71,89,107,125,143,160,178,195,213,230,248,265,282,299,316,333,350,367,384,400,416,433,449,465,481,496,512,527,543,558,573,587,602,616,630,644,658,672,685,698,711,724,737,749,761,773,784,796,807,818,828,839,849,859,868,878,887,896,904,912,920,928,935,943,949,956,962,968,974,979,984,989,994,998,1002,1005,1008,1011,1014,1016,1018,1020,1022,1023,1023,1024,1024};
    int a=degrees%360;
    if (a<0) a+=360;
    int j=a%180;
    int v=(q[j<=90?j:180-j]*amplitude+512)/1024;
    return a>=180?-v:v;
}
