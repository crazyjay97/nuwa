/* Optional SC7A20H input on I2C0. No bus access before the first read. */
#include "badge.h"
#include "liot_log.h"
#include "liot_gpio2.h"
#include "liot_i2c.h"
#include "sc7a20h.h"
#include "pinmap.h"

static sc7a20h_dev_t accel;
extern const sc7a20h_hal_t g_sc7a20h_hal_liot;

static bool open_accel(void)
{
    sc7a20h_config_t cfg={.range=SC7A20H_RANGE_4G,.odr=SC7A20H_ODR_100HZ,
                          .mode=SC7A20H_MODE_HI_PERF,.high_pass_filter=false};
    return Liot_SetPinFunc(SC7A20H_I2C_SDA_PIN,SC7A20H_I2C1_SDA_FUNC)==L_GPIO_ERR_SUCCESS
        && Liot_SetPinFunc(SC7A20H_I2C_SCL_PIN,SC7A20H_I2C1_SCL_FUNC)==L_GPIO_ERR_SUCCESS
        && liot_I2cInit(0,LIOT_STANDARD_MODE)==LIOT_I2C_SUCCESS
        && sc7a20h_init(&accel,&g_sc7a20h_hal_liot)==SC7A20H_OK
        && sc7a20h_apply_config(&accel,&cfg)==SC7A20H_OK;
}

void badge_read_tilt(BadgeInput *in)
{
    static bool started, ready;
    static int failures;
    if (!started) {
        started=true;
        ready=open_accel();
        if (!ready) liot_trace("[badge] tilt unavailable");
    }
    in->tilt_ok=false;
    if (!ready) return;
    sc7a20h_accel_data_t xyz;
    if (sc7a20h_read_accel(&accel,&xyz)==SC7A20H_OK) {
        in->ax=xyz.x; in->ay=xyz.y; in->az=xyz.z;
        in->tilt_ok=true;
        failures=0;
    } else if (++failures>=5) {
        ready=false;
        liot_trace("[badge] tilt lost");
    }
}
