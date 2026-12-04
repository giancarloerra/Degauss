//! Physical typing uses the Linux console's keyboard layout, not a US scan-code map.
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Insert(char),
    Backspace,
}

impl Edit {
    pub fn apply(self, draft: &mut String, limit: usize) {
        match self {
            Self::Insert(c) if draft.len() < limit || draft.chars().count() < limit => {
                draft.push(c)
            }
            Self::Backspace => {
                draft.pop();
            }
            _ => {}
        }
    }
}

/// Left/right variants stay separate so releasing one Shift does not release both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    held: u8,
    pub locks: Option<u8>,
}

impl Modifiers {
    const KEYS: [u16; 8] = [42, 54, 100, 29, 97, 56, 125, 126];

    pub fn from_held(mut down: impl FnMut(u16) -> bool) -> Self {
        let mut state = Self::default();
        for (bit, code) in Self::KEYS.into_iter().enumerate() {
            if down(code) {
                state.held |= 1 << bit;
            }
        }
        state
    }

    pub fn update(&mut self, code: u16, value: i32) {
        if let Some(bit) = Self::KEYS.iter().position(|key| *key == code) {
            match value {
                1 => self.held |= 1 << bit,
                0 => self.held &= !(1 << bit),
                _ => {}
            }
        }
    }

    fn table(self) -> Option<u8> {
        // Ctrl, left Alt and Super are shortcuts, not text. Right Alt is AltGr.
        (self.held & !7 == 0).then(|| u8::from(self.held & 3 != 0) | ((self.held & 4) >> 1))
    }
}

// Linux input-event-codes.h: typing block, space, ISO/international and keypad
// characters. Esc, Enter, Tab and direction keys retain their navigation actions.
pub fn is_text_key(code: u16) -> bool {
    matches!(code, 2..=14 | 16..=27 | 30..=41 | 43..=53 | 55 | 57 | 71..=83 | 86 | 89 | 95 | 98 | 117 | 121 | 124)
}

pub fn translate(
    code: u16,
    mods: Modifiers,
    mut entry: impl FnMut(u8, u8) -> io::Result<u16>,
    mut locks: impl FnMut() -> io::Result<u8>,
) -> io::Result<Option<Edit>> {
    let Some(table) = mods.table() else {
        return Ok(None);
    };
    if code == 14 {
        return Ok(Some(Edit::Backspace));
    }
    let Ok(index) = u8::try_from(code) else {
        return Ok(None);
    };
    let mut symbol = entry(table, index)?;
    match symbol >> 8 {
        11 if locks()? & 4 != 0 => symbol = entry(table ^ 1, index)?, // KT_LETTER + Caps Lock
        3 => {
            // KT_PAD, per linux/keyboard.h
            let value = symbol as u8;
            let c = match value {
                0..=9 if locks()? & 2 != 0 => b'0' + value,
                10 => b'+',
                11 => b'-',
                12 => b'*',
                13 => b'/',
                15 | 16 if locks()? & 2 != 0 => {
                    if value == 15 {
                        b','
                    } else {
                        b'.'
                    }
                }
                _ => return Ok(None),
            };
            return Ok(Some(Edit::Insert(char::from(c))));
        }
        _ => {}
    }
    let c = symbol as u8;
    Ok(
        (matches!(symbol >> 8, 0 | 11 | 0xf0) && (b' '..=b'~').contains(&c))
            .then(|| Edit::Insert(char::from(c))),
    )
}

#[cfg(target_os = "linux")]
fn console_entry(table: u8, index: u8) -> io::Result<u16> {
    #[repr(C)]
    struct KbEntry {
        table: u8,
        index: u8,
        value: u16,
    }
    let mut key = KbEntry {
        table,
        index,
        value: 0,
    };
    // SAFETY: KDGKBENT reads/writes one initialized struct kbentry.
    if unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b46, &mut key) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(key.value)
}

#[cfg(target_os = "linux")]
pub(super) fn console_locks() -> io::Result<u8> {
    let mut flags = 0u8;
    // SAFETY: KDGKBLED writes a single byte of console lock flags.
    if unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b64, &mut flags) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(flags & 6)
}

#[cfg(target_os = "linux")]
pub(super) fn lock_symbol(code: u16, mods: Modifiers) -> Option<u16> {
    console_entry(mods.table()?, u8::try_from(code).ok()?).ok()
}

#[cfg(target_os = "linux")]
pub fn console_edit(code: u16, mods: Modifiers) -> io::Result<Option<Edit>> {
    translate(code, mods, console_entry, || {
        mods.locks.map_or_else(console_locks, Ok)
    })
}

#[cfg(not(target_os = "linux"))]
pub fn console_edit(_: u16, _: Modifiers) -> io::Result<Option<Edit>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not a Linux virtual console",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_held_modifiers_and_lock_state_select_the_character() {
        let get = |s, led| {
            translate(
                16,
                s,
                |table, index| {
                    assert_eq!(index, 16);
                    Ok([0x0b61, 0x0b41, 0x0040, 0x0023][usize::from(table)])
                },
                || Ok(led),
            )
            .unwrap()
        };
        let mut s = Modifiers::default();
        assert_eq!(get(s, 0), Some(Edit::Insert('a'))); // alternate layout at KEY_Q
        assert_eq!(get(s, 4), Some(Edit::Insert('A')));
        s.update(42, 1);
        s.update(54, 1);
        s.update(42, 0);
        assert_eq!(get(s, 0), Some(Edit::Insert('A')));
        assert_eq!(get(s, 4), Some(Edit::Insert('a')));
        s.update(100, 1);
        assert_eq!(get(s, 0), Some(Edit::Insert('#')));
        s.update(54, 0);
        assert_eq!(get(s, 0), Some(Edit::Insert('@')));
        assert_eq!(
            get(Modifiers::from_held(|k| k == 100), 0),
            Some(Edit::Insert('@'))
        );
        for key in [29, 97, 56, 125, 126] {
            assert_eq!(get(Modifiers::from_held(|k| k == key), 0), None);
        }
    }

    #[test]
    fn keypad_backspace_and_errors_do_not_bypass_field_rules() {
        let mods = Modifiers::default();
        for (symbol, leds, edit) in [
            (0x305, 2, Some('5')),
            (0x305, 0, None),
            (0x30a, 0, Some('+')),
            (0x310, 2, Some('.')),
            (0x0200, 0, None),
        ] {
            assert_eq!(
                translate(76, mods, |_, _| Ok(symbol), || Ok(leds)).unwrap(),
                edit.map(Edit::Insert)
            );
        }
        let mut draft = String::from("é");
        let remove = translate(14, mods, |_, _| unreachable!(), || unreachable!())
            .unwrap()
            .unwrap();
        for edit in [
            Edit::Insert('a'),
            Edit::Insert('a'),
            Edit::Insert('a'),
            remove,
        ] {
            edit.apply(&mut draft, 3);
        }
        assert_eq!(draft, "éa");
        for code in [16, 25, 57, 14, 76, 86] {
            assert!(is_text_key(code));
        }
        for code in [1, 15, 28, 96, 103, 105, 108] {
            assert!(!is_text_key(code));
        }
        let result = translate(
            16,
            mods,
            |_, _| Err(io::ErrorKind::NotConnected.into()),
            || unreachable!(),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotConnected);
    }
}
