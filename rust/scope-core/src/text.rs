//! Short formatted texts without a heap: `write!(label, "{} ms", 5)`.

use core::fmt;

/// Holds up to 31 characters, like the original's text buffers. The rest is cut off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Label {
    bytes: [u8; 31],
    len: u8,
}

impl Label {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

impl fmt::Write for Label {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let len = self.len as usize;
        let take = s.len().min(self.bytes.len() - len);
        self.bytes[len..len + take].copy_from_slice(&s.as_bytes()[..take]);
        self.len += take as u8;
        Ok(())
    }
}

/// `label!("{} ms", 5)` is a new [`Label`] with that text.
#[macro_export]
macro_rules! label {
    ($($arg:tt)*) => {{
        let mut label = $crate::text::Label::default();
        // INFALLIBLE: `Label::write_str` cuts off instead of failing.
        let _ = core::fmt::Write::write_fmt(&mut label, format_args!($($arg)*));
        label
    }};
}
