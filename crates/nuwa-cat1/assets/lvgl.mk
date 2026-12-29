# LVGL sources and SDK flags used by the full L_CT4IT02_1698W application.
BUILD_MODE := app
LIOT_LVGL_UI_WATCH_PROFILE := typical
ifeq ($(APP_OPEN_LAYOUT),y)
CODE_REGION_ADJUST :=
else
CODE_REGION_ADJUST := 0x1F4000
endif
BUILD_THPART_LVGL_ENABLE := y
EXDEMO_LVGL_USE_SOURCE_LIB := y
FEATURES := BAJI WATCHFACE ATTITUDE SALARY MAP MP3
ifeq ($(filter y,$(foreach feature,$(FEATURES),$(APP_$(feature)_EN))),)
$(error Select at least one APP_*_EN=y)
endif
CFLAGS_DEFS += $(foreach feature,$(FEATURES),-DAPP_$(feature)_EN=$(if $(filter y,$(APP_$(feature)_EN)),1,0))
CFLAGS_DEFS += -DLV_LVGL_H_INCLUDE_SIMPLE -DBUILD_LVGL_IMAGE_OPT_ENABLE=1
BAJI_PHOTO_ENABLE_JPEG_SUPPORT ?= 1
BAJI_PHOTO_JPEG_MAX_COMPRESSED_SIZE ?= 1048576
CFLAGS_DEFS += -DBAJI_PHOTO_ENABLE_JPEG_SUPPORT=$(BAJI_PHOTO_ENABLE_JPEG_SUPPORT)
CFLAGS_DEFS += -DBAJI_PHOTO_JPEG_MAX_COMPRESSED_SIZE=$(BAJI_PHOTO_JPEG_MAX_COMPRESSED_SIZE)
APP_REV := $(shell git -C "$(CAT1_PROJECT_DIR)" rev-parse --short HEAD 2>/dev/null)
CFLAGS_DEFS += -DAPP_BUILD_GIT_SHORT=\"$(or $(APP_REV),unknown)\" -DAPP_BUILD_PROJECT=\"$(PROJECT)\" -DAPP_BUILD_MODE=\"app\"

UI := driver/src/lvgl
GEN := $(UI)/generated
SENSOR := driver/src/sc7a20h
APP_SRC_DIRS := app/src $(UI) $(GEN) $(GEN)/images_opt $(GEN)/guider_fonts \
                $(UI)/baji_photo $(SENSOR)/PAL $(SENSOR)/HAL
APP_INC_DIRS := driver/inc $(UI) $(GEN) $(GEN)/images_opt app/inc $(SENSOR)/PAL $(SENSOR)/HAL

ifeq ($(APP_WATCHFACE_EN)$(APP_WATCHFACE_EARTH_2015_EN),yy)
APP_SRC_DIRS += $(UI)/watch_earth_2015
APP_INC_DIRS += $(UI)/watch_earth_2015
CFLAGS_DEFS += -DAPP_WATCHFACE_EARTH_2015_EN=1
else
CFLAGS_DEFS += -DAPP_WATCHFACE_EARTH_2015_EN=0
endif
ifeq ($(APP_MAP_EN),y)
APP_SRC_DIRS += features/gnss features/location
APP_INC_DIRS += features/gnss features/location
CFLAGS_DEFS += -DHWDEMO_GNSS_EN -DHWDEMO_LOCATION_EN
endif
ifeq ($(APP_SALARY_EN),y)
APP_SRC_DIRS += features/salary_calculator
APP_INC_DIRS += features/salary_calculator
CFLAGS_DEFS += -DHWDEMO_SALARY_CALCULATOR_EN
endif
ifneq ($(filter y,$(APP_SALARY_EN) $(APP_MP3_EN)),)
APP_SRC_DIRS += features/mp3
APP_INC_DIRS += features/mp3
BUILD_THPART_MP3_ENABLE := y
CFLAGS_DEFS += -DHWDEMO_MP3_EN
endif
ifeq ($(APP_MP3_EN),y)
ifeq ($(wildcard $(CAT1_PROJECT_DIR)/features/mp3/track.mp3),)
$(error Provide features/mp3/track.mp3 to enable the music player)
endif
endif
ifneq ($(wildcard $(CAT1_PROJECT_DIR)/local.h),)
APP_CFLAGS += -include $(CAT1_PROJECT_DIR)/local.h
endif
