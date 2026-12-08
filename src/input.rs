//! Reading the controller and keyboard while MiSTer is still running.
//!
//! This module is shaped entirely by how MiSTer's Main process behaves, all
//! of it read from its source rather than assumed:
//!
//! * Main normally holds an EXCLUSIVE grab on every input device, so an
//!   ordinary process sees nothing at all. It releases that grab in exactly
//!   one situation: while a script runs on the framebuffer terminal, which
//!   is how Degauss is launched. Outside that situation Degauss will
//!   correctly report that it is receiving no input rather than appearing
//!   broken.
//! * Degauss must NEVER grab a device itself. Main re-grabs everything
//!   when the script ends and does not check whether that succeeded, so a
//!   grab held here would leave the user's controller dead until a reboot.
//!   There is no call to `grab()` anywhere in this file, and the tests
//!   assert the reader does not take one.
//! * While the framebuffer terminal is up, Main translates gamepad input
//!   into ordinary key events through its own virtual device: d-pad to the
//!   arrow keys, and the face buttons to Enter, Escape, Space and Tab. So
//!   reading the keyboard is enough to support a controller, and no
//!   per-pad mapping is needed.
//! * Keystrokes still reach the console as well, so the terminal is put
//!   into a quiet mode while Degauss draws and restored when it exits.
//!
//! Key repeat is generated here rather than taken from the kernel, because
//! the cadence of a held direction is a setting the user controls.
//!
//! Some controllers, or the input stack between them and Degauss, deliver
//! one physical press as two very fast press and release pairs. The second
//! pair is dropped by the [`DuplicateGuard`] before anything else sees it,
//! so one press moves once.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use crate::settings::{HoldButton, HoldShortcut};

pub mod keyboard_text;

pub(crate) const TTY_NOTICE_PARENT: &str = "DEGAUSS_TTY_NOTICE_PARENT";

/// The frontend consumes evdev events rather than stdin. Do not leave a
/// second copy of typed text for the next program on the same terminal.
pub fn clear_frontend_terminal_input() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        // SAFETY: TCIFLUSH discards this descriptor's kernel input queue only.
        if unsafe { libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(unix))]
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "not a Unix terminal",
    ))
}

/// Compare the input paths already open with the keyboard-capable paths found
/// by a later scan. Sorted, deduplicated results keep hotplug reconciliation
/// deterministic without changing the order of the live device readers.
fn input_path_changes(
    existing: &[PathBuf],
    discovered: &[PathBuf],
    missing_scans: &mut BTreeMap<PathBuf, u8>,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let existing = existing.iter().cloned().collect::<BTreeSet<_>>();
    let discovered = discovered.iter().cloned().collect::<BTreeSet<_>>();
    let added = discovered.difference(&existing).cloned().collect();
    missing_scans.retain(|path, _| existing.contains(path) && !discovered.contains(path));
    let mut removed = Vec::new();
    for path in existing.difference(&discovered) {
        let count = missing_scans.entry(path.clone()).or_default();
        *count = count.saturating_add(1);
        if *count >= 2 {
            removed.push(path.clone());
        }
    }
    for path in &removed {
        missing_scans.remove(path);
    }
    (added, removed)
}

/// What Degauss does, independent of which key or button produced it.
///
/// Only the device build turns real key codes into these; a development
/// machine constructs just the couple the benchmark drives, hence the
/// off-target allowance.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    /// Scroll slower: one step down the speed ladder.
    Slower,
    /// Scroll faster: one step up the speed ladder. This is the control that
    /// matters, because the question is how fast the list can move before it
    /// stops looking smooth.
    Faster,
    /// A screenful back. Keyboard only, and always a page whatever the
    /// Left and right setting makes of the stick.
    PageUp,
    /// A screenful on.
    PageDown,
    Home,
    End,
    /// Launch the selected entry.
    Accept,
    /// Go back: out of a folder, out of a screen, or to the menu at the top.
    Quit,
    /// Switch between the presentation paths being compared.
    CyclePresent,
    /// Open the menu.
    Menu,
    /// Open the contextual menu: what can be done with the folder on screen.
    Context,
    /// Run the configured browsing action after a face button is held.
    HoldShortcut(HoldShortcut),
}

/// Optional remapping applied only to MiSTer's translated controller device.
/// Direct keyboards keep their established keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ControllerMapping {
    swap_a_b: bool,
    swap_x_y: bool,
}

impl ControllerMapping {
    pub const fn new(swap_a_b: bool, swap_x_y: bool) -> Self {
        Self { swap_a_b, swap_x_y }
    }

    pub const fn map_action(self, action: Action) -> Action {
        match action {
            Action::Accept if self.swap_a_b => Action::Quit,
            Action::Quit if self.swap_a_b => Action::Accept,
            Action::Context if self.swap_x_y => Action::Menu,
            Action::Menu if self.swap_x_y => Action::Context,
            other => other,
        }
    }

    pub const fn map_edge(self, edge: KeyEdge) -> KeyEdge {
        match edge {
            KeyEdge::Down(action) => KeyEdge::Down(self.map_action(action)),
            KeyEdge::Up(action) => KeyEdge::Up(self.map_action(action)),
        }
    }

    /// Transform only standalone face-button tokens in text already known to
    /// be a control hint or prompt. Ordinary titles and descriptions never
    /// pass through this function.
    pub fn map_hint(self, text: &str) -> String {
        if !self.swap_a_b && !self.swap_x_y {
            return text.to_string();
        }
        let characters = text.chars().collect::<Vec<_>>();
        characters
            .iter()
            .enumerate()
            .map(|(index, character)| {
                let standalone = index
                    .checked_sub(1)
                    .and_then(|before| characters.get(before))
                    .is_none_or(|before| !before.is_ascii_alphanumeric())
                    && characters
                        .get(index + 1)
                        .is_none_or(|after| !after.is_ascii_alphanumeric());
                if !standalone {
                    return *character;
                }
                match (*character, self.swap_a_b, self.swap_x_y) {
                    ('A', true, _) => 'B',
                    ('B', true, _) => 'A',
                    ('X', _, true) => 'Y',
                    ('Y', _, true) => 'X',
                    _ => *character,
                }
            })
            .collect()
    }
}

#[cfg(test)]
fn device_action(
    mapping: ControllerMapping,
    action: Action,
    controller: bool,
) -> (Action, Option<HoldButton>) {
    let physical_button = button_for_action(action);
    let action = if controller {
        mapping.map_action(action)
    } else {
        action
    };
    (action, physical_button)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IniChordResult {
    Forward,
    Consume,
    Switch(u8),
}

/// Back is delayed until release so a direction can select an INI even when
/// the current video mode leaves the display invisible.
#[derive(Default)]
pub struct IniChord {
    back_down: bool,
    used: bool,
}

impl IniChord {
    pub fn intercept(&mut self, edge: KeyEdge) -> IniChordResult {
        match edge {
            KeyEdge::Down(Action::Quit) => {
                self.back_down = true;
                self.used = false;
            }
            KeyEdge::Down(direction) if self.back_down => {
                let slot = match direction {
                    Action::Faster => Some(0),
                    Action::Slower => Some(1),
                    Action::Up => Some(2),
                    Action::Down => Some(3),
                    _ => None,
                };
                if let Some(slot) = slot {
                    if self.used {
                        return IniChordResult::Consume;
                    }
                    self.used = true;
                    return IniChordResult::Switch(slot);
                }
            }
            KeyEdge::Up(Action::Quit) => {
                self.back_down = false;
                if self.used {
                    self.used = false;
                    return IniChordResult::Consume;
                }
            }
            _ => {}
        }
        IniChordResult::Forward
    }

    pub fn back_hold_fired(&mut self) {
        self.back_down = false;
    }

    pub fn reset_for_device_loss(&mut self) {
        *self = Self::default();
    }
}

impl Action {
    /// Every action that can be produced directly by a keyboard or by
    /// MiSTer's translated controller input.
    #[cfg(test)]
    pub const INPUTS: [Action; 13] = [
        Action::Up,
        Action::Down,
        Action::Slower,
        Action::Faster,
        Action::PageUp,
        Action::PageDown,
        Action::Home,
        Action::End,
        Action::Accept,
        Action::Quit,
        Action::CyclePresent,
        Action::Menu,
        Action::Context,
    ];

    /// Stable array slot for duplicate filtering. This match is deliberately
    /// exhaustive, so adding an action cannot silently address past the table.
    /// Generated hold actions never come from an input device, but retain a
    /// slot so a synthetic edge remains safe in tests and diagnostics.
    fn duplicate_slot(self) -> usize {
        match self {
            Action::Up => 0,
            Action::Down => 1,
            Action::Slower => 2,
            Action::Faster => 3,
            Action::PageUp => 4,
            Action::PageDown => 5,
            Action::Home => 6,
            Action::End => 7,
            Action::Accept => 8,
            Action::Quit => 9,
            Action::CyclePresent => 10,
            Action::Menu => 11,
            Action::Context => 12,
            Action::HoldShortcut(_) => 13,
        }
    }

    /// Whether holding the key always repeats. Only movement repeats:
    /// repeating "launch" would be dangerous, and repeating a speed change
    /// would run the whole ladder off one press. Left and right join in only
    /// through the [`Repeater`]'s contextual flag, while the Direction setting
    /// or continuous colour picker turns them into movement too.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn repeats(self) -> bool {
        matches!(self, Action::Up | Action::Down)
    }
}

/// Scroll speeds, expressed as a multiple of the baseline rate so the
/// interface can say "3x" instead of "30 ms per row". The baseline is one
/// row every 90 ms, which is what a conventional frontend gives for a held
/// direction; everything above it is the point of the exercise.
pub const SPEED_STEPS: [(f32, u64); 7] = [
    (0.5, 180),
    (1.0, 90),
    (2.0, 45),
    (3.0, 30),
    (6.0, 15),
    (8.0, 11),
    (12.0, 7),
];

/// A fresh start sits at 3x: quick enough to feel the point of the
/// exercise, slow enough to read on the way past.
pub const SPEED_START: usize = 3;

/// How long a face button is held before its optional shortcut fires.
pub const SHORTCUT_HOLD: Duration = Duration::from_secs(1);

/// Held-key repeat cadence.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct RepeatConfig {
    /// Wait after the first press before repeating.
    pub delay: Duration,
    /// Time between repeats once started.
    pub interval: Duration,
}

impl Default for RepeatConfig {
    fn default() -> Self {
        RepeatConfig {
            // Short, because Degauss is about the held scroll, not about
            // discrete taps.
            delay: Duration::from_millis(220),
            interval: Duration::from_millis(SPEED_STEPS[SPEED_START].1),
        }
    }
}

/// Tracks one held action and decides when it should fire again.
#[derive(Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct Held {
    action: Action,
    /// The physical face button, before an optional controller swap.
    button: Option<HoldButton>,
    source: Option<u16>,
    pressed_at: Instant,
    last_fired: Instant,
    repeating: bool,
}

/// Turns key up/down transitions into a stream of actions, including
/// repeats while a key stays down.
#[derive(Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Repeater {
    config: RepeatConfig,
    held: Vec<Held>,
    /// Whether holding left or right repeats. The app enables this only when
    /// they move continuously: browse Direction/Letter/Page or one RGB channel
    /// in the colour picker. Choices and ladders remain one step per press.
    horizontal_repeats: bool,
    /// One available hold action per face button. Unavailable configured
    /// actions are represented by None, leaving the ordinary press immediate.
    hold_shortcuts: [Option<HoldShortcut>; 4],
    /// Changes whenever the selected browse target changes.
    hold_context: u64,
}

impl Repeater {
    pub fn new(config: RepeatConfig) -> Self {
        Repeater {
            config,
            held: Vec::new(),
            horizontal_repeats: false,
            hold_shortcuts: [None; 4],
            hold_context: 0,
        }
    }

    /// Update the actions that can run at this exact browse selection.
    /// Removing or changing one consumes any pending press for that button,
    /// so a screen or selection change cannot leak its release elsewhere.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_hold_shortcuts(&mut self, shortcuts: [Option<HoldShortcut>; 4]) {
        for button in HoldButton::ALL {
            let at = button.index();
            if self.hold_shortcuts[at] != shortcuts[at] {
                self.held.retain(|held| held.button != Some(button));
            }
        }
        self.hold_shortcuts = shortcuts;
    }

    /// Consume every selection-scoped face-button gesture when its browse
    /// target changes. Back without a hold shortcut remains pending because
    /// its release is the ordinary Back action, not an action on that target.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_hold_context(&mut self, context: u64) {
        if self.hold_context == context {
            return;
        }
        self.hold_context = context;
        let hold_shortcuts = self.hold_shortcuts;
        self.held.retain(|held| {
            held.button.is_none()
                || (held.action == Action::Quit
                    && held
                        .button
                        .and_then(|button| hold_shortcuts[button.index()])
                        .is_none())
        });
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn hold_action(&self, button: Option<HoldButton>) -> Option<Action> {
        button
            .and_then(|button| self.hold_shortcuts[button.index()])
            .map(Action::HoldShortcut)
    }

    /// Turn held-key repeat for left and right on or off. Turning it off also
    /// drops either of them if held, so a continuous action cannot keep firing
    /// after its screen or editor mode closes.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_horizontal_repeats(&mut self, enabled: bool) {
        if self.horizontal_repeats == enabled {
            return;
        }
        self.horizontal_repeats = enabled;
        if !enabled {
            let hold_shortcuts = self.hold_shortcuts;
            self.held.retain(|held| {
                held.action.repeats()
                    || held.action == Action::Quit
                    || held
                        .button
                        .and_then(|button| hold_shortcuts[button.index()])
                        .is_some()
            });
        }
    }

    /// Change the repeat interval while a key may already be held, so a
    /// speed change takes effect mid-scroll rather than at the next press.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_interval(&mut self, interval: Duration) {
        self.config.interval = interval;
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn interval(&self) -> Duration {
        self.config.interval
    }

    /// A key went down. Returns the action to perform immediately.
    #[cfg(test)]
    pub fn press(&mut self, action: Action, now: Instant) -> Option<Action> {
        self.press_with_button(action, button_for_action(action), None, now)
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn press_with_button(
        &mut self,
        action: Action,
        button: Option<HoldButton>,
        source: Option<u16>,
        now: Instant,
    ) -> Option<Action> {
        // Every shortcut acts on the exact selection and screen where its
        // button went down. Any other input cancels every pending face-button
        // hold before that input can change the target.
        for candidate in HoldButton::ALL {
            if button != Some(candidate) && self.hold_action(Some(candidate)).is_some() {
                self.held.retain(|held| held.button != Some(candidate));
            }
        }
        let hold_action = self.hold_action(button);
        if hold_action.is_some()
            && self
                .held
                .iter()
                .any(|held| held.action != action || held.button != button)
        {
            // A direction already held can change the shortcut's scope.
            // Keep the ordinary menu action immediate in that case.
            return Some(action);
        }
        if self
            .held
            .iter()
            .any(|held| held.action == action && held.button == button)
        {
            return None;
        }
        let retained = action.repeats()
            || (self.horizontal_repeats && matches!(action, Action::Slower | Action::Faster))
            || hold_action.is_some()
            || action == Action::Quit;
        if retained {
            self.held.push(Held {
                action,
                button,
                source,
                pressed_at: now,
                last_fired: now,
                repeating: false,
            });
        }
        if hold_action.is_some() || action == Action::Quit {
            None
        } else {
            Some(action)
        }
    }

    #[cfg(test)]
    pub fn release(&mut self, action: Action, now: Instant) -> Option<Action> {
        self.release_with_button(action, button_for_action(action), None, now)
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn release_with_button(
        &mut self,
        action: Action,
        button: Option<HoldButton>,
        source: Option<u16>,
        now: Instant,
    ) -> Option<Action> {
        let held = self
            .held
            .iter()
            .position(|held| {
                held.action == action && held.button == button && held.source == source
            })
            .map(|at| self.held.remove(at));
        let held = held?;
        if let Some(shortcut) = self.hold_action(held.button).filter(|_| !held.repeating) {
            if now.duration_since(held.pressed_at) >= SHORTCUT_HOLD {
                Some(shortcut)
            } else {
                Some(action)
            }
        } else if action == Action::Quit && self.hold_action(held.button).is_none() {
            Some(Action::Quit)
        } else {
            None
        }
    }

    /// A Back+direction INI chord consumes Back rather than navigating.
    pub fn cancel(&mut self, action: Action) {
        self.held.retain(|held| held.action != action);
    }

    /// A removed input device cannot deliver releases for its held keys.
    pub fn clear_all(&mut self) {
        self.held.clear();
    }

    /// A keyboard overrun does not drop held input from another device.
    pub fn clear_source(&mut self, source: u16) {
        self.held.retain(|held| held.source != Some(source));
    }

    /// Actions due because a key is still held.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        let mut due = Vec::new();
        for held in &mut self.held {
            let shortcut = held
                .button
                .and_then(|button| self.hold_shortcuts[button.index()])
                .map(Action::HoldShortcut);
            if let Some(shortcut) = shortcut {
                if !held.repeating && now.duration_since(held.pressed_at) >= SHORTCUT_HOLD {
                    held.repeating = true;
                    due.push(shortcut);
                }
                continue;
            }
            if held.action == Action::Quit {
                // Back alone acts on release so a following direction can
                // form a chord. It is never a repeating navigation action.
                continue;
            }
            let ready = if held.repeating {
                now.duration_since(held.last_fired) >= self.config.interval
            } else {
                now.duration_since(held.pressed_at) >= self.config.delay
            };
            if ready {
                held.repeating = true;
                held.last_fired = now;
                due.push(held.action);
            }
        }
        due
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn anything_held(&self) -> bool {
        !self.held.is_empty()
    }
}

fn button_for_action(action: Action) -> Option<HoldButton> {
    match action {
        Action::Accept => Some(HoldButton::A),
        Action::Quit => Some(HoldButton::B),
        Action::Context => Some(HoldButton::X),
        Action::Menu => Some(HoldButton::Y),
        _ => None,
    }
}

/// Map a Linux key code to an action. Codes are the kernel's own, and the
/// gamepad reaches Degauss through the same codes courtesy of MiSTer. Only the
/// device build reads real key codes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn action_for_key(code: u16) -> Option<Action> {
    // From the kernel's input-event-codes.h.
    const KEY_ESC: u16 = 1;
    const KEY_ENTER: u16 = 28;
    const KEY_SPACE: u16 = 57;
    const KEY_TAB: u16 = 15;
    const KEY_Q: u16 = 16;
    const KEY_P: u16 = 25;
    const KEY_KPENTER: u16 = 96;
    const KEY_UP: u16 = 103;
    const KEY_PAGEUP: u16 = 104;
    const KEY_LEFT: u16 = 105;
    const KEY_RIGHT: u16 = 106;
    const KEY_END: u16 = 107;
    const KEY_DOWN: u16 = 108;
    const KEY_PAGEDOWN: u16 = 109;
    const KEY_HOME: u16 = 102;

    Some(match code {
        KEY_UP => Action::Up,
        KEY_DOWN => Action::Down,
        // Left and right change the scroll speed unless the Left and right
        // setting says otherwise. PageUp and PageDown are their own
        // actions rather than aliases of these, so a keyboard keeps two
        // keys that always page whatever the stick is set to do.
        KEY_LEFT => Action::Slower,
        KEY_RIGHT => Action::Faster,
        KEY_PAGEUP => Action::PageUp,
        KEY_PAGEDOWN => Action::PageDown,
        KEY_HOME => Action::Home,
        KEY_END => Action::End,
        KEY_ENTER | KEY_KPENTER => Action::Accept,
        KEY_ESC | KEY_Q => Action::Quit,
        // MiSTer's own translation layer is the only thing a stick reaches
        // us through, and it sends Space for Y and Tab for X. Y opens the
        // menu, X asks what can be done where you are standing.
        KEY_SPACE => Action::Menu,
        KEY_TAB => Action::Context,
        KEY_P => Action::CyclePresent,
        _ => return None,
    })
}

/// A key transition read from a device.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEdge {
    Down(Action),
    Up(Action),
}

/// A raw key transition and the device facts needed before controller-only
/// mapping is applied.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEdge {
    pub kind: InputKind,
    pub physical_button: Option<HoldButton>,
    pub controller: bool,
    /// Event-node number distinguishes raw keyboard-style pad events from
    /// Main's translated virtual input without copying paths per event.
    pub source_node: Option<u16>,
    /// Physical key code, before Main translation or logical-action aliases.
    pub key_code: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Navigation(KeyEdge),
    Text(keyboard_text::Modifiers),
}

