/* display.c — Settings → Displays, axia-server side (see display.h, docs/DISPLAYS.md). */
#include "display.h"
#include "display_config.h"
#include "display_actions.h"
#include "display_json.h"
#include "display_plan.h"
#include "display_idle.h"
#include "display_state.h"
#include "night.h"

#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

_Static_assert(OUT_MAX == DISPLAY_CONFIG_MAX_OUTPUTS, "update Rust display snapshot capacity");
_Static_assert(KMS_MAX_OUTPUTS == DISPLAY_CONFIG_MAX_CONNECTORS, "update Rust connector capacity");

/* Validate the C/Rust layout before the first use, including before display_init. */
static DisplayState *cached_state;
static __attribute__((cold, noinline)) DisplayState *state_slow(void) {
    const size_t offsets[] = {
        offsetof(DisplayState, host), offsetof(DisplayState, path), offsetof(DisplayState, saved),
        offsetof(DisplayState, live), offsetof(DisplayState, undo), offsetof(DisplayState, capture_all),
        offsetof(DisplayState, sync), offsetof(DisplayState, cur), offsetof(DisplayState, kelvin),
        offsetof(DisplayState, soft), offsetof(DisplayState, lut), offsetof(DisplayState, idle),
        offsetof(DisplayState, hotplug_seq)
    };
    cached_state = axia_display_state_checked(sizeof(DisplayState), offsets, sizeof offsets / sizeof offsets[0]);
    if (!cached_state) { fputs("displays: incompatible Rust state layout\n", stderr); abort(); }
    return cached_state;
}
static inline DisplayState *state(void) { return cached_state ? cached_state : state_slow(); }
#define D (*state())
_Static_assert(NIGHT_K_MAX == 6500, "update Rust display state default");

static void apply_tint_all(void);
static int save_now(void);

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static Kms *kms(void) { return D.host && D.host->kms ? D.host->kms() : NULL; }
static void event(const char *kind, const char *json) { if (D.host && D.host->event) D.host->event(kind, json); }
static int heads(Kms **out, int max) {
    if (D.host && D.host->heads) return D.host->heads(out, max);
    Kms *k = kms();
    if (!k || max < 1) return 0;
    out[0] = k;
    return 1;
}
static void notify_list(void) {
    char *j = display_list_json();
    if (j) { event("display", j); free(j); }
}

/* ---- displays.json ---- */

static void load(void) {
    memset(&D.saved, 0, sizeof D.saved);
    if (axia_display_config_load(D.path, &D.saved, &D.capture_all) < 0)
        fprintf(stderr, "displays: invalid displays.json\n");
    D.live = D.saved;
}

static int store(void) {
    return axia_display_config_store(D.path, &D.saved, D.capture_all);
}

void display_init(const DisplayHost *h) {
    D.host = h;
    const char *home = getenv("HOME");
    if (home && home[0] == '/') {
        char dir[PATH_MAX];
        snprintf(dir, sizeof dir, "%s/.config", home);
        mkdir(dir, 0700);
        snprintf(dir, sizeof dir, "%s/.config/axia", home);
        mkdir(dir, 0700);
        snprintf(D.path, sizeof D.path, "%s/.config/axia/displays.json", home);
        load();
    }
    /* axia-server started on its own card as root (development): the picker ran before $HOME was
     * the user's, so the saved configuration is applied now (and the other displays are opened) */
    axia_display_sync_mark(&D.sync);
}

/* ---- the plan ---- */

static int connected_count(const KmsOutput *o, int n) {
    int c = 0;
    for (int i = 0; i < n; i++) if (o[i].connected && o[i].nmodes) c++;
    return c;
}

int display_plan(const KmsOutput *o, int n, DisplayPlan *p) {
    return axia_display_plan(&D.live, o, n, p, kms_connector_type_name);
}

int display_pick(const KmsOutput *o, int n, int *index, struct drm_mode_modeinfo *mode) {
    return axia_display_pick(&D.live, o, n, index, mode, kms_connector_type_name);
}

int display_take_resync(void) {
    if (!axia_display_sync_dirty(&D.sync) || !kms()) return 0;
    axia_display_sync_take(&D.sync);
    return 1;
}

