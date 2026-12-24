/* Temporary access to the compositor's C surface and output storage. */
#include "../src/wl/wl.c"
typedef struct { Surf *surface; struct wl_resource *resource, *output1, *output2; } PresentationFixture;
PresentationFixture *present_fixture_new(struct wl_client *client) {
    PresentationFixture *f = calloc(1, sizeof *f);
    if (!f) return NULL;
    f->surface = calloc(1, sizeof *f->surface);
    f->resource = wl_resource_create(client, &wl_surface_interface, 1, 3);
    f->output1 = wl_resource_create(client, &wl_output_interface, 1, 4);
    f->output2 = wl_resource_create(client, &wl_output_interface, 1, 5);
    if (!f->surface || !f->resource || !f->output1 || !f->output2) {
        if (f->resource) wl_resource_destroy(f->resource);
        if (f->output1) wl_resource_destroy(f->output1);
        if (f->output2) wl_resource_destroy(f->output2);
        free(f->surface); free(f); return NULL;
    }
    wl_list_init(&oslots[0].res); oslots[0].used = 1; out_main = 0;
    wl_resource_set_implementation(f->output1, NULL, NULL, out_gone);
    wl_resource_set_implementation(f->output2, NULL, NULL, out_gone);
    wl_list_insert(oslots[0].res.prev, wl_resource_get_link(f->output1));
    wl_list_insert(oslots[0].res.prev, wl_resource_get_link(f->output2));
    f->surface->res = f->resource; f->surface->client = client; f->surface->outmask = 1;
    axia_presentation_init(&f->surface->presentation);
    wl_resource_set_implementation(f->resource, NULL, f->surface, NULL);
    return f;
}
int present_fixture_foreign_output(struct wl_client *client) {
    struct wl_resource *output = wl_resource_create(client, &wl_output_interface, 1, 2);
    if (!output) return 0;
    wl_resource_set_implementation(output, NULL, NULL, out_gone);
    wl_list_insert(oslots[0].res.prev, wl_resource_get_link(output));
    return 1;
}
void present_fixture_commit(PresentationFixture *f) { axia_presentation_commit(&f->surface->presentation); }
void present_fixture_frame(PresentationFixture *f) { axia_presentation_frame_done(&f->surface->presentation); }
int present_fixture_unseen(PresentationFixture *f) { return axia_presentation_discard_unseen(&f->surface->presentation); }
void present_fixture_show(PresentationFixture *f, uint64_t ns, unsigned seq, unsigned refresh) {
    axia_presentation_presented(&f->surface->presentation, f->surface, ns, seq, refresh);
}
void present_fixture_clear(PresentationFixture *f) { axia_presentation_clear(&f->surface->presentation); }
void present_fixture_free(PresentationFixture *f) {
    axia_presentation_clear(&f->surface->presentation);
    wl_resource_set_user_data(f->resource, NULL);
    wl_resource_destroy(f->resource);
    wl_resource_destroy(f->output1); wl_resource_destroy(f->output2);
    oslots[0].used = 0;
    free(f->surface); free(f);
}
