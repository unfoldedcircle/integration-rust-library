//! The frame of the standard flow: the route through its named steps, a state machine on
//! `rust-fsm`.
//!
//! The runner does the work of the step it is in (shows a page, calls the driver), turns the
//! result into an [`Event`] and feeds it to the machine; the machine decides the next step.
//! Steps a setup does not need are passed at once with their event, so the log shows every
//! step:
//! - without a search page, the runner answers [`Step::Search`] with [`Event::Searched`];
//! - the device page of an action for one device is passed with the choice of that device,
//!   except for a removal, which the user confirms on it;
//! - the one device at an entered address is [`Event::Chosen`] without a page;
//! - a settings page without a form is skipped by the index in [`Event::Next`].
//!
//! An error ends the setup in any step and is no event: an abort, a failed pairing, a store
//! that cannot be written. So is nothing found without a search page: there is nothing the
//! user could correct, so the runner fails the setup as not found instead of raising
//! [`Event::SearchAgain`], which would loop through the search passed at once.

use rust_fsm::StateMachineImpl;

/// A step of the standard flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Before the first event.
    Start,
    /// The menu of a reconfiguration, a library page.
    Menu,
    /// The choice of a configured device for the action of the menu, a library page.
    Device,
    /// The search page, a library page.
    Search,
    /// The driver's `discover`.
    Discover,
    /// The choice of a found device, a library page.
    Choice,
    /// The driver's `pair`, a conversation.
    Pair,
    /// The settings page with this index in `SETTINGS_PAGES`, a declared page.
    Settings(usize),
    /// An own action of the menu, a conversation.
    Action,
    /// The backup page, a library page.
    Backup,
    /// The log level page, a library page.
    LogLevel,
    /// The library stores the devices.
    Store,
    /// The setup is complete.
    Done,
}

impl Step {
    /// The name of the step, for the log and as the id of its page. A settings page is
    /// `settings`; the runner adds the name of the page.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Menu => "menu",
            Self::Device => "device",
            Self::Search => "search",
            Self::Discover => "discover",
            Self::Choice => "choice",
            Self::Pair => "pair",
            Self::Settings(_) => "settings",
            Self::Action => "action",
            Self::Backup => "backup",
            Self::LogLevel => "log_level",
            Self::Store => "store",
            Self::Done => "done",
        }
    }
}

/// What happened in a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// The setup starts: a reconfiguration with the menu, a first setup with the search.
    Begin {
        /// Whether the setup is a reconfiguration.
        configured: bool,
    },
    /// The user chose in the menu, or chose the device for the action of the menu.
    Chose(MenuChoice),
    /// The search page was answered, or there is none.
    Searched,
    /// `discover` found devices that can be set up.
    Found,
    /// `discover` found nothing or rejected the address: the search page again.
    SearchAgain,
    /// The user chose the device, or devices with `select_many`, or there was one at the
    /// entered address.
    Chosen,
    /// The pairing or a settings page is done: the next settings page with a form, or `None`
    /// to store.
    Next(Option<usize>),
    /// With `select_many`: the device is done, the next chosen device is paired.
    NextDevice,
    /// The answer to the page was rejected: the same page again, with the message.
    Rejected,
    /// The action, backup or expert step is done.
    Finished {
        /// Whether the devices changed and are stored.
        changed: bool,
    },
    /// The devices are stored.
    Stored,
}

/// The choices of the menu, as far as they change the route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuChoice {
    /// Add a device to the configured ones.
    Add,
    /// An action for a configured device: the device page comes first.
    Device,
    /// Set up again from the start, replacing the configured devices.
    Reset,
    /// The settings of the chosen device, from the settings page with this index: the first
    /// with a form.
    Configure(usize),
    /// Remove the chosen device.
    Remove,
    /// Back up or restore the devices.
    Backup,
    /// The log level. Only with the log output of the feature `logging`.
    #[cfg_attr(not(feature = "logging"), allow(dead_code))]
    LogLevel,
    /// An own action of the driver.
    Action,
}

/// What the runner does after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// Enter the step.
    Enter(Step),
    /// Show the page of the current step again, with the message.
    Reshow,
}

/// The route of the standard flow.
pub(crate) struct Frame;

impl StateMachineImpl for Frame {
    type Input = Event;
    type State = Step;
    type Output = Output;
    const INITIAL_STATE: Step = Step::Start;

