#ifndef AXIA_DISPLAY_STATE_H
#define AXIA_DISPLAY_STATE_H
#include "display.h"
#include "display_config.h"
#include "display_idle.h"
#include <limits.h>
#include <stddef.h>
/* Rust-owned; accessed only on the compositor thread, with no references held across callbacks. */
typedef struct {
    const DisplayHost *host;
    char path[PATH_MAX];
    Conf saved, live, undo;
    int capture_all;
    DisplaySync sync;
    DisplayPlan cur;
    int kelvin, soft;
    uint8_t lut[3][256];
    DisplayIdle idle;
    unsigned hotplug_seq;
} DisplayState;
DisplayState *axia_display_state_checked(size_t size, const size_t *offsets, size_t count);
#endif
