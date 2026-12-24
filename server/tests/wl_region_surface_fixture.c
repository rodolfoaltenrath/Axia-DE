/* Temporary bridge to surface code still in C; assertions and protocol driver are Rust. */
#include "../src/wl/wl.c"

typedef struct {
    Surf parent, child;
    struct wl_resource *surface;
} RegionSurfaceFixture;

RegionSurfaceFixture *region_fixture_new(struct wl_client *client) {
    RegionSurfaceFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->parent.content = f->child.content = 1;
    f->parent.lw = f->parent.lh = f->child.lw = f->child.lh = 100;
    f->child.role = R_SUB; f->child.parent = &f->parent;
    f->parent.kids[0] = &f->child; f->parent.nkids = 1;
    f->surface = wl_resource_create(client, &wl_surface_interface, 6, 0);
    if (!f->surface) { free(f); return NULL; }
    wl_resource_set_implementation(f->surface, NULL, &f->child, NULL);
    return f;
}
void region_fixture_set(RegionSurfaceFixture *f, struct wl_client *client, struct wl_resource *region) {
    srf_input_region(client, f->surface, region);
}
void region_fixture_commit(RegionSurfaceFixture *f) { input_region_state_commit(&f->child.input_state); }
int region_fixture_hit(RegionSurfaceFixture *f, float x, float y) {
    float ox, oy;
    Surf *hit = surface_at(&f->parent, x, y, &ox, &oy);
    return hit == &f->child ? 2 : hit == &f->parent ? 1 : 0;
}
int region_fixture_empty_parent(RegionSurfaceFixture *f) {
    InputRegion *empty = input_region_new();
    if (!empty) return 0;
    int ok = input_region_state_set(&f->parent.input_state, empty, 1);
    input_region_free(empty);
    if (ok) input_region_state_commit(&f->parent.input_state);
    return ok;
}
void region_fixture_free(RegionSurfaceFixture *f) {
    wl_resource_destroy(f->surface);
    input_region_state_clear(&f->parent.input_state);
    input_region_state_clear(&f->child.input_state);
    free(f);
}
