/* notifyd.c — org.freedesktop.Notifications server (see notifyd.h). */
#include "notifyd.h"
#include "../vault/dbus.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define BUS_NAME "org.freedesktop.Notifications"
#define OBJ "/org/freedesktop/Notifications"

static DConn conn = { .fd = -1 };
static int up;
static uint32_t next_id = 1;
static NotifydEvent emit;

/* Pending calls and sender verification belong to Rust. */
extern int axia_notifyd_pending_full(void);
extern int axia_notifyd_pending_count(void);
extern int axia_notifyd_pending_push(uint32_t serial, DMsg *message, double since);
extern void axia_notifyd_pending_reply(const DMsg *, void (*finish)(const DMsg *, int), void (*free_message)(DMsg *));
extern int axia_notifyd_pending_expire(double now, void (*finish)(const DMsg *, int), void (*free_message)(DMsg *));
extern void axia_notifyd_pending_clear(void (*free_message)(DMsg *));

static double mono_ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

int notifyd_fd(void) { return up ? conn.fd : -1; }
int notifyd_wants_write(void) { return up && dbus_pending_out(&conn); }

static void reply_caps(const DMsg *m) {
    DBuf b;
    dw_init(&b);
    size_t a = dw_arr_begin(&b, 4);
    dw_str(&b, "body");
    dw_str(&b, "body-markup");
    dw_str(&b, "actions");
    dw_arr_end(&b, a);
    dbus_reply(&conn, m, "as", &b);
    dw_free(&b);
}

static void reply_info(const DMsg *m) {
    DBuf b;
    dw_init(&b);
    dw_str(&b, "Axia DE");
    dw_str(&b, "Axia DE");
    dw_str(&b, "0.7");
    dw_str(&b, "1.2");
    dbus_reply(&conn, m, "ssss", &b);
    dw_free(&b);
}

extern char *axia_notifyd_json(const DMsg *message, uint32_t next, uint32_t *id, int *generated);
static void on_notify(const DMsg *m) {
    uint32_t id = 0;
    int generated = 0;
    char *js = axia_notifyd_json(m, next_id, &id, &generated);
    if (!js) {
        dbus_error(&conn, m, "org.freedesktop.DBus.Error.InvalidArgs", "Notify(susssasa{sv}i)");
        return;
    }
    if (generated) next_id++;
    if (!next_id) next_id = 1;
    DBuf b;
    dw_init(&b);
    dw_u32(&b, id);
    dbus_reply(&conn, m, "u", &b);
    dw_free(&b);
    if (js && emit) emit("notify", js);
    free(js);
}

/* A restricted app's notification: not shown, but answered with a real id (and closed at once),
 * so the app doesn't treat it as an error. */
static void drop_notify(const DMsg *m) {
    DRd r;
    dr_init(&r, m);
    dr_str(&r, NULL);
    uint32_t replaces = dr_u32(&r);
    uint32_t id = replaces ? replaces : next_id++;
    if (!next_id) next_id = 1;
    DBuf b;
    dw_init(&b);
    dw_u32(&b, id);
    dbus_reply(&conn, m, "u", &b);
    dw_free(&b);
    notifyd_closed(id, 3);
}

static void finish_notify(const DMsg *m, int blocked) { if (blocked) drop_notify(m); else on_notify(m); }

/* Asks the bus who sent the Notify; the call waits in `pending`. 1 kept, 0 handled now. */
static int ask_sender(DMsg *m) {
    if (!m->sender || axia_notifyd_pending_full()) {
        dbus_error(&conn, m, "org.freedesktop.DBus.Error.LimitsExceeded", "too many notifications at once");
        return 0;
    }
    DBuf b;
    dw_init(&b);
    dw_str(&b, m->sender);
    DHdr h = { .type = DBUS_CALL, .path = "/org/freedesktop/DBus", .iface = "org.freedesktop.DBus",
               .member = "GetConnectionUnixProcessID", .dest = "org.freedesktop.DBus", .sig = "s" };
    uint32_t s = dbus_send(&conn, &h, &b);
    dw_free(&b);
    if (!s) { drop_notify(m); return 0; }      /* fail closed: who sent it is unknown */
    if (axia_notifyd_pending_push(s, m, mono_ms())) return 1;
    drop_notify(m);                             /* queue changed: still fail closed */
    return 0;
}

/* The bus's answer about a pending Notify. Only the bus itself may answer (its sender can't be
 * forged: the bus daemon sets it); a reply from anyone else is ignored. An error, an odd answer
 * or no answer within PENDING_MS: the notification is dropped (with a valid id). */
static void on_sender(const DMsg *m) {
    axia_notifyd_pending_reply(m, finish_notify, dbus_msg_free);
}

