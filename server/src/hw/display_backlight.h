#ifndef AXIA_DISPLAY_BACKLIGHT_H
#define AXIA_DISPLAY_BACKLIGHT_H
/* Read a sysfs backlight directory into a malloc-owned JSON array; NULL for invalid input or a failed final allocation. */
char *axia_display_backlights_json(const char *root);
#endif
