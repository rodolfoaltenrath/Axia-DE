//! Owned compositor protocols. The host calls these on the Wayland/UI thread.
pub(crate) mod ffi;
mod gestures;
mod names;
pub(crate) mod input;
mod text_input;

mod dnd;
pub(crate) mod dnd_protocol;

mod region;

mod subsurface;

mod tearing;

mod viewporter;

mod relative_pointer;

mod ptrlock;
mod pointer_constraints;
mod idle_inhibit;
mod cursor_shape;
mod fractional_scale;
mod presentation;
mod frames;
pub(crate) mod decoration;
mod positioner;
