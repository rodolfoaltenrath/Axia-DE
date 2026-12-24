#ifndef AXIA_DISPLAY_ACTIONS_H
#define AXIA_DISPLAY_ACTIONS_H
#include "display.h"
#include "display_config.h"
int axia_display_arrange(const DisplayPlan *plan, Conf *live, Conf *undo, DisplaySync *sync,
    uint32_t conn, int x, int y, int apply, int *sx, int *sy);
int axia_display_set_main(const DisplayPlan *plan, Conf *live, Conf *undo, DisplaySync *sync,
    uint32_t conn, const char *identity);
int axia_display_keep_plan(const DisplayPlan *plan, Conf *saved, Conf *live, Conf *undo);
#endif
