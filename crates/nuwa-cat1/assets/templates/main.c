#include "liot_log.h"
#include "liot_os.h"
#include "user_main.h"

void user_main(void)
{
    while (1) {
        liot_trace("Hello from Nuwa!");
        liot_rtos_task_sleep_s(2);
    }
}