/* 1 if the message was kept (a Notify waiting for its sender), 0 if the caller frees it. */
static int handle(DMsg *m) {
    if ((m->type == DBUS_RETURN || m->type == DBUS_ERROR) && m->reply_serial) { on_sender(m); return 0; }
    if (m->type != DBUS_CALL || !m->member) return 0;
    if (m->iface && !strcmp(m->iface, "org.freedesktop.DBus.Introspectable")) {
        DBuf b;
        dw_init(&b);
        dw_str(&b, "<node><interface name=\"org.freedesktop.Notifications\">"
                   "<method name=\"Notify\"/><method name=\"CloseNotification\"/><method name=\"GetCapabilities\"/>"
                   "<method name=\"GetServerInformation\"/><signal name=\"NotificationClosed\"/><signal name=\"ActionInvoked\"/>"
                   "</interface></node>");
        dbus_reply(&conn, m, "s", &b);
        dw_free(&b);
        return 0;
    }
    if (!m->path || strcmp(m->path, OBJ) || (m->iface && strcmp(m->iface, BUS_NAME))) {
        dbus_error(&conn, m, "org.freedesktop.DBus.Error.UnknownObject", "no such object");
        return 0;
    }
    const char *sig = m->sig ? m->sig : "";
    if (!strcmp(m->member, "GetCapabilities")) reply_caps(m);
    else if (!strcmp(m->member, "GetServerInformation")) reply_info(m);
    else if (!strcmp(m->member, "Notify") && !strcmp(sig, "susssasa{sv}i")) return ask_sender(m);
    else if (!strcmp(m->member, "CloseNotification") && !strcmp(sig, "u")) {
        DRd r;
        dr_init(&r, m);
        uint32_t id = dr_u32(&r);
        dbus_reply(&conn, m, NULL, NULL);
        char j[48];
        snprintf(j, sizeof j, "{\"id\":%u}", id);
        if (emit) emit("notify-close", j);
        notifyd_closed(id, 3);
    } else dbus_error(&conn, m, "org.freedesktop.DBus.Error.UnknownMethod", "unknown method");
    return 0;
}

int notifyd_start(NotifydEvent fn) {
    emit = fn;
    int fd = dbus_connect_session();
    if (fd < 0 || dbus_open(&conn, fd, 2000)) { if (fd >= 0) dbus_close(&conn); return -1; }
    DBuf b;
    dw_init(&b);
    dw_str(&b, BUS_NAME);
    dw_u32(&b, 4);                          /* DBUS_NAME_FLAG_DO_NOT_QUEUE */
    DHdr h = { .type = DBUS_CALL, .path = "/org/freedesktop/DBus", .iface = "org.freedesktop.DBus", .member = "RequestName",
               .dest = "org.freedesktop.DBus", .sig = "su" };
    uint32_t s = dbus_send(&conn, &h, &b);
    dw_free(&b);
    DMsg m;
    int ok = s && dbus_wait_reply(&conn, s, &m, 2000) == 1;
    uint32_t res = 0;
    if (ok) { DRd r; dr_init(&r, &m); res = dr_u32(&r); }
    if (s) dbus_msg_free(&m);
    if (!ok || (res != 1 && res != 4)) {
        fprintf(stderr, "notifyd: another program already serves %s\n", BUS_NAME);
        dbus_close(&conn);
        return -1;
    }
    up = 1;
    return 0;
}

void notifyd_tick(void) {
    if (!up || !axia_notifyd_pending_count()) return;
    if (axia_notifyd_pending_expire(mono_ms(), finish_notify, dbus_msg_free)) dbus_flush(&conn);
}

void notifyd_dispatch(void) {
    if (!up) return;
    DMsg m;
    int r;
    while ((r = dbus_next(&conn, &m)) == 1) { if (!handle(&m)) dbus_msg_free(&m); }
    notifyd_tick();
    if (r < 0 || dbus_flush(&conn) < 0) {
        fprintf(stderr, "notifyd: lost the session bus\n");
        axia_notifyd_pending_clear(dbus_msg_free);
        dbus_close(&conn);
        up = 0;
    }
}

void notifyd_closed(uint32_t id, uint32_t reason) {
    if (!up || !id) return;
    if (reason < 1 || reason > 4) reason = 4;
    DBuf b;
    dw_init(&b);
    dw_u32(&b, id);
    dw_u32(&b, reason);
    dbus_signal(&conn, OBJ, BUS_NAME, "NotificationClosed", "uu", &b);
    dw_free(&b);
    dbus_flush(&conn);
}

void notifyd_action(uint32_t id, const char *key) {
    if (!up || !id || !key || strlen(key) > 128) return;
    DBuf b;
    dw_init(&b);
    dw_u32(&b, id);
    dw_str(&b, key);
    dbus_signal(&conn, OBJ, BUS_NAME, "ActionInvoked", "us", &b);
    dw_free(&b);
    notifyd_closed(id, 2);
}
