/* Temporary host bridge for the production C surface tree; checks are in Rust. */
#include "../src/wl/wl.c"

Ui ui;
Node *node_get(int id) { (void)id; return NULL; }
int gpu_active(void) { return 0; }
void damage_add(Box box) { (void)box; }
int paint_external_glass_damage(Box box) { (void)box; return 0; }

typedef struct {
    Surf parent;
    Surf *child;
    struct wl_resource *parent_resource, *child_resource;
} SubsurfaceFixture;

SubsurfaceFixture *sub_fixture_new(struct wl_client *client) {
    SubsurfaceFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->child = calloc(1, sizeof *f->child);
    f->child_resource = wl_resource_create(client, &wl_surface_interface, 1, 3);
    f->parent_resource = wl_resource_create(client, &wl_surface_interface, 1, 4);
    if (!f->child || !f->parent_resource || !f->child_resource) {
        if (f->parent_resource) wl_resource_destroy(f->parent_resource);
        if (f->child_resource) wl_resource_destroy(f->child_resource);
        free(f->child); free(f); return NULL;
    }
    wl_resource_set_implementation(f->parent_resource, NULL, &f->parent, NULL);
    wl_resource_set_implementation(f->child_resource, NULL, f->child, NULL);
    return f;
}
int sub_fixture_children(SubsurfaceFixture *f) { return f->parent.nkids; }
int sub_fixture_role(SubsurfaceFixture *f) { return f->child ? f->child->role : -1; }
int sub_fixture_pending_x(SubsurfaceFixture *f) { return f->child->p_sx; }
int sub_fixture_pending_y(SubsurfaceFixture *f) { return f->child->p_sy; }
int sub_fixture_validate(SubsurfaceFixture *f, int which) {
    if (which == 0) return axia_subsurface_validate(f->child, &f->parent);
    if (which == 1) return axia_subsurface_validate(&f->parent, &f->parent);
    if (which == 2) return axia_subsurface_validate(&f->parent, f->child);
    int old = f->parent.nkids;
    f->parent.nkids = 16;
    int result = axia_subsurface_validate(f->child, &f->parent);
    f->parent.nkids = old;
    return result;
}
void sub_fixture_drop_child(SubsurfaceFixture *f) {
    if (!f->child) return;
    subsurface_forget_surface(f->child);
    f->parent.nkids = 0;
    wl_resource_set_user_data(f->child_resource, NULL);
    wl_resource_destroy(f->child_resource);
    f->child_resource = NULL;
    free(f->child); f->child = NULL;
}
void sub_fixture_free(SubsurfaceFixture *f) {
    sub_fixture_drop_child(f);
    wl_resource_destroy(f->parent_resource);
    free(f);
}
/* Called after libwayland has destroyed all resources of this client. */
void sub_fixture_free_allocations(SubsurfaceFixture *f) { free(f->child); free(f); }
