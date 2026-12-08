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
    held: u16,
    pub locks: Option<u8>,
}

impl Modifiers {
    fn table(self) -> Option<u8> {
        // Linux KG_SHIFT, KG_ALTGR, KG_SHIFTL and KG_SHIFTR select
        // printable layers. Ctrl, ordinary Alt and Super are shortcuts.
        (self.held & !0x33 == 0).then_some(self.held as u8)
    }
}

/// Keep physical press identity, but use the active console map for its role.
#[derive(Default)]
pub(super) struct HeldModifiers(Vec<(u16, u16)>);

fn modifier_mask(binding: u16) -> Option<u16> {
    match binding {
        // The VT's sticky modifier handler also processes the held key.
        sym @ (0x0700..=0x0707 | 0x0c00..=0x0c07) => Some(1 << (sym & 0xff)),
        0x0708 | 0x0c08 => Some(1), // KG_CAPSSHIFT is the normal Shift layer.
        _ => None,
    }
}

impl HeldModifiers {
    pub(super) fn contains(&self, code: u16) -> bool {
        self.0.iter().any(|(key, _)| *key == code)
    }
    pub(super) fn record(&mut self, code: u16, value: i32, binding: Option<u16>) {
        if value == 0 {
            self.0.retain(|(key, _)| *key != code);
            return;
        }
        if value != 1 || self.contains(code) {
            return;
        }
        let mask = match binding.and_then(modifier_mask) {
            Some(mask) => mask,
            None if matches!(code, 125 | 126) => 0x100, // Degauss reserves Super shortcuts.
            None => return,
        };
        self.0.push((code, mask));
    }
    pub(super) fn state(&self) -> Modifiers {
        Modifiers {
            held: self.0.iter().fold(0, |mask, (_, b)| mask | b),
            locks: None,
        }
    }
}

// Linux input-event-codes.h: typing block, space, ISO/international and keypad
// characters. Esc, Enter, Tab and direction keys retain their navigation actions.
pub fn is_text_key(code: u16) -> bool {
    matches!(code, 2..=14 | 16..=27 | 30..=41 | 43..=53 | 55 | 57 | 71..=83 | 86 | 89 | 95 | 98 | 117 | 118 | 121 | 124 | 179 | 180)
}

enum Composition {
    Dead(char),
    Direct,
}

