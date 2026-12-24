/* Temporary access to C surface storage; the protocol and assertions are Rust. */
#include "../src/wl/wl.c"
typedef struct { Surf *surface; struct wl_resource *resource; } FractionalFixture;
FractionalFixture *frac_fixture_new(struct wl_client *client, int fallback, int version) {
    FractionalFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->resource = wl_resource_create(client, &wl_surface_interface, version, 3);
    if (!f->surface || !f->resource) {
        if (f->resource) wl_resource_destroy(f->resource);
        free(f->surface); free(f); return NULL;
    }
    pointer_scale = fallback;
    f->surface->res = f->resource;
    wl_resource_set_implementation(f->resource, NULL, f->surface, NULL);
    return f;
}
void frac_fixture_set(FractionalFixture *f, int pct) { set_pref_scale(f->surface, pct); }
int frac_fixture_preferred(FractionalFixture *f) { return axia_fractional_preferred(&f->surface->fractional); }
int frac_fixture_has_object(FractionalFixture *f) { return axia_fractional_has_object(&f->surface->fractional); }
void frac_fixture_drop(FractionalFixture *f) {
    if (!f->surface) return;
    axia_fractional_surface_gone(&f->surface->fractional);
    wl_resource_set_user_data(f->resource, NULL);
    wl_resource_destroy(f->resource);
    free(f->surface); f->surface = NULL; f->resource = NULL;
}
void frac_fixture_free(FractionalFixture *f) { frac_fixture_drop(f); free(f); }
void frac_fixture_free_allocations(FractionalFixture *f) { free(f->surface); free(f); }
