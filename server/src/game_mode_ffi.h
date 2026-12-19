#ifndef AXIA_GAME_MODE_FFI_H
#define AXIA_GAME_MODE_FFI_H
/* Which flips of a game may tear (rust/axia-shell/src/game_mode.rs). Main thread. */
/* 1: queue this flip with DRM_MODE_PAGE_FLIP_ASYNC: the game asked for it (wp_tearing_control_v1), its
 * buffer is on the primary plane (direct scanout) and the card's DRM_CAP_ASYNC_PAGE_FLIP is set. */
int axia_game_flip_async(int hint_async, int direct_scanout, int kernel_cap);
/* The kernel refused an asynchronous flip and it was queued again as an ordinary one: no more of them. */
void axia_game_flip_refused(void);
int axia_game_flip_is_refused(void);
#endif
