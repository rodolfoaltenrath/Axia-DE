/* The cursor preview is generated in the compositor, independently of a GPU. */
#include "../src/wl/wl.c"
#include <assert.h>
#include <stdio.h>

int main(void) {
    int w, h;
    const uint32_t *p = file_drag_image(0, 1, &w, &h);
    assert(w == 62 && h == 68 && p[52 * w + 49] == 0xffffffff);
    assert(p[52 * w + 49 + 4] == 0xffd93939);
    p = file_drag_image(1, 1, &w, &h);
    assert(p[52 * w + 49 + 4] == 0xffffffff);
    assert(p[52 * w + 49] == 0xffffffff);
    p = file_drag_image(0, 2, &w, &h);
    assert(w == 124 && h == 136 && p[104 * w + 106] == 0xffd93939);
    uint32_t image[4] = {0xff112233, 0xff445566, 0xff778899, 0xffaabbcc};
    Surf icon = {.px = image, .w = 2, .h = 2};
    p = file_drag_client_image(&icon, 0, &w, &h);
    assert(w == 12 && h == 12 && image[0] == 0xff112233);
    puts("File drag cursor passed");
    return 0;
}
