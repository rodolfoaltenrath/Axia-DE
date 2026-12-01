/* FileChooser wire transport only. The request's options are read in Rust (portal_chooser.rs), and
 * the user interface and path validation live there too. A request for a file is never refused
 * for what it asks: an application that gets an error often shows nothing at all. */
#include "portal_files.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define FILES "org.freedesktop.portal.FileChooser"
#define REQUEST "org.freedesktop.portal.Request"
#define ROOT "/org/freedesktop/portal/desktop"
#define SLOTS 8
/* A request bigger than this is not a file dialog. */
#define LARGEST (4u * 1024 * 1024)

/* rust/axia-shell/src/portal_chooser.rs */
typedef struct {
    char token[129], mode[12], title[1025], folder[4096], name[16384], patterns[16384], choices[4096];
    int multiple;
    unsigned filters;
    int ignored;
} AxiaChooser;
void axia_portal_chooser(const char *member, const unsigned char *body, size_t len, int big_endian, AxiaChooser *out);

struct Pick { unsigned id; char owner[256], path[512], choices[4096]; };
struct Admission { unsigned duplicates[SLOTS], duplicate_count, caller_cancel, capacity_cancel; };
unsigned axia_portal_pick_next(void);
int axia_portal_pick_admission(const char *owner, const char *path, struct Admission *out);
unsigned axia_portal_pick_oldest(const char *owner, unsigned *count);
unsigned axia_portal_pick_find(const char *path, const char *owner);
int axia_portal_pick_insert(unsigned id, const char *owner, const char *path, const char *choices);
int axia_portal_pick_take(unsigned id, struct Pick *out);
int axia_powerbox_portal_open(unsigned id, const char *mode, const char *title, const char *start,
                             const char *name, int multiple, const char *patterns);
void axia_powerbox_portal_close(unsigned id);
static DConn *bus;

