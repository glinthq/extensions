//! The writer the SVG plan targets twice: `SvgSink` is the byte-appending
//! surface `write` spells the document onto, `String` is the real artifact
//! buffer, and `CountingWriter` is the dry run `measure` uses so the exact
//! output size is known before the buffer is reserved.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

pub(crate) trait SvgSink: std::fmt::Write {
    fn push_str(&mut self, value: &str);

    fn push(&mut self, value: char);

    /// Glint: a photo is megabytes, so its base64 is not pushed letter by letter.
    fn push_base64(&mut self, bytes: &[u8]);
}

impl SvgSink for String {
    fn push_str(&mut self, value: &str) {
        String::push_str(self, value);
    }

    fn push(&mut self, value: char) {
        String::push(self, value);
    }

    fn push_base64(&mut self, bytes: &[u8]) {
        STANDARD.encode_string(bytes, self);
    }
}

impl<T: SvgSink + ?Sized> SvgSink for &mut T {
    fn push_str(&mut self, value: &str) {
        T::push_str(self, value);
    }

    fn push(&mut self, value: char) {
        T::push(self, value);
    }

    fn push_base64(&mut self, bytes: &[u8]) {
        T::push_base64(self, bytes);
    }
}

#[derive(Default)]
pub(super) struct CountingWriter {
    pub(super) len: usize,
    pub(super) overflowed: bool,
}

impl CountingWriter {
    fn add(&mut self, bytes: usize) {
        if let Some(len) = self.len.checked_add(bytes) {
            self.len = len;
        } else {
            self.overflowed = true;
        }
    }
}

impl std::fmt::Write for CountingWriter {
    fn write_str(&mut self, value: &str) -> std::fmt::Result {
        self.add(value.len());
        Ok(())
    }
}

impl SvgSink for CountingWriter {
    fn push_str(&mut self, value: &str) {
        self.add(value.len());
    }

    fn push(&mut self, value: char) {
        self.add(value.len_utf8());
    }

    fn push_base64(&mut self, bytes: &[u8]) {
        self.add(bytes.len().div_ceil(3).saturating_mul(4));
    }
}
