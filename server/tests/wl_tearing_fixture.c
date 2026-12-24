/* Temporary access to the C surface storage; protocol and assertions are Rust. */
#include "../src/wl/wl.c"
typedef struct { Surf *surface; struct wl_resource *resource; } TearingFixture;
TearingFixture *tear_fixture_new(struct wl_client *client) {
    TearingFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->resource = wl_resource_create(client, &wl_surface_interface, 1, 3);
    if (!f->surface || !f->resource) {
        if (f->resource) wl_resource_destroy(f->resource);
        free(f->surface); free(f); return NULL;
    }
    wl_resource_set_implementation(f->resource, NULL, f->surface, NULL);
    return f;
}
int tear_fixture_pending(TearingFixture *f) { return f->surface->tearing.pending; }
int tear_fixture_current(TearingFixture *f) { return axia_tearing_current(&f->surface->tearing); }
void tear_fixture_commit(TearingFixture *f) { axia_tearing_commit(&f->surface->tearing); }
void tear_fixture_drop(TearingFixture *f) {
    if (!f->surface) return;
    axia_tearing_surface_gone(&f->surface->tearing);
    wl_resource_set_user_data(f->resource, NULL);
    wl_resource_destroy(f->resource);
    free(f->surface); f->surface = NULL; f->resource = NULL;
}
void tear_fixture_free(TearingFixture *f) { tear_fixture_drop(f); free(f); }
void tear_fixture_free_allocations(TearingFixture *f) { free(f->surface); free(f); }
