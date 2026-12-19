//! Policy for games that ask for tearing (`wp_tearing_control_v1`, server/src/wl/wl.c) and the flip
//! that shows their frame (server/src/kms.c, server/src/gpu/gpu.c).
//!
//! A game that wants the lowest latency, and does not mind a torn frame, sets the presentation hint
//! of its fullscreen surface to `async`. A normal page flip waits for the next vblank, so a frame
//! that was finished just after it sits for up to a whole refresh (16.7 ms at 60 Hz, 6.7 ms at
//! 150 Hz). An asynchronous flip (`DRM_MODE_PAGE_FLIP_ASYNC`) is taken by the display at once, in the
//! middle of the scan if need be.
//!
//! It is only used when all of these hold:
//!
//! * the game asked for it (the hint is a request, never a default);
//! * its buffer is on the screen by direct scanout, so nothing the desktop draws can tear with it;
//! * the kernel says the card can (`DRM_CAP_ASYNC_PAGE_FLIP`);
//! * the kernel did not refuse one before in this session (a driver can advertise it and still
//!   refuse a particular buffer or plane; after that every flip is an ordinary one, and the game
//!   does not see the difference);
//! * `AXIA_TEARING=0` is not set (the user's switch).
//!
//! The decision is a function of those facts alone, so it is tested here without a display.
use std::cell::Cell;

/// What the compositor knows when it queues a flip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlipFacts {
    /// The fullscreen surface's `wp_tearing_control_v1` hint is `async`.
    pub hint_async: bool,
    /// The frame goes to the primary plane as the app's own buffer.
    pub direct_scanout: bool,
    /// `DRM_CAP_ASYNC_PAGE_FLIP` is set on the card.
    pub kernel_cap: bool,
}

/// What this session has learned about the card.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tearing {
    refused: bool,
    off: bool,
}

impl Tearing {
    /// With the user's switch: `AXIA_TEARING=0` (or `off`, `no`, `false`) never tears.
    pub fn from_setting(value: Option<&str>) -> Self {
        let off = matches!(
            value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
            Some("0" | "off" | "no" | "false")
        );
        Tearing { refused: false, off }
    }

    /// True: queue this flip with `DRM_MODE_PAGE_FLIP_ASYNC`.
    pub fn flip_async(&self, f: FlipFacts) -> bool {
        !self.off && !self.refused && f.hint_async && f.direct_scanout && f.kernel_cap
    }

    /// The kernel refused an asynchronous flip: no more of them in this session.
    pub fn refused(&mut self) {
        self.refused = true;
    }

    pub fn is_refused(&self) -> bool {
        self.refused
    }
}

thread_local! {
    static STATE: Cell<Option<Tearing>> = const { Cell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut Tearing) -> R) -> R {
    STATE.with(|s| {
        let mut t = s.get().unwrap_or_else(|| Tearing::from_setting(std::env::var("AXIA_TEARING").ok().as_deref()));
        let r = f(&mut t);
        s.set(Some(t));
        r
    })
}

/// Main thread, when a flip is queued. 1: add `DRM_MODE_PAGE_FLIP_ASYNC`.
#[no_mangle]
pub extern "C" fn axia_game_flip_async(hint_async: i32, direct_scanout: i32, kernel_cap: i32) -> i32 {
    with_state(|t| {
        t.flip_async(FlipFacts { hint_async: hint_async != 0, direct_scanout: direct_scanout != 0, kernel_cap: kernel_cap != 0 })
    }) as i32
}

/// Main thread, when the kernel refused an asynchronous flip and the same flip was queued again as
/// an ordinary one.
#[no_mangle]
pub extern "C" fn axia_game_flip_refused() {
    with_state(Tearing::refused);
}

/// 1 once an asynchronous flip was refused (the session log says so once, from gpu.c).
#[no_mangle]
pub extern "C" fn axia_game_flip_is_refused() -> i32 {
    with_state(|t| t.is_refused()) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: FlipFacts = FlipFacts { hint_async: true, direct_scanout: true, kernel_cap: true };

    #[test]
    fn a_game_that_asked_and_is_on_the_plane_tears() {
        assert!(Tearing::default().flip_async(ALL));
    }

    #[test]
    fn every_condition_is_needed() {
        let t = Tearing::default();
        assert!(!t.flip_async(FlipFacts { hint_async: false, ..ALL }), "the hint is a request, not a default");
        assert!(!t.flip_async(FlipFacts { direct_scanout: false, ..ALL }), "a composed frame never tears");
        assert!(!t.flip_async(FlipFacts { kernel_cap: false, ..ALL }), "the card must say it can");
    }

    #[test]
    fn a_refusal_ends_it_for_the_session() {
        let mut t = Tearing::default();
        assert!(t.flip_async(ALL));
        t.refused();
        assert!(t.is_refused());
        assert!(!t.flip_async(ALL));
        // and nothing brings it back, whatever the next facts are
        assert!(!t.flip_async(FlipFacts { hint_async: true, direct_scanout: true, kernel_cap: true }));
    }

    #[test]
    fn the_users_switch_wins() {
        for off in ["0", "off", "OFF", " no ", "false"] {
            assert!(!Tearing::from_setting(Some(off)).flip_async(ALL), "{off:?}");
        }
        for on in [None, Some("1"), Some("on"), Some(""), Some("yes")] {
            assert!(Tearing::from_setting(on).flip_async(ALL), "{on:?}");
        }
    }

    #[test]
    fn the_exported_functions_follow_the_policy() {
        // each test runs on its own thread, so this state is its own; the user's switch in the
        // environment is read once, and is what the first call answers to
        if Tearing::from_setting(std::env::var("AXIA_TEARING").ok().as_deref()).off {
            assert_eq!(axia_game_flip_async(1, 1, 1), 0);
            return;
        }
        assert_eq!(axia_game_flip_async(1, 1, 1), 1);
        assert_eq!(axia_game_flip_async(0, 1, 1), 0);
        assert_eq!(axia_game_flip_is_refused(), 0);
        axia_game_flip_refused();
        assert_eq!(axia_game_flip_is_refused(), 1);
        assert_eq!(axia_game_flip_async(1, 1, 1), 0);
    }
}