void display_resync_done(int ok, const DisplayPlan *applied) {
    if (axia_display_sync_finish(&D.sync, ok, &D.live, &D.undo) > 0)
        fprintf(stderr, "displays: the new configuration failed; restoring the previous one\n");
    if (applied) D.cur = *applied;
    if (axia_display_sync_take_save(&D.sync)) save_now();
    apply_tint_all();
    notify_list();
}

const DisplayPlan *display_current(void) { return &D.cur; }

int display_cpu_only(void) {
    for (int i = 0; i < D.cur.n; i++) if (D.cur.o[i].rot) return 1;
    return 0;
}

/* ---- Night Light ---- */

static int gamma_size(void *head) { return kms_gamma_size(head); }
static int gamma_set(void *head, int n, const uint16_t *r, const uint16_t *g, const uint16_t *b) {
    return kms_set_gamma(head, n, r, g, b);
}
static void apply_tint(void) { apply_tint_all(); }
static void apply_tint_all(void) {
    Kms *hs[OUT_MAX];
    int nh = heads(hs, OUT_MAX);
    int was_soft = D.soft;
    D.soft = 0;
    void *handles[OUT_MAX];
    if (nh < 0 || nh > OUT_MAX) nh = 0;
    for (int i = 0; i < nh; i++) handles[i] = hs[i];
    int flags = axia_display_apply_gamma(D.kelvin, getenv("LORD_SOFT_GAMMA") != NULL,
        handles, nh, &D.lut[0][0], gamma_size, gamma_set);
    if (flags >= 0) D.soft = (flags & 1) != 0;
    if (flags > 0 && (flags & 2)) fprintf(stderr, "displays: failed to restore neutral gamma on a display\n");
    if ((D.soft || was_soft) && D.host && D.host->redraw) D.host->redraw();
    if (D.soft != was_soft) {                   /* Settings shows when the tint is by software */
        char *j = display_list_json();
        if (j) { event("display", j); free(j); }
    }
}

void display_set_temperature(int kelvin) {
    if (kelvin < NIGHT_K_MIN) kelvin = NIGHT_K_MIN;
    if (kelvin > NIGHT_K_MAX) kelvin = NIGHT_K_MAX;
    if (kelvin == D.kelvin) return;
    D.kelvin = kelvin;
    apply_tint();
}

int display_temperature(void) { return D.kelvin; }
const uint8_t *display_soft_lut(void) { return D.soft ? &D.lut[0][0] : NULL; }

void display_tint(Canvas *c, Rect r) {
    if (!D.soft) return;
    axia_display_apply_tint(c->px, c->w, c->h, c->stride, r, &D.lut[0][0]);
}

/* ---- outputs, modes ---- */

char *display_list_json(void) {
    Kms *k = kms();
    int gamma = k ? kms_gamma_size(k) : 0;
    KmsOutput outs[KMS_MAX_OUTPUTS];
    int n = k ? kms_outputs(k->fd, outs, KMS_MAX_OUTPUTS) : 0;
    char *json = axia_display_outputs_json(&D.cur, &D.saved, k != NULL, D.capture_all,
        D.kelvin, gamma, D.soft, outs, n, "/sys/class/backlight", kms_connector_type_name);
    if (k) kms_outputs_free(outs, n);
    return json;
}

int display_request(uint32_t conn, int w, int h, int refresh_mhz, int rotation, int scale) {
    if (!axia_display_mode_args_valid(rotation, scale)) return -1;
    Kms *k = kms();
    if (!k) return -1;
    KmsOutput outs[KMS_MAX_OUTPUTS];
    int n = kms_outputs(k->fd, outs, KMS_MAX_OUTPUTS);
    int ret = axia_display_request_snapshot(&D.live, &D.undo, &D.sync, outs, n, conn,
        w, h, refresh_mhz, rotation, scale, kms_connector_type_name);
    kms_outputs_free(outs, n);
    return ret;
}

int display_set_main(uint32_t conn) {
    Kms *k = kms();
    if (!k) return -1;
    KmsOutput outs[KMS_MAX_OUTPUTS];
    int n = kms_outputs(k->fd, outs, KMS_MAX_OUTPUTS);
    int ret = axia_display_main_snapshot(&D.cur, &D.live, &D.undo, &D.sync,
        outs, n, conn, kms_connector_type_name);
    kms_outputs_free(outs, n);
    return ret;
}

