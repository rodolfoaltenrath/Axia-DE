//! Independent Xlib peer for the installed compositor's clipboard bridge.
//! Compiled only for `cargo xtask clipboard-x11-check`, never linked into Axia.
use std::ffi::{c_char, c_int, c_long, c_uchar, c_ulong, c_void, CString};
use std::ptr;
use std::time::{Duration, Instant};

type Display = c_void;
type Xid = c_ulong;
const PRIMARY: Xid = 1;
const STRING: Xid = 31;
const ATOM: Xid = 4;
const SELECTION_REQUEST: c_int = 30;
const SELECTION_NOTIFY: c_int = 31;
const PROPERTY_NOTIFY: c_int = 28;
const PROPERTY_NEW: c_int = 0;
const PROPERTY_DELETE: c_int = 1;
const PROPERTY_MASK: c_long = 1 << 22;
const STRUCTURE_MASK: c_long = 1 << 17;
const FOCUS_MASK: c_long = 1 << 21;

#[repr(C)]
#[derive(Clone, Copy)]
struct SelectionRequest {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    owner: Xid,
    requestor: Xid,
    selection: Xid,
    target: Xid,
    property: Xid,
    time: c_ulong,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct SelectionNotify {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    requestor: Xid,
    selection: Xid,
    target: Xid,
    property: Xid,
    time: c_ulong,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct PropertyNotify {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Xid,
    atom: Xid,
    time: c_ulong,
    state: c_int,
}
#[repr(C)]
union Event {
    kind: c_int,
    request: SelectionRequest,
    selection: SelectionNotify,
    property: PropertyNotify,
    pad: [c_long; 24],
}
#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}
#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut Display;
    fn XCloseDisplay(d: *mut Display) -> c_int;
    fn XDefaultRootWindow(d: *mut Display) -> Xid;
    fn XCreateSimpleWindow(
        d: *mut Display,
        p: Xid,
        x: c_int,
        y: c_int,
        w: u32,
        h: u32,
        b: u32,
        bc: c_ulong,
        bg: c_ulong,
    ) -> Xid;
    fn XStoreName(d: *mut Display, w: Xid, name: *const c_char) -> c_int;
    fn XSelectInput(d: *mut Display, w: Xid, mask: c_long) -> c_int;
    fn XMapWindow(d: *mut Display, w: Xid) -> c_int;
    fn XFlush(d: *mut Display) -> c_int;
    fn XPending(d: *mut Display) -> c_int;
    fn XConnectionNumber(d: *mut Display) -> c_int;
    fn XNextEvent(d: *mut Display, e: *mut Event) -> c_int;
    fn XInternAtom(d: *mut Display, name: *const c_char, only: c_int) -> Xid;
    fn XSetSelectionOwner(d: *mut Display, s: Xid, w: Xid, time: c_ulong) -> c_int;
    fn XGetSelectionOwner(d: *mut Display, s: Xid) -> Xid;
    fn XChangeProperty(
        d: *mut Display,
        w: Xid,
        p: Xid,
        t: Xid,
        format: c_int,
        mode: c_int,
        data: *const c_uchar,
        n: c_int,
    ) -> c_int;
    fn XSendEvent(d: *mut Display, w: Xid, propagate: c_int, mask: c_long, e: *mut Event) -> c_int;
    fn XDeleteProperty(d: *mut Display, w: Xid, p: Xid) -> c_int;
    fn XConvertSelection(d: *mut Display, s: Xid, t: Xid, p: Xid, w: Xid, time: c_ulong) -> c_int;
    fn XGetWindowProperty(
        d: *mut Display,
        w: Xid,
        p: Xid,
        offset: c_long,
        len: c_long,
        delete: c_int,
        t: Xid,
        actual: *mut Xid,
        format: *mut c_int,
        n: *mut c_ulong,
        left: *mut c_ulong,
        data: *mut *mut c_uchar,
    ) -> c_int;
    fn XGetInputFocus(d: *mut Display, w: *mut Xid, revert: *mut c_int) -> c_int;
    fn XFree(data: *mut c_void) -> c_int;
}
extern "C" {
    fn poll(fds: *mut PollFd, n: usize, timeout: c_int) -> c_int;
}

struct Peer {
    d: *mut Display,
    win: Xid,
    targets: Xid,
    utf8: Xid,
    incr: Xid,
    clip: Xid,
    prop: Xid,
    offered: Xid,
    selection: Xid,
    receiver: Xid,
    receiver_prop: Xid,
    payload: Vec<u8>,
    offset: usize,
    exporting: u8,
    served: bool,
    early: bool,
}
impl Drop for Peer {
    fn drop(&mut self) {
        unsafe {
            XCloseDisplay(self.d);
        }
    }
}
impl Peer {
    unsafe fn new() -> Self {
        let d = XOpenDisplay(ptr::null());
        assert!(!d.is_null(), "X11 clipboard: connect");
        let win = XCreateSimpleWindow(d, XDefaultRootWindow(d), 20, 20, 320, 160, 0, 0, 0x315b87);
        XStoreName(d, win, c"Native clipboard X11 peer".as_ptr());
        XSelectInput(d, win, STRUCTURE_MASK | PROPERTY_MASK | FOCUS_MASK);
        XMapWindow(d, win);
        XFlush(d);
        let atom = |s: &str| XInternAtom(d, CString::new(s).unwrap().as_ptr(), 0);
        Self {
            d,
            win,
            targets: atom("TARGETS"),
            utf8: atom("UTF8_STRING"),
            incr: atom("INCR"),
            clip: atom("CLIPBOARD"),
            prop: atom("AXIA_CLIP_TEST"),
            offered: 0,
            selection: 0,
            receiver: 0,
            receiver_prop: 0,
            payload: Vec::new(),
            offset: 0,
            exporting: 0,
            served: false,
            early: false,
        }
    }
    unsafe fn respond(&mut self, r: SelectionRequest) {
        let p = if r.property == 0 {
            r.target
        } else {
            r.property
        };
        let mut response = Event { pad: [0; 24] };
        response.selection = SelectionNotify {
            kind: SELECTION_NOTIFY,
            serial: 0,
            send_event: 0,
            display: self.d,
            requestor: r.requestor,
            selection: r.selection,
            target: r.target,
            property: p,
            time: r.time,
        };
        if r.target == self.targets {
            let list = [self.targets, self.offered];
            XChangeProperty(self.d, r.requestor, p, ATOM, 32, 0, list.as_ptr().cast(), 2);
        } else if r.target == self.offered {
            self.receiver = r.requestor;
            self.receiver_prop = p;
            self.offset = 0;
            XSelectInput(self.d, self.receiver, PROPERTY_MASK);
            if self.payload.len() > 65536 {
                let total = self.payload.len() as c_ulong;
                self.exporting = 1;
                XChangeProperty(
                    self.d,
                    self.receiver,
                    p,
                    self.incr,
                    32,
                    0,
                    (&total as *const c_ulong).cast(),
                    1,
                );
            } else {
                self.exporting = 2;
                XChangeProperty(
                    self.d,
                    self.receiver,
                    p,
                    self.offered,
                    8,
                    0,
                    self.payload.as_ptr(),
                    self.payload.len() as c_int,
                );
            }
        } else {
            response.selection.property = 0;
        }
        XSendEvent(self.d, r.requestor, 0, 0, &mut response);
        if r.target == self.offered && self.early && self.exporting == 2 {
            XSetSelectionOwner(self.d, self.selection, 0, 0);
        }
        XFlush(self.d);
    }
    unsafe fn event(&mut self, ms: c_int) -> Option<Event> {
        if XPending(self.d) == 0 {
            let mut p = PollFd {
                fd: XConnectionNumber(self.d),
                events: 1,
                revents: 0,
            };
            if poll(&mut p, 1, ms) <= 0 {
                return None;
            }
        }
        if XPending(self.d) == 0 {
            return None;
        }
        let mut e = Event { pad: [0; 24] };
        XNextEvent(self.d, &mut e);
        if e.kind == SELECTION_REQUEST {
            self.respond(e.request);
            return None;
        }
        if e.kind == PROPERTY_NOTIFY && self.exporting != 0 {
            let p = e.property;
            if p.window == self.receiver
                && p.atom == self.receiver_prop
                && p.state == PROPERTY_DELETE
            {
                if self.exporting == 2 {
                    self.exporting = 0;
                    self.served = true;
                    return None;
                }
                let n = (self.payload.len() - self.offset).min(65536);
                XChangeProperty(
                    self.d,
                    self.receiver,
                    self.receiver_prop,
                    self.offered,
                    8,
                    0,
                    self.payload.as_ptr().add(self.offset),
                    n as c_int,
                );
                self.offset += n;
                if n == 0 {
                    self.exporting = 2;
                    if self.early {
                        XSetSelectionOwner(self.d, self.selection, 0, 0);
                    }
                }
                XFlush(self.d);
                return None;
            }
        }
        Some(e)
    }
    unsafe fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.event(20);
        }
    }
    unsafe fn take(&mut self, selection: Xid, target: Xid, expected: &[u8]) {
        XDeleteProperty(self.d, self.win, self.prop);
        XConvertSelection(self.d, selection, target, self.prop, self.win, 0);
        XFlush(self.d);
        let mut got = 0usize;
        let mut receiving = false;
        let mut notified = false;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            let Some(e) = self.event(20) else { continue };
            let inspect = (e.kind == SELECTION_NOTIFY && e.selection.selection == selection)
                || (receiving
                    && e.kind == PROPERTY_NOTIFY
                    && e.property.window == self.win
                    && e.property.atom == self.prop
                    && e.property.state == PROPERTY_NEW);
            if !inspect {
                continue;
            }
            if e.kind == SELECTION_NOTIFY {
                assert_ne!(e.selection.property, 0, "X11 clipboard: conversion refused");
                notified = true;
            }
            let (mut kind, mut format, mut n, mut left, mut data) = (0, 0, 0, 0, ptr::null_mut());
            assert_eq!(
                XGetWindowProperty(
                    self.d,
                    self.win,
                    self.prop,
                    0,
                    4 << 20,
                    1,
                    0,
                    &mut kind,
                    &mut format,
                    &mut n,
                    &mut left,
                    &mut data
                ),
                0
            );
            if kind == self.incr {
                receiving = true;
                if !data.is_null() {
                    XFree(data.cast());
                }
                XFlush(self.d);
                continue;
            }
            assert!(
                notified,
                "X11 clipboard: property arrived before notification"
            );
            assert_eq!(format, 8, "X11 clipboard: property format");
            let n = n as usize;
            assert!(got + n <= expected.len(), "X11 clipboard: excess data");
            if n > 0 {
                assert!(!data.is_null());
                assert_eq!(
                    std::slice::from_raw_parts(data, n),
                    &expected[got..got + n],
                    "X11 clipboard: converted bytes differ"
                );
            }
            got += n;
            if !data.is_null() {
                XFree(data.cast());
            }
            XFlush(self.d);
            if !receiving || n == 0 {
                assert_eq!(got, expected.len(), "X11 clipboard: incomplete paste");
                return;
            }
        }
        panic!("X11 clipboard: conversion timed out");
    }
    unsafe fn roundtrip(
        &mut self,
        selection: Xid,
        mime: Xid,
        body: &[u8],
        target: Xid,
        expected: &[u8],
        early: bool,
    ) {
        self.selection = selection;
        self.early = early;
        self.payload = body.to_vec();
        self.offered = mime;
        self.exporting = 0;
        self.served = false;
        XSetSelectionOwner(self.d, selection, self.win, 0);
        XFlush(self.d);
        let end = Instant::now() + Duration::from_secs(5);
        while !self.served && Instant::now() < end {
            self.event(20);
        }
        assert!(self.served,"X11 clipboard: source transfer did not complete (bytes={}, offset={}, state={}, early={}, owner={:#x}, window={:#x})",
            body.len(),self.offset,self.exporting,early,XGetSelectionOwner(self.d,selection),self.win);
        if !early {
            XSetSelectionOwner(self.d, selection, 0, 0);
            XFlush(self.d);
        }
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            self.settle(20);
            let owner = XGetSelectionOwner(self.d, selection);
            if owner != 0 && owner != self.win {
                break;
            }
            assert!(
                Instant::now() < end,
                "X11 clipboard: compositor did not retain the selection"
            );
        }
        self.take(selection, target, expected);
    }
}
fn main() {
    unsafe {
        let mut p = Peer::new();
        p.settle(800);
        let (mut focused, mut revert) = (0, 0);
        XGetInputFocus(p.d, &mut focused, &mut revert);
        assert_eq!(focused, p.win, "X11 clipboard: mapped window lacks focus");
        let large: Vec<u8> = (0..1 << 20).map(|i| b'a' + (i % 26) as u8).collect();
        p.roundtrip(p.clip, p.utf8, &large, p.utf8, &large, false);
        for _ in 0..16 {
            p.roundtrip(p.clip, p.utf8, &large, p.utf8, &large, true);
        }
        p.roundtrip(p.clip, STRING, b"caf\xe9", p.utf8, "café".as_bytes(), true);
        p.take(p.clip, STRING, b"caf\xe9");
        p.roundtrip(
            PRIMARY,
            p.utf8,
            b"primary text",
            p.utf8,
            b"primary text",
            true,
        );
        println!("X11 clipboard: passed (INCR both directions, retained copy, UTF-8/Latin-1 and PRIMARY)");
    }
}