/// Keep the key press unresolved until earlier input from the same frame
/// has been handled. The small per-device latch survives an unplug while
/// its final events are queued, but cannot leak into a reconnected device.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum PendingInput {
    Navigation(InputEdge),
    /// Lost input from this keyboard: clear holds here, between real packets.
    InputResync(Option<u16>),
    /// Ordered changes of the foreground VT's two typing locks.
    Lock {
        bit: u8,
        value: Option<bool>,
        node: Option<u16>,
    },
    /// K_NUM switches Num Lock only in numeric keypad mode. In application
    /// mode it sends a terminal key sequence without changing any flags.
    KeypadNum(Option<u16>),
    /// Lamp changes corroborate a mapped Num Lock key; on their own they
    /// never change logical keyboard state (Linux can force keyboard lamps).
    NumLamp(bool, Option<u16>),
    Keyboard {
        route: Rc<KeyboardRoute>,
        code: u16,
        value: i32,
        may_type: bool,
        modifiers: keyboard_text::Modifiers,
        node: Option<u16>,
    },
}

impl PendingInput {
    #[cfg(any(target_os = "linux", test))]
    fn node(&self) -> Option<u16> {
        match self {
            Self::Navigation(edge) => edge.source_node,
            Self::Keyboard { node, .. }
            | Self::Lock { node, .. }
            | Self::InputResync(node)
            | Self::KeypadNum(node)
            | Self::NumLamp(_, node) => *node,
        }
    }

    #[cfg(test)]
    fn resolve(self, typing: bool) -> Option<InputEdge> {
        self.resolve_in(typing.then_some(0))
    }

    pub fn resolve_in(self, field: Option<u64>) -> Option<InputEdge> {
        match self {
            Self::Navigation(edge) => Some(edge),
            Self::InputResync(_) | Self::Lock { .. } | Self::KeypadNum(_) | Self::NumLamp(..) => {
                None
            }
            Self::Keyboard {
                route,
                code,
                value,
                may_type,
                modifiers,
                node,
            } => {
                // Remember where the press started even when a remapped
                // modifier emits no text. Its release belongs to that route.
                let edge = route.event(code, value, field, false, modifiers, node)?;
                (may_type || !matches!(edge.kind, InputKind::Text(_))).then_some(edge)
            }
        }
    }
}

/// The exceptional second read can contain an earlier event from another
/// keyboard. Join records from the same device in read order first, then
/// merge the streams using the usual cross-device timestamp ordering.
#[cfg(any(target_os = "linux", test))]
fn merge_keyboard_tail(
    edges: &mut Vec<(PendingInput, SystemTime)>,
    tail: Vec<(PendingInput, SystemTime)>,
) {
    if tail.is_empty() {
        return;
    }
    let mut streams = BTreeMap::<Option<u16>, Vec<_>>::new();
    for edge in edges.drain(..).chain(tail) {
        streams.entry(edge.0.node()).or_default().push(edge);
    }
    for stream in streams.into_values() {
        let split = edges.len();
        edges.extend(stream);
        merge_by_stamp(edges, split);
    }
}

#[cfg(any(target_os = "linux", test))]
fn lock_after_key(flags: u8, event: &PendingInput, numeric_keypad: bool) -> u8 {
    match event {
        PendingInput::Lock {
            bit,
            value: Some(true),
            ..
        } => flags | bit,
        PendingInput::Lock {
            bit,
            value: Some(false),
            ..
        } => flags & !bit,
        PendingInput::Lock {
            bit, value: None, ..
        } => flags ^ bit,
        PendingInput::KeypadNum(_) if numeric_keypad => flags ^ 2,
        _ => flags,
    }
}

#[cfg(any(target_os = "linux", test))]
fn place_attachment_locks(
    events: &mut [(PendingInput, SystemTime)],
    end: u8,
    opened: SystemTime,
    attached: u8,
) -> u8 {
    // A lock changed before the descriptor opened will be missing from the
    // queue. Apply that flag only after the last keyboard attached:
    // earlier keys from another keyboard may predate the missed change.
    // Queued transitions have already been replayed and are left alone.
    let queued = events.iter().fold(0, |bits, (key, _)| {
        bits | match key {
            PendingInput::Lock { bit, .. } => *bit,
            PendingInput::KeypadNum(_) => 2,
            _ => 0,
        }
    });
    let update = |flags| (flags & queued) | (attached & !queued);
    for (key, at) in events {
        if *at < opened {
            continue;
        }
        if let PendingInput::Keyboard { modifiers, .. } = key {
            modifiers.locks = modifiers.locks.map(update);
        }
    }
    update(end)
}

#[cfg(any(target_os = "linux", test))]
fn observed_numeric_keypad(
    events: &[(PendingInput, SystemTime)],
    tail: &[(PendingInput, SystemTime)],
    before: u8,
    observed: u8,
) -> bool {
    if tail.iter().any(|(key, _)| {
        matches!(
            key,
            PendingInput::Lock { bit: 2, .. } | PendingInput::InputResync(_)
        )
    }) {
        // An unconditional Num transition not yet read can explain the
        // sample without demonstrating that ordinary K_NUM was active.
        return false;
    }
    let (without, with) = events
        .iter()
        .fold((before, before), |(off, on), (event, _)| {
            (
                lock_after_key(off, event, false),
                lock_after_key(on, event, true),
            )
        });
    (without ^ observed) & 2 != 0 && (with ^ observed) & 2 == 0
}

/// The VT already processed the whole batch by the time evdev is drained.
/// Reconstruct each key's lock state from ordered keymap/LED reports.
/// An observation without a corresponding event cannot change an earlier key.
#[cfg(any(target_os = "linux", test))]
fn freeze_keyboard_locks(
    events: &mut [(PendingInput, SystemTime)],
    before: u8,
    after: u8,
    intermediate_num_confirmed: bool,
) -> u8 {
    // Actual LED reports and unconditional K_BARENUMLOCK work even when
    // two toggles cancel out. On LED-less keyboards, apply an ordinary
    // K_NUM only when needed to explain a real VT flag change. Two such
    // presses with no evidence must never fabricate a keypad digit.
    let without_num = events
        .iter()
        .fold(before, |f, (e, _)| lock_after_key(f, e, false));
    let mut possible_numeric = before;
    let mut awaiting_lamp = false;
    let mut confirmed_numeric = false;
    for (key, _) in events.iter() {
        possible_numeric = lock_after_key(possible_numeric, key, true);
        match key {
            PendingInput::KeypadNum(_) => awaiting_lamp = true,
            PendingInput::Lock { bit: 2, .. } => awaiting_lamp = false,
            PendingInput::NumLamp(on, _) if awaiting_lamp => {
                confirmed_numeric |= (*on) == (possible_numeric & 2 != 0);
                awaiting_lamp = false;
            }
            _ => {}
        }
    }
    let numeric_keypad = (without_num ^ after) & 2 != 0
        || ((confirmed_numeric || intermediate_num_confirmed)
            && (possible_numeric ^ after) & 2 == 0);
    // Lost lock events cannot affect old keys. Work backwards from the
    // observed VT state to the latest recovery boundary, undoing only
    // definite toggles. A forced value or an ordinary K_NUM (mode dependent)
    // cannot establish what that flag was before the event.
    let locks_at_recovery = events
        .iter()
        .rposition(|(e, _)| matches!(e, PendingInput::InputResync(_)))
        .map(|at| {
            let mut recoverable = 6;
            let mut flags = after;
            for (event, _) in &events[at + 1..] {
                match event {
                    PendingInput::Lock {
                        bit, value: None, ..
                    } => flags ^= bit,
                    PendingInput::Lock {
                        bit,
                        value: Some(_),
                        ..
                    } => recoverable &= !bit,
                    PendingInput::KeypadNum(_) => recoverable &= !2,
                    _ => {}
                }
            }
            (at, recoverable, flags)
        });
    let mut flags = before;
    for (index, (event, _)) in events.iter_mut().enumerate() {
        if let Some((_, mask, recovered)) = locks_at_recovery.filter(|(at, ..)| *at == index) {
            flags = (flags & !mask) | (recovered & mask);
        }
        flags = lock_after_key(flags, event, numeric_keypad);
        if let PendingInput::Keyboard { modifiers, .. } = event {
            modifiers.locks = Some(flags);
        }
    }
    flags
}

/// Repeats and releases belong to the press that started typing. In
/// particular, a key already held while browsing cannot edit a new field.
#[derive(Default)]
pub struct KeyboardRoute {
    typing_keys: RefCell<Vec<(u16, u64)>>,
}

impl KeyboardRoute {
    fn event(
        &self,
        code: u16,
        value: i32,
        field: Option<u64>,
        controller: bool,
        modifiers: keyboard_text::Modifiers,
        source_node: Option<u16>,
    ) -> Option<InputEdge> {
        let mut held = self.typing_keys.borrow_mut();
        let original = held.iter().position(|(key, _)| *key == code);
        if value == 0 {
            if let Some(index) = original {
                held.swap_remove(index);
                return None;
            }
        }
        let edit = !controller
            && keyboard_text::is_text_key(code)
            && field.is_some_and(|field| {
                if value == 1 {
                    if let Some(index) = original {
                        held[index].1 = field;
                    } else {
                        held.push((code, field));
                    }
                    true
                } else {
                    value == 2 && original.is_some_and(|index| held[index].1 == field)
                }
            });
        let (kind, physical_button) = if edit {
            (InputKind::Text(modifiers), None)
        } else {
            let action = action_for_key(code)?;
            (
                InputKind::Navigation(key_edge(action, value)?),
                button_for_action(action),
            )
        };
        Some(InputEdge {
            kind,
            physical_button,
            controller,
            source_node,
            key_code: code,
        })
    }
}

/// The edge a Linux key event value means. 1 is a press and 0 a release;
/// 2 is the kernel's own auto-repeat, ignored because Degauss times its
/// own repeats.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn key_edge(action: Action, value: i32) -> Option<KeyEdge> {
    match value {
        1 => Some(KeyEdge::Down(action)),
        0 => Some(KeyEdge::Up(action)),
        _ => None,
    }
}

/// Merge the edges one device delivered, `edges[split..]`, into those the
/// devices before it delivered, `edges[..split]`, by stamp. Devices are
/// drained one after another, so without this a batch carries one
/// device's later edges before another's earlier ones, and the guard and
/// the repeater take the edges in turn: a press placed before the release
/// it followed reaches the repeater while that action is still held, and
/// the press is lost. Each device's own order is kept whatever its stamps
/// say, so a wall-clock step between a press and its release cannot swap
/// them and leave the key held. Nothing is allocated unless both sides
/// hold edges.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn merge_by_stamp<T>(edges: &mut Vec<(T, SystemTime)>, split: usize) {
    if split == 0 || split == edges.len() {
        return;
    }
    let later = edges.split_off(split);
    let earlier = std::mem::replace(edges, Vec::with_capacity(split + later.len()));
    let mut earlier = earlier.into_iter().peekable();
    let mut later = later.into_iter().peekable();
    while let (Some((_, before)), Some((_, after))) = (earlier.peek(), later.peek()) {
        if after < before {
            edges.extend(later.next());
        } else {
            edges.extend(earlier.next());
        }
    }
    edges.extend(earlier);
    edges.extend(later);
}

/// A second press of the same action closer than this to the accepted one
/// is the same physical press arriving twice, not a deliberate second tap.
pub const DUPLICATE_WINDOW: Duration = Duration::from_millis(40);

/// One slot for every branch in [`Action::duplicate_slot`].
const ACTION_SLOTS: usize = 14;
/// No physical face button, followed by A, B, X and Y.
const INPUT_IDENTITIES: usize = 5;

#[derive(Debug, Default)]
struct Slot {
    /// When the device delivered the last accepted press of this action.
    /// It anchors the window: a rejected duplicate never moves it, so a
    /// run of duplicates cannot keep the window open.
    accepted_at: Option<SystemTime>,
    accepted_source: Option<u16>,
    /// A rejected duplicate is still down as far as its device is
    /// concerned, so a release is owed for each one. Those releases must
    /// be swallowed rather than end the genuine hold under them.
    duplicates_down: Vec<(Option<u16>, u8)>,
}

/// Drops the second delivery of one physical press before it reaches the
/// [`Repeater`]. Only real key edges pass through here; the repeats the
/// [`Repeater`] generates for a held key never do, which is what keeps the
/// 7 ms scroll interval intact.
///
/// The window is measured on the kernel's own timestamps, taken when each
/// device delivered the event, not on the run loop's clock: a frame that
/// stalls on a system read drains every press queued behind it in one
/// poll, and two deliberate taps in that queue must still count as two.
/// An ordinary press does not allocate. Only an actual duplicate records
/// a release debt, owned by the device that delivered it.
#[derive(Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct DuplicateGuard {
    slots: [Slot; ACTION_SLOTS * INPUT_IDENTITIES],
}

impl DuplicateGuard {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn new() -> Self {
        DuplicateGuard {
            slots: std::array::from_fn(|_| Slot::default()),
        }
    }

    fn slot(action: Action, button: Option<HoldButton>) -> usize {
        action.duplicate_slot() * INPUT_IDENTITIES + button.map_or(0, |button| button.index() + 1)
    }

    /// Filter one key edge read from a device, `at` being the time the
    /// kernel stamped on it. `None` means drop it.
    ///
    /// A press inside [`DUPLICATE_WINDOW`] of the last accepted press of the
    /// same action and physical face button is a duplicate: rejected, and its
    /// eventual release is swallowed too, on the same source. Copies from
    /// another device cannot swallow the original device's release.
    /// A press exactly at the window's end is accepted. A different action or
    /// physical button is never affected, an opposite direction included. An
    /// accepted press clears any releases still owed, so a duplicate whose
    /// release never arrives cannot swallow a later genuine release.
    ///
    /// The window reaches both ways from the accepted press. A poll merges
    /// what it drained by stamp, but a copy injected on one device just
    /// after that device was read reaches the next poll behind the other
    /// device's copy stamped later; and the stamps come from the wall
    /// clock, which can step. A step larger than the window lets one press
    /// through and the next accepted press re-anchors.
    #[cfg(test)]
    fn admit(
        &mut self,
        edge: KeyEdge,
        button: Option<HoldButton>,
        at: SystemTime,
    ) -> Option<KeyEdge> {
        self.admit_from(edge, button, at, None)
    }

    pub fn admit_from(
        &mut self,
        edge: KeyEdge,
        button: Option<HoldButton>,
        at: SystemTime,
        source: Option<u16>,
    ) -> Option<KeyEdge> {
        match edge {
            KeyEdge::Down(action) => {
                let slot = &mut self.slots[Self::slot(action, button)];
                if slot.accepted_at.is_some_and(|accepted| {
                    let apart = match at.duration_since(accepted) {
                        Ok(later) => later,
                        Err(earlier) => earlier.duration(),
                    };
                    apart < DUPLICATE_WINDOW
                }) {
                    if let Some((_, owed)) = slot
                        .duplicates_down
                        .iter_mut()
                        .find(|(node, _)| *node == source)
                    {
                        *owed = owed.saturating_add(1);
                    } else {
                        slot.duplicates_down.push((source, 1));
                    }
                    return None;
                }
                slot.accepted_at = Some(at);
                slot.accepted_source = source;
                slot.duplicates_down.clear();
                Some(edge)
            }
            KeyEdge::Up(action) => {
                let slot = &mut self.slots[Self::slot(action, button)];
                if let Some(index) = slot
                    .duplicates_down
                    .iter()
                    .position(|(node, _)| *node == source)
                {
                    slot.duplicates_down[index].1 -= 1;
                    if slot.duplicates_down[index].1 == 0 {
                        slot.duplicates_down.swap_remove(index);
                    }
                    return None;
                }
                Some(edge)
            }
        }
    }

