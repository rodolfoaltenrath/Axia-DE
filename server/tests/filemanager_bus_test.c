/* A private dbus-run-session drives the real registration and transport. */
#include "../src/ui/portal.h"
#include "../src/ui/portal_files.h"
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int opened;
int portal_files_handle(DConn *c, const DMsg *m) { (void)c; (void)m; return 0; }
void js_reveal_path(const char *path, int folder) {
    if ((!opened && !folder && !strcmp(path, "/tmp/report name.pdf")) ||
        (opened == 1 && folder && !strcmp(path, "/tmp/example"))) opened++;
    else opened = -100;
}
int main(void) {
    alarm(15);
    if (portal_start()) return 1;
    while (opened >= 0 && opened < 2) {
        struct pollfd fd = {portal_fd(), POLLIN | (portal_wants_write() ? POLLOUT : 0), 0};
        if (poll(&fd, 1, 1000) < 0) return 2;
        if (fd.revents) portal_dispatch();
    }
    if (opened != 2) return 3;
    puts("FileManager1 private bus passed");
    return 0;
}
