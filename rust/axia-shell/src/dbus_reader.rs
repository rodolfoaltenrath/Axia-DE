//! Shared bounded D-Bus body reader; callers validate the complete message.

const DEPTH: u32 = 32;

/// A bounds-checked reader of the D-Bus wire format. `pos` is relative to the body, which starts
/// on an 8-byte boundary.
pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
    pub(crate) big: bool,
}
impl<'a> Reader<'a> {
    pub(crate) fn align(&mut self, to: usize) -> Option<()> {
        let next = self.pos.checked_add(to - 1)? / to * to;
        (next <= self.bytes.len()).then(|| self.pos = next)
    }
    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let out = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(out)
    }
    pub(crate) fn u32(&mut self) -> Option<u32> {
        self.align(4)?;
        let b: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(if self.big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    }
    /// `s` and `o`: a length, the bytes and a NUL.
    pub(crate) fn string(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        let out = self.take(n)?;
        (self.take(1)? == [0]).then_some(out)
    }
    pub(crate) fn signature(&mut self) -> Option<&'a [u8]> {
        let n = usize::from(self.take(1)?[0]);
        let out = self.take(n)?;
        (self.take(1)? == [0]).then_some(out)
    }
    /// `ay`.
    pub(crate) fn bytes_array(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    /// The end of an array whose elements align to `to`.
    pub(crate) fn array(&mut self, to: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        self.align(to)?;
        let end = self.pos.checked_add(n)?;
        (end <= self.bytes.len()).then_some(end)
    }
    /// Calls `each` for every element of an array.
    pub(crate) fn each(
        &mut self,
        to: usize,
        mut each: impl FnMut(&mut Self) -> Option<()>,
    ) -> Option<()> {
        let end = self.array(to)?;
        while self.pos < end {
            let before = self.pos;
            each(self)?;
            if self.pos <= before {
                return None;
            }
        }
        (self.pos == end).then_some(())
    }
    /// Passes over one value of the first complete type in `signature`; returns the rest.
    pub(crate) fn skip<'s>(&mut self, signature: &'s [u8], depth: u32) -> Option<&'s [u8]> {
        let (&kind, rest) = signature.split_first()?;
        if depth > DEPTH {
            return None;
        }
        match kind {
            b'y' => drop(self.take(1)?),
            b'n' | b'q' => {
                self.align(2)?;
                self.take(2)?;
            }
            b'b' | b'i' | b'u' | b'h' => drop(self.u32()?),
            b'x' | b't' | b'd' => {
                self.align(8)?;
                self.take(8)?;
            }
            b's' | b'o' => drop(self.string()?),
            b'g' => drop(self.signature()?),
            b'v' => {
                let inner = self.signature()?;
                self.skip(inner, depth + 1)?;
            }
            b'a' => {
                let element = *rest.first()?;
                let alignment = match element {
                    b'(' | b'{' | b'x' | b't' | b'd' => 8,
                    b'n' | b'q' => 2,
                    b'y' | b'g' | b'v' => 1,
                    _ => 4,
                };
                let after = after_type(rest, depth + 1)?;
                let end = self.array(alignment)?;
                self.pos = end;
                return Some(after);
            }
            b'(' | b'{' => {
                self.align(8)?;
                let mut inside = rest;
                while !matches!(inside.first()?, b')' | b'}') {
                    inside = self.skip(inside, depth + 1)?;
                }
                return Some(&inside[1..]);
            }
            _ => return None,
        }
        Some(rest)
    }
}
/// What follows the first complete type of `signature`.
fn after_type(signature: &[u8], depth: u32) -> Option<&[u8]> {
    let (&kind, rest) = signature.split_first()?;
    if depth > DEPTH {
        return None;
    }
    match kind {
        b'a' => after_type(rest, depth + 1),
        b'(' | b'{' => {
            let mut inside = rest;
            while !matches!(inside.first()?, b')' | b'}') {
                inside = after_type(inside, depth + 1)?;
            }
            Some(&inside[1..])
        }
        _ => Some(rest),
    }
}