    /// A source that lost its input stream cannot owe a release, and an old
    /// press from that source must not debounce its first recovered press.
    pub fn clear_source(&mut self, source: u16) {
        for slot in &mut self.slots {
            slot.duplicates_down
                .retain(|(node, _)| *node != Some(source));
            if slot.accepted_source == Some(source) {
                slot.accepted_at = None;
                slot.accepted_source = None;
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{
    install_signal_handlers, restore_console, restore_terminal, ConsoleGuard, InputReader,
    TerminalGuard,
};

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Duration, Instant, SystemTime};

    use evdev::{Device, EventSummary};

    use super::{
        action_for_key, input_path_changes,
        keyboard_text::{self, HeldModifiers},
        merge_by_stamp, KeyboardRoute, PendingInput,
    };
    use crate::error::{DegaussError, Result};

    /// What was opened, so Degauss can show whether it is actually
    /// listening to anything.
    #[derive(Debug, Clone)]
    pub struct DeviceSummary {
        pub path: PathBuf,
        pub name: String,
        /// True for MiSTer's own virtual device, which is where gamepad
        /// presses arrive once Main has translated them.
        pub is_mister_virtual: bool,
    }

    #[derive(Default)]
    struct DeviceKeys {
        route: Rc<KeyboardRoute>,
        held: HeldModifiers,
        attachment: Option<evdev::AttributeSet<evdev::KeyCode>>,
    }

    impl DeviceKeys {
        fn append_events(
            &mut self,
            events: impl Iterator<Item = evdev::InputEvent>,
            virtual_pad: bool,
            node: Option<u16>,
            edges: &mut Vec<(PendingInput, SystemTime)>,
        ) {
            let direct_text = !virtual_pad;
            for event in events {
                let at = event.timestamp();
                let summary = event.destructure();
                if direct_text {
                    if let EventSummary::Led(_, led, value) = summary {
                        if led == evdev::LedCode::LED_NUML {
                            edges.push((PendingInput::NumLamp(value != 0, node), at));
                        }
                        continue;
                    }
                }
                if let EventSummary::Key(_, code, value) = summary {
                    let mut modifier_key = false;
                    if direct_text {
                        let binding = if value == 1 {
                            keyboard_text::bound_symbol(code.code(), self.held.state())
                        } else {
                            None
                        };
                        modifier_key = self.held.contains(code.code());
                        self.held.record(code.code(), value, binding);
                        modifier_key |= self.held.contains(code.code());
                        // A keyboard need not expose any LEDs. Use its real
                        // VT keymap, not the position printed on the key.
                        if value == 1 {
                            let change = match binding {
                                Some(0x0207) => Some((4, None)),       // K_CAPS
                                Some(0x020d) => Some((4, Some(true))), // K_CAPSON
                                Some(0x0208) => {
                                    // K_NUM: conditional on the VT keypad mode
                                    edges.push((PendingInput::KeypadNum(node), at));
                                    None
                                }
                                Some(0x0213) => Some((2, None)), // K_BARENUMLOCK
                                Some(0x0708 | 0x0c08) => Some((4, Some(false))), // K_CAPSSHIFT
                                _ => None,
                            };
                            if let Some((bit, value)) = change {
                                edges.push((PendingInput::Lock { bit, value, node }, at));
                            }
                        }
                    }
                    let code = code.code();
                    let modifiers = self.held.state();
                    if direct_text && keyboard_text::is_text_key(code) {
                        edges.push((
                            PendingInput::Keyboard {
                                route: Rc::clone(&self.route),
                                code,
                                value,
                                may_type: !modifier_key,
                                modifiers,
                                node,
                            },
                            at,
                        ));
                    } else if let Some(input) =
                        self.route
                            .event(code, value, None, virtual_pad, modifiers, node)
                    {
                        edges.push((PendingInput::Navigation(input), at));
                    }
                }
            }
        }
        fn seed_modifiers(&mut self, down: &evdev::AttributeSetRef<evdev::KeyCode>) {
            self.attachment = None;
            self.held = HeldModifiers::default();
            for key in down.iter() {
                let code = key.code();
                self.held.record(code, 1, keyboard_text::held_symbol(code));
            }
        }
        fn initialise_modifiers(&mut self, events: &[evdev::InputEvent]) {
            if let Some(mut down) = self.attachment.take() {
                // The sample may already include some queued presses or
                // releases. The first edge for a key tells its starting state.
                let mut seen = evdev::AttributeSet::new();
                for event in events {
                    if let EventSummary::Key(_, code, value @ (0 | 1)) = event.destructure() {
                        if seen.contains(code) {
                            continue;
                        }
                        seen.insert(code);
                        if value == 1 {
                            down.remove(code);
                        } else {
                            down.insert(code);
                        }
                    }
                }
                self.seed_modifiers(&down);
            }
        }
        fn open(path: &std::path::Path, virtual_pad: bool) -> std::io::Result<Self> {
            let mut state = Self::default();
            if !virtual_pad {
                // Linux EVIOCGKEY flushes queued EV_KEY on its own client.
                // Query a separate client, not the one delivering presses.
                let down = evdev::raw_stream::RawDevice::open(path)?.get_key_state()?;
                state.seed_modifiers(&down);
                state.attachment = Some(down);
            }
            Ok(state)
        }
    }

    fn useful_device(device: &Device) -> bool {
        let virtual_pad = device
            .name()
            .is_some_and(|n| n.contains("MiSTer virtual input"));
        device.supported_keys().is_some_and(|keys| {
            keys.iter().any(|k| {
                action_for_key(k.code()).is_some()
                    || (!virtual_pad && keyboard_text::is_text_key(k.code()))
            })
        })
    }

    pub struct InputReader {
        devices: Vec<(PathBuf, Device, bool, DeviceKeys)>,
        direct_packet: Vec<evdev::InputEvent>,
        summaries: Vec<DeviceSummary>,
        missing_scans: BTreeMap<PathBuf, u8>,
        device_lost: bool,
        last_scan: Instant,
        last_locks: Option<u8>,
        opening_locks: Option<(SystemTime, u8)>,
        unplaced_locks: Option<u8>,
    }

    const INPUT_SCAN_INTERVAL: Duration = Duration::from_secs(1);

    impl InputReader {
        /// Open every keyboard-capable input device, without grabbing any.
        pub fn open() -> Result<Self> {
            let before_open = keyboard_text::console_locks().ok();
            let mut devices = Vec::new();
            let mut summaries = Vec::new();
            let mut last_keyboard = None;

            for (path, device) in evdev::enumerate() {
                let opened = SystemTime::now();
                // Only devices that can produce the keys we act on.
                if !useful_device(&device) {
                    continue;
                }

                // Non-blocking: Degauss polls between frames and must never
                // stall the render loop waiting for a keypress.
                device
                    .set_nonblocking(true)
                    .map_err(|e| DegaussError::io("setting input device non-blocking", &path, e))?;

                let name = device.name().unwrap_or("unnamed").to_string();
                let is_mister_virtual = name.contains("MiSTer virtual input");
                let keys = match DeviceKeys::open(&path, is_mister_virtual) {
                    Ok(keys) => keys,
                    Err(e) => {
                        crate::note(&format!(
                            "input        cannot read held keys on {}: {e}",
                            path.display()
                        ));
                        continue;
                    }
                };
                if !is_mister_virtual {
                    last_keyboard = Some(opened);
                }
                summaries.push(DeviceSummary {
                    path: path.clone(),
                    // MiSTer names its translated-gamepad device this; unlike
                    // Main we deliberately keep it, because it is the only
                    // place controller input appears while a script runs.
                    is_mister_virtual,
                    name,
                });
                devices.push((path, device, is_mister_virtual, keys));
            }

            let mut reader = InputReader {
                devices,
                direct_packet: Vec::new(),
                summaries,
                missing_scans: BTreeMap::new(),
                device_lost: false,
                last_scan: Instant::now(),
                last_locks: before_open,
                opening_locks: None,
                unplaced_locks: None,
            };
            reader.finish_open(last_keyboard);
            Ok(reader)
        }

        fn finish_open(&mut self, last_keyboard: Option<SystemTime>) {
            let current = keyboard_text::console_locks().ok();
            // Keep both observations if input arrived during attachment.
            // The first drain tells which flags have transitions to replay.
            if self.keyboard_events_waiting() {
                self.opening_locks = last_keyboard.zip(current);
            } else {
                self.last_locks = current;
                self.opening_locks = None;
                self.unplaced_locks = None;
            }
        }

        pub fn devices(&self) -> &[DeviceSummary] {
            &self.summaries
        }

        pub fn has_mister_virtual(&self) -> bool {
            self.summaries.iter().any(|d| d.is_mister_virtual)
        }

        /// Reconcile direct keyboards that appeared or disappeared after
        /// startup. MiSTer's gamepads continue to arrive through its existing
        /// virtual input device, so this does not change controller mapping.
        fn refresh_devices(&mut self) {
            let mut discovered = Vec::new();
            for (path, device) in evdev::enumerate() {
                let opened = SystemTime::now();
                if useful_device(&device) {
                    discovered.push((path, device, opened));
                }
            }

            let existing_paths = self
                .devices
                .iter()
                .map(|(path, ..)| path.clone())
                .collect::<Vec<_>>();
            let discovered_paths = discovered
                .iter()
                .map(|(path, ..)| path.clone())
                .collect::<Vec<_>>();
            let (added, removed) =
                input_path_changes(&existing_paths, &discovered_paths, &mut self.missing_scans);

            for path in &removed {
                crate::note(&format!("input        disconnected {}", path.display()));
            }
            self.device_lost |= !removed.is_empty();
            self.devices.retain(|(path, ..)| !removed.contains(path));
            self.summaries
                .retain(|summary| !removed.contains(&summary.path));

            let mut last_keyboard = None;
            for (path, device, opened) in discovered {
                if !added.contains(&path) {
                    continue;
                }
                if let Err(error) = device.set_nonblocking(true) {
                    crate::note(&format!(
                        "input        {} could not be opened non-blocking: {error}",
                        path.display()
                    ));
                    continue;
                }

                let name = device.name().unwrap_or("unnamed").to_string();
                let is_mister_virtual = name.contains("MiSTer virtual input");
                let keys = match DeviceKeys::open(&path, is_mister_virtual) {
                    Ok(keys) => keys,
                    Err(e) => {
                        crate::note(&format!(
                            "input        cannot read held keys on {}: {e}",
                            path.display()
                        ));
                        continue;
                    }
                };
                let summary = DeviceSummary {
                    path: path.clone(),
                    is_mister_virtual,
                    name,
                };
                crate::note(&format!(
                    "input        connected {} {}",
                    path.display(),
                    summary.name
                ));
                self.summaries.push(summary);
                self.devices.push((path, device, is_mister_virtual, keys));
                if !is_mister_virtual {
                    last_keyboard = Some(opened);
                }
            }
            if last_keyboard.is_some() {
                self.finish_open(last_keyboard);
            }
        }

        /// Drain whatever is waiting, each edge with the time the kernel
        /// stamped on its event, in stamp order. Never blocks.
        pub fn poll(&mut self) -> Vec<(PendingInput, SystemTime)> {
            let now = Instant::now();
            if now.duration_since(self.last_scan) >= INPUT_SCAN_INTERVAL {
                self.refresh_devices();
                self.last_scan = now;
            }

            let mut edges = Vec::new();
            self.drain_devices(&mut edges);
            self.finish_lock_batch(&mut edges);
            edges
        }

        fn drain_devices(&mut self, edges: &mut Vec<(PendingInput, SystemTime)>) {
            let mut disconnected = Vec::new();
            for (path, device, virtual_pad, keys) in &mut self.devices {
                let start = edges.len();
                let node = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("event"))
                    .and_then(|s| s.parse().ok());
                let result = if *virtual_pad {
                    // Keep Main's controller navigation on its existing synchronized stream.
                    device
                        .fetch_events()
                        .map(|events| keys.append_events(events, true, node, edges))
                } else {
                    let snapshot = device.cached_state().timestamp();
                    self.direct_packet.clear();
                    let read = device
                        .fetch_events()
                        .map(|events| self.direct_packet.extend(events));
                    // In evdev 0.13 the snapshot changes only on SYN_DROPPED.
                    // Its synthetic correction packet ends at the first SYN_REPORT.
                    if device.cached_state().timestamp() != snapshot {
                        edges.push((
                            PendingInput::InputResync(node),
                            device.cached_state().timestamp(),
                        ));
                        keys.route = Rc::default();
                        if let Some(end) = self.direct_packet.iter().position(|event| {
                            matches!(
                                event.destructure(),
                                EventSummary::Synchronization(
                                    _,
                                    evdev::SynchronizationCode::SYN_REPORT,
                                    _
                                )
                            )
                        }) {
                            self.direct_packet.drain(..=end);
                        }
                        if let Some(down) = device.cached_state().key_vals() {
                            // evdev's cache includes the real packets following recovery.
                            // Undo their edges before seeding, then replay them once in order.
                            let mut at_sync: evdev::AttributeSet<_> = down.iter().collect();
                            for event in self.direct_packet.iter().rev() {
                                match event.destructure() {
                                    EventSummary::Key(_, code, 1) => at_sync.remove(code),
                                    EventSummary::Key(_, code, 0) => at_sync.insert(code),
                                    _ => {}
                                }
                            }
                            keys.seed_modifiers(&at_sync);
                        }
                    }
                    read.map(|()| {
                        keys.initialise_modifiers(&self.direct_packet);
                        keys.append_events(self.direct_packet.drain(..), false, node, edges)
                    })
                };
                match result {
                    Ok(()) => (),
                    Err(error) if error.kind() == ErrorKind::WouldBlock => (),
                    Err(error) => {
                        crate::note(&format!(
                            "input        {} stopped responding: {error}",
                            path.display()
                        ));
                        disconnected.push(path.clone());
                    }
                }
                // Resync can advance the state even when the subsequent read would block.
                merge_by_stamp(edges, start);
            }
            if !disconnected.is_empty() {
                self.device_lost = true;
                self.devices
                    .retain(|(path, ..)| !disconnected.contains(path));
                self.summaries.retain(|s| !disconnected.contains(&s.path));
                for path in disconnected {
                    self.missing_scans.remove(&path);
                }
            }
        }

        fn finish_lock_batch(&mut self, edges: &mut Vec<(PendingInput, SystemTime)>) {
            let opening = self.opening_locks.take();
            if !edges
                .iter()
                .any(|(key, _)| !matches!(key, PendingInput::Navigation(_)))
            {
                // Both samples predate this empty drain; attachment is newer.
                let unplaced = self.unplaced_locks.take();
                if let Some(placed) = opening.map(|(_, flags)| flags).or(unplaced) {
                    self.last_locks = Some(placed);
                }
                return;
            }
            let mut observed = keyboard_text::console_locks().ok();
            let mut num_hint = None;
            let mut intermediate_num_confirmed = false;
            if let (Some(before), Some(first)) = (self.last_locks, observed) {
                let changed = before ^ first;
                if changed & 6 != 0 && self.keyboard_events_waiting() {
                    // Read the queued events once. A digit waiting behind Num
                    // Lock cannot invalidate the flags observed for that key.
                    let mut tail = Vec::new();
                    self.drain_devices(&mut tail);
                    intermediate_num_confirmed =
                        super::observed_numeric_keypad(edges, &tail, before, first);
                    let later_num = tail.iter().any(|(key, _)| {
                        matches!(
                            key,
                            PendingInput::KeypadNum(_) | PendingInput::Lock { bit: 2, .. }
                        )
                    });
                    super::merge_keyboard_tail(edges, tail);
                    observed = keyboard_text::console_locks().ok();
                    num_hint = observed.map(|last| {
                        let pending_reversal = (first ^ before) & (first ^ last) & 2 != 0
                            && self.keyboard_events_waiting();
                        num_after_second_read(first, last, later_num, pending_reversal)
                    });
                }
            }
            if let (Some(before), Some(after)) = (self.last_locks, observed) {
                let placed = super::freeze_keyboard_locks(
                    edges,
                    before,
                    num_hint.unwrap_or(after),
                    intermediate_num_confirmed,
                );
                let placed = opening.map_or(placed, |(opened, attached)| {
                    super::place_attachment_locks(edges, placed, opened, attached)
                });
                self.last_locks = Some(placed);
                self.unplaced_locks = (placed != after).then_some(after);
            } else {
                // Non-VT navigation does not require this observation; typing
                // still reports the real console error when it needs the layout.
                self.last_locks = observed;
                self.unplaced_locks = None;
            }
        }

        fn keyboard_events_waiting(&self) -> bool {
            use std::os::fd::AsRawFd;
            let mut fds: Vec<_> = self
                .devices
                .iter()
                .filter(|(_, _, virtual_pad, _)| !virtual_pad)
                .map(|(_, dev, _, _)| libc::pollfd {
                    fd: dev.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();
            // SAFETY: poll reads and updates exactly the supplied pollfd array.
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 0) };
            if ready < 0 {
                crate::note(&format!(
                    "input        cannot check pending keyboard events: {}",
                    std::io::Error::last_os_error()
                ));
            }
            ready != 0
        }

        pub fn take_device_loss(&mut self) -> bool {
            std::mem::take(&mut self.device_lost)
        }
    }

    fn num_after_second_read(
        first: u8,
        last: u8,
        collected_num: bool,
        pending_reversal: bool,
    ) -> u8 {
        // Do not let a possible unread reversal erase an already observed
        // Num transition. Caps uses the later sample at a recovery boundary.
        let num = if collected_num && !pending_reversal {
            last & 2
        } else {
            first & 2
        };
        (last & !2) | num
    }

    #[cfg(test)]
    #[test]
    fn confirmed_num_lock_is_not_rolled_back_by_an_unread_letter() {
        assert_eq!(num_after_second_read(2, 2, true, false), 2);
        assert_eq!(num_after_second_read(0, 0, true, false), 0);
        assert_eq!(
            num_after_second_read(4, 6, true, false),
            6,
            "Caps first, then Num and KP1"
        );
        assert_eq!(
            num_after_second_read(4, 6, false, false),
            4,
            "uncollected Num cannot affect an earlier digit"
        );
        assert_eq!(
            num_after_second_read(2, 4, true, true),
            6,
            "retain the observed Num activation when its reversal is still unread"
        );
        assert_eq!(
            num_after_second_read(2, 4, true, false),
            4,
            "when all input has been read, the latest Num sample is authoritative"
        );
    }

    #[cfg(test)]
    #[test]
    #[ignore = "requires a disposable Linux kernel, isolated /dev/input, /dev/uinput, and a real VT on stdin"]
    fn isolated_keyboard_hotplug_to_console_text() {
        use super::{keyboard_text::Composer, InputKind};
        use evdev::{uinput::VirtualDevice, AttributeSet, InputEvent, KeyCode};
        use std::io::Write;
        if let Some(probe) = std::env::var_os("DEGAUSS_ISOLATED_TERM_PROBE") {
            assert_eq!(
                std::env::var("DEGAUSS_ISOLATED_INPUT_TEST").as_deref(),
                Ok("1")
            );
            let marker = || {
                let mut byte = 0u8;
                // SAFETY: the parent installed its private marker on fd 3.
                let count = unsafe { libc::pread(3, (&mut byte as *mut u8).cast(), 1, 0) };
                assert!(count >= 0);
                (count == 1).then_some(byte)
            };
            assert_eq!(marker(), None);
            if probe == "sigint" {
                // This test child is in its own (background) process group.
                // Let it change the controlling VT before sending the group SIGINT.
                // SAFETY: SIG_IGN is a valid disposition for SIGTTOU.
                assert_ne!(
                    unsafe { libc::signal(libc::SIGTTOU, libc::SIG_IGN) },
                    libc::SIG_ERR
                );
            }
            super::install_signal_handlers();
            let mut terminal = TerminalGuard::acquire().unwrap();
            assert_eq!(marker(), Some(b'1'));
            if probe == "sigint" {
                // This child is its own process group. Raw-mode Ctrl+C
                // cannot send this signal; model an external group interrupt.
                assert_eq!(unsafe { libc::getpgrp() }, std::process::id() as i32);
                assert_eq!(unsafe { libc::kill(0, libc::SIGINT) }, 0);
                std::thread::sleep(Duration::from_secs(2));
                panic!("SIGINT did not terminate the child");
            }
            terminal.restore();
            assert_eq!(marker(), Some(b'0'));
            return;
        }
        let mut composer = Composer::default();

        assert_eq!(
            std::env::var("DEGAUSS_ISOLATED_INPUT_TEST").as_deref(),
            Ok("1")
        );
        assert_eq!(std::fs::read_dir("/dev/input").unwrap().count(), 0);
        // The assertions below use a known Caps/Num state. Preserve the
        // disposable VT's other flags and restore its original state on unwind.
        struct RestoreVtLocks(u8);
        impl Drop for RestoreVtLocks {
            fn drop(&mut self) {
                // SAFETY: KDSKBLED accepts its flags as an integer on the test VT.
                let rc =
                    unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b65, libc::c_ulong::from(self.0)) };
                if rc < 0 {
                    let error = std::io::Error::last_os_error();
                    if !std::thread::panicking() {
                        panic!("restoring test VT locks: {error}");
                    }
                    eprintln!("restoring test VT locks on unwind: {error}");
                }
            }
        }
        let mut original_locks = 0u8;
        // SAFETY: KDGKBLED writes one byte; KDSKBLED takes the flags by value.
        assert_eq!(
            unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b64, &mut original_locks) },
            0
        );
        let _restore_locks = RestoreVtLocks(original_locks);
        assert_eq!(
            unsafe {
                libc::ioctl(
                    libc::STDIN_FILENO,
                    0x4b65,
                    libc::c_ulong::from(original_locks & !6),
                )
            },
            0
        );
        let normal_q = SavedBinding::capture_at(0, 16);
        normal_q.set(0x0b71);
        let shifted_q = SavedBinding::capture_at(1, 16);
        shifted_q.set(0x0b51);
        let mut vt = std::fs::OpenOptions::new()
            .write(true)
            // Reopen stdin's VT for writing; the test launcher opened it read-only.
            .open("/proc/self/fd/0")
            .unwrap();
        vt.write_all(b"\x1b>").unwrap();
        let mut reader = InputReader::open().unwrap();
        assert!(reader.devices().is_empty());
        let mut keys = AttributeSet::<KeyCode>::new();
        for code in [14, 16, 25, 28, 29, 42, 57, 58, 69, 79, 103, 118, 179, 180] {
            keys.insert(KeyCode(code));
        }
        let mut keyboard = VirtualDevice::builder()
            .unwrap()
            .name("Degauss isolated keyboard")
            .with_keys(&keys)
            .unwrap()
            .build()
            .unwrap();
        fn expose(keyboard: &mut VirtualDevice) {
            let path = keyboard
                .enumerate_dev_nodes_blocking()
                .unwrap()
                .next()
                .unwrap()
                .unwrap();
            let number = std::fs::read_to_string(
                keyboard
                    .get_syspath()
                    .unwrap()
                    .join(path.file_name().unwrap())
                    .join("dev"),
            )
            .unwrap();
            let (major, minor) = number.trim().split_once(':').unwrap();
            if path.exists() {
                use std::os::unix::fs::MetadataExt;
                assert_eq!(
                    std::fs::metadata(&path).unwrap().rdev(),
                    libc::makedev(major.parse().unwrap(), minor.parse().unwrap()) as u64
                );
                return;
            }
            assert!(std::process::Command::new("mknod")
                .arg(&path)
                .args(["c", major, minor])
                .status()
                .unwrap()
                .success());
        }
        expose(&mut keyboard);
        // Drive the normal rescan, not a separate device-reading implementation.
        keyboard.emit(&[InputEvent::new(1, 42, 1)]).unwrap();
        reader.last_scan = Instant::now() - INPUT_SCAN_INTERVAL;
        assert!(reader.poll().is_empty());
        assert_eq!(reader.devices().len(), 1);
        assert!(!reader.devices()[0].is_mister_virtual);
        keyboard
            .emit(&[(16, 1), (16, 0), (42, 0)].map(|(c, v)| InputEvent::new(1, c, v)))
            .unwrap();
        let mut seeded = String::new();
        for (key, _) in reader.poll() {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut seeded, 20);
                    }
                }
            }
        }
        assert_eq!(
            seeded, "Q",
            "a key held before the reader opened must already be active"
        );
        // Keep a real reader descriptor open while keys arrive, then sample
        // held state on attachment before the first drain.
        let mut attaching = InputReader::open().unwrap();
        keyboard
            .emit(
                &[(103, 1), (103, 0), (16, 1), (16, 0), (42, 1)]
                    .map(|(c, v)| InputEvent::new(1, c, v)),
            )
            .unwrap();
        let (path, _, virtual_pad, device_keys) = &mut attaching.devices[0];
        *device_keys = DeviceKeys::open(path, *virtual_pad).unwrap();
        let mut nav = Vec::new();
        let mut early = Vec::new();
        for (input, _) in attaching.poll() {
            if let Some(edge) = input.resolve(true) {
                match edge.kind {
                    InputKind::Navigation(key) => nav.push(key),
                    InputKind::Text(mods) => {
                        early.extend(
                            composer
                                .console_edits(edge.key_code, mods)
                                .unwrap()
                                .into_iter()
                                .flatten(),
                        );
                    }
                }
            }
        }
        assert_eq!(
            nav,
            [
                super::KeyEdge::Down(super::Action::Up),
                super::KeyEdge::Up(super::Action::Up),
            ]
        );
        assert_eq!(early, [super::keyboard_text::Edit::Insert('q')]);
        drop(attaching);
        keyboard.emit(&[InputEvent::new(1, 42, 0)]).unwrap();
        reader.poll();
        keyboard
            .emit(
                &[
                    (42, 1),
                    (16, 1),
                    (16, 0),
                    (42, 0),
                    (57, 1),
                    (57, 0),
                    (16, 1),
                    (16, 2),
                    (16, 0),
                    (14, 1),
                    (14, 0),
                ]
                .map(|(c, v)| InputEvent::new(1, c, v)),
            )
            .unwrap();
        let mut draft = String::new();
        for (key, _) in reader.poll() {
            let Some(edge) = key.resolve(true) else {
                continue;
            };
            let InputKind::Text(mods) = edge.kind else {
                panic!("unexpected navigation whilst typing")
            };
            for edit in composer
                .console_edits(edge.key_code, mods)
                .unwrap()
                .into_iter()
                .flatten()
            {
                edit.apply(&mut draft, 20);
            }
        }
        assert_eq!(draft, "Q q");
        for queued_toggle in [false, true] {
            let off = keyboard_text::console_locks().unwrap() & !4;
            assert_eq!(
                // SAFETY: KDSKBLED takes the requested flags on the isolated VT.
                unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b65, libc::c_ulong::from(off)) },
                0
            );
            let caps = [InputEvent::new(1, 58, 1), InputEvent::new(1, 58, 0)];
            if !queued_toggle {
                keyboard.emit(&caps).unwrap();
            }
            reader = InputReader::open().unwrap();
            let opened = SystemTime::now();
            // The pre-open observation was taken before Caps was pressed.
            reader.last_locks = Some(off);
            if queued_toggle {
                keyboard.emit(&caps).unwrap();
            }
            keyboard
                .emit(&[InputEvent::new(1, 16, 1), InputEvent::new(1, 16, 0)])
                .unwrap();
            assert_ne!(keyboard_text::console_locks().unwrap() & 4, 0);
            reader.finish_open(Some(opened));
            let typed = reader
                .poll()
                .into_iter()
                .filter_map(|(key, _)| key.resolve(true))
                .filter_map(|edge| match edge.kind {
                    InputKind::Text(mods) => {
                        Some(composer.console_edits(edge.key_code, mods).unwrap())
                    }
                    _ => None,
                })
                .flatten()
                .flatten()
                .collect::<Vec<_>>();
            assert_eq!(
                typed,
                [keyboard_text::Edit::Insert('Q')],
                "queued Caps: {queued_toggle}"
            );
        }
        assert_eq!(
            // SAFETY: restore the fixture's initial typing state for the next journey.
            unsafe {
                libc::ioctl(
                    libc::STDIN_FILENO,
                    0x4b65,
                    libc::c_ulong::from(original_locks & !6),
                )
            },
            0
        );
        // Control was already down on opening, Q was then pressed while
        // browsing, and both releases disappeared in a real kernel overrun.
        keyboard.emit(&[InputEvent::new(1, 29, 1)]).unwrap();
        reader = InputReader::open().unwrap();
        assert!(reader.devices[0].3.held.contains(29));
        let revision = reader.devices[0].1.cached_state().timestamp();
        let mut chord = super::IniChord::default();
        keyboard.emit(&[InputEvent::new(1, 16, 1)]).unwrap();
        let down = reader
            .poll()
            .into_iter()
            .find_map(|(k, _)| k.resolve(false))
            .unwrap();
        assert_eq!(
            down.kind,
            InputKind::Navigation(super::KeyEdge::Down(super::Action::Quit))
        );
        chord.intercept(super::KeyEdge::Down(super::Action::Quit));
        keyboard
            .emit(&[InputEvent::new(1, 16, 0), InputEvent::new(1, 29, 0)])
            .unwrap();
        for _ in 0..2048 {
            keyboard
                .emit(&[InputEvent::new(1, 25, 1), InputEvent::new(1, 25, 0)])
                .unwrap();
        }
        for _ in 0..32 {
            keyboard
                .emit(&[InputEvent::new(1, 25, 1), InputEvent::new(1, 25, 0)])
                .unwrap();
            let pending = reader.poll();
            if reader.take_device_loss() {
                chord.reset_for_device_loss();
            }
            for (key, _) in pending {
                if matches!(key, PendingInput::InputResync(_)) {
                    chord.reset_for_device_loss();
                    continue;
                }
                if let Some(InputKind::Navigation(edge)) = key.resolve(true).map(|k| k.kind) {
                    chord.intercept(edge);
                }
            }
            if reader.devices[0].1.cached_state().timestamp() != revision {
                break;
            }
        }
        assert_ne!(reader.devices[0].1.cached_state().timestamp(), revision);
        keyboard
            .emit(&[InputEvent::new(1, 16, 1), InputEvent::new(1, 16, 0)])
            .unwrap();
        let mut after_loss = String::new();
        for (key, _) in reader.poll() {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut after_loss, 20);
                    }
                }
            }
        }
        assert_eq!(
            (
                chord.intercept(super::KeyEdge::Down(super::Action::Up)),
                after_loss.as_str()
            ),
            (super::IniChordResult::Forward, "q"),
            "lost releases cannot leave an INI chord or suppress a new search character"
        );
        // Overrun the disposable evdev ring while Backspace is held in
        // browsing. A compensated down is state, not a press in the new field.
        let revision = reader.devices[0].1.cached_state().timestamp();
        keyboard.emit(&[InputEvent::new(1, 14, 1)]).unwrap();
        for _ in 0..2048 {
            keyboard
                .emit(&[InputEvent::new(1, 16, 1), InputEvent::new(1, 16, 0)])
                .unwrap();
        }
        for (key, _) in reader.poll() {
            let _ = key.resolve(false);
        }
        let mut phantom = false;
        for _ in 0..24 {
            keyboard
                .emit(&[InputEvent::new(1, 16, 1), InputEvent::new(1, 16, 0)])
                .unwrap();
            phantom |= reader
                .poll()
                .into_iter()
                .filter_map(|(key, _)| key.resolve(true))
                .any(|edge| edge.key_code == 14 && matches!(edge.kind, InputKind::Text(_)));
            if reader.devices[0].1.cached_state().timestamp() != revision {
                break;
            }
        }
        assert_ne!(
            reader.devices[0].1.cached_state().timestamp(),
            revision,
            "exercise a real kernel overrun and evdev resync"
        );
        keyboard
            .emit(&[InputEvent::new(1, 14, 2), InputEvent::new(1, 14, 0)])
            .unwrap();
        phantom |= reader
            .poll()
            .into_iter()
            .filter_map(|(key, _)| key.resolve(true))
            .any(|edge| edge.key_code == 14 && matches!(edge.kind, InputKind::Text(_)));
        assert!(
            !phantom,
            "a recovered Backspace must not start or repeat an edit"
        );
        keyboard
            .emit(&[InputEvent::new(1, 14, 1), InputEvent::new(1, 14, 0)])
            .unwrap();
        assert_eq!(
            reader
                .poll()
                .into_iter()
                .filter_map(|(k, _)| k.resolve(true))
                .filter(|e| e.key_code == 14 && matches!(e.kind, InputKind::Text(_)))
                .count(),
            1,
            "first real press after resync is accepted"
        );
        keyboard.emit(&[InputEvent::new(1, 14, 1)]).unwrap();
        for (key, _) in reader.poll() {
            let _ = key.resolve(false);
        }
        keyboard
            .emit(&[InputEvent::new(1, 14, 2), InputEvent::new(1, 14, 0)])
            .unwrap();
        assert!(!reader
            .poll()
            .into_iter()
            .filter_map(|(key, _)| key.resolve(true))
            .any(|edge| matches!(edge.kind, InputKind::Text(_))));
        // A fast Enter followed by Q reaches one poll. Enter opens the
        // editor; Q and its release must not subsequently act as Quit.
        keyboard
            .emit(&[(28, 1), (28, 0), (16, 1), (16, 0)].map(|(c, v)| InputEvent::new(1, c, v)))
            .unwrap();
        let mut editing = false;
        let mut text = String::new();
        for (key, _) in reader.poll() {
            let Some(edge) = key.resolve(editing) else {
                continue;
            };
            match edge.kind {
                InputKind::Navigation(super::KeyEdge::Down(super::Action::Accept)) => {
                    editing = true
                }
                InputKind::Navigation(super::KeyEdge::Up(super::Action::Accept)) => {}
                InputKind::Text(mods) => {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut text, 20);
                    }
                }
                _ => panic!("a queued letter leaked into navigation"),
            }
        }
        assert_eq!(text, "q");
        // No LED capability is advertised by this keyboard. The real VT
        // still applies Caps/Num Lock between text presses before the poll.
        for code in [16, 58, 16, 79, 69, 79] {
            keyboard
                .emit(&[InputEvent::new(1, code, 1), InputEvent::new(1, code, 0)])
                .unwrap();
        }
        let mut text = String::new();
        for (key, _) in reader.poll() {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut text, 20);
                    }
                }
            }
        }
        assert_eq!(text, "qQ1");
        // ESC = selects application keypad mode on the real VT. Ordinary
        // K_NUM now sends an application key instead of toggling Num Lock.
        keyboard
            .emit(&[InputEvent::new(1, 69, 1), InputEvent::new(1, 69, 0)])
            .unwrap();
        reader.poll();
        assert_eq!(keyboard_text::console_locks().unwrap() & 2, 0);
        vt.write_all(b"\x1b=").unwrap();
        for code in [69, 79, 69] {
            keyboard
                .emit(&[InputEvent::new(1, code, 1), InputEvent::new(1, code, 0)])
                .unwrap();
        }
        let mut edits = Vec::new();
        for (key, _) in reader.poll() {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    edits.extend(
                        composer
                            .console_edits(edge.key_code, mods)
                            .unwrap()
                            .into_iter()
                            .flatten(),
                    );
                }
            }
        }
        vt.write_all(b"\x1b>").unwrap();
        assert!(
            edits.is_empty(),
            "application Num Lock did not enable digit entry: {edits:?}"
        );
        // Exercise a real kernel keymap and accent table in this isolated VT.
        // KT_DEAD,2 is dead_circumflex; Space must emit its literal ASCII mark.
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct Binding {
            table: u8,
            code: u8,
            symbol: u16,
        }
        struct SavedBinding(Binding);
        impl SavedBinding {
            fn capture(code: u8) -> Self {
                Self::capture_at(0, code)
            }
            fn capture_at(table: u8, code: u8) -> Self {
                let mut entry = Binding {
                    table,
                    code,
                    symbol: 0,
                };
                // SAFETY: the ioctl initializes this one Linux kbentry.
                assert_eq!(
                    unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b46, &mut entry) },
                    0
                );
                Self(entry)
            }
            fn set(&self, symbol: u16) {
                let entry = Binding { symbol, ..self.0 };
                // SAFETY: the ioctl reads exactly this initialized kbentry.
                assert_eq!(
                    unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b47, &entry) },
                    0
                );
            }
        }
        impl Drop for SavedBinding {
            fn drop(&mut self) {
                // SAFETY: the original entry stays valid through this call.
                if unsafe { libc::ioctl(libc::STDIN_FILENO, 0x4b47, &self.0) } != 0 {
                    let e = std::io::Error::last_os_error();
                    if std::thread::panicking() {
                        eprintln!("failed to restore test key binding: {e}");
                    } else {
                        panic!("failed to restore test key binding: {e}");
                    }
                }
            }
        }
        let original = SavedBinding::capture(16).0.symbol;
        let interrupted = std::panic::catch_unwind(|| {
            let temporary = SavedBinding::capture(16);
            temporary.set(0x0402);
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(interrupted.is_err());
        assert_eq!(SavedBinding::capture(16).0.symbol, original);
        let binding = SavedBinding::capture(16);
        binding.set(0x0402);
        let mut type_key = |code, draft: &mut String| {
            keyboard
                .emit(&[InputEvent::new(1, code, 1), InputEvent::new(1, code, 0)])
                .unwrap();
            for (key, _) in reader.poll() {
                if let Some(edge) = key.resolve(true) {
                    if let InputKind::Text(mods) = edge.kind {
                        for edit in composer
                            .console_edits(edge.key_code, mods)
                            .unwrap()
                            .into_iter()
                            .flatten()
                        {
                            edit.apply(draft, 20);
                        }
                    }
                }
            }
        };
        let left_paren = SavedBinding::capture(179);
        let right_paren = SavedBinding::capture(180);
        let plus_minus = SavedBinding::capture(118);
        left_paren.set(0x0312);
        right_paren.set(0x0313);
        plus_minus.set(0x0311);
        let mut parens = String::new();
        type_key(179, &mut parens);
        type_key(180, &mut parens);
        type_key(118, &mut parens);
        assert_eq!(parens, "()?");
        drop((left_paren, right_paren, plus_minus));
        let mut literal = String::new();
        for code in [16, 57] {
            type_key(code, &mut literal);
        }
        let mut filtered = String::new();
        let mut observed = Vec::new();
        for symbol in [0x0402, 0x00e9, 0x0031] {
            binding.set(symbol);
            type_key(16, &mut filtered);
            observed.push(filtered.clone());
        }
        drop(binding);
        assert_eq!(literal, "^");
        assert_eq!(
            observed,
            ["", "^", "^1"],
            "filter the unsupported glyph, not the next printable key"
        );
        // The console has already seen a press which arrived after the
        // first evdev drain. Its earlier letter must keep its original case,
        // and subsequent input must see the actual Caps Lock transition once.
        let earlier = keyboard_text::console_locks().unwrap();
        keyboard
            .emit(&[InputEvent::new(1, 16, 1), InputEvent::new(1, 16, 0)])
            .unwrap();
        let mut first = reader.poll();
        keyboard
            .emit(&[InputEvent::new(1, 58, 1), InputEvent::new(1, 58, 0)])
            .unwrap();
        assert_eq!(keyboard_text::console_locks().unwrap(), earlier ^ 4);
        reader.finish_lock_batch(&mut first);
        assert_eq!(reader.last_locks, Some(earlier ^ 4));
        assert!(first
            .into_iter()
            .filter_map(|(k, _)| k.resolve(true))
            .any(|e| matches!(e.kind,InputKind::Text(m) if m.locks==Some(earlier))));
        reader.poll();
        assert_eq!(reader.last_locks, Some(earlier ^ 4));
        let remap = SavedBinding::capture(58);
        remap.set(0x0702); // K_CTRL at the physical Caps Lock position
        keyboard
            .emit(
                &[(58, 1), (16, 1), (16, 0), (58, 0), (16, 1), (16, 0)]
                    .map(|(c, v)| InputEvent::new(1, c, v)),
            )
            .unwrap();
        let mut controlled = String::new();
        for (key, _) in reader.poll() {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut controlled, 20);
                    }
                }
            }
        }
        drop(remap);
        assert_eq!(
            controlled, "q",
            "only the Q after releasing the remapped Control enters the draft"
        );
        let modifier = SavedBinding::capture(16);
        let shifted = SavedBinding::capture_at(1, 16);
        modifier.set(0x0700);
        shifted.set(0x0058);
        keyboard
            .emit(
                &[(16, 1), (16, 2), (25, 1), (25, 0), (16, 0)]
                    .map(|(c, v)| InputEvent::new(1, c, v)),
            )
            .unwrap();
        let remapped: Vec<_> = reader
            .poll()
            .into_iter()
            .filter_map(|(k, _)| {
                let e = k.resolve(true)?;
                if let InputKind::Text(m) = e.kind {
                    return Some(composer.console_edits(e.key_code, m).unwrap());
                }
                None
            })
            .flatten()
            .flatten()
            .collect();
        assert_eq!(
            remapped,
            [super::keyboard_text::Edit::Insert('P')],
            "the modifier itself is not text; its layer affects the next key"
        );
        drop((modifier, shifted));
        let modifier = SavedBinding::capture(16);
        let shifted = SavedBinding::capture_at(1, 16);
        modifier.set(0x0702); // Control only in the plain layer.
        shifted.set(0x0058);
        keyboard
            .emit(&[(42, 1), (16, 1), (42, 0)].map(|(c, v)| InputEvent::new(1, c, v)))
            .unwrap();
        reader = InputReader::open().unwrap();
        keyboard
            .emit(&[(25, 1), (25, 0), (16, 0)].map(|(c, v)| InputEvent::new(1, c, v)))
            .unwrap();
        let typed: Vec<_> = reader
            .poll()
            .into_iter()
            .filter_map(|(event, _)| {
                let edge = event.resolve(true)?;
                if let InputKind::Text(mods) = edge.kind {
                    return Some(composer.console_edits(edge.key_code, mods).unwrap());
                }
                None
            })
            .flatten()
            .flatten()
            .collect();
        assert_eq!(
            typed,
            [super::keyboard_text::Edit::Insert('p')],
            "Q was held as a letter across attach, not as a Control key"
        );
        drop((modifier, shifted));
        // A's first read is empty. B then receives Num Lock and Q, with
        // a real Caps Lock from A timestamped between the two. Model the
        // interval between device reads without changing either kernel queue.
        assert_eq!(keyboard_text::console_locks().unwrap() & 6, 0);
        let mut caps_keys = AttributeSet::<KeyCode>::new();
        caps_keys.insert(KeyCode(58));
        caps_keys.insert(KeyCode(16));
        caps_keys.insert(KeyCode(69));
        let mut caps_board = VirtualDevice::builder()
            .unwrap()
            .name("Degauss isolated Caps keyboard")
            .with_keys(&caps_keys)
            .unwrap()
            .build()
            .unwrap();
        expose(&mut caps_board);
        reader.refresh_devices();
        let a = reader
            .devices
            .iter()
            .position(|(_, d, _, _)| d.name() == Some("Degauss isolated Caps keyboard"))
            .unwrap();
        let stroke = |dev: &mut VirtualDevice, code| {
            dev.emit(&[InputEvent::new(1, code, 1), InputEvent::new(1, code, 0)])
                .unwrap();
        };
        for with_num in [true, false] {
            let already_drained = reader.devices.remove(a);
            if with_num {
                stroke(&mut keyboard, 69);
            }
            std::thread::sleep(Duration::from_millis(2));
            stroke(&mut caps_board, 58);
            std::thread::sleep(Duration::from_millis(2));
            stroke(&mut keyboard, 16);
            let mut interleaved = Vec::new();
            reader.drain_devices(&mut interleaved);
            reader.devices.insert(a, already_drained);
            reader.finish_lock_batch(&mut interleaved);
            let decoded: Vec<_> = interleaved
                .into_iter()
                .filter_map(|(key, _)| {
                    let edge = key.resolve(true)?;
                    if let InputKind::Text(mods) = edge.kind {
                        return Some(composer.console_edits(edge.key_code, mods).unwrap());
                    }
                    None
                })
                .flatten()
                .flatten()
                .collect();
            assert_eq!(decoded, [super::keyboard_text::Edit::Insert('Q')]);
            stroke(&mut caps_board, 58);
            if with_num {
                stroke(&mut keyboard, 69);
            }
            reader.poll();
            assert_eq!(keyboard_text::console_locks().unwrap() & 6, 0);
        }
        let already_drained = reader.devices.remove(a);
        stroke(&mut caps_board, 69);
        std::thread::sleep(Duration::from_millis(2));
        stroke(&mut keyboard, 79);
        let mut numeric = Vec::new();
        reader.drain_devices(&mut numeric);
        reader.devices.insert(a, already_drained);
        reader.finish_lock_batch(&mut numeric);
        let digits: Vec<_> = numeric
            .into_iter()
            .filter_map(|(k, _)| {
                let e = k.resolve(true)?;
                if let InputKind::Text(m) = e.kind {
                    return Some(composer.console_edits(e.key_code, m).unwrap());
                }
                None
            })
            .flatten()
            .flatten()
            .collect();
        assert_eq!(
            digits,
            [super::keyboard_text::Edit::Insert('1')],
            "Num Lock on A precedes a digit on B"
        );
        stroke(&mut caps_board, 69);
        reader.poll();
        drop(caps_board);
        reader.poll();
        drop(keyboard);
        reader.poll();
        assert!(reader.take_device_loss());
        assert!(reader.devices().is_empty());
        let mut keypad_keys = AttributeSet::<KeyCode>::new();
        for code in [69, 79, 80] {
            keypad_keys.insert(KeyCode(code));
        }
        let mut keypad = VirtualDevice::builder()
            .unwrap()
            .name("Degauss isolated numeric keypad")
            .with_keys(&keypad_keys)
            .unwrap()
            .build()
            .unwrap();
        expose(&mut keypad);
        assert_eq!(
            InputReader::open().unwrap().devices().len(),
            1,
            "a numeric-only keypad is admitted at startup"
        );
        assert_eq!(keyboard_text::console_locks().unwrap() & 2, 0);
        stroke(&mut keypad, 69);
        assert_eq!(keyboard_text::console_locks().unwrap() & 2, 2);
        reader.last_scan = Instant::now() - INPUT_SCAN_INTERVAL;
        reader.poll();
        assert_eq!(
            reader.devices().len(),
            1,
            "the same keypad is admitted on hotplug"
        );
        stroke(&mut keypad, 79);
        let hotplug_digit: Vec<_> = reader
            .poll()
            .into_iter()
            .filter_map(|(key, _)| {
                let edge = key.resolve(true)?;
                match edge.kind {
                    InputKind::Text(mods) => {
                        Some(composer.console_edits(edge.key_code, mods).unwrap())
                    }
                    _ => None,
                }
            })
            .flatten()
            .flatten()
            .collect();
        assert_eq!(
            hotplug_digit,
            [super::keyboard_text::Edit::Insert('1')],
            "a Num Lock press before the new descriptor opens is already active"
        );
        stroke(&mut keypad, 69);
        reader.poll();
        assert_eq!(keyboard_text::console_locks().unwrap() & 2, 0);
        let opened = SystemTime::now();
        for code in [69, 79] {
            keypad
                .emit(&[InputEvent::new(1, code, 1), InputEvent::new(1, code, 0)])
                .unwrap();
        }
        let mut first = Vec::new();
        // As at start-up, the VT now reflects the queued Num Lock press.
        // Do not put the observed new flag into the baseline and replay it.
        reader.finish_open(Some(opened));
        reader.drain_devices(&mut first);
        // Model a backward wall-clock step without changing the guest or host clock.
        for (_, stamp) in &mut first {
            *stamp += Duration::from_secs(5);
        }
        // A second digit can arrive between the evdev read and the VT
        // flags observation. It does not undo the earlier Num Lock press.
        keypad
            .emit(&[InputEvent::new(1, 80, 1), InputEvent::new(1, 80, 0)])
            .unwrap();
        reader.finish_lock_batch(&mut first);
        let mut number = String::new();
        for (key, _) in first.into_iter().chain(reader.poll()) {
            if let Some(edge) = key.resolve(true) {
                if let InputKind::Text(mods) = edge.kind {
                    for edit in composer
                        .console_edits(edge.key_code, mods)
                        .unwrap()
                        .into_iter()
                        .flatten()
                    {
                        edit.apply(&mut number, 20);
                    }
                }
            }
        }
        assert_eq!(number, "12");
        super::clear_frontend_terminal_input().unwrap();
        // Exercise the production claim/release on a real VT. Never replace
        // an existing fd in the main input test (only in its new child).
        use std::os::{fd::AsRawFd, unix::process::CommandExt};
        let temp = std::env::temp_dir();
        std::fs::create_dir_all(&temp).unwrap();
        let path = temp.join(format!("degauss-tty-test-{}", std::process::id()));
        let marker = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        let fd = marker.as_raw_fd();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "input::linux::isolated_keyboard_hotplug_to_console_text",
                "--exact",
                "--ignored",
            ])
            .env("DEGAUSS_ISOLATED_TERM_PROBE", "1")
            .env("DEGAUSS_TTY_NOTICE_PARENT", std::process::id().to_string());
        // SAFETY: only async-signal-safe descriptor operations before exec.
        unsafe {
            child.pre_exec(move || {
                if libc::dup2(fd, 3) < 0 || libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        assert!(child.status().unwrap().success());
        use std::os::unix::{fs::FileExt, process::ExitStatusExt};
        marker.set_len(0).unwrap();
        child
            .process_group(0)
            .env("DEGAUSS_ISOLATED_TERM_PROBE", "sigint");
        assert_eq!(child.status().unwrap().signal(), Some(libc::SIGINT));
        let mut released = [0];
        marker.read_exact_at(&mut released, 0).unwrap();
        assert_eq!(
            released, *b"0",
            "the signal handler itself flushed and released the terminal"
        );
    }

    /// The terminal settings as they were before Degauss touched them.
    /// Kept globally as well as in the guard because the release build
    /// aborts on panic, which skips destructors: the panic hook restores
    /// the console through this.
    struct OriginalTerminal {
        fd: i32,
        mode: libc::termios,
        notice: Option<i32>,
    }
    static ORIGINAL: std::sync::Mutex<Option<OriginalTerminal>> = std::sync::Mutex::new(None);

    fn launcher_notice() -> std::io::Result<Option<i32>> {
        // Descendants and independent launches do not own their parent's notice.
        if std::env::var(super::TTY_NOTICE_PARENT).ok().as_deref()
            != Some(unsafe { libc::getppid() }.to_string().as_str())
        {
            return Ok(None);
        }
        // SAFETY: fstat writes a valid stat into initialized storage.
        let mut found: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(3, &mut found) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if found.st_mode & libc::S_IFMT != libc::S_IFREG
            || found.st_nlink != 0
            || found.st_uid != unsafe { libc::geteuid() }
        {
            return Err(std::io::Error::other(
                "launcher notice is not a private unlinked regular file",
            ));
        }
        if unsafe { libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Some(3))
    }

    fn notify_launcher(fd: Option<i32>, owned: bool) -> std::io::Result<()> {
        if let Some(fd) = fd {
            let byte = if owned { b'1' } else { b'0' };
            // SAFETY: write one byte without changing either reader's offset.
            match unsafe { libc::pwrite(fd, (&byte as *const u8).cast(), 1, 0) } {
                1 => (),
                -1 => return Err(std::io::Error::last_os_error()),
                _ => return Err(std::io::ErrorKind::WriteZero.into()),
            }
        }
        Ok(())
    }

    /// Put the console back. Safe to call more than once, and from a panic
    /// hook. Never fails loudly: it runs while something else is already
    /// going wrong.
    pub fn restore_terminal() {
        let Ok(mut slot) = ORIGINAL.lock() else {
            return;
        };
        if let Some(original) = slot.take() {
            // SAFETY: restoring settings captured from this same descriptor.
            unsafe {
                let restored = libc::tcsetattr(original.fd, libc::TCSANOW, &original.mode) == 0;
                let cleared = libc::tcflush(original.fd, libc::TCIFLUSH) == 0;
                if restored && cleared && notify_launcher(original.notice, false).is_err() {
                    const MESSAGE: &[u8] = b"Degauss could not release its terminal notice.\n";
                    libc::write(libc::STDERR_FILENO, MESSAGE.as_ptr().cast(), MESSAGE.len());
                }
            }
        }
    }

    // Console ioctls, from linux/kd.h.
    const KDGETMODE: libc::Ioctl = 0x4B3B;
    const KDSETMODE: libc::Ioctl = 0x4B3A;
    const KD_TEXT: libc::c_int = 0x00;
    const KD_GRAPHICS: libc::c_int = 0x01;

    /// The console mode as found, for the same reason as [`ORIGINAL`].
    static ORIGINAL_KD: std::sync::Mutex<Option<(i32, libc::c_int)>> = std::sync::Mutex::new(None);

    /// Put the console back into text mode. Safe to call repeatedly and from
    /// a panic hook.
    pub fn restore_console() {
        let Ok(mut slot) = ORIGINAL_KD.lock() else {
            return;
        };
        if let Some((fd, mode)) = slot.take() {
            // The cursor comes back with the text mode it belongs to.
            hide_cursor(fd, false);
            // SAFETY: restoring a mode read from this same descriptor.
            unsafe {
                libc::ioctl(fd, KDSETMODE, mode);
                libc::close(fd);
            }
        }
    }

    /// Restore the console on the signals that end a process without
    /// unwinding.
    ///
    /// A destructor does not run for SIGTERM or SIGHUP, and the panic hook
    /// does not either, so without this a terminated Degauss leaves the
    /// terminal raw and the console in graphics mode: a black screen with no
    /// echo, which reads as a broken machine. The handler puts both back and
    /// then dies of the original signal, so the exit status still says what
    /// happened.
    pub fn install_signal_handlers() {
        extern "C" fn on_signal(sig: libc::c_int) {
            restore_terminal();
            restore_console();
            // SAFETY: restoring the default action and re-raising is the
            // documented way to die of the signal that arrived.
            unsafe {
                libc::signal(sig, libc::SIG_DFL);
                libc::raise(sig);
            }
        }
        for sig in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            // SAFETY: registering a handler for a signal this process owns.
            unsafe {
                libc::signal(
                    sig,
                    on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t,
                );
            }
        }
    }

    /// Stops the kernel's virtual terminal from drawing on the framebuffer
    /// while Degauss owns it.
    ///
    /// Without this, fbcon keeps painting a blinking block cursor on top of
    /// the rendered frame. Putting the terminal in graphics mode makes it
    /// stand back. On MiSTer's framebuffer driver this does not blank or
    /// clear anything: fbcon skips its blank path once the mode is no longer
    /// text.
    ///
    /// Leaving a console in graphics mode would give the user a black
    /// terminal, so it is restored on drop, on panic and on error.
    pub struct ConsoleGuard {
        active: bool,
    }

    /// True when this process is attached to a Linux virtual console rather
    /// than, say, an SSH session.
    ///
    /// This matters: taking the console into graphics mode blanks whatever
    /// the television is showing. Doing that from an SSH login would black
    /// out the screen of someone who is not even looking at a terminal, and
    /// they would have no way to interact with Degauss because MiSTer
    /// still holds the input devices in that situation.
    fn on_virtual_console() -> bool {
        // SAFETY: ttyname returns a pointer to a static buffer or null.
        let name = unsafe { libc::ttyname(libc::STDIN_FILENO) };
        if name.is_null() {
            return false;
        }
        // SAFETY: ttyname returned a NUL-terminated string.
        let name = unsafe { std::ffi::CStr::from_ptr(name) };
        let Ok(name) = name.to_str() else {
            return false;
        };
        name.strip_prefix("/dev/tty")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    }

    impl ConsoleGuard {
        /// Take the current terminal into graphics mode. A failure here is
        /// reported, not fatal: Degauss still renders, with a cursor
        /// blinking over it.
        pub fn acquire() -> std::result::Result<Self, String> {
            if !on_virtual_console() {
                return Err(
                    "not attached to a virtual console, so the screen was left alone \
                     (run this from the Scripts menu, not over SSH)"
                        .to_string(),
                );
            }

            // /dev/tty0 is whichever terminal is in front, which is the one
            // MiSTer switched to before running the script.
            let path = c"/dev/tty0";
            // SAFETY: opening a device by a NUL-terminated literal path.
            let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR) };
            if fd < 0 {
                return Err(format!(
                    "cannot open /dev/tty0: {}",
                    std::io::Error::last_os_error()
                ));
            }

            let mut previous: libc::c_int = KD_TEXT;
            // SAFETY: fd is open; the ioctl writes one int through this pointer.
            if unsafe { libc::ioctl(fd, KDGETMODE, &mut previous) } != 0 {
                let err = std::io::Error::last_os_error();
                // SAFETY: closing the descriptor we just opened.
                unsafe { libc::close(fd) };
                return Err(format!("cannot read console mode: {err}"));
            }

            // SAFETY: fd is an open terminal descriptor.
            if unsafe { libc::ioctl(fd, KDSETMODE, KD_GRAPHICS) } != 0 {
                let err = std::io::Error::last_os_error();
                // SAFETY: closing the descriptor we just opened.
                unsafe { libc::close(fd) };
                return Err(format!("cannot switch console to graphics mode: {err}"));
            }

            if let Ok(mut slot) = ORIGINAL_KD.lock() {
                *slot = Some((fd, previous));
            }

            // Belt and braces. Graphics mode is meant to stop the terminal
            // drawing, and on some kernels the block cursor keeps blinking
            // through it anyway: a black square in the corner that vanishes
            // whenever the screen is redrawn over it and comes back a moment
            // later. Ask for it to be hidden as well.
            hide_cursor(fd, true);

            Ok(ConsoleGuard { active: true })
        }

        pub fn restore(&mut self) {
            if !self.active {
                return;
            }
            self.active = false;
            restore_console();
        }
    }

    impl Drop for ConsoleGuard {
        fn drop(&mut self) {
            self.restore();
        }
    }

    /// Show or hide the terminal's own cursor.
    ///
    /// Ignores failure on purpose: this is a nicety on top of graphics mode,
    /// and a terminal that will not take the escape is not a reason to stop.
    fn hide_cursor(fd: libc::c_int, hide: bool) {
        let sequence: &[u8] = if hide { b"\x1b[?25l" } else { b"\x1b[?25h" };
        // SAFETY: fd is an open terminal descriptor and the slice is valid
        // for the length given.
        unsafe {
            libc::write(fd, sequence.as_ptr() as *const libc::c_void, sequence.len());
        }
    }

    /// Puts the console into a quiet mode for the duration of Degauss:
    /// no echo, no line buffering, so keystrokes do not print over the UI
    /// and do not queue up for the shell.
    ///
    /// Drop, the panic hook and the signal handlers restore the prior mode.
    /// The launcher can recover it when a signal cannot run a handler.
    pub struct TerminalGuard {
        active: bool,
    }

    impl TerminalGuard {
        pub fn acquire() -> Result<Self> {
            let fd = libc::STDIN_FILENO;
            let notice = launcher_notice()
                .map_err(|e| DegaussError::io("opening launcher terminal notice", "fd 3", e))?;
            // SAFETY: zeroed termios is a valid value to fill in via ioctl.
            let mut original: libc::termios = unsafe { std::mem::zeroed() };
            // SAFETY: fd is a valid descriptor, pointer is correctly typed.
            if unsafe { libc::tcgetattr(fd, &mut original) } != 0 {
                return Err(DegaussError::io(
                    "reading terminal settings",
                    "/dev/stdin",
                    std::io::Error::last_os_error(),
                ));
            }

            let mut raw = original;
            raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG);
            raw.c_cc[libc::VMIN] = 0;
            raw.c_cc[libc::VTIME] = 0;
            if let Ok(mut slot) = ORIGINAL.lock() {
                *slot = Some(OriginalTerminal {
                    fd,
                    mode: original,
                    notice,
                });
            }
            let guard = TerminalGuard { active: true };
            // Make the recovery notice visible before changing any terminal
            // settings, so an uncatchable signal cannot strand the tty.
            notify_launcher(notice, true)
                .map_err(|e| DegaussError::io("claiming launcher terminal notice", "fd 3", e))?;
            // SAFETY: raw is a fully initialised termios for this fd.
            if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
                return Err(DegaussError::io(
                    "setting terminal to quiet mode",
                    "/dev/stdin",
                    std::io::Error::last_os_error(),
                ));
            }
            Ok(guard)
        }

        /// Put the terminal back exactly as it was found, discarding
        /// anything typed while Degauss was drawing so it is not replayed
        /// into the shell afterwards.
        pub fn restore(&mut self) {
            if !self.active {
                return;
            }
            self.active = false;
            restore_terminal();
        }
    }

    impl Drop for TerminalGuard {
        fn drop(&mut self) {
            self.restore();
        }
    }
}

