/* L_CT4IT02_1698W: GC9B72 via QSPI, BL6178 via I2C1. */
#include "badge.h"
#include "liot_os.h"
#include "liot_log.h"
#include "liot_gpio2.h"
#include "liot_lcd.h"
#include "liot_tp.h"
#include "liot_sleep.h"
#include "liot_power.h"
#include "cmsis_os2.h"
#include "liot_rtc.h"

LIOT_ADD_DISPLAY(liot_gc9b72_dev);
LIOT_ADD_TP_DEV(g_liot_tp_bl6178);

typedef struct { uint16_t x,y; bool pressed, start; } Sample;
static osMessageQueueId_t samples;
static void transfer_done(void) {}

#if defined(TYPE_EC718UM)
/* 1698W V02, F8D_A pin map. GPIO numbers differ from module pin numbers.
 * U103 and the load switch feed CON300 pin 19. U104 independently feeds
 * LEDA on pin 23. The PWM on module pin 100 only switches LEDK. */
static bool enable_display_rails(void)
{
    int rc=Liot_GpioInit(L_GPIO_25,L_IO_OUTPUT,L_IO_HIGH,NULL); /* pin 16, LDO33_EN */
    if (rc) { liot_trace("[badge] LDO33_EN failed rc=%d\r\n",rc); return false; }
    liot_rtos_task_sleep_ms(10);
    rc=Liot_GpioInit(L_GPIO_27,L_IO_OUTPUT,L_IO_HIGH,NULL); /* pin 20, 3V3_EN */
    if (rc) { liot_trace("[badge] 3V3_EN failed rc=%d\r\n",rc); return false; }
    rc=Liot_GpioInit(L_GPIO_24,L_IO_OUTPUT,L_IO_HIGH,NULL); /* pin 101, 2V9_EN */
    if (rc) { liot_trace("[badge] 2V9_EN failed rc=%d\r\n",rc); return false; }
    liot_rtos_task_sleep_ms(30);
    return true;
}
#endif

static liot_lcd_handle_t open_display(void)
{
    static liot_lcd_config_t cfg = {
        .interface = {
            .type=LIOT_LCD_INTERFACE_QSPI,
            .qspi={.num=LIOT_LSPI_PORT2,.cmd_line=LIOT_QSPI_DATA_LINE_1,
                   .data_line=LIOT_QSPI_DATA_LINE_4,.instruction=0x32,.speed=LIOT_LSPI_51MHZ,
                   .sync=true,.cs=LIOT_LSPI_CS0,.cb=transfer_done},
            .blk.type=LIOT_LCD_BACKLIGHT_PWM,.blk.pin=100,.blk.pwm_num=LIOT_PWM_0,
            .rst.pin=78,.rst.delay=100
        },
        .lcdDev=&liot_gc9b72_dev
    };
    Liot_AonPowerCtl(true);
    Liot_SetVoltage(L_DOMAIN_ALL,L_VOLT_3_30V);
    LiotSleepModeCfg_t sleep={LIOT_SLEEP_MODE_NORMAL};
    Liot_SleepSetMode(&sleep);
#if defined(TYPE_EC718UM)
    if (!enable_display_rails()) return NULL;
#else
    Liot_GpioInit(L_GPIO_25,L_IO_OUTPUT,L_IO_HIGH,NULL);
    Liot_GpioInit(L_GPIO_27,L_IO_OUTPUT,L_IO_HIGH,NULL);
#endif
    return liot_lcd_init(&cfg);
}

static void on_touch(liot_tp_touch_data_t *t,void *ctx)
{
    (void)ctx;
    if (!t || !samples) return;
    Sample s={0};
    if (t->touch_cnt && t->point[0].event!=LIOT_TP_EVT_UP) {
        if (t->point[0].event==LIOT_TP_EVT_NONE) return;
        s.pressed=true; s.x=t->point[0].x; s.y=t->point[0].y;
        s.start=t->point[0].event==LIOT_TP_EVT_DOWN;
    }
    if (osMessageQueuePut(samples,&s,0,0)!=osOK) {
        Sample old;
        osMessageQueueGet(samples,&old,NULL,0);
        osMessageQueuePut(samples,&s,0,0);
    }
}

/* SDK 1.7's interrupt worker drops empty reports. BL6178 can signal
 * release either as an explicit UP or by clearing its point count. */
static int read_contact(liot_tp_handle_t tp,liot_tp_touch_data_t *data)
{
    int rc=g_liot_tp_bl6178.func.read_touch(tp,data);
    if (!rc && data && !data->touch_cnt) {
        data->touch_cnt=1;
        data->point[0].event=LIOT_TP_EVT_UP;
    }
    return rc;
}

