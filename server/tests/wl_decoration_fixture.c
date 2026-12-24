/* Temporary access to C surface storage and the real window decoration bridges. */
#include "../src/wl/wl.c"
Ui ui;
void xwm_place(XWin *w, int x, int y) { (void)w; (void)x; (void)y; }
void xwm_resize(XWin *w, int x, int y) { (void)w; (void)x; (void)y; }
void xwm_set_state(XWin *w, int a, int b, int c) { (void)w; (void)a; (void)b; (void)c; }
typedef struct { Surf *surface; struct wl_resource *wl, *top, *xdg; } DecorationFixture;
static void deco_fixture_surface_gone(struct wl_resource *resource) {
    Surf *surface = wl_resource_get_user_data(resource);
    if (!surface) return;
    if (surface->top) wl_resource_set_user_data(surface->top, NULL);
    if (surface->xdg) wl_resource_set_user_data(surface->xdg, NULL);
    free(surface);
}
DecorationFixture *deco_fixture_new(struct wl_client *client) {
    DecorationFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->wl = wl_resource_create(client, &wl_surface_interface, 1, 4);
    f->top = wl_resource_create(client, &xdg_toplevel_interface, 1, 5);
    f->xdg = wl_resource_create(client, &xdg_surface_interface, 1, 6);
    if (!f->surface || !f->wl || !f->top || !f->xdg) {
        if (f->wl) wl_resource_destroy(f->wl);
        if (f->top) wl_resource_destroy(f->top);
        if (f->xdg) wl_resource_destroy(f->xdg);
        free(f->surface); free(f); return NULL;
    }
    dpy = wl_client_get_display(client); nev = 0;
    f->surface->res = f->wl; f->surface->top = f->top; f->surface->xdg = f->xdg;
    f->surface->client = client; f->surface->role = R_TOPLEVEL; f->surface->mapped = 1;
    f->surface->csd = 1; f->surface->conf_w = 640; f->surface->conf_h = 480;
    wl_resource_set_implementation(f->wl, NULL, f->surface, deco_fixture_surface_gone);
    wl_resource_set_implementation(f->top, NULL, f->surface, NULL);
    wl_resource_set_implementation(f->xdg, NULL, f->surface, NULL);
    return f;
}
int deco_fixture_csd(DecorationFixture *f) { return f->surface->csd; }
int deco_fixture_kde_ssd(DecorationFixture *f) { return axia_decoration_kde_ssd(&f->surface->decoration); }
int deco_fixture_events(void) { return nev; }
void deco_fixture_configured(DecorationFixture *f, int configured) { f->surface->sent_configure = configured; }
void deco_fixture_drop_surface(DecorationFixture *f) {
    if (!f->surface) return;
    wl_resource_destroy(f->wl); f->surface = NULL; f->wl = NULL;
}
void deco_fixture_free(DecorationFixture *f) {
    deco_fixture_drop_surface(f); wl_resource_destroy(f->top); wl_resource_destroy(f->xdg);
    dpy = NULL; free(f);
}
