//! Decoding and display text for the freedesktop notification protocol.
use crate::dbus_reader::Reader;
use std::{
    ffi::{c_char, c_int, CStr},
    ptr,
};

#[cfg(target_os = "linux")]
#[path = "notifyd_pending.rs"]
mod pending;
#[cfg(target_os = "linux")]
#[path = "notifyd_service.rs"]
mod service;

#[repr(C)]
pub struct Message {
    kind: u8,
    flags: u8,
    big: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    signature: *const c_char,
    body: *const u8,
    body_len: u32,
    raw: *mut u8,
    raw_len: usize,
}

fn plain(input: &[u8], limit: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(input.len().min(limit));
    let mut at = 0;
    while at < input.len() && result.len() < limit {
        if input[at] == b'<' {
            let Some(end) = input[at..].iter().position(|&b| b == b'>') else {
                break;
            };
            if input[at..].starts_with(b"<br") {
                result.push(b'\n');
            }
            at += end + 1;
            continue;
        }
        if input[at] == b'&' {
            if let Some((entity, value)) = [
                (b"&amp;".as_slice(), b'&'),
                (b"&lt;", b'<'),
                (b"&gt;", b'>'),
                (b"&quot;", b'"'),
                (b"&apos;", b'\''),
            ]
            .into_iter()
            .find(|(entity, _)| input[at..].starts_with(entity))
            {
                result.push(value);
                at += entity.len();
                continue;
            }
        }
        result.push(input[at]);
        at += 1;
    }
    result
}

/// The input is a NUL-terminated string; output points to at least `capacity` bytes.
/// As in the C implementation, the limit counts bytes and reserves one for NUL.
#[no_mangle]
pub unsafe extern "C" fn notifyd_plain(input: *const c_char, output: *mut c_char, capacity: usize) {
    if capacity == 0 || output.is_null() {
        return;
    }
    let input = if input.is_null() {
        &[][..]
    } else {
        CStr::from_ptr(input).to_bytes()
    };
    let result = plain(input, capacity - 1);
    ptr::copy_nonoverlapping(result.as_ptr(), output.cast(), result.len());
    *output.add(result.len()) = 0;
}

struct Notification<'a> {
    id: u32,
    replaces: bool,
    urgency: u8,
    timeout: i32,
    app: Vec<u8>,
    desktop: &'a [u8],
    title: Vec<u8>,
    body: Vec<u8>,
    actions: Vec<(&'a [u8], Vec<u8>)>,
}
fn decode<'a>(bytes: &'a [u8], big: bool, next_id: u32) -> Option<Notification<'a>> {
    let mut r = Reader { bytes, pos: 0, big };
    let app = r.string()?;
    let replaces = r.u32()?;
    let _icon = r.string()?;
    let summary = r.string()?;
    let body = r.string()?;
    let end = r.array(4)?;
    let mut actions = Vec::new();
    while r.pos < end {
        let key = r.string()?;
        let label = if r.pos < end { Some(r.string()?) } else { None };
        if r.pos > end {
            return None;
        }
        if let Some(label) = label {
            if actions.len() < 3 {
                actions.push((key, plain(label, 95)));
            }
        }
    }
    if r.pos != end {
        return None;
    }
    let end = r.array(8)?;
    let mut desktop = &[][..];
    let mut urgency = 1;
    while r.pos < end {
        r.align(8)?;
        let key = r.string()?;
        let signature = r.signature()?;
        match (key, signature) {
            (b"desktop-entry", b"s") => {
                let value = r.string()?;
                desktop = &value[..value.len().min(159)];
            }
            (b"urgency", b"y") => urgency = r.take(1)?[0],
            _ => {
                if !r.skip(signature, 0)?.is_empty() {
                    return None;
                }
            }
        }
        if r.pos > end {
            return None;
        }
    }
    if r.pos != end {
        return None;
    }
    let timeout = r.u32()? as i32;
    Some(Notification {
        id: if replaces != 0 { replaces } else { next_id },
        replaces: replaces != 0,
        urgency,
        timeout,
        app: plain(app, 127),
        desktop,
        title: plain(summary, 255),
        body: plain(body, 2047),
        actions,
    })
}
fn json(n: &Notification<'_>) -> Vec<u8> {
    use std::io::Write;
    let mut out = b"{\"actions\":[".to_vec();
    for (index, (key, label)) in n.actions.iter().enumerate() {
        if index != 0 {
            out.push(b',');
        }
        out.push(b'[');
        crate::json::quote(key, &mut out);
        out.push(b',');
        crate::json::quote(label, &mut out);
        out.push(b']');
    }
    write!(
        out,
        "],\"id\":{},\"replaces\":{},\"urgency\":{},\"timeout\":{},\"app\":",
        n.id, n.replaces, n.urgency, n.timeout
    )
    .unwrap();
    crate::json::quote(&n.app, &mut out);
    out.extend_from_slice(b",\"desktop\":");
    crate::json::quote(n.desktop, &mut out);
    out.extend_from_slice(b",\"title\":");
    crate::json::quote(&n.title, &mut out);
    out.extend_from_slice(b",\"body\":");
    crate::json::quote(&n.body, &mut out);
    out.push(b'}');
    out
}