#[cfg(not(target_os = "linux"))]
#[allow(unused_imports)]
pub use elsewhere::{
    install_signal_handlers, restore_console, restore_terminal, ConsoleGuard, InputReader,
    TerminalGuard,
};

/// On a development machine there is no evdev and no console to protect.
/// These stubs exist so the rest of Degauss compiles and can be tested
/// without a MiSTer attached; nothing calls them there, which is the point.
#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
mod elsewhere {
    use std::path::PathBuf;
    use std::time::SystemTime;

    use super::PendingInput;
    use crate::error::Result;

    #[derive(Debug, Clone)]
    pub struct DeviceSummary {
        pub path: PathBuf,
        pub name: String,
        pub is_mister_virtual: bool,
    }

    pub struct InputReader;

    impl InputReader {
        pub fn open() -> Result<Self> {
            Ok(InputReader)
        }
        pub fn devices(&self) -> &[DeviceSummary] {
            &[]
        }
        pub fn has_mister_virtual(&self) -> bool {
            false
        }
        pub fn poll(&mut self) -> Vec<(PendingInput, SystemTime)> {
            Vec::new()
        }
        pub fn take_device_loss(&mut self) -> bool {
            false
        }
    }

    pub struct TerminalGuard;

    impl TerminalGuard {
        pub fn acquire() -> Result<Self> {
            Ok(TerminalGuard)
        }
        pub fn restore(&mut self) {}
    }