fn translate(
    code: u16,
    mods: Modifiers,
    mut entry: impl FnMut(u8, u8) -> io::Result<u16>,
    mut locks: impl FnMut() -> io::Result<u8>,
    composition: &mut Option<Composition>,
) -> io::Result<Option<Edit>> {
    *composition = None;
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
        4 | 13 => {
            // KT_DEAD indices from Linux VT k_dead(); KT_DEAD2 contains
            // the mark itself. Neither inserts a character on this press.
            const DEAD: &[u8] = b"`'^~\",_U.*=cki#o!?+-)(:n;$@";
            let value = symbol as u8;
            *composition = if symbol >> 8 == 4 {
                DEAD.get(usize::from(value)).copied().map(char::from)
            } else {
                Some(char::from(value))
            }
            .map(Composition::Dead);
            return Ok(None);
        }
        11 if locks()? & 4 != 0 => {
            // The VT uses the alternate entry only when that table exists.
            // KDGKBENT distinguishes a missing table at index zero only.
            let alternate = entry(table ^ 1, index)?;
            if alternate != 0x0200 || entry(table ^ 1, 0)? != 0x027f {
                // The VT keeps its Latin handler, including when a present
                // table supplies zero. Composition precedes printable filtering.
                symbol = alternate & 0xff;
            }
        }
        3 => {
            // KT_PAD, per linux/keyboard.h
            let value = symbol as u8;
            let c = match value {
                0..=9 if locks()? & 2 != 0 => b'0' + value,
                10 => b'+',
                11 => b'-',
                12 => b'*',
                13 => b'/',
                17 => b'?',
                18 => b'(',
                19 => b')',
                15 | 16 if locks()? & 2 != 0 => {
                    if value == 15 {
                        b','
                    } else {
                        b'.'
                    }
                }
                _ => return Ok(None),
            };
            // Linux k_pad writes directly without consuming a pending accent.
            *composition = Some(Composition::Direct);
            return Ok(Some(Edit::Insert(char::from(c))));
        }
        _ => {}
    }
    // KDGKBENT returns U(keysym), XOR 0xf000, for a Unicode binding.
    // An unsupported glyph still consumes a pending accent. Filter only
    // the resulting characters, never a printable input to composition.
    let ch = match symbol >> 8 {
        0 | 11 => Some(char::from(symbol as u8)),
        _ if symbol & 0xf000 != 0 => char::from_u32(u32::from(symbol ^ 0xf000)),
        _ => None,
    };
    Ok(ch.map(Edit::Insert))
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
pub(super) fn bound_symbol(code: u16, mods: Modifiers) -> Option<u16> {
    console_entry(mods.held as u8, u8::try_from(code).ok()?).ok()
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn steady_modifier(
    code: u16,
    mut entry: impl FnMut(u8, u8) -> io::Result<u16>,
) -> Option<u16> {
    let index = u8::try_from(code).ok()?;
    let plain = entry(0, index).ok()?;
    let wanted = modifier_mask(plain)?;
    // A key reported held at attach/recovery arrived without a press layer.
    // Seed it only if all allocated VT layers give it the same modifier role.
    for table in 1..=u8::MAX {
        if entry(table, 0).ok()? != 0x027f
            && modifier_mask(entry(table, index).ok()?) != Some(wanted)
        {
            return None;
        }
    }
    Some(plain)
}

#[cfg(target_os = "linux")]
pub(super) fn held_symbol(code: u16) -> Option<u16> {
    steady_modifier(code, console_entry)
}

/// A dead key belongs to the open physical text editor, not the next dialog.
#[derive(Default)]
pub struct Composer(Option<char>);

impl Composer {
    pub fn clear(&mut self) {
        self.0 = None;
    }

    fn finish(
        &mut self,
        composition: Option<Composition>,
        edit: Option<Edit>,
        lookup: impl FnOnce(char, char) -> io::Result<Option<char>>,
    ) -> io::Result<[Option<Edit>; 2]> {
        let dead = match composition {
            Some(Composition::Direct) => return Ok([edit, None]),
            Some(Composition::Dead(ch)) => Some(ch),
            None => None,
        };
        let printable = |ch: char| (' '..='~').contains(&ch).then_some(Edit::Insert(ch));
        let Some(next) = dead.or(match edit {
            Some(Edit::Insert(ch)) => Some(ch),
            _ => None,
        }) else {
            if edit == Some(Edit::Backspace) && self.0.take().is_some() {
                return Ok([None, None]);
            }
            return Ok([edit, None]);
        };
        let Some(accent) = self.0.take() else {
            self.0 = dead;
            return Ok([
                if dead.is_none() {
                    printable(next)
                } else {
                    None
                },
                None,
            ]);
        };
        // Same order as the VT: the user's table takes precedence. Space
        // or the same mark makes the accent literal; an unknown pair emits both.
        let combined =
            lookup(accent, next)?.or_else(|| (next == ' ' || next == accent).then_some(accent));
        if dead.is_some() {
            self.0 = Some(combined.unwrap_or(next));
            Ok([
                if combined.is_none() {
                    printable(accent)
                } else {
                    None
                },
                None,
            ])
        } else if let Some(ch) = combined {
            Ok([printable(ch), None])
        } else {
            Ok([printable(accent), printable(next)])
        }
    }

    #[cfg(target_os = "linux")]
    pub fn console_edits(&mut self, code: u16, mods: Modifiers) -> io::Result<[Option<Edit>; 2]> {
        let mut dead = None;
        let edit = translate(
            code,
            mods,
            console_entry,
            || mods.locks.map_or_else(console_locks, Ok),
            &mut dead,
        )?;
        self.finish(dead, edit, console_accent)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn console_edits(&mut self, _: u16, _: Modifiers) -> io::Result<[Option<Edit>; 2]> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "not a Linux virtual console",
        ))
    }
}

