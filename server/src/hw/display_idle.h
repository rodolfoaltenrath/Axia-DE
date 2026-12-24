/* Display idle deadlines and state, implemented in Rust. */
#ifndef AXIA_DISPLAY_IDLE_H
#define AXIA_DISPLAY_IDLE_H

typedef struct { int off_s, lock_s, sleep_s, done, off; double last; } DisplayIdle;
enum { DISPLAY_IDLE_OFF = 1, DISPLAY_IDLE_LOCK = 2, DISPLAY_IDLE_SLEEP = 4 };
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
#endif
