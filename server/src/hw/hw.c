/* hw.c — main-loop glue for Settings' hardware modules (see hw.h). */
#include "hw.h"
#include "bt.h"
#include "jbuf.h"
#include "notifyd.h"
#include "../sec/pwguard.h"
#include "ppd.h"
#include "sysbus.h"
#include "uevent.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static const DisplayHost *host;

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000.0 + ts.tv_nsec / 1e6;
}

void hw_emit(const char *kind, const char *json) { if (host && host->event) host->event(kind, json); }

static void td_signal(const DMsg *m) {
    if (m->path && !strcmp(m->path, "/org/freedesktop/timedate1") && m->member && !strcmp(m->member, "PropertiesChanged")) hw_timedate_refresh();
}

void hw_start(const DisplayHost *h, int with_bus) {
    host = h;
    display_init(h);
    hw_battery_start("/sys/class/power_supply", now_ms());
    if (uevent_open()) fprintf(stderr, "hw: no kernel uevents (battery refresh remains active; display hotplug unavailable)\n");
    if (with_bus && notifyd_start(hw_emit)) fprintf(stderr, "hw: no notification server for Linux apps\n");
    if (with_bus && pwguard_start()) fprintf(stderr, "hw: PipeWire not reachable yet (the microphone and camera restrictions of Linux apps apply once it is)\n");
    if (with_bus && sysbus_start() == 0) {
        bt_start(hw_emit);
        ppd_start(hw_emit);
        sysbus_on_signal(td_signal);
        sysbus_add_match("type='signal',sender='org.freedesktop.timedate1',interface='org.freedesktop.DBus.Properties',path='/org/freedesktop/timedate1'");
    }
}

/* ---- timedated (read-only: NTP, synchronized, can NTP) ---- */

static void got_timedate(const DMsg *m, void *ctx) {
    (void)ctx;
    int ntp = 0, synced = 0, can = 0, rtc = 0;
    char zone[96] = "";
    if (m && m->type == DBUS_RETURN && m->sig && !strcmp(m->sig, "a{sv}")) {
        DRd r;
        dr_init(&r, m);
        size_t end = dr_arr(&r, 8);
        while (!r.err && dr_more(&r, end)) {
            dr_struct(&r);
            const char *k = dr_str(&r, NULL), *sig = dr_variant(&r);
            if (r.err || !k || !sig) break;
            if (!strcmp(sig, "b")) {
                int v = dr_bool(&r);
                if (!strcmp(k, "NTP")) ntp = v;
                else if (!strcmp(k, "NTPSynchronized")) synced = v;
                else if (!strcmp(k, "CanNTP")) can = v;
                else if (!strcmp(k, "LocalRTC")) rtc = v;
            } else if (!strcmp(sig, "s") && !strcmp(k, "Timezone")) {
                const char *z = dr_str(&r, NULL);
                snprintf(zone, sizeof zone, "%s", z ? z : "");
            } else dr_skip(&r, sig);
        }
    }
    HBuf b = { 0 };
    hb_printf(&b, "{\"available\":%s,\"ntp\":%s,\"synced\":%s,\"canNTP\":%s,\"localRTC\":%s,\"zone\":",
              m && m->type == DBUS_RETURN ? "true" : "false", ntp ? "true" : "false", synced ? "true" : "false",
              can ? "true" : "false", rtc ? "true" : "false");
    hb_str(&b, zone);
    hb_printf(&b, "}");
    char *j = hb_take(&b);
    if (j) hw_emit("timedate", j);
    free(j);
}

void hw_timedate_refresh(void) {
    if (!sysbus_up()) { got_timedate(NULL, NULL); return; }
    DBuf b;
    dw_init(&b);
    dw_str(&b, "org.freedesktop.timedate1");
    if (!sysbus_call("org.freedesktop.timedate1", "/org/freedesktop/timedate1", "org.freedesktop.DBus.Properties", "GetAll", "s", &b, got_timedate, NULL))
        got_timedate(NULL, NULL);
    dw_free(&b);
}