int display_set_mirror(int on) {
    if (!kms()) return -1;
    return axia_display_set_mirror(&D.live, &D.undo, &D.sync, on);
}

void display_set_capture_all(int all) {
    if (D.capture_all == (all != 0)) return;
    D.capture_all = all != 0;
    store();
}
int display_capture_all(void) { return D.capture_all; }

int display_arrange(uint32_t conn, int x, int y, int apply, int *sx, int *sy) {
    return axia_display_arrange(&D.cur, &D.live, &D.undo, &D.sync, conn, x, y, apply, sx, sy);
}

int display_save(uint32_t conn) {
    (void)conn;                         /* the whole arrangement is kept together */
    if (!kms()) return -1;
    if (axia_display_sync_request_save(&D.sync)) return 0; /* after main.c applies the change */
    return save_now();
}

static int save_now(void) {
    if (axia_display_keep_plan(&D.cur, &D.saved, &D.live, &D.undo)) return -1;
    return store();
}

void display_attached(void) {
    axia_display_idle_attached(&D.idle, now_ms());
    axia_display_sync_mark(&D.sync);                        /* the other displays (and their saved modes) */
    apply_tint_all();
    notify_list();
}

void display_detached(void) { axia_display_idle_detached(&D.idle); D.soft = D.soft && D.kelvin != NIGHT_K_MAX; memset(&D.cur, 0, sizeof D.cur); }

unsigned display_hotplug_seq(void) { return D.hotplug_seq; }

void display_hotplug(void) {
    D.hotplug_seq++;
    Kms *k = kms();
    if (k) {
        KmsOutput outs[KMS_MAX_OUTPUTS];
        int n = kms_outputs(k->fd, outs, KMS_MAX_OUTPUTS);
        fprintf(stderr, "displays: hotplug, %d connected\n", connected_count(outs, n));
        kms_outputs_free(outs, n);
        axia_display_sync_mark(&D.sync);                    /* main.c opens the new display or closes the one unplugged */
    }
    notify_list();
}

/* ---- idle ---- */

void display_set_idle(int off_s, int lock_s, int sleep_s) {
    axia_display_idle_configure(&D.idle, off_s, lock_s, sleep_s, now_ms());
}

static int dpms_set(void *head, int on) { return kms_dpms(head, on); }
static int dpms_all(int on) {
    Kms *hs[OUT_MAX];
    int nh = heads(hs, OUT_MAX);
    if (nh < 0 || nh > OUT_MAX) return 0;
    void *handles[OUT_MAX];
    for (int i = 0; i < nh; i++) handles[i] = hs[i];
    int ok = axia_display_dpms_all(handles, nh, on, dpms_set);
    if (!ok && nh) fprintf(stderr, "displays: the card did not take DPMS %s\n", on ? "on" : "off");
    return ok;
}
static int idle_dpms(void *ctx, int on) { (void)ctx; return dpms_all(on); }
static void idle_redraw(void *ctx) {
    (void)ctx;
    if (D.host && D.host->redraw) D.host->redraw();
}
static void idle_event(void *ctx, int stage) {
    (void)ctx;
    if (stage == DISPLAY_IDLE_OFF) event("idle", "{\"stage\":\"off\"}");
    else if (stage == DISPLAY_IDLE_LOCK) event("idle", "{\"stage\":\"lock\"}");
    else if (stage == DISPLAY_IDLE_SLEEP) event("idle", "{\"stage\":\"sleep\"}");
    else if (stage == DISPLAY_IDLE_WAKE) event("idle", "{\"stage\":\"wake\"}");
}
void display_wake(void) {
    if (!axia_display_idle_is_off(&D.idle)) return;
    axia_display_idle_wake_host(&D.idle, kms() != NULL, NULL, idle_dpms, idle_redraw, idle_event);
}

void display_activity(double now) {
    if (axia_display_idle_activity(&D.idle, now)) display_wake();
}

double display_timeout(double now) {
    return axia_display_idle_timeout(&D.idle, now, kms() != NULL);
}

void display_tick(double now) {
    axia_display_idle_tick_host(&D.idle, now, kms() != NULL, NULL, idle_dpms, idle_event);
}

int display_is_off(void) { return axia_display_idle_is_off(&D.idle); }
