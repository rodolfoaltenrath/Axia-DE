#ifndef AXIA_DISPLAY_JSON_H
#define AXIA_DISPLAY_JSON_H
#include <stdint.h>
#include <drm/drm_mode.h>
/* Transient snapshot: mode buffers remain owned by KMS until serialization finishes. */
typedef struct {
    uint32_t id, mm_w, mm_h;
    char connector[48], identity[96], name[64], vendor[4];
    int builtin, connected, current, active, diagonal, pref_w, pref_h;
    int mode_w, mode_h, mode_rate, rotation, scale, recommended;
    int x, y, w, h, pw, ph;
    int has_saved, saved_w, saved_h, saved_refresh, saved_rotation, saved_scale;
    const struct drm_mode_modeinfo *modes;
    int nmodes;
} DisplayJsonOutput;
typedef struct {
    int on_monitor, scale, rotation, mirror, capture_all, width, height;
    int temperature, gamma_size, soft_tint, max_outputs;
} DisplayJsonState;
/* Returns a malloc-owned JSON response, or NULL for invalid input or failed final allocation. */
char *axia_display_list_json(const DisplayJsonState *state, const DisplayJsonOutput *outputs, int count, const char *backlight_root);
#endif
