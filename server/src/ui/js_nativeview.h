/* js_nativeview.h — native views: compiled apps that Rust mounts straight into the scene
 * (rust/axia-shell/src/native_view). C converts arguments; Rust owns the views. */
#ifndef LORD_JS_NATIVEVIEW_H
#define LORD_JS_NATIVEVIEW_H
#include "quickjs.h"
#include "winmodel_ffi.h"
#include "../keyboard.h"

/* Rust (native_view/mod.rs). UI thread only. */
char    *axia_clock_request(const char *input);
void     axia_view_init(const char *assets, const char *home);
void     axia_view_shutdown(void);
unsigned axia_view_mount(int node, const char *app, const char *facts);
unsigned axia_view_mount_windows(int node, const char *app, const char *facts, const AxiaWindows *windows);
unsigned axia_view_mount_session(int node, const char *app, const char *facts, const AxiaWindows *windows);
void     axia_view_unmount(unsigned handle);
void     axia_view_facts(unsigned handle, const char *facts);
void     axia_view_focus(unsigned handle, int focused);
char    *axia_view_take(unsigned handle);
void     axia_view_free(char *p);
void     axia_view_result(unsigned handle, const char *result);
void     axia_view_paste(unsigned handle, const char *text);
unsigned axia_view_hold_text(void);
int      axia_view_insert_text(unsigned handle, const char *text);
void     axia_view_release_text(unsigned handle);
char    *axia_view_text(unsigned handle);
int      axia_view_find_text(unsigned handle, const char *label);
/* A pointer event or a touchpad gesture: the view under it handles it; JS's target is returned
 * (the view's mount node, so the window and the shell still see the event). */
int      axia_view_pointer(const char *type, int target, float x, float y, int button);
int      axia_view_gesture(const char *kind, const char *phase, int target, double dx, double dy);
int      axia_view_key(const char *key, const char *chr, int flags);
int      axia_view_ime_key(const KeyInfo *key);
/* The same with the physical key code (-1 unknown), the base key ("" unknown), whether it repeats and Shift. */
int      axia_view_key_event(const char *key, const char *chr, int flags, int code, const char *base, int repeat, int shift);
/* The modifiers held (shift 1, ctrl 2, alt 4, altgr 8, meta 16), after each key: the pointer events of a
 * native view carry them (Files' Ctrl+click and Shift+click). */
void     axia_view_set_modifiers(int flags);
int      axia_view_get_modifiers(void);
/* Typed pre-dispatch: bit 0 consumed, bit 1 forward modifier state to the client. */
int      axia_session_key(int code, int value, const char *key, int flags);
int      axia_session_swipe(int phase, int fingers, double dx, double dy);
/* An action for the view's app, from the shell's glue: {"action": [cmd, key], "extra": {…}}. */
void     axia_view_action(unsigned handle, const char *json);
int      axia_session_prepare_display_shutdown(void *context, int fd, int (*pending)(void *), void (*dispatch)(void *), void (*resync)(void *));
void     axia_view_tick(double now);
double   axia_view_timeout(double now);
int      axia_view_pending(void);
int      axia_volume_jobs_fd(void);
void     axia_volume_jobs_ack(void);
int      axia_files_network_fd(void);
void     axia_files_network_ack(void);
int      axia_files_doc_fd(void);
void     axia_files_doc_ack(void);

/* lord.nativeViews */
void js_nativeview_register(JSContext *ctx, JSValue lord, const char *assets_dir);
/* An isolated app's process: only its own view (`id`), driven from js_tick. */
void js_nativeview_register_isolated(JSContext *ctx, JSValue lord, const char *assets_dir, const char *id);
int  js_nativeview_isolated(void);
#endif
