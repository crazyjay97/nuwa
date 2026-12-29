ifeq ($(BOARD),badge1698)
ifeq ($(filter NT26F9D0/F9D_A NT26F8D0/F8D_A,$(MODEM)/$(MODEMPKG)),)
$(error badge1698 requires NT26F9D0/F9D_A or NT26F8D0/F8D_A)
endif
BUILD_COMP_THIRDPART_EN := y
BUILD_DRIVER_LCD_EN := y
BUILD_DRIVER_TP_EN := y
ifneq ($(NUWA_LVGL),y)
IOINI := $(NUWA_DIR)/badge1698/iodriver.ini
CFLAGS_INC += -I$(NUWA_DIR)/badge1698
obj-y += badge1698/board.o badge1698/paint.o
# The SDK ships SC7A20H as an example. Keep it optional for SDKs without it.
# Unreferenced inputs are dropped by the SDK linker (--gc-sections).
SENSOR_DIR := examples/L_CT4IT02_1698W/driver/src/sc7a20h
SENSOR_OBJS := $(SENSOR_DIR)/PAL/sc7a20h.o $(SENSOR_DIR)/HAL/sc7a20h_hal_cfg.o
ifeq ($(words $(wildcard $(addprefix $(TOP)/,$(SENSOR_OBJS:.o=.c)))),2)
obj-y += badge1698/tilt.o $(SENSOR_OBJS)
$(addprefix $(BUILDDIR)/,badge1698/tilt.o $(SENSOR_OBJS)): private CFLAGS_INC += -I$(TOP)/$(SENSOR_DIR)/PAL -I$(TOP)/$(SENSOR_DIR)/HAL
$(addprefix $(BUILDDIR)/,$(SENSOR_OBJS)): private CFLAGS += -include string.h -include cmsis_os2.h
endif
endif
endif

ifneq ($(wildcard $(CAT1_PROJECT_DIR)/default.ini),)
DEFINI := $(CAT1_PROJECT_DIR)/default.ini
endif
ifneq ($(wildcard $(CAT1_PROJECT_DIR)/iodriver.ini),)
IOINI := $(CAT1_PROJECT_DIR)/iodriver.ini
endif

CFLAGS_INC += $(addprefix -I$(CAT1_PROJECT_DIR)/,$(APP_INC_DIRS))
APP_FILES := $(foreach dir,$(APP_SRC_DIRS),$(wildcard $(CAT1_PROJECT_DIR)/$(dir)/*.c))
APP_FILES := $(patsubst $(CAT1_PROJECT_DIR)/%,%,$(APP_FILES)) $(APP_SOURCES)
ifeq ($(strip $(APP_FILES)),)
$(error No application sources found under $(CAT1_PROJECT_DIR))
endif
ifneq ($(strip $(filter /%,$(APP_FILES)) $(findstring ../,$(APP_FILES)) $(filter-out %.c,$(APP_FILES))),)
$(error Application sources must be project-relative .c files)
endif
APP_OBJS := $(addprefix $(BUILDDIR)/project/,$(APP_FILES:.c=.o))

$(BUILDDIR)/project/%.o: $(CAT1_PROJECT_DIR)/%.c $(CAT1_PROJECT_DIR)/nuwa.toml
	@mkdir -p $(dir $@)
	$(ECHO) CC $<
	$(Q)cd $(CAT1_PROJECT_DIR) && $(CC) $(CFLAGS) $(CFLAGS_CPU) $(CFLAGS_INC) $(CFLAGS_DEFS) $(APP_CFLAGS) -MMD -MP -c $< -o $@

libusr-y += lib_custom_$(PROJECT).a
$(BUILDDIR)/lib/libusr/lib_custom_$(PROJECT).a: $(APP_OBJS)
	@mkdir -p $(dir $@)
	$(ECHO) AR $@
	$(Q)rm -f $@
	$(Q)$(AR) -cr $@ $^