    pub fn restore_terminal() {}

    pub fn install_signal_handlers() {}

    pub struct ConsoleGuard;

    impl ConsoleGuard {
        pub fn acquire() -> std::result::Result<Self, String> {
            Ok(ConsoleGuard)
        }
        pub fn restore(&mut self) {}
    }

    pub fn restore_console() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_device_reconciliation_adds_and_removes_each_path_once() {
        let existing = [
            PathBuf::from("/dev/input/event0"),
            PathBuf::from("/dev/input/event2"),
        ];
        let discovered = [
            PathBuf::from("/dev/input/event0"),
            PathBuf::from("/dev/input/event1"),
            PathBuf::from("/dev/input/event1"),
        ];

        let mut missing_scans = BTreeMap::new();
        let (added, removed) = input_path_changes(&existing, &discovered, &mut missing_scans);

        assert_eq!(added, [PathBuf::from("/dev/input/event1")]);
        assert!(removed.is_empty());

        let existing = [
            PathBuf::from("/dev/input/event0"),
            PathBuf::from("/dev/input/event1"),
            PathBuf::from("/dev/input/event2"),
        ];
        let (added, removed) = input_path_changes(&existing, &discovered, &mut missing_scans);
        assert!(added.is_empty());
        assert_eq!(removed, [PathBuf::from("/dev/input/event2")]);
    }

    #[test]
    fn one_omitted_scan_does_not_drop_an_open_input_device() {
        let path = PathBuf::from("/dev/input/event2");
        let mut missing_scans = BTreeMap::new();

        let (_, removed) = input_path_changes(std::slice::from_ref(&path), &[], &mut missing_scans);
        assert!(removed.is_empty());
        let (_, removed) = input_path_changes(
            std::slice::from_ref(&path),
            std::slice::from_ref(&path),
            &mut missing_scans,
        );
        assert!(removed.is_empty());
        let (_, removed) = input_path_changes(std::slice::from_ref(&path), &[], &mut missing_scans);
        assert!(removed.is_empty());
    }

    fn shortcuts(entries: &[(HoldButton, HoldShortcut)]) -> [Option<HoldShortcut>; 4] {
        let mut shortcuts = [None; 4];
        for (button, shortcut) in entries {
            shortcuts[button.index()] = Some(*shortcut);
        }
        shortcuts
    }

    #[test]
    fn a_remapped_modifier_keeps_the_navigation_release_that_owns_its_press() {
        let route = Rc::new(KeyboardRoute::default());
        let key = |value, field| {
            PendingInput::Keyboard {
                route: Rc::clone(&route),
                code: 16,
                value,
                may_type: false,
                modifiers: keyboard_text::Modifiers::default(),
                node: Some(3),
            }
            .resolve_in(field)
            .map(|k| k.kind)
        };
        assert_eq!(
            key(1, None),
            Some(InputKind::Navigation(KeyEdge::Down(Action::Quit)))
        );
        assert_eq!(
            key(0, Some(1)),
            Some(InputKind::Navigation(KeyEdge::Up(Action::Quit)))
        );
        assert_eq!(key(1, Some(1)), None);
        assert_eq!(key(2, Some(1)), None);
        assert_eq!(key(0, None), None);
    }

    #[test]
    fn recovering_a_keyboard_does_not_stop_a_controller_hold() {
        let now = Instant::now();
        let mut repeater = Repeater::new(RepeatConfig::default());
        assert_eq!(
            repeater.press_with_button(Action::Down, None, Some(9), now),
            Some(Action::Down)
        );
        assert_eq!(
            repeater.press_with_button(Action::Up, None, Some(3), now),
            Some(Action::Up)
        );
        repeater.clear_source(3);
        assert_eq!(
            repeater.release_with_button(Action::Down, None, Some(3), now),
            None
        );
        assert_eq!(
            repeater.tick(now + Duration::from_millis(300)),
            [Action::Down]
        );
        assert_eq!(
            repeater.release_with_button(Action::Down, None, Some(9), now),
            None
        );
        assert!(repeater.tick(now + Duration::from_millis(400)).is_empty());
    }

