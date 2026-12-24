//! Testbench pointer-lock shortcut and timeout policy.
const KEY_L: u32 = 38; // Linux input-event-codes.h
const LOCK_MS: f64 = 10_000.0;

#[no_mangle]
pub extern "C" fn tb_lock_key(
    key: u32,
    pressed: i32,
    ctrl: i32,
    locked: i32,
    pointer_in: i32,
) -> i32 {
    i32::from(pressed != 0 && key == KEY_L && ctrl != 0 && (locked != 0 || pointer_in != 0))
}
#[no_mangle]
pub extern "C" fn tb_lock_over(locked: i32, since_ms: f64, now_ms: f64) -> i32 {
    i32::from(locked != 0 && now_ms - since_ms >= LOCK_MS)
}
