/* Expose the production compositor's static hit-testing helpers to the Rust test. */
#include "../src/wl/wl.c"

Ui ui;
Node *node_get(int id) { (void)id; return NULL; }
static Surf *test_confined_surface;
Surf *axia_constraint_confined_surface(void) { return test_confined_surface; }

int fullscreen_input_probe(int child, float x, float y, float *lx, float *ly) {
    Surf root = { .content = 1, .lw = 1280, .lh = 720, .role = R_TOPLEVEL };
    Surf sub = { .content = 1, .lw = 100, .lh = 80, .role = R_SUB,
                 .parent = &root, .sx = 100, .sy = 50 };
    root.kids[0] = &sub; root.nkids = 1;
    ui.width = 1920; ui.height = 1080;
    fs_surf = &root; fs_slot = -1;
    Surf *target = child ? &sub : &root;
    int ok = surface_local(target, x, y, lx, ly);
    if (!child && ok) ok = surface_at(&root, *lx, *ly, lx, ly) == &root;
    fs_surf = NULL;
    return ok;
}

void fullscreen_confine_probe(int child, int *x, int *y) {
    Surf root = { .content = 1, .lw = 1280, .lh = 720, .role = R_TOPLEVEL };
    Surf sub = { .content = 1, .lw = 100, .lh = 80, .role = R_SUB,
                 .parent = &root, .sx = 100, .sy = 50 };
    ui.width = 1920; ui.height = 1080;
    fs_surf = &root; fs_slot = -1; test_confined_surface = child ? &sub : &root;
    wl_pointer_confine(x, y);
    test_confined_surface = NULL; fs_surf = NULL;
}