static int copy(char *out, size_t size, const char *in) {
    if (!in || strlen(in) >= size) return 0;
    memcpy(out, in, strlen(in) + 1);
    return 1;
}
/* Closes a dialog that makes room for a newer one, and tells its caller it was cancelled. */
static void replace(unsigned id, const char *why) {
    fprintf(stderr, "portal: file dialog %u cancelled: %s\n", id, why);
    axia_powerbox_portal_close(id);
    portal_files_result(id, NULL, 0);
}
static void open_file(DConn *c, const DMsg *m) {
    if (!m->sig || strcmp(m->sig, "ssa{sv}") || !m->sender || m->body_len > LARGEST) {
        fprintf(stderr, "portal: %s from %s is not a file chooser request\n", m->member, m->sender ? m->sender : "?");
        dbus_error(c, m, "org.freedesktop.DBus.Error.InvalidArgs", "Invalid file chooser request");
        return;
    }
    static AxiaChooser ask;
    axia_portal_chooser(m->member, m->body, m->body_len, m->big_endian, &ask);
    char sender[256];
    if (!copy(sender, sizeof sender, m->sender + 1)) return;
    for (char *q = sender; *q; q++) if (*q == '.') *q = '_';
    unsigned id = axia_portal_pick_next();
    if (!ask.token[0]) snprintf(ask.token, sizeof ask.token, "axia%u", id);
    char path[512];
    snprintf(path, sizeof path, ROOT "/request/%s/%s", sender, ask.token);
    bus = c;
    /* the same request again: the old dialog goes, without an answer (it would reach the new one) */
    struct Admission admission;
    if (!axia_portal_pick_admission(m->sender, path, &admission)) {
        dbus_error(c, m, "org.freedesktop.DBus.Error.Failed", "Could not register file chooser request");
        return;
    }
    struct Pick discarded;
    for (unsigned i = 0; i < admission.duplicate_count; i++) {
        axia_powerbox_portal_close(admission.duplicates[i]);
        axia_portal_pick_take(admission.duplicates[i], &discarded);
    }
    if (admission.caller_cancel) replace(admission.caller_cancel, "the application asked for another one");
    if (admission.capacity_cancel) replace(admission.capacity_cancel, "too many dialogs were open");
    if (!axia_portal_pick_insert(id, m->sender, path, ask.choices)) {
        dbus_error(c, m, "org.freedesktop.DBus.Error.Failed", "Could not register file chooser request");
        return;
    }
    fprintf(stderr, "portal: file dialog %u for %s: %s, %u filters%s\n", id, m->sender, ask.mode, ask.filters,
            ask.ignored ? " (some options were left out)" : "");
    /* A queued UI cannot answer until this event returns, so return the handle first. */
    DBuf reply;
    dw_init(&reply);
    dw_str(&reply, path);
    dbus_reply(c, m, "o", &reply);
    dw_free(&reply);
    if (!axia_powerbox_portal_open(id, ask.mode, ask.title, ask.folder, ask.name, ask.multiple, ask.patterns)) {
        fprintf(stderr, "portal: file dialog %u could not be shown\n", id);
        portal_files_result(id, NULL, 0);
    }
}
/* The application's extra choices go back with the values they started with. */
static void put_choices(DBuf *b, char *lines) {
    dw_struct(b);
    dw_str(b, "choices");
    dw_variant(b, "a(ss)");
    size_t list = dw_arr_begin(b, 8);
    for (char *line = lines; *line; ) {
        char *end = strchr(line, '\n'), *tab = strchr(line, '\t');
        if (!end || !tab || tab > end) break;
        *tab = 0;
        *end = 0;
        dw_struct(b);
        dw_str(b, line);
        dw_str(b, tab + 1);
        line = end + 1;
    }
    dw_arr_end(b, list);
}
void portal_files_result(unsigned id, const char *const *uris, unsigned count) {
    if (!bus || !id) return;
    struct Pick pick;
    if (axia_portal_pick_take(id, &pick)) {
        DBuf b;
        dw_init(&b);
        dw_u32(&b, count ? 0 : 1);
        size_t dict = dw_arr_begin(&b, 8);
        if (count) {
            dw_struct(&b);
            dw_str(&b, "uris");
            dw_variant(&b, "as");
            size_t list = dw_arr_begin(&b, 4);
            for (unsigned j = 0; j < count; j++) dw_str(&b, uris[j]);
            dw_arr_end(&b, list);
            if (pick.choices[0]) put_choices(&b, pick.choices);
        }
        dw_arr_end(&b, dict);
        DHdr h = {.type = DBUS_SIGNAL, .path = pick.path, .iface = REQUEST, .member = "Response", .dest = pick.owner, .sig = "ua{sv}"};
        dbus_send(bus, &h, &b);
        dw_free(&b);
        return;
    }
}
int portal_files_handle(DConn *c, const DMsg *m) {
    if (m->type == DBUS_SIGNAL && m->sender && !strcmp(m->sender, "org.freedesktop.DBus") && m->iface && !strcmp(m->iface, "org.freedesktop.DBus") && m->member && !strcmp(m->member, "NameOwnerChanged") && m->sig && !strcmp(m->sig, "sss")) {
        DRd r;
        dr_init(&r, m);
        const char *name = dr_str(&r, NULL);
        dr_str(&r, NULL);
        const char *owner = dr_str(&r, NULL);
        if (!r.err && !owner[0]) {
            unsigned id;
            struct Pick discarded;
            while ((id = axia_portal_pick_oldest(name, NULL))) {
                axia_powerbox_portal_close(id);
                axia_portal_pick_take(id, &discarded);
            }
        }
        return 1;
    }
    if (m->type != DBUS_CALL || !m->path || !m->member) return 0;
    if (m->iface && !strcmp(m->iface, REQUEST) && !strcmp(m->member, "Close")) {
        unsigned id = m->sender ? axia_portal_pick_find(m->path, m->sender) : 0;
        if (id) {
            struct Pick discarded;
            axia_powerbox_portal_close(id);
            axia_portal_pick_take(id, &discarded);
            dbus_reply(c, m, NULL, NULL);
            return 1;
        }
        dbus_error(c, m, "org.freedesktop.DBus.Error.UnknownObject", "Request no longer exists");
        return 1;
    }
    if (!strcmp(m->path, ROOT) && m->iface && !strcmp(m->iface, FILES)) {
        if (!strcmp(m->member, "OpenFile") || !strcmp(m->member, "SaveFile") || !strcmp(m->member, "SaveFiles")) open_file(c, m);
        else dbus_error(c, m, "org.freedesktop.DBus.Error.UnknownMethod", "Unknown file chooser method");
        return 1;
    }
    return 0;
}
