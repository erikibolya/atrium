use super::*;
use std::{cell::RefCell, collections::VecDeque};

fn consent() -> Consent {
    Consent {
        abandoned: Arc::default(),
        deadline: Instant::now() + Duration::from_secs(90),
    }
}

struct Dialog<'a> {
    states: RefCell<VecDeque<Result<Status, Error>>>,
    events: &'a RefCell<Vec<&'static str>>,
}

impl Operation for Dialog<'_> {
    type Item = u32;

    fn status(&self) -> Result<Status, Error> {
        self.events.borrow_mut().push("status");
        self.states.borrow_mut().pop_front().unwrap()
    }

    fn cancel(&self) -> Result<(), Error> {
        self.events.borrow_mut().push("cancel");
        Ok(())
    }

    fn result(&self) -> Result<u32, Error> {
        self.events.borrow_mut().push("result");
        Ok(42)
    }

    fn close(&self) -> Result<(), Error> {
        self.events.borrow_mut().push("close");
        Ok(())
    }
}

#[test]
fn owner_loss_while_started_drains_late_completion_before_close() {
    let consent = consent();
    let events = RefCell::default();
    let result = choose(
        consent.clone(),
        |ticket| {
            ticket.present(|_| {
                Ok(Dialog {
                    states: RefCell::new(
                        [
                            Ok(Status::Started),
                            Ok(Status::Started),
                            Ok(Status::Completed),
                        ]
                        .into(),
                    ),
                    events: &events,
                })
            });
            Ok(())
        },
        |delay| {
            assert!(!delay.is_zero());
            events.borrow_mut().push("park");
            consent.abandoned.store(true, Ordering::Release);
        },
    );
    assert_eq!(result, Err(Error::Cancelled));
    assert_eq!(
        *events.borrow(),
        ["status", "park", "status", "cancel", "park", "status", "close"]
    );
}

#[test]
fn cancellation_inside_ui_open_keeps_worker_for_handoff() {
    let consent = consent();
    let events = RefCell::default();
    let result = choose(
        consent.clone(),
        |ticket| {
            ticket.present(|_| {
                consent.abandoned.store(true, Ordering::Release);
                Ok(Dialog {
                    states: RefCell::new([Ok(Status::Started), Ok(Status::Completed)].into()),
                    events: &events,
                })
            });
            assert!(events.borrow().is_empty());
            Ok(())
        },
        |_| events.borrow_mut().push("park"),
    );
    assert_eq!(result, Err(Error::Cancelled));
    assert_eq!(
        *events.borrow(),
        ["status", "cancel", "park", "status", "close"]
    );
}

#[test]
fn dropped_or_undelivered_ticket_cannot_open_after_return() {
    let mut queued = None;
    let result = choose(
        consent(),
        |ticket: Ticket<Dialog>| {
            queued = Some(ticket);
            Err(Error::Failed)
        },
        |_| unreachable!(),
    );
    assert_eq!(result, Err(Error::Failed));
    queued.unwrap().present(|_| panic!("revoked ticket opened"));
    assert_eq!(
        choose(consent(), |_: Ticket<Dialog>| Ok(()), |_| unreachable!()),
        Err(Error::Cancelled)
    );
}

#[test]
fn timeout_waits_through_status_failure_and_discards_late_item() {
    let events = RefCell::default();
    let expired = Consent {
        deadline: Instant::now(),
        ..consent()
    };
    let dialog = Dialog {
        events: &events,
        states: RefCell::new(
            [
                Ok(Status::Started),
                Err(Error::Failed),
                Ok(Status::Completed),
            ]
            .into(),
        ),
    };
    let result = wait(dialog, &expired, None, |delay| {
        assert!(delay >= POLL);
        events.borrow_mut().push("park");
    });
    assert_eq!(result, Err(Error::Timeout));
    assert_eq!(
        *events.borrow(),
        ["status", "cancel", "park", "status", "park", "status", "close"]
    );
}

#[test]
fn terminal_operations_close_once_and_only_success_reads_the_item() {
    for (status, expected) in [
        (Status::Completed, Ok(42)),
        (Status::Canceled, Err(Error::Cancelled)),
        (Status::Failed, Err(Error::Failed)),
    ] {
        let events = RefCell::default();
        let dialog = Dialog {
            events: &events,
            states: RefCell::new([Ok(status)].into()),
        };
        assert_eq!(wait(dialog, &consent(), None, |_| unreachable!()), expected);
        if expected.is_ok() {
            assert_eq!(*events.borrow(), ["status", "result", "close"]);
        } else {
            assert_eq!(*events.borrow(), ["status", "close"]);
        }
    }
}
