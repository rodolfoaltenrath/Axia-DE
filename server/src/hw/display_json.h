#ifndef AXIA_DISPLAY_JSON_H
#define AXIA_DISPLAY_JSON_H
#include "display.h"
#include "display_config.h"
/* KMS retains ownership of its output buffers for the duration of this synchronous call. */
char *axia_display_outputs_json(const DisplayPlan *plan, const Conf *saved, int on_monitor,
    int capture_all, int temperature, int gamma_size, int soft_tint, const KmsOutput *outputs,
    int count, const char *backlight_root, const char *(*connector_name)(uint32_t));
#endif
