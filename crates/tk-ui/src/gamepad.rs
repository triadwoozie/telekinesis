//! Controller / gamepad navigation support via `gilrs` (evdev backend on Linux).
//! Features hotplugging, configurable analog deadzone (~0.30), and repeat timing.

use gilrs::{Axis, Button, Event, EventType, Gilrs};
use std::time::{Duration, Instant};

const DEADZONE: f32 = 0.30;
const REPEAT_INITIAL_DELAY: Duration = Duration::from_millis(380);
const REPEAT_INTERVAL: Duration = Duration::from_millis(130);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadDir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadAction {
    Move(GamepadDir),
    Confirm,     // South (A / Cross)
    Back,        // East (B / Circle)
    Options,     // North (Y / Triangle)
    PrevSection, // Left Bumper (LB)
    NextSection, // Right Bumper (RB)
}

pub struct GamepadManager {
    gilrs: Option<Gilrs>,
    stick_x: f32,
    stick_y: f32,
    held_dir: Option<GamepadDir>,
    next_repeat_at: Option<Instant>,
}

impl Default for GamepadManager {
    fn default() -> Self {
        Self::new()
    }
}

impl GamepadManager {
    pub fn new() -> Self {
        let gilrs = match Gilrs::new() {
            Ok(g) => Some(g),
            Err(e) => {
                tracing::warn!("gamepad init failed (controller nav disabled): {e}");
                None
            }
        };
        Self {
            gilrs,
            stick_x: 0.0,
            stick_y: 0.0,
            held_dir: None,
            next_repeat_at: None,
        }
    }

    /// Polls pending gilrs events (hotplugging is handled automatically by gilrs)
    /// and returns a list of high-level navigation actions.
    pub fn poll(&mut self) -> Vec<GamepadAction> {
        let mut actions = Vec::new();
        let Some(ref mut gilrs) = self.gilrs else {
            return actions;
        };

        let now = Instant::now();
        let mut dpad_changed_to: Option<Option<GamepadDir>> = None;
        let mut stick_changed = false;

        while let Some(Event { event, .. }) = gilrs.next_event() {
            match event {
                EventType::ButtonPressed(btn, _) => match btn {
                    Button::DPadUp => dpad_changed_to = Some(Some(GamepadDir::Up)),
                    Button::DPadDown => dpad_changed_to = Some(Some(GamepadDir::Down)),
                    Button::DPadLeft => dpad_changed_to = Some(Some(GamepadDir::Left)),
                    Button::DPadRight => dpad_changed_to = Some(Some(GamepadDir::Right)),
                    Button::South => actions.push(GamepadAction::Confirm),
                    Button::East => actions.push(GamepadAction::Back),
                    Button::North => actions.push(GamepadAction::Options),
                    Button::LeftTrigger => actions.push(GamepadAction::PrevSection),
                    Button::RightTrigger => actions.push(GamepadAction::NextSection),
                    _ => {}
                },
                EventType::ButtonReleased(btn, _) => match btn {
                    Button::DPadUp
                    | Button::DPadDown
                    | Button::DPadLeft
                    | Button::DPadRight => {
                        dpad_changed_to = Some(None);
                    }
                    _ => {}
                },
                EventType::AxisChanged(axis, val, _) => match axis {
                    Axis::LeftStickX => {
                        self.stick_x = val;
                        stick_changed = true;
                    }
                    Axis::LeftStickY => {
                        self.stick_y = val;
                        stick_changed = true;
                    }
                    _ => {}
                },
                EventType::Disconnected => {
                    self.stick_x = 0.0;
                    self.stick_y = 0.0;
                    self.held_dir = None;
                    self.next_repeat_at = None;
                }
                _ => {}
            }
        }

        if let Some(dpad_dir) = dpad_changed_to {
            if let Some(dir) = dpad_dir {
                self.held_dir = Some(dir);
                self.next_repeat_at = Some(now + REPEAT_INITIAL_DELAY);
                actions.push(GamepadAction::Move(dir));
            } else {
                self.held_dir = self.current_stick_dir();
                self.next_repeat_at = self.held_dir.map(|_| now + REPEAT_INITIAL_DELAY);
            }
        } else if stick_changed {
            let sdir = self.current_stick_dir();
            if sdir != self.held_dir {
                self.held_dir = sdir;
                if let Some(dir) = sdir {
                    self.next_repeat_at = Some(now + REPEAT_INITIAL_DELAY);
                    actions.push(GamepadAction::Move(dir));
                } else {
                    self.next_repeat_at = None;
                }
            }
        } else if let (Some(dir), Some(rep)) = (self.held_dir, self.next_repeat_at)
            && now >= rep
        {
            self.next_repeat_at = Some(now + REPEAT_INTERVAL);
            actions.push(GamepadAction::Move(dir));
        }

        actions
    }

    /// Drains all pending gilrs events and clears stick/dpad repeat state so no
    /// button presses or held directions buffered while covered/unfocused replay.
    pub fn drain_and_reset(&mut self) {
        if let Some(ref mut gilrs) = self.gilrs {
            while gilrs.next_event().is_some() {}
        }
        self.stick_x = 0.0;
        self.stick_y = 0.0;
        self.held_dir = None;
        self.next_repeat_at = None;
    }

    pub fn has_connected_gamepad(&self) -> bool {
        self.gilrs
            .as_ref()
            .is_some_and(|g| g.gamepads().any(|(_, gp)| gp.is_connected()))
    }

    fn current_stick_dir(&self) -> Option<GamepadDir> {
        let ax = self.stick_x.abs();
        let ay = self.stick_y.abs();
        if ax < DEADZONE && ay < DEADZONE {
            return None;
        }
        if ax >= ay {
            Some(if self.stick_x > 0.0 {
                GamepadDir::Right
            } else {
                GamepadDir::Left
            })
        } else {
            // In gilrs standard coords, +Y is up on the left stick.
            Some(if self.stick_y > 0.0 {
                GamepadDir::Up
            } else {
                GamepadDir::Down
            })
        }
    }
}
