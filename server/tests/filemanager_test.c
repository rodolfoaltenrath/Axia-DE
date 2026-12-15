/* Exercise the actual D-Bus body and dispatch without touching the user's bus. */
#include "../src/ui/portal.c"
#include <assert.h>

static int replies, errors, opened, folder_flag;
static char opened_path[4096];
int portal_files_handle(DConn *c, const DMsg *m) { (void)c; (void)m; return 0; }
void js_reveal_path(const char *path, int folder) {
    opened++; folder_flag = folder;
    snprintf(opened_path, sizeof opened_path, "%s", path);
}
uint32_t __wrap_dbus_reply(DConn *c, const DMsg *m, const char *sig, const DBuf *b) {
    (void)c; (void)m; (void)sig; (void)b; replies++; return 1;
}
uint32_t __wrap_dbus_error(DConn *c, const DMsg *m, const char *name, const char *message) {
    (void)c; (void)m; (void)name; (void)message; errors++; return 1;
}
static void call(const char *member, const char *first, const char *second) {
    DBuf body; dw_init(&body);
    size_t array = dw_arr_begin(&body, 4);
    if (first) dw_str(&body, first);
    if (second) dw_str(&body, second);
    dw_arr_end(&body, array);
    dw_str(&body, "");
    assert(dbus_body_valid("ass", body.p, body.n, 0));
    DMsg m = { .type = DBUS_CALL, .path = FILE_MANAGER_PATH, .iface = FILE_MANAGER,
               .member = member, .sig = "ass", .body = body.p, .body_len = body.n };
    handle(&m);
    dw_free(&body);
}
int main(void) {
    call("ShowItems", "file:///home/test/um%20v%C3%ADdeo.pdf", NULL);
    assert(replies == 1 && opened == 1 && !folder_flag);
    assert(!strcmp(opened_path, "/home/test/um v\xc3\xad" "deo.pdf"));
    call("ShowFolders", "file://localhost/home/test", NULL);
    assert(replies == 2 && opened == 2 && folder_flag && !strcmp(opened_path, "/home/test"));
    call("ShowItems", "file:///home/good", "file://remote/home/bad");
    call("ShowItems", "file:///home/bad%00name", NULL);
    call("ShowItems", "file:///home/bad%Q0", NULL);
    call("ShowItems", NULL, NULL);
    assert(errors == 4 && replies == 2 && opened == 2);
    puts("FileManager1 dispatch passed");
    return 0;
}
