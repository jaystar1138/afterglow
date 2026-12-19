//! Regression test: a key press that interrupts `Dam::select` is held inside
//! the dam. `has_event` must report it, or loops of the form
//! `while task_pending && !dam.has_event()` spin without handling the key.

use {
    broot::task_sync::{
        ComputationResult,
        Dam,
    },
    termimad::{
        TimedEvent,
        crossbeam::channel,
        crossterm::event::{
            Event,
            KeyCode,
            KeyEvent,
            KeyModifiers,
        },
    },
};

fn key_event() -> TimedEvent {
    TimedEvent::new(Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)))
}

#[test]
fn has_event_reports_the_event_held_after_an_interruption() {
    let (tx, rx) = channel::unbounded();
    let mut dam = Dam::from(rx);
    // a computation which never finishes
    let (_comp_tx, comp_rx) = channel::bounded::<ComputationResult<()>>(1);
    tx.send(key_event()).unwrap();
    let res = dam.select(comp_rx);
    assert!(res.is_none(), "the key press must interrupt the computation");
    assert!(
        dam.has_event(),
        "the interrupting event is held in the dam, has_event must say so"
    );
    // and it is still delivered, once
    assert!(dam.next_event().is_some());
    assert!(!dam.has_event());
}

#[test]
fn has_event_sees_queued_events() {
    let (tx, rx) = channel::unbounded();
    let dam = Dam::from(rx);
    assert!(!dam.has_event());
    tx.send(key_event()).unwrap();
    assert!(dam.has_event());
}

#[test]
fn clear_drops_the_held_event_too() {
    let (tx, rx) = channel::unbounded();
    let mut dam = Dam::from(rx);
    let (_comp_tx, comp_rx) = channel::bounded::<ComputationResult<()>>(1);
    tx.send(key_event()).unwrap();
    dam.select(comp_rx); // the only event is now held in the dam
    assert_eq!(dam.clear(), 1);
    assert!(!dam.has_event());
}
