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

static int is_device_path(const char *p) { return bt_path_valid(p) && strstr(p, "/dev_"); }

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

typedef struct { char op[16], path[128]; } Op;

static void result(const char *op, const char *path, int ok, const char *err) {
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

static Op *op_new(const char *op, const char *path) {
    Op *o = calloc(1, sizeof *o);
    if (o) { snprintf(o->op, sizeof o->op, "%s", op); snprintf(o->path, sizeof o->path, "%s", path ? path : ""); }
    return o;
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

/* ---- actions ---- */

static void op_done(const DMsg *m, void *ctx) {
    Op *o = ctx;
    const char *err = err_name(m);
    char full[256];                     /* "org.bluez.Error.Failed: br-connection-profile-unavailable" */
    if (err && m && m->sig && !strcmp(m->sig, "s")) {
        DRd r;
        dr_init(&r, m);
        const char *text = dr_str(&r, NULL);
        if (!r.err && text && *text) { snprintf(full, sizeof full, "%s: %s", err, text); err = full; }
    }
    /* a code that was only shown has done its work, whether the pairing took or not: nothing else closes it */
    if (!strcmp(o->op, "pair") && axia_bt_agent_displaying()) axia_bt_agent_drop();
    BtDevice *d = o->path[0] ? device(&model, o->path, 0) : NULL;
    if (!strcmp(o->op, "pair") && !err && d) {
        /* paired: trust it (reconnects without asking) and connect */
        DBuf b;
        dw_init(&b);
        dw_str(&b, "org.bluez.Device1");
        dw_str(&b, "Trusted");
        dw_variant(&b, "b");
        dw_bool(&b, 1);
        sysbus_call(BLUEZ, o->path, "org.freedesktop.DBus.Properties", "Set", "ssv", &b, NULL, NULL);
        dw_free(&b);
        Op *c = op_new("connect", o->path);
        if (c && !sysbus_call(BLUEZ, o->path, "org.bluez.Device1", "Connect", NULL, NULL, op_done, c)) free(c);
        else if (c) { result("pair", o->path, 1, NULL); free(o); dirty = 1; return; }
    }
    if (d) d->busy = 0;
    result(o->op, o->path, !err, err);
    dirty = 1;
    free(o);
}

static int call_op(const char *op, const char *path, const char *iface, const char *member, const char *sig, const DBuf *body) {
    Op *o = op_new(op, path);
    if (!o) return -1;
    if (!sysbus_call(BLUEZ, path, iface, member, sig, body, op_done, o)) { free(o); return -1; }
    return 0;
}

static const BtAdapter *first_adapter(void) { return owner[0] && model.nadapters ? &model.adapters[0] : NULL; }

int bt_power(int on) {
    const BtAdapter *a = first_adapter();
    if (!a) return -1;
    DBuf b;
    dw_init(&b);
    dw_str(&b, "org.bluez.Adapter1");
    dw_str(&b, "Powered");
    dw_variant(&b, "b");
    dw_bool(&b, on);
    Op *o = op_new("power", "");
    int ok = o && sysbus_call(BLUEZ, a->path, "org.freedesktop.DBus.Properties", "Set", "ssv", &b, op_done, o);
    if (!ok) free(o);
    dw_free(&b);
    return ok ? 0 : -1;
}

int bt_discover(int on) {
    const BtAdapter *a = first_adapter();
    if (!a || (on && !a->powered)) return -1;
    Op *o = op_new(on ? "discover" : "stop", "");
    int ok = o && sysbus_call(BLUEZ, a->path, "org.bluez.Adapter1", on ? "StartDiscovery" : "StopDiscovery", NULL, NULL, op_done, o);
    if (!ok) free(o);
    return ok ? 0 : -1;
}

static BtDevice *known(const char *path) { return owner[0] && is_device_path(path) ? device(&model, path, 0) : NULL; }

int bt_pair(const char *path) {
    BtDevice *d = known(path);
    if (!d) return -1;
    if (call_op("pair", d->path, "org.bluez.Device1", "Pair", NULL, NULL)) return -1;
    d->busy = 1;
    dirty = 1;
    return 0;
}

int bt_connect(const char *path) {
    BtDevice *d = known(path);
    if (!d || call_op("connect", d->path, "org.bluez.Device1", "Connect", NULL, NULL)) return -1;
    d->busy = 1;
    dirty = 1;
    return 0;
}

int bt_disconnect(const char *path) {
    BtDevice *d = known(path);
    return d ? call_op("disconnect", d->path, "org.bluez.Device1", "Disconnect", NULL, NULL) : -1;
}

int bt_forget(const char *path) {
    BtDevice *d = known(path);
    if (!d || !d->adapter[0]) return -1;
    DBuf b;
    dw_init(&b);
    dw_str(&b, d->path);
    Op *o = op_new("forget", d->path);
    int ok = o && sysbus_call(BLUEZ, d->adapter, "org.bluez.Adapter1", "RemoveDevice", "o", &b, op_done, o);
    if (!ok) free(o);
    dw_free(&b);
    return ok ? 0 : -1;
}
