#pragma once
#include <stdint.h>
#include <stdbool.h>
#define SIDE 360
typedef uint32_t Ink; /* 0xRRGGBB */
typedef struct {
    uint32_t ms;
    int x, y, dx, dy;
    bool down, released;
    bool clock_ok;
    int year, month, day, hour, minute, second;
    bool tilt_ok;
    int ax, ay, az;
    bool touched; /* New contact, including a whole tap between two frames. */
    bool skip_refresh; /* Callback may leave the previous image on the LCD. */
    uint16_t frame_ms; /* Zero keeps the default 50 ms frame period. */
} BadgeInput;

typedef struct { int w, h; const uint8_t *a4; } Label;
extern uint16_t badge_pixels[SIDE * SIDE];
/* Call from user_main. The display loop only supplies elapsed time.
 * In the frame callback, read the inputs the application actually uses. */
typedef void (*BadgeFrame)(BadgeInput *input);
void badge_display_run(BadgeFrame draw);
void badge_read_touch(BadgeInput *input);
void badge_read_rtc(BadgeInput *input);
void badge_read_tilt(BadgeInput *input);
void gradient(int y0, int y1, Ink top, Ink bottom);
Ink mix(Ink a, Ink b, int value, int max);
void box(int x,int y,int w,int h,Ink c);
void disc(int x,int y,int radius,Ink c);
void oval(int x,int y,int rx,int ry,Ink c);
void line(int x0,int y0,int x1,int y1,int width,Ink c);
void ring(int x,int y,int radius,int width,Ink c);
void label(const Label *s,int cx,int cy,Ink c);
int wave(int degrees, int amplitude);
static inline int clamp(int x,int lo,int hi) { return x<lo?lo:x>hi?hi:x; }
static inline int mag(int x) { return x<0?-x:x; }
static inline int max2(int a,int b) { return a>b?a:b; }
static inline int min2(int a,int b) { return a<b?a:b; }
static inline void star(int x,int y,int r,Ink c) {
    box(x-r,y,2*r+1,1,c);
    box(x,y-r,1,2*r+1,c);
    if (r>=4) box(x-1,y-1,3,3,c);
}