#[cfg(target_os = "linux")]
fn console_accent(accent: char, base: char) -> io::Result<Option<char>> {
    // struct kbdiacrsuc, linux/kd.h. Read only for an actual dead-key sequence.
    #[repr(C)]
    struct Table {
        count: u32,
        rows: [[u32; 3]; 256],
    }
    let mut table = Table {
        count: 0,
        rows: [[0; 3]; 256],
    };
    // SAFETY: KDGKBDIACRUC writes at most 256 entries into this initialized table.
    if unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4bfa, &mut table) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let rows = table.rows.get(..table.count as usize).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid console accent table size",
        )
    })?;
    rows.iter()
        .find(|r| r[0] == accent as u32 && r[1] == base as u32)
        .map(|r| {
            char::from_u32(r[2]).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid console accent character",
                )
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_modifiers_with_a_known_role_across_layers_are_seeded() {
        let keymap = |table, key| {
            Ok(match (table, key) {
                (0, 16 | 29) | (1, 29) => 0x0702, // Q is also Control, but only unshifted.
                (1, 16) => 0x0058,
                (0 | 1, 42) => 0x0700,
                (0 | 1, _) => 0x0200,
                (_, 0) => 0x027f,
                _ => unreachable!("a missing table has no key binding"),
            })
        };
        assert_eq!(steady_modifier(16, keymap), None);
        assert_eq!(steady_modifier(29, keymap), Some(0x0702));
        assert_eq!(steady_modifier(42, keymap), Some(0x0700));
    }

    #[test]
    fn sticky_altgr_reaches_its_layer_while_held_and_releases_by_key() {
        for altgr in [0x0701, 0x0c01] {
            let mut held = HeldModifiers::default();
            held.record(100, 1, Some(altgr));
            let q = |held: &HeldModifiers| {
                translate(
                    16,
                    held.state(),
                    |table, _| Ok(u16::from(if table == 2 { b'#' } else { b'q' })),
                    || Ok(0),
                    &mut None,
                )
                .unwrap()
            };
            assert_eq!(q(&held), Some(Edit::Insert('#')));
            held.record(100, 0, None);
            assert_eq!(q(&held), Some(Edit::Insert('q')));
        }
    }

    #[test]
    fn console_dead_keys_produce_supported_punctuation_without_crossing_fields() {
        let mut composer = Composer::default();
        let mut key = |symbol, pair: Option<char>| {
            let mut dead = None;
            let edit = translate(
                16,
                Modifiers::default(),
                |_, _| Ok(symbol),
                || Ok(2),
                &mut dead,
            )
            .unwrap();
            composer.finish(dead, edit, |_, _| Ok(pair)).unwrap()
        };
        assert_eq!(key(0x0402, None), [None, None]);
        assert_eq!(key(0x0020, None), [Some(Edit::Insert('^')), None]);
        key(0x0402, None);
        assert_eq!(key(0x0301, None), [Some(Edit::Insert('1')), None]);
        assert_eq!(
            key(0x0020, None),
            [Some(Edit::Insert('^')), None],
            "keypad output bypasses composition without consuming the accent"
        );
        assert_eq!(key(0x0d5e, None), [None, None]); // KT_DEAD2: literal mark
        assert_eq!(
            key(0x0078, None),
            [Some(Edit::Insert('^')), Some(Edit::Insert('x'))]
        );
        key(0x0402, None);
        assert_eq!(
            key(0x0065, Some('ê')),
            [None, None],
            "do not extend the editor's character set"
        );
        key(0x0402, None);
        assert_eq!(
            key(0x0020, Some('@')),
            [Some(Edit::Insert('@')), None],
            "honour an installed console accent table before the literal rule"
        );
        key(0x0402, None);
        assert_eq!(
            key(0x00e9, None),
            [Some(Edit::Insert('^')), None],
            "an unsupported base consumes its dead key before the output filter"
        );
        assert_eq!(key(0x0061, None), [Some(Edit::Insert('a')), None]);
        key(0x0402, None);
        assert_eq!(key(0x0009, None), [Some(Edit::Insert('^')), None]);
        assert_eq!(key(0x0065, Some('ê')), [Some(Edit::Insert('e')), None]);
        assert_eq!(key(0x0009, None), [None, None]);
        assert_eq!(
            key(0x00e9, None),
            [None, None],
            "standalone non-ASCII still does not enter the editor"
        );
        key(0x0402, None);
        assert_eq!(
            key(0x854c, None),
            [Some(Edit::Insert('^')), None],
            "a Unicode binding consumes the accent, too"
        );
        key(0x0402, None);
        composer.clear();
        assert_eq!(
            composer
                .finish(None, Some(Edit::Insert(' ')), |_, _| unreachable!())
                .unwrap(),
            [Some(Edit::Insert(' ')), None]
        );
    }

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
                &mut None,
            )
            .unwrap()
        };
        let mut held = HeldModifiers::default();
        assert_eq!(get(held.state(), 0), Some(Edit::Insert('a')));
        assert_eq!(get(held.state(), 4), Some(Edit::Insert('A')));
        held.record(42, 1, Some(0x0700));
        held.record(54, 1, Some(0x0700));
        held.record(42, 0, None);
        assert_eq!(get(held.state(), 0), Some(Edit::Insert('A')));
        assert_eq!(get(held.state(), 4), Some(Edit::Insert('a')));
        held.record(100, 1, Some(0x0701));
        assert_eq!(get(held.state(), 0), Some(Edit::Insert('#')));
        held.record(54, 0, None);
        assert_eq!(get(held.state(), 0), Some(Edit::Insert('@')));
        for (key, role) in [
            (29, 0x0702),
            (97, 0x0702),
            (58, 0x0702),
            (56, 0x0703),
            (125, 0x0200),
            (126, 0x0200),
        ] {
            let mut down = HeldModifiers::default();
            down.record(key, 1, Some(role));
            assert_eq!(get(down.state(), 0), None);
            down.record(key, 0, None);
            assert_eq!(get(down.state(), 0), Some(Edit::Insert('a')));
        }
        assert_eq!(
            translate(
                16,
                Modifiers::default(),
                |table, _| Ok(if table == 0 { 0x0b71 } else { 0x0840 }),
                || Ok(4),
                &mut None
            )
            .unwrap(),
            Some(Edit::Insert('@'))
        );
        let caps_without_entry = |table_marker| {
            translate(
                16,
                Modifiers::default(),
                |table, index| {
                    Ok(match (table, index) {
                        (0, 16) => 0x0b61,
                        (1, 0) => table_marker,
                        (1, 16) => 0x0200,
                        _ => unreachable!(),
                    })
                },
                || Ok(4),
                &mut None,
            )
            .unwrap()
        };
        assert_eq!(
            caps_without_entry(0x027f),
            Some(Edit::Insert('a')),
            "the VT retains its letter when the alternate table is absent"
        );
        let hole = caps_without_entry(0x0200);
        assert_eq!(
            hole,
            Some(Edit::Insert('\0')),
            "a hole in a present alternate table supplies a Latin zero"
        );
        let mut composed = Composer(Some('^'));
        assert_eq!(
            composed.finish(None, hole, |_, _| Ok(None)).unwrap(),
            [Some(Edit::Insert('^')), None],
            "the VT consumes the accent but the editor never inserts NUL"
        );
    }

    #[test]
    fn keypad_backspace_and_errors_do_not_bypass_field_rules() {
        let mods = Modifiers::default();
        for (symbol, leds, edit) in [
            (0x305, 2, Some('5')),
            (0x305, 0, None),
            (0x30a, 0, Some('+')),
            (0x310, 2, Some('.')),
            (0x311, 0, Some('?')),
            (0x311, 2, Some('?')),
            (0x312, 0, Some('(')),
            (0x313, 0, Some(')')),
            (0x0200, 0, None),
        ] {
            assert_eq!(
                translate(76, mods, |_, _| Ok(symbol), || Ok(leds), &mut None).unwrap(),
                edit.map(Edit::Insert)
            );
        }
        let mut draft = String::from("é");
        let remove = translate(
            14,
            mods,
            |_, _| unreachable!(),
            || unreachable!(),
            &mut None,
        )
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
        for code in [16, 25, 57, 14, 76, 86, 118, 179, 180] {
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
            &mut None,
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotConnected);
    }
}