static bool open_touch(void)
{
    static liot_tp_sensor_t sensor;
    static liot_tp_config_t cfg={
        .interface_type=LIOT_TP_IF_I2C,
        .i2c={.num=1,.sda=66,.scl=57,.addr=0x2c,.scl_func=3,.sda_func=2},
        .rst={.pin=28,.delay_ms=100,.active_low=1},
        .int_pin={.pin=19,.signal=L_INT_EDGE_FALL,.pull=LIOT_FORCE_PULL_UP},
        .sensor=&sensor,.fw_auto_update=0
    };
    sensor=g_liot_tp_bl6178;
    sensor.func.read_touch=read_contact;
    samples=osMessageQueueNew(24,sizeof(Sample),NULL);
    if (!samples) return false;
    liot_tp_handle_t tp=liot_tp_init(&cfg);
    return tp && liot_tp_register_int_callback(tp,on_touch,NULL,NULL,NULL)==LIOT_TP_SUCCESS
              && liot_tp_enable_int(tp,true)==LIOT_TP_SUCCESS;
}

void badge_read_touch(BadgeInput *in)
{
    static bool started, ready, down;
    static int x0, y0, x=SIDE/2, y=SIDE/2;
    if (!started) {
        started=true;
        ready=open_touch();
        if (!ready) liot_trace("[badge] touch unavailable");
    }
    if (!ready) return;
    Sample s;
    while (osMessageQueueGet(samples,&s,NULL,0)==osOK) {
        if (s.pressed) {
            x=clamp(s.x,0,SIDE-1); y=clamp(s.y,0,SIDE-1);
            if (!down || s.start) { x0=x; y0=y; in->touched=true; }
            down=true;
        } else if (down) {
            down=false;
            in->released=true;
            break; /* Preserve consecutive taps between refreshes. */
        }
    }
    in->x=x;
    in->y=y;
    if (down || in->released) { in->dx=x-x0; in->dy=y-y0; }
    in->down=down;
}

void badge_read_rtc(BadgeInput *in)
{
    static uint32_t poll;
    static bool sampled, valid;
    static liot_rtc_time_s tm;
    if (!sampled || in->ms-poll>=250) {
        sampled=true;
        poll=in->ms;
        valid=liot_rtc_get_time(&tm)==LIOT_RTC_SUCCESS &&
            tm.tm_year>=2000 && tm.tm_year<=2100 && tm.tm_mon>=1 && tm.tm_mon<=12 &&
            tm.tm_mday>=1 && tm.tm_mday<=31 && (unsigned)tm.tm_hour<24 &&
            (unsigned)tm.tm_min<60 && (unsigned)tm.tm_sec<60;
    }
    in->clock_ok=valid;
    if (valid) {
        in->year=tm.tm_year; in->month=tm.tm_mon; in->day=tm.tm_mday;
        in->hour=tm.tm_hour; in->minute=tm.tm_min; in->second=tm.tm_sec;
    }
}

void badge_display_run(BadgeFrame draw)
{
    if (!draw) return;
    liot_lcd_handle_t lcd=open_display();
    if (!lcd) { liot_trace("[badge] LCD init failed"); return; }
    int brightness=liot_lcd_set_brightness(lcd,80);
    if (brightness!=LIOT_LCD_OK) liot_trace("[badge] backlight failed rc=%d\r\n",brightness);
    bool write_failed=false;
    uint32_t last=osKernelGetTickCount(), freq=osKernelGetTickFreq(), fraction=0, ms=0;
    if (!freq) freq=1000;
    for (;;) {
        uint32_t now=osKernelGetTickCount();
        fraction+=(now-last)*1000U;
        ms+=fraction/freq;
        fraction%=freq;
        last=now;
        BadgeInput in={.ms=ms, .x=SIDE/2, .y=SIDE/2};
        draw(&in);
        int rc=LIOT_LCD_OK;
        if (!in.skip_refresh || write_failed)
            rc=liot_lcd_write(lcd,0,0,SIDE-1,SIDE-1,(uint8_t *)badge_pixels);
        if (rc!=LIOT_LCD_OK) {
            if (!write_failed) liot_trace("[badge] LCD write failed rc=%d\r\n",rc);
            liot_rtos_task_sleep_ms(100);
        }
        write_failed=rc!=LIOT_LCD_OK;
        uint32_t work=(osKernelGetTickCount()-now)*1000U/freq;
        uint32_t period=in.frame_ms ? in.frame_ms : 50;
        liot_rtos_task_sleep_ms(work<period?period-work:1);
    }
}
