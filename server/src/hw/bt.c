/* bt.c — BlueZ client and pairing agent (see bt.h). */
#include "bt.h"
#include "jbuf.h"
#include "sysbus.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define BLUEZ "org.bluez"
#define AGENT_PATH "/org/lordos/BluetoothAgent"

static BtModel model;
static BtEvent emit;
static char owner[128];                 /* org.bluez's unique name, "" if not running */
static int dirty, agent_ok;

typedef struct { int id, active; char kind[20], dev[128], value[20]; } AgentSnapshot;
extern void axia_bt_agent_snapshot(AgentSnapshot *);
extern void axia_bt_agent_drop(void);
extern int axia_bt_agent_displaying(void);
extern int axia_bt_agent_on_call(const BtModel *, const char *, DMsg *);

BtModel *bt_model(void) { return &model; }
int bt_available(void) { return owner[0] != 0; }

/* ---- model ---- */

/* Model allocation and lookup live in Rust; storage remains owned by BtModel. */
extern BtDevice *axia_bt_model_device(BtModel *model, const char *path, int create);
static BtDevice *device(BtModel *m, const char *path, int create) { return axia_bt_model_device(m, path, create); }

/* ---- events ---- */

/* Rust builds the snapshot; the returned buffer is owned by the caller. */
extern char *axia_bt_state_json(const BtModel *model, int available, int agent, int active,
                                int id, const char *kind, const char *path, const char *value);
char *bt_state_json(void) {
    AgentSnapshot prompt;
    axia_bt_agent_snapshot(&prompt);
    return axia_bt_state_json(&model, owner[0] != 0, agent_ok, prompt.active, prompt.id,
                              prompt.kind, prompt.dev, prompt.value);
}

void bt_flush_events(void) {
    if (!dirty || !emit) return;
    dirty = 0;
    char *j = bt_state_json();
    if (j) { emit("bt", j); free(j); }
}

void axia_bt_result(const char *op, const char *path, int ok, const char *err) {
    if (!emit) return;
    HBuf b = { 0 };
    hb_printf(&b, "{\"op\":");
    hb_str(&b, op);
    hb_printf(&b, ",\"path\":");
    hb_str(&b, path);
    hb_printf(&b, ",\"ok\":%s,\"error\":", ok ? "true" : "false");
    hb_str(&b, err ? err : "");
    hb_printf(&b, "}");
    char *j = hb_take(&b);
    if (j) { emit("bt-result", j); free(j); }
}

static const char *err_name(const DMsg *m) { return !m ? "org.freedesktop.DBus.Error.Disconnected" : m->type == DBUS_ERROR ? m->error : NULL; }

/* ---- signals ---- */

extern int axia_bt_signal(BtModel *model, const char *owner, const DMsg *message);
static void on_signal(const DMsg *m) {
    if (axia_bt_signal(&model, owner, m)) dirty = 1;
}

/* ---- agent ---- */

void axia_bt_agent_dirty(void) { dirty = 1; }
void axia_bt_agent_release(void) { agent_ok = 0; dirty = 1; }
void axia_bt_agent_publish(void) {
    dirty = 1;
    bt_flush_events();
    char *j = bt_state_json();
    if (j && emit) emit("bt-prompt", j);
    free(j);
}
static int on_call(DMsg *m) { return axia_bt_agent_on_call(&model, owner, m); }

/* ---- startup and owner changes ---- */

static void got_managed(const DMsg *m, void *ctx) {
    (void)ctx;
    if (!m || m->type != DBUS_RETURN) return;
    BtModel fresh;
    memset(&fresh, 0, sizeof fresh);
    if (bt_parse_managed(&fresh, m) == 0) {
        /* keep our "busy" flags */
        for (int i = 0; i < fresh.ndevices; i++) {
            BtDevice *old = device(&model, fresh.devices[i].path, 0);
            if (old) fresh.devices[i].busy = old->busy;
        }
        model = fresh;
    }
    dirty = 1;
}

static void got_default(const DMsg *m, void *ctx) {
    (void)ctx;
    agent_ok = m && m->type == DBUS_RETURN;
    if (!agent_ok) fprintf(stderr, "bluetooth: could not become the default agent (%s)\n", err_name(m) ? err_name(m) : "?");
    dirty = 1;
}

static void got_register(const DMsg *m, void *ctx) {
    (void)ctx;
    if (!m || m->type != DBUS_RETURN) {
        fprintf(stderr, "bluetooth: RegisterAgent failed (%s)\n", err_name(m) ? err_name(m) : "?");
        return;
    }
    DBuf b;
    dw_init(&b);
    dw_str(&b, AGENT_PATH);
    sysbus_call(BLUEZ, "/org/bluez", "org.bluez.AgentManager1", "RequestDefaultAgent", "o", &b, got_default, NULL);
    dw_free(&b);
}

static void on_owner(const char *name, const char *now) {
    (void)name;
    snprintf(owner, sizeof owner, "%s", now ? now : "");
    if (!owner[0]) {
        memset(&model, 0, sizeof model);
        AgentSnapshot prompt;
        axia_bt_agent_snapshot(&prompt);
        if (prompt.active) axia_bt_agent_drop();
        agent_ok = 0;
        dirty = 1;
        return;
    }
    sysbus_call(BLUEZ, "/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", NULL, NULL, got_managed, NULL);
    DBuf b;
    dw_init(&b);
    dw_str(&b, AGENT_PATH);
    dw_str(&b, "KeyboardDisplay");
    sysbus_call(BLUEZ, "/org/bluez", "org.bluez.AgentManager1", "RegisterAgent", "os", &b, got_register, NULL);
    dw_free(&b);
    dirty = 1;
}

void bt_start(BtEvent fn) {
    emit = fn;
    if (!sysbus_up()) return;
    sysbus_on_signal(on_signal);
    sysbus_on_call(on_call);
    sysbus_add_match("type='signal',sender='org.bluez',interface='org.freedesktop.DBus.ObjectManager'");
    sysbus_add_match("type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path_namespace='/org/bluez'");
    sysbus_watch_name(BLUEZ, on_owner);
}
