/* Temporary bridge to the compositor's C surface and output geometry. */
#include "../src/wl/wl.c"
Ui ui;
Node *node_get(int id) { (void)id; return NULL; }
static void position_fixture_destroy(struct wl_client *client, struct wl_resource *resource) {
    (void)client; wl_resource_destroy(resource);
}
static const struct xdg_wm_base_interface position_fixture_manager = {
    .destroy = position_fixture_destroy, .create_positioner = axia_wl_positioner_create,
};
int position_fixture_bind(struct wl_client *client) {
    struct wl_resource *resource = wl_resource_create(client, &xdg_wm_base_interface, 6, 2);
    if (!resource) return 0;
    wl_resource_set_implementation(resource, &position_fixture_manager, NULL, NULL);
    return 1;
}
void position_fixture_place(struct wl_resource *positioner, int has_parent, int px, int py,
                            int gx, int gy, int has_output, int *out) {
    Surf parent = { .role = R_POPUP, .xpop = 1, .xx = px, .xy = py, .gx = gx, .gy = gy };
    Surf popup = { .parent = has_parent ? &parent : NULL };
    memset(oslots, 0, sizeof oslots);
    ui.width = 800; ui.height = 600;
    if (has_output) {
        oslots[0].used = 1; oslots[0].o.x = 1000; oslots[0].o.y = 100;
        oslots[0].o.w = 800; oslots[0].o.h = 600;
    }
    position_popup(&popup, wl_resource_get_user_data(positioner));
    out[0] = popup.pop_x; out[1] = popup.pop_y; out[2] = popup.conf_w; out[3] = popup.conf_h;
}