/// The caller guarantees a live validated D-Bus message and writable result pointers.
/// Returns a malloc-owned JSON string, or null on malformed input/allocation failure.
#[no_mangle]
pub unsafe extern "C" fn axia_notifyd_json(
    message: *const Message,
    next_id: u32,
    id: *mut u32,
    generated: *mut c_int,
) -> *mut c_char {
    let (Some(message), Some(id), Some(generated)) =
        (message.as_ref(), id.as_mut(), generated.as_mut())
    else {
        return ptr::null_mut();
    };
    if message.body.is_null() && message.body_len != 0 {
        return ptr::null_mut();
    }
    let bytes = if message.body_len == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(message.body, message.body_len as usize)
    };
    let Some(notification) = decode(bytes, message.big != 0, next_id) else {
        return ptr::null_mut();
    };
    let json = json(&notification);
    let result = libc::malloc(json.len() + 1).cast::<u8>();
    if result.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(json.as_ptr(), result, json.len());
    *result.add(json.len()) = 0;
    *id = notification.id;
    *generated = i32::from(!notification.replaces);
    result.cast()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn align(bytes: &mut Vec<u8>, n: usize) {
        while bytes.len() % n != 0 {
            bytes.push(0);
        }
    }
    fn word(bytes: &mut Vec<u8>, n: u32, big: bool) {
        align(bytes, 4);
        let encoded = if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        };
        bytes.extend_from_slice(&encoded);
    }
    fn string(bytes: &mut Vec<u8>, value: &[u8], big: bool) {
        word(bytes, value.len() as u32, big);
        bytes.extend_from_slice(value);
        bytes.push(0);
    }
    fn array(bytes: &mut Vec<u8>, alignment: usize, big: bool) -> (usize, usize) {
        align(bytes, 4);
        let mark = bytes.len();
        word(bytes, 0, big);
        align(bytes, alignment);
        (mark, bytes.len())
    }
    fn end(bytes: &mut [u8], (mark, start): (usize, usize), big: bool) {
        let n = (bytes.len() - start) as u32;
        let encoded = if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        };
        bytes[mark..mark + 4].copy_from_slice(&encoded);
    }
    fn hint(bytes: &mut Vec<u8>, key: &[u8], sig: &[u8], big: bool) {
        align(bytes, 8);
        string(bytes, key, big);
        bytes.push(sig.len() as u8);
        bytes.extend_from_slice(sig);
        bytes.push(0);
    }
    fn body(big: bool, replaces: u32) -> Vec<u8> {
        let mut b = Vec::new();
        string(&mut b, b"<b>Mail</b> &amp; more", big);
        word(&mut b, replaces, big);
        string(&mut b, b"icon", big);
        string(&mut b, b"Hello &quot;world&quot;", big);
        string(&mut b, b"First<br/>Second &lt;done&gt;", big);
        let actions = array(&mut b, 4, big);
        for s in [
            b"open".as_slice(),
            b"<b>Open</b>",
            b"close",
            b"Close",
            b"later",
            b"Later",
            b"extra",
            b"ignored",
            b"orphan",
        ] {
            string(&mut b, s, big);
        }
        end(&mut b, actions, big);
        let hints = array(&mut b, 8, big);
        hint(&mut b, b"desktop-entry", b"s", big);
        string(&mut b, b"org.example.Mail", big);
        hint(&mut b, b"urgency", b"y", big);
        b.push(2);
        hint(&mut b, b"other", b"as", big);
        let arr = array(&mut b, 4, big);
        string(&mut b, b"ignored", big);
        end(&mut b, arr, big);
        end(&mut b, hints, big);
        word(&mut b, (-1i32) as u32, big);
        b
    }
    #[test]
    fn markup_entities_and_byte_limits_match_the_notification_contract() {
        assert_eq!(
            plain(b"<b>A</b><br/>B &amp; &lt; &gt; &quot; &apos; &other;", 100),
            b"A\nB & < > \" ' &other;"
        );
        assert_eq!(plain(b"ok<unclosed", 100), b"ok");
        assert_eq!(plain(b"a<bravery>z", 2), b"a\n");
        assert_eq!(plain("é".as_bytes(), 1), [0xc3]);
        let mut same = *b"<b>x</b>\0";
        unsafe {
            notifyd_plain(same.as_ptr().cast(), same.as_mut_ptr().cast(), same.len());
        }
        assert_eq!(&same[..2], b"x\0");
    }
    #[test]
    fn decodes_all_fields_in_both_byte_orders_and_limits_actions() {
        for big in [false, true] {
            for replaces in [0, 22] {
                let bytes = body(big, replaces);
                let n = decode(&bytes, big, 7).unwrap();
                assert_eq!(
                    (n.id, n.replaces, n.urgency, n.timeout),
                    (if replaces == 0 { 7 } else { 22 }, replaces != 0, 2, -1)
                );
                assert_eq!(
                    n.actions,
                    [
                        (b"open".as_slice(), b"Open".to_vec()),
                        (b"close", b"Close".to_vec()),
                        (b"later", b"Later".to_vec())
                    ]
                );
                assert_eq!(
                    (
                        n.app.as_slice(),
                        n.desktop,
                        n.title.as_slice(),
                        n.body.as_slice()
                    ),
                    (
                        b"Mail & more".as_slice(),
                        b"org.example.Mail".as_slice(),
                        b"Hello \"world\"".as_slice(),
                        b"First\nSecond <done>".as_slice()
                    )
                );
                let rendered = String::from_utf8(json(&n)).unwrap();
                assert!(rendered.contains(
                    "\"actions\":[[\"open\",\"Open\"],[\"close\",\"Close\"],[\"later\",\"Later\"]]"
                ));
                assert!(rendered.contains("\"body\":\"First\\u000aSecond <done>\""));
                for cut in [0, 1, bytes.len() - 1] {
                    assert!(decode(&bytes[..cut], big, 7).is_none());
                }
            }
        }
    }
    #[test]
    fn ffi_returns_owned_json_and_only_updates_id_after_success() {
        let bytes = body(false, 0);
        let mut message: Message = unsafe { std::mem::zeroed() };
        message.body = bytes.as_ptr();
        message.body_len = bytes.len() as u32;
        let mut id = 99;
        let mut generated = -1;
        let result = unsafe { axia_notifyd_json(&message, 5, &mut id, &mut generated) };
        assert!(!result.is_null());
        assert_eq!((id, generated), (5, 1));
        assert!(unsafe { CStr::from_ptr(result).to_str().unwrap() }.contains("\"id\":5"));
        unsafe {
            libc::free(result.cast());
        }
        message.body_len -= 1;
        id = 99;
        generated = -1;
        assert!(unsafe { axia_notifyd_json(&message, 5, &mut id, &mut generated) }.is_null());
        assert_eq!((id, generated), (99, -1));
    }
}