    fn transition(step: &Step, event: &Event) -> Option<Step> {
        use Event as E;
        use MenuChoice as M;
        use Step as S;
        let next = match (*step, *event) {
            (S::Start, E::Begin { configured: true }) => S::Menu,
            (S::Start, E::Begin { configured: false }) => S::Search,
            // A first setup that restores a backup.
            (S::Start, E::Chose(M::Backup)) => S::Backup,

            (S::Menu, E::Chose(M::Add | M::Reset)) => S::Search,
            (S::Menu, E::Chose(M::Device)) => S::Device,
            (S::Menu, E::Chose(M::Backup)) => S::Backup,
            (S::Menu, E::Chose(M::LogLevel)) => S::LogLevel,
            // An own action without a device.
            (S::Menu | S::Device, E::Chose(M::Action)) => S::Action,
            (S::Device, E::Chose(M::Configure(page))) => S::Settings(page),
            (S::Device, E::Chose(M::Remove)) => S::Store,

            (S::Search, E::Searched) => S::Discover,
            (S::Discover, E::Found) => S::Choice,
            (S::Discover, E::SearchAgain) => S::Search,
            (S::Choice, E::Chosen) => S::Pair,

            // Settings pages only go forward.
            (S::Pair, E::Next(Some(page))) => S::Settings(page),
            (S::Settings(now), E::Next(Some(page))) if page > now => S::Settings(page),
            (S::Pair | S::Settings(_), E::Next(None)) => S::Store,
            (S::Pair | S::Settings(_), E::NextDevice) => S::Pair,

            // A rejected answer keeps the step: the runner shows its page again.
            (
                step @ (S::Menu | S::Search | S::Choice | S::Settings(_) | S::Backup | S::LogLevel),
                E::Rejected,
            ) => step,

            (S::Action | S::Backup, E::Finished { changed: true }) => S::Store,
            // The log level page changes the log level, not the devices.
            (S::Action | S::Backup | S::LogLevel, E::Finished { changed: false }) => S::Done,
            (S::Store, E::Stored) => S::Done,
            _ => return None,
        };
        Some(next)
    }

    fn output(step: &Step, event: &Event) -> Option<Output> {
        let next = Self::transition(step, event)?;
        Some(match event {
            Event::Rejected => Output::Reshow,
            _ => Output::Enter(next),
        })
    }
}

#[cfg(test)]
mod tests {
    use rust_fsm::StateMachine;

    use super::*;

    /// Feeds the events from the start and returns the outputs.
    fn run(events: &[Event]) -> Vec<Output> {
        let mut frame = StateMachine::<Frame>::new();
        events
            .iter()
            .map(|event| frame.consume(event).expect("allowed").expect("an output"))
            .collect()
    }

    /// Whether the machine in the step refuses the event.
    fn refuses(step: Step, event: Event) -> bool {
        StateMachine::<Frame>::from_state(step)
            .consume(&event)
            .is_err()
    }

    #[test]
    fn a_first_setup_with_two_settings_pages_and_a_rejected_page() {
        let outputs = run(&[
            Event::Begin { configured: false },
            Event::Searched,
            Event::Found,
            Event::Chosen,
            Event::Next(Some(0)),
            Event::Rejected,
            Event::Next(Some(1)),
            Event::Next(None),
            Event::Stored,
        ]);
        assert_eq!(
            outputs,
            [
                Output::Enter(Step::Search),
                Output::Enter(Step::Discover),
                Output::Enter(Step::Choice),
                Output::Enter(Step::Pair),
                Output::Enter(Step::Settings(0)),
                Output::Reshow,
                Output::Enter(Step::Settings(1)),
                Output::Enter(Step::Store),
                Output::Enter(Step::Done),
            ]
        );
    }

    #[test]
    fn configure_from_the_menu() {
        // Nothing to configure without the enhanced options: the menu again.
        let outputs = run(&[
            Event::Begin { configured: true },
            Event::Rejected,
            Event::Chose(MenuChoice::Device),
            Event::Chose(MenuChoice::Configure(1)),
            Event::Next(None),
            Event::Stored,
        ]);
        assert_eq!(
            outputs,
            [
                Output::Enter(Step::Menu),
                Output::Reshow,
                Output::Enter(Step::Device),
                Output::Enter(Step::Settings(1)),
                Output::Enter(Step::Store),
                Output::Enter(Step::Done),
            ]
        );
    }

    #[test]
    fn nothing_found_goes_back_to_the_search() {
        let outputs = run(&[
            Event::Begin { configured: false },
            Event::Searched,
            Event::SearchAgain,
            Event::Searched,
            Event::Found,
        ]);
        assert_eq!(
            outputs,
            [
                Output::Enter(Step::Search),
                Output::Enter(Step::Discover),
                Output::Enter(Step::Search),
                Output::Enter(Step::Discover),
                Output::Enter(Step::Choice),
            ]
        );
    }

    #[test]
    fn select_many_pairs_the_next_device() {
        // The first device has a settings page, the second has none.
        let outputs = run(&[
            Event::Begin { configured: false },
            Event::Searched,
            Event::Found,
            Event::Chosen,
            Event::Next(Some(0)),
            Event::NextDevice,
            Event::Next(None),
            Event::Stored,
        ]);
        assert_eq!(
            &outputs[4..],
            [
                Output::Enter(Step::Settings(0)),
                Output::Enter(Step::Pair),
                Output::Enter(Step::Store),
                Output::Enter(Step::Done),
            ]
        );
        // A device without settings pages is followed by the next one at once.
        let mut frame = StateMachine::<Frame>::from_state(Step::Pair);
        let output = frame.consume(&Event::NextDevice).unwrap();
        assert_eq!(output, Some(Output::Enter(Step::Pair)));
    }

