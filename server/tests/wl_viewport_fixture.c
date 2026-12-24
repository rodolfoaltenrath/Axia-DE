/* Temporary bridge to C surface storage while wl_surface is migrated. */
#include "../src/wl/wl.c"
typedef struct { Surf *surface; struct wl_resource *resource; } ViewportFixture;
ViewportFixture *viewport_fixture_new(struct wl_client *client) {
    ViewportFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->resource = wl_resource_create(client, &wl_surface_interface, 1, 3);
    if (!f->surface || !f->resource) {
        if (f->resource) wl_resource_destroy(f->resource);
        free(f->surface); free(f); return NULL;
    }
    axia_viewport_init(&f->surface->viewport);
    f->surface->w = 640; f->surface->h = 480; f->surface->bscale = 2;
    apply_viewport(f->surface);
    wl_resource_set_implementation(f->resource, NULL, f->surface, NULL);
    return f;
}
void viewport_fixture_commit(ViewportFixture *f) { axia_viewport_commit(&f->surface->viewport); apply_viewport(f->surface); }
void viewport_fixture_recompute(ViewportFixture *f) { apply_viewport(f->surface); }
int viewport_fixture_width(ViewportFixture *f) { return f->surface->lw; }
int viewport_fixture_height(ViewportFixture *f) { return f->surface->lh; }
int viewport_fixture_blocked(ViewportFixture *f) { return axia_viewport_blocks_scanout(&f->surface->viewport); }
void viewport_fixture_source(ViewportFixture *f, float *out) { source_rect(f->surface, out, out+1, out+2, out+3); }
void viewport_fixture_drop(ViewportFixture *f) {
    if (!f->surface) return;
    axia_viewport_surface_gone(&f->surface->viewport);
    wl_resource_set_user_data(f->resource, NULL);
    wl_resource_destroy(f->resource);
    free(f->surface); f->surface = NULL; f->resource = NULL;
}
void viewport_fixture_free(ViewportFixture *f) { viewport_fixture_drop(f); free(f); }
void viewport_fixture_free_allocations(ViewportFixture *f) { free(f->surface); free(f); }
