unsafe extern "C" {
    fn fullscreen_input_probe(child: i32, x: f32, y: f32, lx: *mut f32, ly: *mut f32) -> i32;
    fn fullscreen_confine_probe(child: i32, x: *mut i32, y: *mut i32);
}

fn main() {
    unsafe {
        let (mut x, mut y) = (0.0, 0.0);
        // Near the bottom-right corner must remain inside the 1280x720 surface.
        assert_eq!(fullscreen_input_probe(0, 1918.5, 1078.5, &mut x, &mut y), 1);
        assert_eq!((x, y), (1279.0, 719.0));
        assert_eq!(fullscreen_input_probe(1, 225.0, 120.0, &mut x, &mut y), 1);
        assert_eq!((x, y), (50.0, 30.0));
        let (mut cx, mut cy) = (4000, 4000);
        fullscreen_confine_probe(0, &mut cx, &mut cy);
        assert_eq!((cx, cy), (1919, 1079));
        fullscreen_confine_probe(1, &mut cx, &mut cy);
        assert_eq!((cx, cy), (299, 194));
        (cx, cy) = (0, 0);
        fullscreen_confine_probe(1, &mut cx, &mut cy);
        assert_eq!((cx, cy), (150, 75));
    }
    println!("fullscreen input: scaled hit testing and subsurface coordinates passed");
}
