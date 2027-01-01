//! Gives [`Panel`] the same levels and times as the original's knob decoder, button timer and
//! event routine, and compares the events.

use scope_core::{menu::Event, panel::Panel};

#[test]
fn panel() {
    compare(include_bytes!("vectors/panel.bin"));
}

#[test]
fn button_held_at_start() {
    compare(include_bytes!("vectors/panel_held.bin"));
}

fn compare(bytes: &[u8]) {
    let mut bytes = bytes.iter().copied();
    let mut u8 = || bytes.next().unwrap();
    let mut panel = Panel::new();
    // Turns of each sign, clicks, long presses, button down or up, passes with more than one event.
    let mut seen = [0; 6];
    for call in 0.. {
        match u8() {
            0 => break,
            1 => {
                let levels = u8();
                panel.knob(levels & 2 != 0, levels & 1 != 0);
            }
            2 => {
                let up = u8() != 0;
                panel.button(up, u32::from_le_bytes([u8(), u8(), u8(), u8()]));
            }
            _ => {
                let original: Vec<_> = (0..u8())
                    .map(|_| {
                        let kind = u8();
                        let steps = i32::from_le_bytes([u8(), u8(), u8(), u8()]);
                        match kind {
                            1 | 2 => None,
                            3 => Some(Event::Click),
                            4 => Some(Event::LongPress),
                            _ => Some(Event::Turn(steps)),
                        }
                    })
                    .collect();
                assert_eq!(panel.events().collect::<Vec<_>>(), original, "call {call}");
                for event in &original {
                    seen[match event {
                        Some(Event::Turn(steps)) => (*steps > 0) as usize,
                        Some(Event::Click) => 2,
                        Some(Event::LongPress) => 3,
                        None => 4,
                    }] += 1;
                }
                seen[5] += (original.len() > 1) as usize;
            }
        }
    }
    assert!(seen.iter().all(|&n| n >= 5), "{seen:?}");
}

/// Sets the button down at 0 ms and up `held` ms later, as the clock has it when that counts.
fn press(panel: &mut Panel, held: u32) {
    for (up, time) in [(true, 0), (false, 0), (true, held)] {
        (0..13).for_each(|_| panel.button(up, time));
    }
}

/// The recording has no press of exactly this long. The original: `cmp r3, #0x190` at 0x20000190.
#[test]
fn a_click_is_shorter_than_400_ms() {
    for (held, clicks) in [(399, 1), (400, 0)] {
        let mut panel = Panel::new();
        press(&mut panel, held);
        assert_eq!(panel.events().filter(|event| *event == Some(Event::Click)).count(), clicks);
    }
}

#[test]
fn a_click_waits_while_the_program_is_busy() {
    let mut panel = Panel::new();
    press(&mut panel, 100);
    press(&mut panel, 500);
    assert!(panel.events().any(|event| event == Some(Event::Click)));
}
