/* Temporary bridge to C surface storage while wl_surface is migrated. */
#include "../src/wl/wl.c"
/* Unused branches of the real commit path require these isolated host stubs. */
int xwm_is_fixed(const XWin *w) { (void)w; return 0; }
int xwm_is_dialog(const XWin *w) { (void)w; return 0; }
void xwm_set_state(XWin *w, int a, int b, int c) { (void)w; (void)a; (void)b; (void)c; }
void xwm_resize(XWin *w, int a, int b) { (void)w; (void)a; (void)b; }
void xwm_place(XWin *w, int a, int b) { (void)w; (void)a; (void)b; }
int gpu_active(void) { return 0; }
int gpu_tex_current(const GpuTex *t) { (void)t; return 0; }
unsigned gpu_generation(void) { return 0; }
GpuTex *gpu_tex_dmabuf(const GpuDmabuf *d) { (void)d; return NULL; }
void gpu_tex_free(GpuTex *t) { (void)t; }
int paint_external_glass_damage(Box b) { (void)b; return 0; }
typedef struct { Surf *surface; struct wl_resource *resource; struct wl_client *client; struct wl_resource *buffer; Dmabuf dmabuf; } ViewportFixture;
ViewportFixture *viewport_fixture_new(struct wl_client *client) {
    ViewportFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->resource = wl_resource_create(client, &wl_surface_interface, 1, 3);
    if (!f->surface || !f->resource) {
        if (f->resource) wl_resource_destroy(f->resource);
        free(f->surface); free(f); return NULL;
    }
    f->client = client;
    axia_viewport_init(&f->surface->viewport);
    f->surface->w = 640; f->surface->h = 480; f->surface->bscale = f->surface->p_bscale = 2;
    f->surface->content = 1;
    axia_frames_init(&f->surface->frames);
    axia_presentation_init(&f->surface->presentation); wl_list_init(&f->surface->p_buf_destroy.link);
    apply_viewport(f->surface);
    wl_resource_set_implementation(f->resource, NULL, f->surface, NULL);
    return f;
}
int viewport_fixture_commit(ViewportFixture *f) {
    uint64_t previous = f->surface->preview_gen;
    srf_commit(f->client, f->resource);
    return f->surface->preview_gen != previous;
}
/* Expose only the real frame and commit requests for socket-level tests. */
static const struct wl_surface_interface viewport_frame_impl = {
    .frame = axia_wl_surface_frame,
    .commit = srf_commit,
};
void viewport_fixture_enable_frame(ViewportFixture *f) {
    wl_resource_set_implementation(f->resource, &viewport_frame_impl, f->surface, NULL);
}
int viewport_fixture_frames_done(ViewportFixture *f, uint32_t time) {
    return axia_frames_done(&f->surface->frames, time);
}
int viewport_fixture_presentation_unseen(ViewportFixture *f) {
    return axia_presentation_discard_unseen(&f->surface->presentation);
}
int viewport_fixture_validate(ViewportFixture *f) { return viewport_validate_commit(f->surface); }
void viewport_fixture_transform(ViewportFixture *f, int transform) { srf_transform(f->client, f->resource, transform); }
int viewport_fixture_pending_empty_input(ViewportFixture *f) {
    InputRegion *empty = input_region_new();
    if (!empty) return 0;
    int ok = input_region_state_set(&f->surface->input_state, empty, 1);
    input_region_free(empty);
    return ok;
}
int viewport_fixture_input_pending(ViewportFixture *f) { return f->surface->input_state.pending_set; }
int viewport_fixture_input_accepts(ViewportFixture *f) { return input_region_state_contains(&f->surface->input_state, 50, 50); }

int viewport_fixture_pending_shm(ViewportFixture *f, struct wl_resource *buffer) {
    if (!buffer || !wl_shm_buffer_get(buffer)) return 0;
    f->surface->p_attached = 1; f->surface->p_buf = buffer;
    return 1;
}
int viewport_fixture_pending_buffer(ViewportFixture *f, int w, int h) {
    if (f->buffer) { wl_resource_destroy(f->buffer); f->buffer = NULL; }
    f->surface->p_attached = 1; f->surface->p_buf = NULL;
    if (w == 0 && h == 0) return 1;
    f->dmabuf.d.width = w; f->dmabuf.d.height = h;
    f->buffer = wl_resource_create(f->client, &wl_buffer_interface, 1, 0);
    if (!f->buffer) return 0;
    wl_resource_set_implementation(f->buffer, &dmabuf_buffer_impl, &f->dmabuf, NULL);
    f->surface->p_buf = f->buffer;
    return 1;
}
void viewport_fixture_clear_pending_buffer(ViewportFixture *f) {
    f->surface->p_attached = 0; f->surface->p_buf = NULL;
    if (f->buffer) { wl_resource_destroy(f->buffer); f->buffer = NULL; }
}
void viewport_fixture_recompute(ViewportFixture *f) { apply_viewport(f->surface); }
int viewport_fixture_width(ViewportFixture *f) { return f->surface->lw; }
int viewport_fixture_height(ViewportFixture *f) { return f->surface->lh; }
int viewport_fixture_blocked(ViewportFixture *f) { return axia_viewport_blocks_scanout(&f->surface->viewport); }
void viewport_fixture_source(ViewportFixture *f, float *out) { source_rect(f->surface, out, out+1, out+2, out+3); }
void viewport_fixture_drop(ViewportFixture *f) {
    if (!f->surface) return;
    viewport_fixture_clear_pending_buffer(f);
    axia_frames_clear(&f->surface->frames);
    axia_presentation_clear(&f->surface->presentation);
    axia_viewport_surface_gone(&f->surface->viewport);
    wl_resource_set_user_data(f->resource, NULL);
    wl_resource_destroy(f->resource);
    input_region_state_clear(&f->surface->input_state);
    free(f->surface); f->surface = NULL; f->resource = NULL;
}
void viewport_fixture_free(ViewportFixture *f) { viewport_fixture_drop(f); free(f); }
void viewport_fixture_free_allocations(ViewportFixture *f) {
    if (f->surface) input_region_state_clear(&f->surface->input_state);
    free(f->surface); free(f);
}
