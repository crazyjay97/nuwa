# Invoked with make -C <application>/gccout/.nuwa. All writes stay under gccout.
override NUWA_DIR := $(CURDIR)
override BUILDDIR := $(abspath ..)
override CAT1_PROJECT_DIR := $(abspath ../..)
override TOP := $(shell cd "$(subst \,/,$(CAT1_SDK))" && pwd)
override GCC_PATH := $(shell cd "$(subst \,/,$(NUWA_GCC))" && pwd)
override TOOLCHAIN := GCC
ifeq ($(OS),Windows_NT)
BUILD_ENV := windows
else
BUILD_ENV := linux
endif
ifeq ($(wildcard $(TOP)/rules/Makefile.tools),)
$(error Cannot locate SDK at $(CAT1_SDK))
endif

APP_SRC_DIRS := src
APP_INC_DIRS := inc
APP_SOURCES :=
NUWA_LVGL := n
include $(NUWA_DIR)/project.mk
BINNAME := $(PROJECT)_$(MODEM)
include rules.mk
