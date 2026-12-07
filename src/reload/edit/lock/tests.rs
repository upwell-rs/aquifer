//! The edit lock lets one edit at a time hold it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::EditLock;

#[test]
fn a_second_edit_waits_until_the_first_releases_the_lock() {
    let lock = Arc::new(EditLock::default());
    let acquired = Arc::new(AtomicBool::new(false));

    let first = lock.acquire();
    let second = thread::spawn({
        let lock = Arc::clone(&lock);
        let acquired = Arc::clone(&acquired);

        move || {
            let _guard = lock.acquire();

            acquired.store(true, Ordering::SeqCst);
        }
    });
    thread::sleep(Duration::from_millis(50));
    let while_held = acquired.load(Ordering::SeqCst);
    drop(first);
    second.join().expect("the second edit finishes");

    assert!(!while_held, "the second edit waited for the first");
    assert!(acquired.load(Ordering::SeqCst), "and then held the lock");
}

#[test]
fn a_released_lock_can_be_held_again() {
    let lock = Arc::new(EditLock::default());

    drop(lock.acquire());
    let again = lock.acquire();

    drop(again);
}
