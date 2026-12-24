/* ptrlock.h — when a pointer lock or confinement holds (zwp_pointer_constraints_v1, wl.c).
 *
 * A locked pointer is hidden and stops moving, so a constraint must only hold while the user can get out
 * of it: with the pointer on the surface AND the keyboard on its app. Without the second condition a
 * window in the background hides the pointer as it passes over, and nothing the user types reaches
 * the app that could let it go. ❖Esc always lets go (wl_key).
 *
 * `spent`: the constraint must not hold again (a oneshot that was released, or ❖Esc). */
#ifndef AXIA_WL_PTRLOCK_H
#define AXIA_WL_PTRLOCK_H

enum { PTRLOCK_SAME, PTRLOCK_ON, PTRLOCK_OFF };

/* Rust owns the transition policy; pointers are non-null and stay on the UI thread. */
int ptrlock_step(int *active, int *spent, int oneshot, int pointer_on, int keyboard_on);
int ptrlock_escape(int *active, int *spent);
/* Clamp to a surface's half-open scaled bounds; invalid bounds leave coordinates unchanged. */
void ptrlock_confine(int *x, int *y, float ox, float oy, int width, int height, float sx, float sy);

#endif