    #[test]
    fn an_own_action_with_a_change_is_stored() {
        let outputs = run(&[
            Event::Begin { configured: true },
            Event::Chose(MenuChoice::Device),
            Event::Chose(MenuChoice::Action),
            Event::Finished { changed: true },
            Event::Stored,
        ]);
        assert_eq!(
            &outputs[1..],
            [
                Output::Enter(Step::Device),
                Output::Enter(Step::Action),
                Output::Enter(Step::Store),
                Output::Enter(Step::Done),
            ]
        );
    }

    #[test]
    fn an_own_action_without_a_change_is_done() {
        let outputs = run(&[
            Event::Begin { configured: true },
            Event::Chose(MenuChoice::Action),
            Event::Finished { changed: false },
        ]);
        assert_eq!(outputs.last(), Some(&Output::Enter(Step::Done)));
    }

    #[test]
    fn a_first_setup_can_start_with_a_restore() {
        let outputs = run(&[
            Event::Chose(MenuChoice::Backup),
            Event::Rejected,
            Event::Finished { changed: true },
            Event::Stored,
        ]);
        assert_eq!(
            outputs,
            [
                Output::Enter(Step::Backup),
                Output::Reshow,
                Output::Enter(Step::Store),
                Output::Enter(Step::Done),
            ]
        );
        // No other menu choice at the start.
        assert!(refuses(Step::Start, Event::Chose(MenuChoice::Add)));
    }

    #[test]
    fn a_restored_backup_is_stored_and_an_unchanged_one_is_done() {
        let outputs = run(&[
            Event::Begin { configured: true },
            Event::Chose(MenuChoice::Backup),
            Event::Rejected,
            Event::Finished { changed: true },
        ]);
        assert_eq!(
            &outputs[1..],
            [
                Output::Enter(Step::Backup),
                Output::Reshow,
                Output::Enter(Step::Store),
            ]
        );
        let mut frame = StateMachine::<Frame>::from_state(Step::Backup);
        let output = frame.consume(&Event::Finished { changed: false }).unwrap();
        assert_eq!(output, Some(Output::Enter(Step::Done)));
    }

    #[test]
    fn the_other_menu_choices() {
        let enters = |choice| {
            let mut frame = StateMachine::<Frame>::from_state(Step::Menu);
            frame.consume(&Event::Chose(choice)).unwrap()
        };
        let search = Some(Output::Enter(Step::Search));
        assert_eq!(enters(MenuChoice::Add), search);
        assert_eq!(enters(MenuChoice::Reset), search);
        assert_eq!(
            enters(MenuChoice::Action),
            Some(Output::Enter(Step::Action))
        );
        // Removing a device.
        let mut frame = StateMachine::<Frame>::from_state(Step::Device);
        let output = frame.consume(&Event::Chose(MenuChoice::Remove)).unwrap();
        assert_eq!(output, Some(Output::Enter(Step::Store)));
        assert_eq!(
            enters(MenuChoice::LogLevel),
            Some(Output::Enter(Step::LogLevel))
        );
        // The log level page is done without storing devices.
        let mut frame = StateMachine::<Frame>::from_state(Step::LogLevel);
        let output = frame.consume(&Event::Finished { changed: false }).unwrap();
        assert_eq!(output, Some(Output::Enter(Step::Done)));
    }

    #[test]
    fn an_event_out_of_place_is_refused() {
        let mut frame = StateMachine::<Frame>::new();
        frame.consume(&Event::Begin { configured: false }).unwrap();
        // A pairing result while the search page is shown.
        assert!(frame.consume(&Event::Next(None)).is_err());
        assert_eq!(frame.state(), &Step::Search);

        // A device is chosen on the device page, not in the menu.
        assert!(refuses(Step::Menu, Event::Chose(MenuChoice::Remove)));
        assert!(refuses(Step::Menu, Event::Chose(MenuChoice::Configure(0))));
        // The device page offers only what can be chosen.
        assert!(refuses(Step::Device, Event::Rejected));
        // Pairing and searching are no pages of the library.
        assert!(refuses(Step::Pair, Event::Rejected));
        assert!(refuses(Step::Discover, Event::Rejected));
        // The log level page stores no devices.
        assert!(refuses(Step::LogLevel, Event::Finished { changed: true }));
        // Nothing follows the end.
        assert!(refuses(Step::Done, Event::Begin { configured: false }));
    }

    #[test]
    fn a_settings_page_backwards_is_refused() {
        assert!(refuses(Step::Settings(1), Event::Next(Some(0))));
        assert!(refuses(Step::Settings(1), Event::Next(Some(1))));
    }

    #[test]
    fn the_names_of_the_library_pages() {
        let names = [
            Step::Menu,
            Step::Device,
            Step::Search,
            Step::Choice,
            Step::Backup,
            Step::LogLevel,
        ]
        .map(Step::name);
        assert_eq!(
            names,
            ["menu", "device", "search", "choice", "backup", "log_level"]
        );
        assert_eq!(Step::Settings(2).name(), "settings");
    }
}
