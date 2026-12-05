//! The travel of a control's moving part: a switch's knob, the thumb of a
//! segmented control. GPUI redraws a control in its new state at once, so a
//! part that should slide has to know where it was. This keeps the last
//! value each control showed, and for a short while after a change says
//! where the part comes from, so the control can draw it on its way.
//!
//! A control seen for the first time does not move: opening a page never
//! sets its switches sliding. Under reduced motion nothing travels.

use gpui::{Animation, ElementId, SharedString};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a travelling part takes (DESIGN.md: 220 ms for knobs and
/// thumbs).
pub const TRAVEL: Duration = Duration::from_millis(220);

/// Whether the system asks for less motion. `App::reduce_motion` holds the
/// same answer, but the controls are built without an `App` at hand.
static STILL: AtomicBool = AtomicBool::new(false);

/// Follows the system's choice; `app::follow_reduced_motion` calls it.
pub fn set_still(still: bool) {
    STILL.store(still, Ordering::Relaxed);
}

/// Whether nothing should travel or fade.
pub fn still() -> bool {
    STILL.load(Ordering::Relaxed)
}

/// What one control last showed, and when it changed.
struct Seen {
    value: u64,
    from: u64,
    changed: Option<Instant>,
    turn: u64,
}

/// A part on its way: where it comes from, and a number that changes with
/// every departure, to name its animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Travel {
    pub from: u64,
    pub turn: u64,
}

thread_local! {
    static SEEN: RefCell<HashMap<ElementId, Seen>> = RefCell::new(HashMap::new());
}

/// Notes that the control shows `value` at `now`, and says whether its part
/// is still travelling there.
fn note(seen: &mut Option<Seen>, value: u64, now: Instant) -> Option<Travel> {
    let s = seen.get_or_insert(Seen {
        value,
        from: value,
        changed: None,
        turn: 0,
    });
    if s.value != value {
        s.from = s.value;
        s.value = value;
        s.changed = Some(now);
        s.turn += 1;
    }
    let under_way = s.changed.is_some_and(|at| now.duration_since(at) < TRAVEL);
    under_way.then_some(Travel {
        from: s.from,
        turn: s.turn,
    })
}

/// Where the moving part of the control `id` comes from, while it travels
/// to `value`; `None` once it has arrived, the first time the control is
/// drawn, and under reduced motion.
pub fn travel(id: &ElementId, value: u64) -> Option<Travel> {
    let now = Instant::now();
    let travel = SEEN.with_borrow_mut(|seen| {
        let mut entry = seen.remove(id);
        let travel = note(&mut entry, value, now);
        if let Some(entry) = entry {
            seen.insert(id.clone(), entry);
        }
        travel
    });
    travel.filter(|_| !STILL.load(Ordering::Relaxed))
}

/// The animation of a travelling part, and the id that restarts it at each
/// departure.
pub fn animation(id: &ElementId, travel: Travel) -> (ElementId, Animation) {
    (
        ElementId::NamedInteger(SharedString::from(format!("{id}-travel")), travel.turn),
        Animation::new(TRAVEL).with_easing(gpui::ease_in_out),
    )
}

/// The point `t` of the way from `from` to `to`.
pub fn between(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_travels_only_after_a_change_and_only_for_a_while() {
        let start = Instant::now();
        let mut seen = None;
        // First sight: the part is where it is.
        assert_eq!(note(&mut seen, 1, start), None);
        assert_eq!(note(&mut seen, 1, start + TRAVEL), None);
        // A change sends it off, from where it was.
        let off = start + TRAVEL * 2;
        assert_eq!(note(&mut seen, 0, off), Some(Travel { from: 1, turn: 1 }));
        assert_eq!(
            note(&mut seen, 0, off + TRAVEL / 2),
            Some(Travel { from: 1, turn: 1 })
        );
        // Arrived.
        assert_eq!(note(&mut seen, 0, off + TRAVEL), None);
        // Each departure has its own number.
        assert_eq!(
            note(&mut seen, 1, off + TRAVEL * 3),
            Some(Travel { from: 0, turn: 2 })
        );
    }

    #[test]
    fn halfway_is_halfway() {
        assert_eq!(between(0.0, 14.0, 0.5), 7.0);
        assert_eq!(between(2.0, 0.0, 1.0), 0.0);
    }
}
