#ifndef AXIA_DISPLAY_PLAN_H
#define AXIA_DISPLAY_PLAN_H
#include "display.h"
#include "display_config.h"
/* Builds the plan using the supplied configuration and a synchronous KMS output snapshot. */
int axia_display_plan(const Conf *conf, const KmsOutput *outputs, int n, DisplayPlan *plan,
    const char *(*connector_name)(uint32_t));
int axia_display_pick(const Conf *conf, const KmsOutput *outputs, int n, int *index,
    struct drm_mode_modeinfo *mode, const char *(*connector_name)(uint32_t));
#endif