    #[test]
    fn only_keys_after_a_recovery_see_a_caps_toggle_lost_to_the_overrun() {
        let stamp = SystemTime::UNIX_EPOCH;
        let key = || {
            (
                PendingInput::Keyboard {
                    route: Rc::default(),
                    code: 16,
                    value: 1,
                    may_type: true,
                    modifiers: keyboard_text::Modifiers::default(),
                    node: Some(3),
                },
                stamp,
            )
        };
        let marker = || (PendingInput::InputResync(Some(3)), stamp);
        let toggle = (
            PendingInput::Lock {
                bit: 4,
                value: None,
                node: Some(3),
            },
            stamp,
        );
        let locks = |(event, _): (PendingInput, SystemTime)| match event {
            PendingInput::Keyboard { modifiers, .. } => modifiers.locks,
            _ => None,
        };

        let mut events = [key(), marker(), key()];
        assert_eq!(freeze_keyboard_locks(&mut events, 0, 4, false), 4);
        assert_eq!(
            events.into_iter().filter_map(locks).collect::<Vec<_>>(),
            [0, 4]
        );

        let mut events = [key(), marker(), key(), toggle, key()];
        assert_eq!(freeze_keyboard_locks(&mut events, 0, 0, false), 0);
        assert_eq!(
            events.into_iter().filter_map(locks).collect::<Vec<_>>(),
            [0, 4, 0]
        );

        let num_toggle = (
            PendingInput::Lock {
                bit: 2,
                value: None,
                node: Some(3),
            },
            stamp,
        );
        let mut events = [key(), marker(), key(), num_toggle, key()];
        assert_eq!(freeze_keyboard_locks(&mut events, 0, 0, false), 0);
        assert_eq!(
            events.into_iter().filter_map(locks).collect::<Vec<_>>(),
            [0, 2, 0],
            "a lost Num Lock activation is visible only past recovery; bare Num still toggles once"
        );
    }

    #[test]
    fn a_translated_duplicate_release_ends_the_hold_on_its_original_device() {
        let start = Instant::now();
        let at = SystemTime::UNIX_EPOCH;
        let keyboard = Some(3);
        let virtual_pad = Some(9);
        for (order, overrun) in [
            (&[keyboard, virtual_pad][..], false),
            (&[virtual_pad, keyboard][..], false),
            (&[virtual_pad][..], true),
        ] {
            let mut repeater = Repeater::new(RepeatConfig::default());
            let mut guard = DuplicateGuard::new();
            let down = KeyEdge::Down(Action::Down);
            let up = KeyEdge::Up(Action::Down);
            assert_eq!(guard.admit_from(down, None, at, virtual_pad), Some(down));
            assert_eq!(
                repeater.press_with_button(Action::Down, None, virtual_pad, start),
                Some(Action::Down)
            );
            assert!(guard
                .admit_from(down, None, at + Duration::from_millis(2), keyboard)
                .is_none());
            if overrun {
                guard.clear_source(3);
                repeater.clear_source(3);
                assert_eq!(
                    repeater.tick(start + Duration::from_millis(225)),
                    [Action::Down]
                );
            }
            for &source in order {
                let released = guard.admit_from(up, None, at + Duration::from_millis(300), source);
                assert_eq!(released, (source == virtual_pad).then_some(up));
                if released.is_some() {
                    assert_eq!(
                        repeater.release_with_button(
                            Action::Down,
                            None,
                            source,
                            start + Duration::from_millis(300)
                        ),
                        None
                    );
                }
            }
            assert!(repeater.tick(start + Duration::from_millis(350)).is_empty());
            // A later genuine controller press and release still go through.
            assert_eq!(
                guard.admit_from(down, None, at + Duration::from_millis(410), virtual_pad),
                Some(down)
            );
            assert_eq!(
                guard.admit_from(up, None, at + Duration::from_millis(480), virtual_pad),
                Some(up)
            );
        }
    }

    #[test]
    fn first_press_after_recovering_a_keyboard_is_not_a_duplicate_of_its_lost_press() {
        let mut guard = DuplicateGuard::new();
        let at = SystemTime::UNIX_EPOCH;
        let down = KeyEdge::Down(Action::Down);
        assert_eq!(guard.admit_from(down, None, at, Some(3)), Some(down));
        guard.clear_source(3);
        assert_eq!(
            guard.admit_from(down, None, at + Duration::from_millis(4), Some(3)),
            Some(down)
        );
    }

