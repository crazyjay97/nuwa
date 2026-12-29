#include "badge.h"
#include "user_main.h"

static void badge_frame(BadgeInput *input)
{
    /* Add badge_read_rtc(input) or badge_read_tilt(input) here if needed. */
    badge_read_touch(input);

    static int theme;
    if (input->released) theme ^= 1;
    Ink ink = theme ? 0xffac83 : 0x62efd6;
    gradient(0, SIDE, 0x182844, 0x080e21);
    ring(180, 180, 127, 2, ink);
    disc(180, 180, 40 + wave(input->ms / 5, 8), ink);
    if (input->down) disc(input->x, input->y, 9, 0xffffff);
}

void user_main(void)
{
    badge_display_run(badge_frame);
}
