//! Controller and console switch inputs for the Atari 2600, 7800, and 5200.

/// Joystick direction and fire button bits.
pub mod stick {
    /// Up.
    pub const UP: u8 = 1 << 0;
    /// Down.
    pub const DOWN: u8 = 1 << 1;
    /// Left.
    pub const LEFT: u8 = 1 << 2;
    /// Right.
    pub const RIGHT: u8 = 1 << 3;
    /// Primary fire button.
    pub const FIRE: u8 = 1 << 4;
    /// Secondary fire button (Atari 7800 / 5200).
    pub const FIRE2: u8 = 1 << 5;
}

/// Atari 2600 / 7800 console panel switches.
pub mod switch {
    /// Game Reset (momentary).
    pub const RESET: u8 = 1 << 0;
    /// Game Select (momentary).
    pub const SELECT: u8 = 1 << 1;
    /// B&W / Pause switch (2600: TV Type B&W when set; 7800: Pause momentary).
    pub const BW_PAUSE: u8 = 1 << 2;
    /// Left difficulty A (Expert) when set; B (Novice) when clear.
    pub const DIFF_LEFT: u8 = 1 << 3;
    /// Right difficulty A (Expert) when set; B (Novice) when clear.
    pub const DIFF_RIGHT: u8 = 1 << 4;
}

/// Complete controller and console-switch snapshot for one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// Player 0 and Player 1 joystick bits (`stick::*`).
    pub joysticks: [u8; 2],
    /// Console panel switches (`switch::*`).
    pub switches: u8,
    /// Optional paddle positions (`0..=255`, where `0` is left/minimum charge and `255` is
    /// right/maximum charge) for paddles 0–3.
    pub paddles: [Option<u8>; 4],
}
