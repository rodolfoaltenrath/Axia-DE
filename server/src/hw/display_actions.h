#ifndef AXIA_DISPLAY_ACTIONS_H
#define AXIA_DISPLAY_ACTIONS_H
#include "display.h"
#include "display_config.h"
int axia_display_arrange(const DisplayPlan *plan, Conf *live, Conf *undo, DisplaySync *sync,
    uint32_t conn, int x, int y, int apply, int *sx, int *sy);
int axia_display_set_main(const DisplayPlan *plan, Conf *live, Conf *undo, DisplaySync *sync,
    uint32_t conn, const char *identity);
int axia_display_keep_plan(const DisplayPlan *plan, Conf *saved, Conf *live, Conf *undo);
int axia_display_mode_args_valid(int rotation, int scale);
int axia_display_request_snapshot(Conf *live, Conf *undo, DisplaySync *sync, const KmsOutput *outputs,
    int n, uint32_t conn, int w, int h, int refresh, int rotation, int scale,
    const char *(*connector_name)(uint32_t));
int axia_display_main_snapshot(const DisplayPlan *plan, Conf *live, Conf *undo, DisplaySync *sync,
    const KmsOutput *outputs, int n, uint32_t conn, const char *(*connector_name)(uint32_t));
int axia_display_set_mirror(Conf *live, Conf *undo, DisplaySync *sync, int on);
#endif
