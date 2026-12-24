/* Display idle deadlines and state, implemented in Rust. */
#ifndef AXIA_DISPLAY_IDLE_H
#define AXIA_DISPLAY_IDLE_H

typedef struct { int off_s, lock_s, sleep_s, done, off; double last; } DisplayIdle;
enum { DISPLAY_IDLE_OFF = 1, DISPLAY_IDLE_LOCK = 2, DISPLAY_IDLE_SLEEP = 4, DISPLAY_IDLE_WAKE = 8 };
void axia_display_idle_configure(DisplayIdle *, int off, int lock, int sleep, double now);
void axia_display_idle_attached(DisplayIdle *, double now);
void axia_display_idle_detached(DisplayIdle *);
int axia_display_idle_activity(DisplayIdle *, double now);
int axia_display_idle_wake(DisplayIdle *);
int axia_display_idle_is_off(const DisplayIdle *);
double axia_display_idle_timeout(const DisplayIdle *, double now, int connected);
int axia_display_idle_due(const DisplayIdle *, double now, int connected);
void axia_display_idle_mark(DisplayIdle *, int stage);
void axia_display_idle_off_result(DisplayIdle *, int succeeded);
int axia_display_dpms_all(void *const *heads, int n, int on, int (*set)(void *, int));
void axia_display_idle_wake_host(DisplayIdle *, int connected, void *ctx,
    int (*dpms)(void *, int), void (*redraw)(void *), void (*event)(void *, int));
void axia_display_idle_tick_host(DisplayIdle *, double now, int connected, void *ctx,
    int (*dpms)(void *, int), void (*event)(void *, int));
#endif
