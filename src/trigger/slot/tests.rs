use std::time::Duration;

use super::*;

const NOW: Duration = Duration::ZERO;
const DEBOUNCE: Duration = Duration::from_millis(250);

#[test]
fn a_burst_of_requests_leaves_one_pending_reload() {
    let mut slot = Slot::default();

    for _ in 0..100 {
        assert!(slot.push(ReloadCause::FileWatch, NOW, DEBOUNCE));
    }

    let first = slot.next(DEBOUNCE);
    let second = slot.next(DEBOUNCE);

    assert!(
        matches!(first, Step::Run(Pending { coalesced: 99, .. })),
        "first: {first:?}"
    );
    assert_eq!(second, Step::Wait(None), "100 requests leave one reload");
}

#[test]
fn the_first_cause_of_a_burst_is_the_one_reported() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);
    slot.push(ReloadCause::FileWatch, NOW, Duration::ZERO);

    assert!(matches!(
        slot.next(NOW),
        Step::Run(Pending {
            cause: ReloadCause::Signal,
            ..
        })
    ));
}

#[test]
fn a_reload_is_not_due_before_its_debounce_has_passed() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::FileWatch, NOW, DEBOUNCE);

    assert_eq!(
        slot.next(Duration::from_millis(100)),
        Step::Wait(Some(Duration::from_millis(150)))
    );
    assert!(matches!(slot.next(DEBOUNCE), Step::Run(_)));
}

#[test]
fn later_requests_do_not_push_the_due_time_back() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::FileWatch, NOW, DEBOUNCE);
    slot.push(ReloadCause::FileWatch, Duration::from_millis(200), DEBOUNCE);

    assert!(matches!(slot.next(DEBOUNCE), Step::Run(_)));
}

#[test]
fn an_immediate_request_pulls_a_debounced_one_forward() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::FileWatch, NOW, DEBOUNCE);
    slot.push(
        ReloadCause::Signal,
        Duration::from_millis(10),
        Duration::ZERO,
    );

    let step = slot.next(Duration::from_millis(10));

    assert!(
        matches!(
            step,
            Step::Run(Pending {
                cause: ReloadCause::FileWatch,
                coalesced: 1,
                ..
            })
        ),
        "step: {step:?}"
    );
}

#[test]
fn a_request_while_a_reload_runs_causes_one_more_reload() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);

    assert!(matches!(slot.next(NOW), Step::Run(_)));

    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);
    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);

    assert!(matches!(slot.next(NOW), Step::Run(_)));
    assert_eq!(slot.next(NOW), Step::Wait(None));
}

#[test]
fn closing_drops_the_pending_reload_and_refuses_requests() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);
    slot.close();

    assert!(slot.is_closed());
    assert!(!slot.push(ReloadCause::Signal, NOW, Duration::ZERO));
    assert_eq!(slot.next(NOW), Step::Stop);
}

#[test]
fn finishing_runs_the_pending_reload_and_then_stops() {
    let mut slot = Slot::default();

    slot.push(ReloadCause::Signal, NOW, Duration::ZERO);
    slot.finish();

    assert!(matches!(slot.next(NOW), Step::Run(_)));
    assert_eq!(slot.next(NOW), Step::Stop);
}

#[test]
fn a_rearm_request_is_served_once() {
    let mut slot = Slot::default();

    slot.request_rearm();

    assert_eq!(slot.next(NOW), Step::Rearm);
    assert_eq!(slot.next(NOW), Step::Wait(None));
}