    #[test]
    fn queued_letters_use_the_lock_state_before_and_after_the_console_toggles() {
        let stamp = SystemTime::UNIX_EPOCH;
        let route = Rc::new(KeyboardRoute::default());
        let key = || {
            (
                PendingInput::Keyboard {
                    route: Rc::clone(&route),
                    code: 16,
                    value: 1,
                    may_type: true,
                    modifiers: keyboard_text::Modifiers::default(),
                    node: Some(3),
                },
                stamp,
            )
        };
        let toggle = || {
            (
                PendingInput::Lock {
                    bit: 4,
                    value: None,
                    node: Some(3),
                },
                stamp,
            )
        };
        let led = |value| {
            (
                PendingInput::Lock {
                    bit: 4,
                    value: Some(value),
                    node: Some(3),
                },
                stamp,
            )
        };
        let mut late = [key()];
        freeze_keyboard_locks(&mut late, 0, 4, false);
        assert!(
            matches!(late.into_iter().next().unwrap().0.resolve(true).unwrap().kind,
                         InputKind::Text(mods) if mods.locks==Some(0)),
            "a lock transition absent from this batch cannot precede a drained letter"
        );
        let mut after_attach = key();
        let opened = stamp + Duration::from_millis(1);
        after_attach.1 = opened + Duration::from_millis(1);
        let mut across_attachment = [key(), after_attach];
        let end = freeze_keyboard_locks(&mut across_attachment, 0, 4, false);
        assert_eq!(
            place_attachment_locks(&mut across_attachment, end, opened, 4),
            4
        );
        assert_eq!(
            across_attachment.iter().map(|(event, _)| match event {
                PendingInput::Keyboard { modifiers, .. } => modifiers.locks.unwrap(),
                _ => unreachable!(),
            }).collect::<Vec<_>>(),
            [0, 4],
            "a key queued while a second keyboard was still attaching keeps the earlier Caps Lock flag"
        );
        let mut external_lamp = [(PendingInput::NumLamp(true, Some(3)), stamp), key()];
        freeze_keyboard_locks(&mut external_lamp, 0, 0, false);
        assert!(
            external_lamp
                .into_iter()
                .filter_map(|(k, _)| k.resolve(true))
                .all(|e| matches!(e.kind,InputKind::Text(m) if m.locks==Some(0))),
            "a forced lamp alone is not logical Num Lock"
        );
        let mut contradicted_lamp = [
            (PendingInput::KeypadNum(Some(3)), stamp),
            (PendingInput::NumLamp(true, Some(3)), stamp),
            key(),
        ];
        freeze_keyboard_locks(&mut contradicted_lamp, 0, 0, false);
        assert!(
            matches!(
                contradicted_lamp.into_iter().last().unwrap().0.resolve(true).unwrap().kind,
                InputKind::Text(m) if m.locks == Some(0)
            ),
            "a lamp cannot confirm an application-mode key if it contradicts the logical end state"
        );
        let mut verified_num = [
            (PendingInput::KeypadNum(Some(3)), stamp),
            (PendingInput::NumLamp(true, Some(3)), stamp),
            key(),
            (PendingInput::KeypadNum(Some(3)), stamp),
            (PendingInput::NumLamp(false, Some(3)), stamp),
            key(),
        ];
        freeze_keyboard_locks(&mut verified_num, 0, 0, false);
        assert_eq!(
            verified_num
                .into_iter()
                .filter_map(|(k, _)| match k.resolve(true)?.kind {
                    InputKind::Text(m) => m.locks,
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [2, 0]
        );
        let mut events = [
            key(),
            toggle(),
            led(true),
            key(),
            toggle(),
            led(false),
            key(),
        ];
        freeze_keyboard_locks(&mut events, 2, 2, false);
        let locks: Vec<_> = events
            .into_iter()
            .filter_map(|(k, _)| match k.resolve(true)?.kind {
                InputKind::Text(mods) => mods.locks,
                _ => None,
            })
            .collect();
        assert_eq!(
            locks,
            [2, 6, 2],
            "duplicate per-device LED reports do not double-toggle"
        );
        let num = || (PendingInput::KeypadNum(Some(3)), stamp);
        let mut events = [key(), num(), key(), num(), key()];
        freeze_keyboard_locks(&mut events, 0, 0, false);
        assert!(
            events
                .into_iter()
                .filter_map(|(k, _)| k.resolve(true))
                .all(|e| matches!(e.kind,InputKind::Text(mods) if mods.locks==Some(0))),
            "an application-mode Num Lock key must not fabricate a VT state change"
        );
        // On a keyboard with no LEDs the first sample can still prove the
        // numeric mode, even when a second K_NUM makes the last sample equal
        // to the initial one. The intervening keypad press remains a digit.
        let intermediate = observed_numeric_keypad(&[num()], &[num()], 0, 2);
        assert!(intermediate);
        let mut events = [num(), key(), num(), key()];
        assert_eq!(freeze_keyboard_locks(&mut events, 0, 0, intermediate), 0);
        assert_eq!(
            events
                .into_iter()
                .filter_map(|(key, _)| match key.resolve(true)?.kind {
                    InputKind::Text(mods) => mods.locks,
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [2, 0],
        );
        let bare = || {
            (
                PendingInput::Lock {
                    bit: 2,
                    value: None,
                    node: Some(3),
                },
                stamp,
            )
        };
        assert!(
            !observed_numeric_keypad(&[num()], &[bare(), bare(), num()], 0, 2),
            "an unread bare Num transition can explain the intermediate observation"
        );
        let mut events = [key(), bare(), key(), bare(), key()];
        freeze_keyboard_locks(&mut events, 0, 0, false);
        assert_eq!(
            events
                .into_iter()
                .filter_map(|(key, _)| match key.resolve(true)?.kind {
                    InputKind::Text(mods) => mods.locks,
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [0, 2, 0],
            "bare Num Lock always toggles"
        );
    }

    #[test]
    fn text_shortcuts_stay_with_the_press_that_started_them() {
        let route = KeyboardRoute::default();
        let kind = |code, value, typing: bool, controller| {
            route
                .event(
                    code,
                    value,
                    typing.then_some(0),
                    controller,
                    keyboard_text::Modifiers::default(),
                    Some(3),
                )
                .map(|event| event.kind)
        };
        for (code, action) in [
            (16, Action::Quit),
            (25, Action::CyclePresent),
            (57, Action::Menu),
        ] {
            assert!(matches!(
                kind(code, 1, true, false),
                Some(InputKind::Text(_))
            ));
            assert!(matches!(
                kind(code, 2, true, false),
                Some(InputKind::Text(_))
            ));
            assert_eq!(kind(code, 0, false, false), None);
            assert_eq!(
                kind(code, 1, false, false),
                Some(InputKind::Navigation(KeyEdge::Down(action)))
            );
            assert_eq!(kind(code, 2, true, false), None);
            assert_eq!(
                kind(code, 0, true, false),
                Some(InputKind::Navigation(KeyEdge::Up(action)))
            );
            assert_eq!(
                kind(code, 1, true, true),
                Some(InputKind::Navigation(KeyEdge::Down(action)))
            );
            assert_eq!(
                kind(code, 0, true, true),
                Some(InputKind::Navigation(KeyEdge::Up(action)))
            );
        }
        for code in [14, 30] {
            let _ = kind(code, 1, false, false);
            assert_eq!(
                kind(code, 2, true, false),
                None,
                "a held key must not edit a newly opened field"
            );
            let _ = kind(code, 0, true, false);
            assert!(matches!(
                kind(code, 1, true, false),
                Some(InputKind::Text(_))
            ));
            assert!(matches!(
                kind(code, 2, true, false),
                Some(InputKind::Text(_))
            ));
            assert_eq!(kind(code, 0, true, false), None);
        }
        assert_eq!(
            kind(14, 2, true, false),
            None,
            "a Backspace repeat after release is not a new press"
        );
        assert_eq!(
            kind(28, 1, true, false),
            Some(InputKind::Navigation(KeyEdge::Down(Action::Accept)))
        );
        assert_eq!(
            kind(103, 1, true, false),
            Some(InputKind::Navigation(KeyEdge::Down(Action::Up)))
        );
    }

    #[test]
    fn controller_face_button_swaps_are_independent_and_keyboard_is_unchanged() {
        let ab = ControllerMapping::new(true, false);
        assert_eq!(device_action(ab, Action::Accept, true).0, Action::Quit);
        assert_eq!(device_action(ab, Action::Quit, true).0, Action::Accept);
        assert_eq!(device_action(ab, Action::Context, true).0, Action::Context);
        assert_eq!(device_action(ab, Action::Accept, false).0, Action::Accept);

        let xy = ControllerMapping::new(false, true);
        assert_eq!(device_action(xy, Action::Context, true).0, Action::Menu);
        assert_eq!(device_action(xy, Action::Menu, true).0, Action::Context);
        assert_eq!(device_action(xy, Action::Quit, true).0, Action::Quit);

        let both = ControllerMapping::new(true, true);
        assert_eq!(device_action(both, Action::Accept, true).0, Action::Quit);
        assert_eq!(device_action(both, Action::Menu, true).0, Action::Context);
        assert_eq!(both.map_action(Action::Down), Action::Down);
        assert_eq!(
            ControllerMapping::default().map_action(Action::Menu),
            Action::Menu
        );
    }

    #[test]
    fn controller_hints_swap_only_standalone_button_tokens() {
        let mapping = ControllerMapping::new(true, true);
        assert_eq!(
            mapping.map_hint("A Open   B Back   X Actions   Y Menu"),
            "B Open   A Back   Y Actions   X Menu"
        );
        assert_eq!(mapping.map_hint("B/X Actions"), "A/Y Actions");
        assert_eq!(
            mapping.map_hint("Arcade BOX XYLOPHONE"),
            "Arcade BOX XYLOPHONE",
            "ordinary words are not button tokens"
        );
        assert_eq!(
            ControllerMapping::default().map_hint("A Open   B Back"),
            "A Open   B Back"
        );
    }

    #[test]
    fn duplicate_guard_keeps_distinct_physical_buttons_independent() {
        let mut guard = DuplicateGuard::new();
        let at = SystemTime::UNIX_EPOCH;
        let keyboard = Some(HoldButton::A);
        let swapped_controller = Some(HoldButton::B);
        assert_eq!(
            guard.admit(KeyEdge::Down(Action::Accept), keyboard, at),
            Some(KeyEdge::Down(Action::Accept))
        );
        assert_eq!(
            guard.admit(
                KeyEdge::Down(Action::Accept),
                swapped_controller,
                at + Duration::from_millis(5),
            ),
            Some(KeyEdge::Down(Action::Accept))
        );
        assert_eq!(
            guard.admit(
                KeyEdge::Up(Action::Accept),
                keyboard,
                at + Duration::from_millis(10),
            ),
            Some(KeyEdge::Up(Action::Accept))
        );
        assert_eq!(
            guard.admit(
                KeyEdge::Up(Action::Accept),
                swapped_controller,
                at + Duration::from_millis(15),
            ),
            Some(KeyEdge::Up(Action::Accept))
        );
    }

    #[test]
    fn duplicate_guard_filters_mixed_devices_before_controller_mapping() {
        let mut guard = DuplicateGuard::new();
        let mapping = ControllerMapping::new(true, false);
        let at = SystemTime::UNIX_EPOCH;
        let button = Some(HoldButton::A);

        let controller_down = guard
            .admit(KeyEdge::Down(Action::Accept), button, at)
            .map(|edge| mapping.map_edge(edge));
        assert_eq!(controller_down, Some(KeyEdge::Down(Action::Quit)));
        assert_eq!(
            guard.admit(
                KeyEdge::Down(Action::Accept),
                button,
                at + Duration::from_millis(5),
            ),
            None,
            "the keyboard copy is a duplicate of the same raw button action"
        );
        assert_eq!(
            guard.admit(
                KeyEdge::Up(Action::Accept),
                button,
                at + Duration::from_millis(10),
            ),
            None,
            "the duplicate keyboard release is swallowed"
        );
        let controller_up = guard
            .admit(
                KeyEdge::Up(Action::Accept),
                button,
                at + Duration::from_millis(15),
            )
            .map(|edge| mapping.map_edge(edge));
        assert_eq!(controller_up, Some(KeyEdge::Up(Action::Quit)));
    }

    #[test]
    fn swapped_controller_actions_keep_hold_shortcuts_on_physical_buttons() {
        let mapping = ControllerMapping::new(true, true);
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[
            (HoldButton::A, HoldShortcut::CycleView),
            (HoldButton::X, HoldShortcut::GameInformation),
        ]));
        let now = Instant::now();

        let (action, button) = device_action(mapping, Action::Accept, true);
        assert_eq!((action, button), (Action::Quit, Some(HoldButton::A)));
        assert_eq!(repeater.press_with_button(action, button, None, now), None);
        assert_eq!(
            repeater.tick(now + SHORTCUT_HOLD),
            vec![Action::HoldShortcut(HoldShortcut::CycleView)]
        );
        assert_eq!(
            repeater.release_with_button(action, button, None, now + SHORTCUT_HOLD),
            None
        );

        let (action, button) = device_action(mapping, Action::Context, true);
        assert_eq!((action, button), (Action::Menu, Some(HoldButton::X)));
        assert_eq!(
            repeater.press_with_button(action, button, None, now + Duration::from_secs(2)),
            None
        );
        assert_eq!(
            repeater.tick(now + Duration::from_secs(3)),
            vec![Action::HoldShortcut(HoldShortcut::GameInformation)]
        );
    }

    #[test]
    fn a_face_button_stays_immediate_without_an_available_hold_action() {
        for action in [Action::Accept, Action::Context, Action::Menu] {
            let mut repeater = Repeater::new(RepeatConfig::default());
            let now = Instant::now();
            assert_eq!(repeater.press(action, now), Some(action));
            assert!(repeater.tick(now + SHORTCUT_HOLD).is_empty());
            assert_eq!(repeater.release(action, now + SHORTCUT_HOLD), None);
        }
    }

    #[test]
    fn back_alone_waits_for_release_but_its_hold_shortcut_still_fires() {
        let now = Instant::now();
        let mut ordinary = Repeater::new(RepeatConfig::default());
        assert_eq!(ordinary.press(Action::Quit, now), None);
        assert!(ordinary.tick(now + SHORTCUT_HOLD).is_empty());
        assert_eq!(
            ordinary.release(Action::Quit, now + SHORTCUT_HOLD),
            Some(Action::Quit)
        );

        let mut held = Repeater::new(RepeatConfig::default());
        held.set_hold_shortcuts(shortcuts(&[(HoldButton::B, HoldShortcut::RandomGame)]));
        assert_eq!(held.press(Action::Quit, now), None);
        assert_eq!(
            held.tick(now + SHORTCUT_HOLD),
            [Action::HoldShortcut(HoldShortcut::RandomGame)]
        );
        assert_eq!(held.release(Action::Quit, now + SHORTCUT_HOLD), None);
    }

    #[test]
    fn back_direction_chords_map_to_main_slots_and_consume_back() {
        for (direction, slot) in [
            (Action::Faster, 0),
            (Action::Slower, 1),
            (Action::Up, 2),
            (Action::Down, 3),
        ] {
            let mut chord = IniChord::default();
            assert_eq!(
                chord.intercept(KeyEdge::Down(Action::Quit)),
                IniChordResult::Forward
            );
            assert_eq!(
                chord.intercept(KeyEdge::Down(direction)),
                IniChordResult::Switch(slot)
            );
            assert_eq!(
                chord.intercept(KeyEdge::Down(direction)),
                IniChordResult::Consume
            );
            assert_eq!(
                chord.intercept(KeyEdge::Up(Action::Quit)),
                IniChordResult::Consume
            );
            assert_eq!(
                chord.intercept(KeyEdge::Down(direction)),
                IniChordResult::Forward
            );
        }
    }

    #[test]
    fn losing_the_keyboard_cancels_a_partly_held_ini_chord() {
        let mut chord = IniChord::default();
        assert_eq!(
            chord.intercept(KeyEdge::Down(Action::Quit)),
            IniChordResult::Forward
        );

        chord.reset_for_device_loss();

        assert_eq!(
            chord.intercept(KeyEdge::Down(Action::Up)),
            IniChordResult::Forward
        );
    }

    #[test]
    fn all_four_face_buttons_keep_taps_and_fire_their_configured_hold_once() {
        for (button, physical, shortcut) in [
            (HoldButton::A, Action::Accept, HoldShortcut::CycleView),
            (HoldButton::B, Action::Quit, HoldShortcut::RandomGame),
            (
                HoldButton::X,
                Action::Context,
                HoldShortcut::GameInformation,
            ),
            (HoldButton::Y, Action::Menu, HoldShortcut::SearchThisFolder),
        ] {
            let mut tapped = Repeater::new(RepeatConfig::default());
            tapped.set_hold_shortcuts(shortcuts(&[(button, shortcut)]));
            let now = Instant::now();
            assert_eq!(tapped.press(physical, now), None);
            assert_eq!(
                tapped.release(physical, now + Duration::from_millis(999)),
                Some(physical)
            );

            let mut held = Repeater::new(RepeatConfig::default());
            held.set_hold_shortcuts(shortcuts(&[(button, shortcut)]));
            assert_eq!(held.press(physical, now), None);
            assert_eq!(
                held.tick(now + SHORTCUT_HOLD),
                vec![Action::HoldShortcut(shortcut)]
            );
            assert!(held.tick(now + Duration::from_secs(3)).is_empty());
            assert_eq!(held.release(physical, now + Duration::from_secs(3)), None);
        }
    }

    #[test]
    fn changing_an_available_action_cancels_the_pending_gesture() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let now = Instant::now();
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::A, HoldShortcut::CycleView)]));
        assert_eq!(repeater.press(Action::Accept, now), None);
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::A, HoldShortcut::RandomGame)]));
        assert!(repeater.tick(now + SHORTCUT_HOLD).is_empty());
        assert_eq!(repeater.release(Action::Accept, now + SHORTCUT_HOLD), None);
    }

    #[test]
    fn changing_the_browse_target_cancels_the_pending_gesture() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let now = Instant::now();
        repeater.set_hold_context(10);
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::X, HoldShortcut::GameInformation)]));
        assert_eq!(repeater.press(Action::Context, now), None);
        repeater.set_hold_context(11);
        assert!(repeater.tick(now + SHORTCUT_HOLD).is_empty());
        assert_eq!(repeater.release(Action::Context, now + SHORTCUT_HOLD), None);
    }

    #[test]
    fn changing_the_browse_target_keeps_ordinary_back_pending() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let now = Instant::now();
        repeater.set_hold_context(10);
        assert_eq!(repeater.press(Action::Down, now), Some(Action::Down));
        assert_eq!(
            repeater.press(Action::Quit, now + Duration::from_millis(10)),
            None
        );
        repeater.set_hold_context(11);
        assert_eq!(
            repeater.release(Action::Quit, now + Duration::from_millis(20)),
            Some(Action::Quit)
        );
    }

    #[test]
    fn short_y_release_opens_menu_and_a_one_second_hold_picks_once() {
        for released_at in [Duration::from_millis(999), SHORTCUT_HOLD] {
            let mut repeater = Repeater::new(RepeatConfig::default());
            repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::Y, HoldShortcut::RandomGame)]));
            let now = Instant::now();
            assert_eq!(repeater.press(Action::Menu, now), None);
            assert_eq!(
                repeater.release(Action::Menu, now + released_at),
                Some(if released_at < SHORTCUT_HOLD {
                    Action::Menu
                } else {
                    Action::HoldShortcut(HoldShortcut::RandomGame)
                })
            );
            assert!(repeater.tick(now + Duration::from_secs(3)).is_empty());
        }
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::Y, HoldShortcut::RandomGame)]));
        let now = Instant::now();
        assert_eq!(repeater.press(Action::Menu, now), None);
        assert!(repeater
            .tick(now + SHORTCUT_HOLD - Duration::from_millis(1))
            .is_empty());
        assert_eq!(
            repeater.tick(now + SHORTCUT_HOLD),
            vec![Action::HoldShortcut(HoldShortcut::RandomGame)]
        );
        assert!(repeater.tick(now + Duration::from_secs(4)).is_empty());
        assert_eq!(
            repeater.release(Action::Menu, now + Duration::from_secs(4)),
            None
        );
    }

    #[test]
    fn disabling_y_hold_cancels_both_short_and_long_actions() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::Y, HoldShortcut::RandomGame)]));
        let now = Instant::now();
        repeater.press(Action::Menu, now);
        repeater.set_hold_shortcuts([None; 4]);
        assert!(repeater.tick(now + SHORTCUT_HOLD).is_empty());
        assert_eq!(repeater.release(Action::Menu, now + SHORTCUT_HOLD), None);
        assert_eq!(
            repeater.press(Action::Menu, now + SHORTCUT_HOLD),
            Some(Action::Menu)
        );
    }

    #[test]
    fn moving_or_pressing_another_button_cancels_y_hold() {
        for action in [
            Action::Up,
            Action::Down,
            Action::Slower,
            Action::Faster,
            Action::Accept,
            Action::Quit,
            Action::Context,
        ] {
            let mut repeater = Repeater::new(RepeatConfig::default());
            repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::Y, HoldShortcut::RandomGame)]));
            let now = Instant::now();
            repeater.press(Action::Menu, now);
            repeater.press(action, now + Duration::from_millis(10));
            assert!(!repeater
                .tick(now + SHORTCUT_HOLD)
                .contains(&Action::HoldShortcut(HoldShortcut::RandomGame)));
            assert_eq!(repeater.release(Action::Menu, now + SHORTCUT_HOLD), None);
        }
    }

    #[test]
    fn y_pressed_during_a_held_direction_opens_menu_without_arming_random() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(HoldButton::Y, HoldShortcut::RandomGame)]));
        let now = Instant::now();
        repeater.press(Action::Down, now);
        assert_eq!(repeater.press(Action::Menu, now), Some(Action::Menu));
        assert!(!repeater
            .tick(now + SHORTCUT_HOLD)
            .contains(&Action::HoldShortcut(HoldShortcut::RandomGame)));
        assert_eq!(repeater.release(Action::Menu, now + SHORTCUT_HOLD), None);
    }

    #[test]
    fn x_and_y_holds_cancel_each_other_without_losing_the_enabled_gesture() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[
            (HoldButton::X, HoldShortcut::AddRemoveFavourite),
            (HoldButton::Y, HoldShortcut::RandomGame),
        ]));
        let now = Instant::now();
        repeater.press(Action::Context, now);
        repeater.press(Action::Menu, now + Duration::from_millis(10));
        repeater.set_horizontal_repeats(true);
        repeater.set_horizontal_repeats(false);
        assert_eq!(
            repeater.tick(now + Duration::from_millis(1010)),
            vec![Action::HoldShortcut(HoldShortcut::RandomGame)]
        );
        assert_eq!(
            repeater.release(Action::Context, now + Duration::from_secs(2)),
            None
        );
        assert_eq!(
            repeater.release(Action::Menu, now + Duration::from_secs(2)),
            None
        );
    }

    #[test]
    fn the_keys_mister_sends_for_a_gamepad_map_to_movement_and_actions() {
        // While a script owns the framebuffer, MiSTer converts the d-pad to
        // arrows and the face buttons to Enter/Escape/Space/Tab. If this
        // mapping is wrong the controller silently does nothing.
        assert_eq!(action_for_key(103), Some(Action::Up));
        assert_eq!(action_for_key(108), Some(Action::Down));
        assert_eq!(action_for_key(105), Some(Action::Slower));
        assert_eq!(action_for_key(106), Some(Action::Faster));
        assert_eq!(
            action_for_key(104),
            Some(Action::PageUp),
            "PageUp pages on its own, not as an alias of left"
        );
        assert_eq!(
            action_for_key(109),
            Some(Action::PageDown),
            "PageDown pages on its own, not as an alias of right"
        );
        assert_eq!(action_for_key(28), Some(Action::Accept));
        assert_eq!(action_for_key(1), Some(Action::Quit));
        assert_eq!(
            action_for_key(57),
            Some(Action::Menu),
            "Space is Y: the menu"
        );
        assert_eq!(
            action_for_key(15),
            Some(Action::Context),
            "Tab is X: what can be done with this folder"
        );
        assert_eq!(
            action_for_key(47),
            None,
            "V is intentionally unmapped: view scope is chosen explicitly"
        );
        assert_eq!(action_for_key(200), None, "unmapped keys must be ignored");
    }

    #[test]
    fn a_press_fires_once_then_repeats_only_after_the_delay() {
        let config = RepeatConfig {
            delay: Duration::from_millis(300),
            interval: Duration::from_millis(90),
        };
        let mut repeater = Repeater::new(config);
        let t0 = Instant::now();

        assert_eq!(repeater.press(Action::Down, t0), Some(Action::Down));
        assert!(
            repeater.tick(t0 + Duration::from_millis(299)).is_empty(),
            "repeat must not start before the delay"
        );
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(300)),
            vec![Action::Down]
        );
    }

    #[test]
    fn changing_speed_takes_effect_on_a_key_that_is_already_held() {
        // Dialling the speed up mid-scroll must change the scroll, not wait
        // for the next press.
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(10),
            interval: Duration::from_millis(100),
        });
        let t0 = Instant::now();
        repeater.press(Action::Down, t0);
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(10)),
            vec![Action::Down]
        );

        repeater.set_interval(Duration::from_millis(20));
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(30)),
            vec![Action::Down],
            "the new, shorter interval applies to the key still held"
        );
    }

    #[test]
    fn a_speed_change_does_not_repeat_while_held() {
        // Otherwise one press of "faster" would run the whole ladder.
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(1),
            interval: Duration::from_millis(1),
        });
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Faster, t0), Some(Action::Faster));
        assert!(repeater.tick(t0 + Duration::from_secs(1)).is_empty());
    }

    #[test]
    fn left_and_right_repeat_while_held_only_when_they_move_the_cursor() {
        // In the Direction setting a held left or right is a scroll, and
        // must repeat the way a held up or down does.
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(10),
            interval: Duration::from_millis(10),
        });
        let t0 = Instant::now();
        repeater.set_horizontal_repeats(true);
        assert_eq!(repeater.press(Action::Faster, t0), Some(Action::Faster));
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(10)),
            vec![Action::Faster],
            "a held right must keep scrolling"
        );
        assert_eq!(
            repeater.release(Action::Faster, t0 + Duration::from_millis(10)),
            None
        );
        assert!(repeater.tick(t0 + Duration::from_secs(1)).is_empty());
    }

    #[test]
    fn turning_horizontal_repeat_off_drops_a_left_or_right_still_held() {
        // Leaving the browse screen with the stick held must not keep
        // firing speed changes into whatever screen opened under it.
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(10),
            interval: Duration::from_millis(10),
        });
        let t0 = Instant::now();
        repeater.set_horizontal_repeats(true);
        repeater.press(Action::Slower, t0);
        repeater.press(Action::Down, t0);
        repeater.set_horizontal_repeats(false);
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(10)),
            vec![Action::Down],
            "only the key that always repeats may keep firing"
        );
    }

    #[test]
    fn a_held_key_repeats_at_the_configured_interval() {
        let config = RepeatConfig {
            delay: Duration::from_millis(100),
            interval: Duration::from_millis(50),
        };
        let mut repeater = Repeater::new(config);
        let t0 = Instant::now();
        repeater.press(Action::Down, t0);

        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(100)),
            vec![Action::Down]
        );
        assert!(repeater.tick(t0 + Duration::from_millis(140)).is_empty());
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(150)),
            vec![Action::Down]
        );
        assert_eq!(
            repeater.tick(t0 + Duration::from_millis(205)),
            vec![Action::Down]
        );
    }

    #[test]
    fn releasing_stops_the_repeat() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let t0 = Instant::now();
        repeater.press(Action::Down, t0);
        assert_eq!(
            repeater.release(Action::Down, t0 + Duration::from_millis(1)),
            None
        );
        assert!(repeater.tick(t0 + Duration::from_secs(5)).is_empty());
        assert!(!repeater.anything_held());
    }

    #[test]
    fn losing_an_input_device_stops_every_held_repeat() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let t0 = Instant::now();
        repeater.press(Action::Down, t0);
        repeater.clear_all();

        assert!(repeater.tick(t0 + Duration::from_secs(5)).is_empty());
        assert!(!repeater.anything_held());
    }

    #[test]
    fn x_stays_immediate_without_an_available_shortcut() {
        // Off is the upgrade default. A user who never enables the setting
        // must keep the exact press-time contextual-menu behaviour.
        let mut repeater = Repeater::new(RepeatConfig::default());
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), Some(Action::Context));
        assert!(repeater.tick(t0 + SHORTCUT_HOLD).is_empty());
        assert_eq!(repeater.release(Action::Context, t0 + SHORTCUT_HOLD), None);
    }

    #[test]
    fn a_short_x_release_keeps_the_contextual_menu() {
        // Enabling the shortcut adds a long gesture; it must not take away
        // the ordinary X action used throughout Degauss.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), None);
        assert!(repeater
            .tick(t0 + SHORTCUT_HOLD - Duration::from_millis(1))
            .is_empty());
        assert_eq!(
            repeater.release(
                Action::Context,
                t0 + SHORTCUT_HOLD - Duration::from_millis(1)
            ),
            Some(Action::Context)
        );
    }

    #[test]
    fn x_held_for_one_second_fires_the_favourite_shortcut_once() {
        // A destructive removal must not repeat while X remains down.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), None);
        assert_eq!(
            repeater.tick(t0 + SHORTCUT_HOLD),
            vec![Action::HoldShortcut(HoldShortcut::AddRemoveFavourite)]
        );
        assert!(repeater
            .tick(t0 + SHORTCUT_HOLD + Duration::from_secs(2))
            .is_empty());
        assert_eq!(
            repeater.release(Action::Context, t0 + SHORTCUT_HOLD + Duration::from_secs(2)),
            None,
            "release after a long hold must not open the context menu"
        );
    }

    #[test]
    fn release_at_the_threshold_cannot_turn_a_long_hold_into_a_short_press() {
        // Input edges are drained before timed actions. If X comes up exactly
        // at one second, release itself has to emit the long action.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), None);
        assert_eq!(
            repeater.release(Action::Context, t0 + SHORTCUT_HOLD),
            Some(Action::HoldShortcut(HoldShortcut::AddRemoveFavourite))
        );
    }

    #[test]
    fn leaving_an_eligible_row_cancels_x_without_leaking_a_context_press() {
        // A long hold can open the folder chooser. Disabling the gesture on
        // that new screen must consume the eventual button release there.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), None);
        assert_eq!(
            repeater.tick(t0 + SHORTCUT_HOLD),
            vec![Action::HoldShortcut(HoldShortcut::AddRemoveFavourite)]
        );
        repeater.set_hold_shortcuts([None; 4]);
        assert_eq!(repeater.release(Action::Context, t0 + SHORTCUT_HOLD), None);
    }

    #[test]
    fn another_button_cancels_the_held_x_target() {
        // The favourite action belongs to the row selected when X went down.
        // A movement while it is held must not apply it to the new row.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Context, t0), None);
        assert_eq!(
            repeater.press(Action::Down, t0 + Duration::from_millis(100)),
            Some(Action::Down)
        );
        assert!(
            !repeater
                .tick(t0 + SHORTCUT_HOLD)
                .contains(&Action::HoldShortcut(HoldShortcut::AddRemoveFavourite)),
            "movement may repeat, but the cancelled favourite action must not fire"
        );
        assert_eq!(repeater.release(Action::Context, t0 + SHORTCUT_HOLD), None);
    }

    #[test]
    fn x_does_not_arm_the_shortcut_while_movement_is_already_held() {
        // The reverse input order has the same target risk: a held direction
        // can move after X goes down. X remains available as the ordinary
        // context action, but no delayed favourite action may be retained.
        let mut repeater = Repeater::new(RepeatConfig::default());
        repeater.set_hold_shortcuts(shortcuts(&[(
            HoldButton::X,
            HoldShortcut::AddRemoveFavourite,
        )]));
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Down, t0), Some(Action::Down));
        assert_eq!(
            repeater.press(Action::Context, t0 + Duration::from_millis(100)),
            Some(Action::Context)
        );
        assert!(
            !repeater
                .tick(t0 + SHORTCUT_HOLD + Duration::from_millis(100))
                .contains(&Action::HoldShortcut(HoldShortcut::AddRemoveFavourite)),
            "X pressed during movement must not retain a changing target"
        );
        assert_eq!(
            repeater.release(
                Action::Context,
                t0 + SHORTCUT_HOLD + Duration::from_millis(100)
            ),
            None
        );
    }

    #[test]
    fn launching_never_repeats_while_the_button_is_held() {
        // A repeating Accept would fire a second launch into a core that is
        // already loading.
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(1),
            interval: Duration::from_millis(1),
        });
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Accept, t0), Some(Action::Accept));
        assert!(
            repeater.tick(t0 + Duration::from_secs(1)).is_empty(),
            "Accept must fire once per press"
        );
    }

    #[test]
    fn pressing_a_key_that_is_already_down_does_not_double_fire() {
        let mut repeater = Repeater::new(RepeatConfig::default());
        let t0 = Instant::now();
        assert_eq!(repeater.press(Action::Up, t0), Some(Action::Up));
        assert_eq!(
            repeater.press(Action::Up, t0 + Duration::from_millis(10)),
            None,
            "a duplicate press (autorepeat leaking through) must be ignored"
        );
    }

    #[test]
    fn two_directions_held_at_once_both_repeat() {
        let mut repeater = Repeater::new(RepeatConfig {
            delay: Duration::from_millis(10),
            interval: Duration::from_millis(10),
        });
        let t0 = Instant::now();
        repeater.press(Action::Down, t0);
        repeater.press(Action::Up, t0);
        let due = repeater.tick(t0 + Duration::from_millis(10));
        assert_eq!(due.len(), 2);
        assert!(due.contains(&Action::Down) && due.contains(&Action::Up));
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The dispatch shape of the run loop: every key edge read from a
    /// device passes the guard before the repeater, only what the repeater
    /// returns is dispatched, and the repeater's own ticks never see the
    /// guard. The guard judges each edge on the kernel's stamp for it; the
    /// repeater sees the loop's one instant per iteration. Built without
    /// the guard to show what the repeater alone does with the same edges.
    struct Pipeline {
        guard: Option<DuplicateGuard>,
        repeater: Repeater,
        t0: Instant,
    }

    impl Pipeline {
        fn guarded(repeater: Repeater) -> Self {
            Pipeline {
                guard: Some(DuplicateGuard::new()),
                repeater,
                t0: Instant::now(),
            }
        }

        fn unguarded(repeater: Repeater) -> Self {
            Pipeline {
                guard: None,
                repeater,
                t0: Instant::now(),
            }
        }

        /// One loop iteration at `now` dispatching the edges one poll
        /// drained from one device, each stamped `at` milliseconds by the
        /// kernel.
        fn batch(&mut self, now: u64, edges: &[(KeyEdge, u64)]) -> Vec<Action> {
            self.devices(now, &[edges])
        }

        /// One loop iteration at `now` dispatching the edges one poll
        /// drained from several devices, given in the order the devices
        /// were drained, merged as the poll merges them.
        fn devices(&mut self, now: u64, drained: &[&[(KeyEdge, u64)]]) -> Vec<Action> {
            let now = self.t0 + ms(now);
            let mut edges: Vec<(KeyEdge, SystemTime)> = Vec::new();
            for device in drained {
                let split = edges.len();
                edges.extend(
                    device
                        .iter()
                        .map(|&(edge, at)| (edge, SystemTime::UNIX_EPOCH + ms(at))),
                );
                merge_by_stamp(&mut edges, split);
            }
            let mut dispatched = Vec::new();
            for (edge, at) in edges {
                let physical_button = match edge {
                    KeyEdge::Down(action) | KeyEdge::Up(action) => button_for_action(action),
                };
                let edge = match &mut self.guard {
                    Some(guard) => match guard.admit(edge, physical_button, at) {
                        Some(edge) => edge,
                        None => continue,
                    },
                    None => edge,
                };
                let action = match edge {
                    KeyEdge::Down(action) => self.repeater.press(action, now),
                    KeyEdge::Up(action) => self.repeater.release(action, now),
                };
                dispatched.extend(action);
            }
            dispatched
        }

        /// One edge in an iteration of its own, dispatched as soon as it
        /// was delivered.
        fn edge(&mut self, edge: KeyEdge, at: u64) -> Option<Action> {
            self.batch(at, &[(edge, at)]).pop()
        }

        /// Edges each dispatched as soon as delivered: the loop keeping up.
        fn feed(&mut self, edges: &[(KeyEdge, u64)]) -> Vec<Action> {
            edges
                .iter()
                .filter_map(|&(edge, at)| self.edge(edge, at))
                .collect()
        }

        fn tick(&mut self, at: u64) -> Vec<Action> {
            self.repeater.tick(self.t0 + ms(at))
        }
    }

    /// One tap delivered twice: the sequence the affected controllers send
    /// for a single press of `action`.
    fn double_delivery(action: Action) -> [(KeyEdge, u64); 4] {
        [
            (KeyEdge::Down(action), 0),
            (KeyEdge::Up(action), 5),
            (KeyEdge::Down(action), 10),
            (KeyEdge::Up(action), 15),
        ]
    }

    #[test]
    fn a_double_delivery_of_one_press_moves_once() {
        // The repeater alone cannot catch this: the release in between
        // clears its held state, so the second press fires again and one
        // tap moves two rows.
        let mut unguarded = Pipeline::unguarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            unguarded.feed(&double_delivery(Action::Down)),
            vec![Action::Down, Action::Down],
            "the repeater's own duplicate check does not cover a press, release, press"
        );

        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&double_delivery(Action::Down)),
            vec![Action::Down]
        );
        assert!(!guarded.repeater.anything_held());
    }

    #[test]
    fn overlapping_double_delivery_moves_once_and_leaves_nothing_held() {
        // Both presses before either release. The second release belongs to
        // the rejected press; if it reached the repeater it would find
        // nothing held, and if the first one were swallowed instead the
        // direction would stay down and scroll for ever.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 5),
                (KeyEdge::Up(Action::Down), 10),
                (KeyEdge::Up(Action::Down), 15),
            ]),
            vec![Action::Down]
        );
        assert!(!guarded.repeater.anything_held());
        assert!(guarded.tick(1000).is_empty(), "nothing may keep scrolling");
        assert_eq!(
            guarded.edge(KeyEdge::Down(Action::Down), 100),
            Some(Action::Down),
            "the next deliberate press must work"
        );
    }

    #[test]
    fn deliberate_taps_outside_the_window_both_count() {
        // Two quick taps are two moves. The window is exactly 40 ms: a
        // press at 40 ms is a second tap, a press at 39 ms is the same tap.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Up(Action::Down), 10),
                (KeyEdge::Down(Action::Down), 40),
                (KeyEdge::Up(Action::Down), 50),
            ]),
            vec![Action::Down, Action::Down]
        );

        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Up(Action::Down), 10),
                (KeyEdge::Down(Action::Down), 39),
                (KeyEdge::Up(Action::Down), 50),
            ]),
            vec![Action::Down]
        );
    }

    #[test]
    fn taps_queued_behind_a_stalled_frame_are_judged_on_their_own_stamps() {
        // Opening a large system parses its list inside the loop, so the
        // next poll drains everything pressed meanwhile at once. Two taps
        // 100 ms apart in that queue are two moves; only their kernel
        // stamps can tell them from a double delivery, which shares the
        // frame with them just the same.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.batch(
                2000,
                &[
                    (KeyEdge::Down(Action::Down), 0),
                    (KeyEdge::Up(Action::Down), 10),
                    (KeyEdge::Down(Action::Down), 100),
                    (KeyEdge::Up(Action::Down), 110),
                ]
            ),
            vec![Action::Down, Action::Down],
            "two deliberate taps dispatched by one frame must both count"
        );
        assert!(!guarded.repeater.anything_held());

        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.batch(2000, &double_delivery(Action::Down)),
            vec![Action::Down],
            "a double delivery dispatched by one frame is still one press"
        );
        assert!(!guarded.repeater.anything_held());

        // The other way round: a double delivery split across two frames
        // by a stall between them is still one press.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.batch(
                0,
                &[
                    (KeyEdge::Down(Action::Down), 0),
                    (KeyEdge::Up(Action::Down), 5)
                ]
            ),
            vec![Action::Down]
        );
        assert_eq!(
            guarded.batch(
                500,
                &[
                    (KeyEdge::Down(Action::Down), 10),
                    (KeyEdge::Up(Action::Down), 15)
                ]
            ),
            vec![],
            "the frame clock must not decide what the stamps already have"
        );
        assert!(!guarded.repeater.anything_held());
    }

    #[test]
    fn a_second_device_stamped_earlier_is_still_the_same_press() {
        // Devices are drained one after another. A copy of a press
        // injected on one device just after that device was read waits
        // for the next poll, behind the other device's copy stamped a
        // little later, so the copy already accepted can carry the later
        // stamp. The window has to reach both ways or the earlier copy
        // would pass and move the selection again.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.batch(
                20,
                &[
                    (KeyEdge::Down(Action::Down), 12),
                    (KeyEdge::Up(Action::Down), 18),
                ]
            ),
            vec![Action::Down]
        );
        assert_eq!(
            guarded.batch(
                36,
                &[
                    (KeyEdge::Down(Action::Down), 10),
                    (KeyEdge::Up(Action::Down), 16),
                ]
            ),
            vec![]
        );
        assert!(!guarded.repeater.anything_held());
        assert_eq!(
            guarded.edge(KeyEdge::Down(Action::Down), 52),
            Some(Action::Down),
            "the window stays anchored to the accepted stamp, 12 ms"
        );

        // A stamp a whole window or more earlier is not the same press: a
        // wall clock stepped back that far lets one press through and the
        // next accepted press re-anchors the window.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 1000),
                (KeyEdge::Up(Action::Down), 1005),
                (KeyEdge::Down(Action::Down), 960),
                (KeyEdge::Up(Action::Down), 965),
                (KeyEdge::Down(Action::Down), 970),
                (KeyEdge::Up(Action::Down), 975),
            ]),
            vec![Action::Down, Action::Down],
            "the press at 970 ms is inside the window of the one at 960 ms"
        );
    }

    #[test]
    fn a_poll_batch_is_dispatched_in_stamp_order_across_devices() {
        // Two devices report one press; the second copy is rejected and
        // its release is owed. A frame then stalls across the genuine
        // release and the next deliberate tap. The poll drains the first
        // device, which holds that release and the new press, before the
        // second, which holds the duplicate's release. In drain order the
        // owed release swallows the genuine one, the new press reaches the
        // repeater while it still holds the action and dispatches nothing,
        // and the duplicate's release then ends the hold: a deliberate tap
        // lost. In stamp order the two releases come first and the tap
        // acts.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 2),
            ]),
            vec![Action::Down]
        );
        assert_eq!(
            guarded.devices(
                400,
                &[
                    &[
                        (KeyEdge::Up(Action::Down), 300),
                        (KeyEdge::Down(Action::Down), 350),
                    ],
                    &[(KeyEdge::Up(Action::Down), 302)],
                ]
            ),
            vec![Action::Down],
            "the tap at 350 ms must act whichever device was drained first"
        );
        assert!(
            guarded.repeater.anything_held(),
            "the tap at 350 ms is still held when the frame ends"
        );
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 500), None);
        assert!(!guarded.repeater.anything_held());

        // A device's own order is kept whatever its stamps say: the wall
        // clock stepped back between a press and its release queued in
        // one frame. Sorted on the stamps alone, the release would come
        // first and the press would leave the key held.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.devices(
                1000,
                &[
                    &[
                        (KeyEdge::Down(Action::Up), 1000),
                        (KeyEdge::Up(Action::Up), 5)
                    ],
                    &[
                        (KeyEdge::Down(Action::Down), 8),
                        (KeyEdge::Up(Action::Down), 12)
                    ],
                ]
            ),
            vec![Action::Down, Action::Up],
            "the other device's edges are merged in by stamp"
        );
        assert!(
            !guarded.repeater.anything_held(),
            "the release still follows its press"
        );
    }

    #[test]
    fn a_different_action_inside_the_window_is_immediate() {
        // The guard is per action. A reversal of direction, a speed change
        // either way must never wait.
        for (first, second) in [(Action::Down, Action::Up), (Action::Slower, Action::Faster)] {
            let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
            assert_eq!(
                guarded.feed(&[(KeyEdge::Down(first), 0), (KeyEdge::Down(second), 2)]),
                vec![first, second],
                "{first:?} then {second:?} must both act, in order"
            );
            assert_eq!(
                guarded.feed(&[(KeyEdge::Up(first), 4), (KeyEdge::Up(second), 6)]),
                vec![]
            );
            assert!(!guarded.repeater.anything_held());
        }
    }

    #[test]
    fn launching_then_backing_out_keeps_both_actions() {
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Accept), 0),
                (KeyEdge::Down(Action::Quit), 2)
            ]),
            vec![Action::Accept],
            "Back waits for a possible INI chord"
        );
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Up(Action::Accept), 4),
                (KeyEdge::Up(Action::Quit), 6)
            ]),
            vec![Action::Quit],
        );
    }

    #[test]
    fn a_rejected_duplicate_does_not_move_the_window() {
        // The window is anchored to the accepted press. If a rejected
        // duplicate restarted it, a controller that keeps repeating a press
        // could hold the window open and swallow a deliberate second tap.
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Up(Action::Down), 5),
                (KeyEdge::Down(Action::Down), 30),
                (KeyEdge::Up(Action::Down), 32),
            ]),
            vec![Action::Down]
        );
        assert_eq!(
            guarded.edge(KeyEdge::Down(Action::Down), 45),
            Some(Action::Down),
            "45 ms after the accepted press is outside the window even though \
             a duplicate arrived at 30 ms"
        );
    }

    #[test]
    fn a_second_device_delivering_the_same_press_does_not_end_the_hold() {
        // Two devices report the same physical press: one press each, a
        // few milliseconds apart. Only one may act, and the release of the
        // rejected one must not end the scroll the accepted one started.
        let config = RepeatConfig {
            delay: ms(10),
            interval: ms(10),
        };

        // The duplicate's release comes first, while the press is held.
        let mut unguarded = Pipeline::unguarded(Repeater::new(config));
        assert_eq!(
            unguarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 2),
                (KeyEdge::Up(Action::Down), 5),
            ]),
            vec![Action::Down]
        );
        assert!(
            unguarded.tick(10).is_empty(),
            "the repeater alone lets the duplicate's release end the hold"
        );

        let mut guarded = Pipeline::guarded(Repeater::new(config));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 2),
                (KeyEdge::Up(Action::Down), 5),
            ]),
            vec![Action::Down]
        );
        assert_eq!(guarded.tick(10), vec![Action::Down], "the hold goes on");
        assert_eq!(guarded.tick(20), vec![Action::Down]);
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 500), None);
        assert!(!guarded.repeater.anything_held());
        assert!(guarded.tick(1000).is_empty());

        // Both releases come after the repeats started. The guard cannot
        // tell which device sent which, so the first release is taken as
        // the duplicate's and the hold ends on the second; nothing may stay
        // held after both.
        let mut guarded = Pipeline::guarded(Repeater::new(config));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 2),
            ]),
            vec![Action::Down]
        );
        assert_eq!(guarded.tick(10), vec![Action::Down]);
        assert_eq!(guarded.tick(20), vec![Action::Down]);
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 30), None);
        assert_eq!(
            guarded.tick(30),
            vec![Action::Down],
            "one release of two does not end the hold"
        );
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 32), None);
        assert!(!guarded.repeater.anything_held());
        assert!(guarded.tick(1000).is_empty(), "nothing may stay held");
    }

    #[test]
    fn a_press_delivered_three_times_ends_its_hold_on_the_last_release() {
        // Three copies of one press owe three releases. The guard counts
        // the rejected copies, so only their releases are swallowed and the
        // hold ends on the genuine one; a single flag would let the second
        // release through and stop the scroll while the key is still down.
        let config = RepeatConfig {
            delay: ms(10),
            interval: ms(10),
        };
        let mut guarded = Pipeline::guarded(Repeater::new(config));
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 0),
                (KeyEdge::Down(Action::Down), 2),
                (KeyEdge::Down(Action::Down), 4),
                (KeyEdge::Up(Action::Down), 5),
                (KeyEdge::Up(Action::Down), 6),
            ]),
            vec![Action::Down]
        );
        assert_eq!(
            guarded.tick(10),
            vec![Action::Down],
            "two releases of three do not end the hold"
        );
        assert_eq!(guarded.tick(20), vec![Action::Down]);
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 500), None);
        assert!(!guarded.repeater.anything_held());
        assert!(guarded.tick(1000).is_empty(), "nothing may stay held");

        // Copies whose releases never come leave releases owed while the
        // key stays down. The next accepted press clears them, so that
        // press's own release still ends the hold instead of being
        // swallowed as the old debt.
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 1000),
                (KeyEdge::Down(Action::Down), 1002),
                (KeyEdge::Down(Action::Down), 1004),
                (KeyEdge::Up(Action::Down), 1005),
            ]),
            vec![Action::Down]
        );
        assert!(guarded.repeater.anything_held(), "one release of three");
        assert_eq!(
            guarded.feed(&[
                (KeyEdge::Down(Action::Down), 1100),
                (KeyEdge::Up(Action::Down), 1105),
            ]),
            vec![]
        );
        assert!(
            !guarded.repeater.anything_held(),
            "the owed releases were cleared"
        );
    }

    #[test]
    fn a_hold_in_every_direction_at_every_speed_starts_and_ends_through_the_guard() {
        // The repeater's cadence is its own (`a_held_key_repeats_at_the_
        // configured_interval`) and its ticks never see the guard, so what
        // the guard can break about a hold is its two ends: the press must
        // be admitted or nothing scrolls, and the release must be admitted
        // or the scroll never stops. Every direction, at every speed
        // including the 7 ms interval, in the settings where left and
        // right repeat.
        for (_, interval) in SPEED_STEPS {
            let config = RepeatConfig {
                delay: ms(220),
                interval: ms(interval),
            };
            for action in [Action::Up, Action::Down, Action::Slower, Action::Faster] {
                let mut guarded = Pipeline::guarded(Repeater::new(config));
                guarded.repeater.set_horizontal_repeats(true);
                assert_eq!(
                    guarded.edge(KeyEdge::Down(action), 0),
                    Some(action),
                    "{action:?} at {interval} ms: the press starts the hold"
                );
                let mut fired = 0;
                for at in 0..=500 {
                    fired += guarded.tick(at).len();
                }
                let expected = 1 + (500 - 220) / interval;
                assert_eq!(
                    fired, expected as usize,
                    "{action:?} at {interval} ms: the delay and the interval are the repeater's"
                );
                assert_eq!(guarded.edge(KeyEdge::Up(action), 500), None);
                assert!(
                    !guarded.repeater.anything_held(),
                    "{action:?} at {interval} ms: the release ends the hold"
                );
                assert!(guarded.tick(1000).is_empty());
                assert_eq!(
                    guarded.edge(KeyEdge::Down(action), 505),
                    Some(action),
                    "{action:?}: a press right after the release is a new press, \
                     the window ran from the first press, not from the release"
                );
            }
        }
    }

    #[test]
    fn directions_are_guarded_in_every_left_right_setting() {
        // Left and right are retained by the repeater in every Left and
        // Right Behaviour setting other than Scroll Speed Change (Letter,
        // Page and Direction); up and down always are; page keys never are.
        // The guard sits before all of that, so a double delivery is one
        // move in every case and two taps are two.
        for horizontal in [true, false] {
            for action in [
                Action::Up,
                Action::Down,
                Action::Slower,
                Action::Faster,
                Action::PageUp,
                Action::PageDown,
            ] {
                let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
                guarded.repeater.set_horizontal_repeats(horizontal);
                assert_eq!(
                    guarded.feed(&double_delivery(action)),
                    vec![action],
                    "{action:?} with horizontal repeats {horizontal}"
                );
                assert_eq!(
                    guarded.feed(&[
                        (KeyEdge::Down(action), 100),
                        (KeyEdge::Up(action), 105),
                        (KeyEdge::Down(action), 200),
                        (KeyEdge::Up(action), 205),
                    ]),
                    vec![action, action],
                    "{action:?} with horizontal repeats {horizontal}: two taps"
                );
                assert!(!guarded.repeater.anything_held());
            }
        }
    }

    #[test]
    fn face_buttons_act_once_per_physical_press_with_and_without_hold_shortcuts() {
        // The repeater does not retain Accept, Back, Menu or Context, so
        // without the guard a double delivery launches twice or backs out
        // two levels. With a hold shortcut enabled the repeater retains the
        // button, so a second press while it is held is already ignored;
        // what the guard adds is that the duplicate's release cannot end
        // the hold as a short press before the shortcut fires, and no
        // release afterwards may leak into the screen the shortcut opened.
        for action in [Action::Accept, Action::Quit, Action::Menu, Action::Context] {
            let mut unguarded = Pipeline::unguarded(Repeater::new(RepeatConfig::default()));
            assert_eq!(
                unguarded.feed(&double_delivery(action)),
                vec![action, action],
                "{action:?} is not retained, so the repeater alone acts twice"
            );
            let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
            assert_eq!(guarded.feed(&double_delivery(action)), vec![action]);
            assert!(!guarded.repeater.anything_held());
        }

        for (hold_button, button, shortcut) in [
            (HoldButton::A, Action::Accept, HoldShortcut::CycleView),
            (HoldButton::B, Action::Quit, HoldShortcut::SearchThisFolder),
            (
                HoldButton::X,
                Action::Context,
                HoldShortcut::AddRemoveFavourite,
            ),
            (HoldButton::Y, Action::Menu, HoldShortcut::RandomGame),
        ] {
            // Two devices report the press, and the duplicate's release
            // arrives while the button is still held.
            let mut unguarded = Pipeline::unguarded(Repeater::new(RepeatConfig::default()));
            unguarded
                .repeater
                .set_hold_shortcuts(shortcuts(&[(hold_button, shortcut)]));
            assert_eq!(
                unguarded.feed(&[
                    (KeyEdge::Down(button), 0),
                    (KeyEdge::Down(button), 5),
                    (KeyEdge::Up(button), 8),
                ]),
                vec![button],
                "the repeater alone takes the duplicate's release as a short {button:?}"
            );
            assert!(
                unguarded.tick(1000).is_empty(),
                "and the hold it ended never fires the shortcut"
            );

            let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
            guarded
                .repeater
                .set_hold_shortcuts(shortcuts(&[(hold_button, shortcut)]));
            assert_eq!(
                guarded.feed(&[
                    (KeyEdge::Down(button), 0),
                    (KeyEdge::Down(button), 5),
                    (KeyEdge::Up(button), 8),
                ]),
                vec![]
            );
            assert_eq!(
                guarded.tick(1000),
                vec![Action::HoldShortcut(shortcut)],
                "{button:?} held for one second fires its shortcut once"
            );
            assert!(guarded.tick(1005).is_empty());
            // The shortcut opened another screen, which disables the gesture.
            guarded.repeater.set_hold_shortcuts([None; 4]);
            assert_eq!(
                guarded.edge(KeyEdge::Up(button), 1010),
                None,
                "the release may not act on the new screen"
            );
            assert!(!guarded.repeater.anything_held());

            let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
            guarded
                .repeater
                .set_hold_shortcuts(shortcuts(&[(hold_button, shortcut)]));
            assert_eq!(
                guarded.feed(&double_delivery(button)),
                vec![button],
                "a short {button:?} delivered twice is one short press"
            );
            assert!(!guarded.repeater.anything_held());
        }
    }

    #[test]
    fn the_kernel_auto_repeat_value_stays_ignored() {
        // The kernel repeats a held key on its own schedule. Degauss times
        // its own repeats, so taking those events as presses would double
        // every scroll.
        assert_eq!(key_edge(Action::Down, 1), Some(KeyEdge::Down(Action::Down)));
        assert_eq!(key_edge(Action::Down, 0), Some(KeyEdge::Up(Action::Down)));
        assert_eq!(key_edge(Action::Down, 2), None, "value 2 is auto-repeat");
        assert_eq!(key_edge(Action::Accept, 3), None);
        assert_eq!(key_edge(Action::Accept, -1), None);
    }

    #[test]
    fn ordinary_taps_and_holds_are_unchanged_without_duplicate_delivery() {
        // A keyboard or controller that delivers each press once must feel
        // exactly as before: every tap acts, and a hold starts on the
        // press, repeats what the delay and interval give and ends on the
        // release. Generated hold actions are left out: only the repeater
        // produces them.
        let actions = Action::INPUTS.to_vec();
        let mut guarded = Pipeline::guarded(Repeater::new(RepeatConfig::default()));
        let taps: Vec<(KeyEdge, u64)> = actions
            .iter()
            .enumerate()
            .flat_map(|(i, &action)| {
                let at = i as u64 * 150;
                [(KeyEdge::Down(action), at), (KeyEdge::Up(action), at + 20)]
            })
            .collect();
        assert_eq!(guarded.feed(&taps), actions);
        assert!(!guarded.repeater.anything_held());

        let config = RepeatConfig::default();
        let mut guarded = Pipeline::guarded(Repeater::new(config));
        assert_eq!(
            guarded.edge(KeyEdge::Down(Action::Down), 0),
            Some(Action::Down)
        );
        let mut fired = 0;
        for at in 0..=500 {
            fired += guarded.tick(at).len();
        }
        let expected = 1 + (500 - config.delay.as_millis()) / config.interval.as_millis();
        assert_eq!(
            fired, expected as usize,
            "a 500 ms hold repeats what the delay and the interval give"
        );
        assert_eq!(guarded.edge(KeyEdge::Up(Action::Down), 500), None);
        assert!(!guarded.repeater.anything_held());
        assert!(guarded.tick(1000).is_empty());
    }

    #[test]
    fn every_input_action_has_its_own_duplicate_guard_slot() {
        for (slot, action) in Action::INPUTS.into_iter().enumerate() {
            assert_eq!(action.duplicate_slot(), slot);
        }
        for shortcut in HoldShortcut::ALL {
            assert_eq!(Action::HoldShortcut(shortcut).duplicate_slot(), 13);
        }
    }
}
