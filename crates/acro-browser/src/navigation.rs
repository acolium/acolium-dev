use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

// A load completion must not be accepted by another tab merely because both
// navigations have the same per-tab sequence number.
static NEXT_NAVIGATION_OWNER: AtomicU64 = AtomicU64::new(1);

fn new_navigation_owner() -> NonZeroU64 {
    let value = NEXT_NAVIGATION_OWNER
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .expect("navigation owner identity exhausted");
    NonZeroU64::new(value).expect("owner identity is nonzero")
}

pub const MAX_HISTORY_ENTRIES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadState {
    Ready,
    Loading,
    Failed,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NavigationGeneration {
    owner: NonZeroU64,
    sequence: NonZeroU64,
}

impl NavigationGeneration {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.sequence.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidHistoryLimit;

/// Owns one tab's bounded session history and the generation for its active load.
#[derive(Debug)]
pub struct NavigationController<Location> {
    history: Vec<Location>,
    current_index: usize,
    history_limit: usize,
    generation: NavigationGeneration,
    load_state: LoadState,
}

impl<Location: Eq> NavigationController<Location> {
    #[must_use]
    pub fn new(initial_location: Location) -> Self {
        Self::with_history_limit(initial_location, MAX_HISTORY_ENTRIES)
            .expect("the default history limit is valid")
    }

    pub fn with_history_limit(
        initial_location: Location,
        history_limit: usize,
    ) -> Result<Self, InvalidHistoryLimit> {
        if !(1..=MAX_HISTORY_ENTRIES).contains(&history_limit) {
            return Err(InvalidHistoryLimit);
        }
        Ok(Self {
            history: vec![initial_location],
            current_index: 0,
            history_limit,
            generation: NavigationGeneration {
                owner: new_navigation_owner(),
                sequence: NonZeroU64::new(1).expect("one is nonzero"),
            },
            load_state: LoadState::Ready,
        })
    }

    #[must_use]
    pub fn current_location(&self) -> &Location {
        &self.history[self.current_index]
    }

    #[must_use]
    pub const fn current_generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    pub const fn load_state(&self) -> LoadState {
        self.load_state
    }

    #[must_use]
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    #[must_use]
    pub const fn can_go_back(&self) -> bool {
        self.current_index > 0
    }

    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.current_index + 1 < self.history.len()
    }

    /// Starts a visit. The location is visible immediately while its page loads.
    pub fn navigate(&mut self, location: Location) -> NavigationGeneration {
        if self.current_location() != &location {
            self.history.truncate(self.current_index + 1);
            if self.history.len() == self.history_limit {
                self.history.remove(0);
                self.current_index = self.current_index.saturating_sub(1);
            }
            self.history.push(location);
            self.current_index = self.history.len() - 1;
        }
        self.begin_load()
    }

    pub fn go_back(&mut self) -> Option<NavigationGeneration> {
        if !self.can_go_back() {
            return None;
        }
        self.current_index -= 1;
        Some(self.begin_load())
    }

    pub fn go_forward(&mut self) -> Option<NavigationGeneration> {
        if !self.can_go_forward() {
            return None;
        }
        self.current_index += 1;
        Some(self.begin_load())
    }

    pub fn reload(&mut self) -> NavigationGeneration {
        self.begin_load()
    }

    /// Commits the final location, replacing the pending history entry after redirects.
    pub fn complete(&mut self, generation: NavigationGeneration, final_location: Location) -> bool {
        if self.generation != generation || self.load_state != LoadState::Loading {
            return false;
        }
        self.history[self.current_index] = final_location;
        self.load_state = LoadState::Ready;
        true
    }

    pub fn fail(&mut self, generation: NavigationGeneration) -> bool {
        if self.generation != generation || self.load_state != LoadState::Loading {
            return false;
        }
        self.load_state = LoadState::Failed;
        true
    }

    /// Invalidates the in-flight generation so late completions cannot replace the page.
    pub fn stop(&mut self) -> bool {
        if self.load_state != LoadState::Loading {
            return false;
        }
        self.advance_generation();
        self.load_state = LoadState::Stopped;
        true
    }

    fn begin_load(&mut self) -> NavigationGeneration {
        self.advance_generation();
        self.load_state = LoadState::Loading;
        self.generation
    }

    fn advance_generation(&mut self) {
        let next = self
            .generation
            .get()
            .checked_add(1)
            .expect("navigation generation exhausted");
        self.generation = NavigationGeneration {
            owner: self.generation.owner,
            sequence: NonZeroU64::new(next).expect("next is nonzero"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{LoadState, MAX_HISTORY_ENTRIES, NavigationController};

    #[test]
    fn load_tokens_cannot_be_applied_to_a_different_tab() {
        let mut first = NavigationController::new("first");
        let mut second = NavigationController::new("second");
        assert_ne!(first.current_generation(), second.current_generation());

        let first_load = first.navigate("first-next");
        let second_load = second.navigate("second-next");
        assert_eq!(first_load.get(), second_load.get());
        assert_ne!(first_load, second_load);

        assert!(!second.complete(first_load, "foreign-completion"));
        assert!(!first.fail(second_load));
        assert_eq!(first.load_state(), LoadState::Loading);
        assert_eq!(second.load_state(), LoadState::Loading);
        assert_eq!(first.current_location(), &"first-next");
        assert_eq!(second.current_location(), &"second-next");

        assert!(first.complete(first_load, "first-final"));
        assert!(second.complete(second_load, "second-final"));
    }

    #[test]
    fn redirects_replace_the_current_history_entry_and_forward_restores_it() {
        let mut navigation = NavigationController::new("fixture://local/index.html");
        let first_load = navigation.navigate("fixture://local/details.html");
        assert!(navigation.complete(first_load, "fixture://local/final.html"));

        assert!(navigation.can_go_back());
        assert_eq!(navigation.current_location(), &"fixture://local/final.html");
        let back = navigation.go_back().unwrap();
        assert_eq!(navigation.current_location(), &"fixture://local/index.html");
        assert!(navigation.complete(back, "fixture://local/index.html"));

        let forward = navigation.go_forward().unwrap();
        assert_eq!(navigation.current_location(), &"fixture://local/final.html");
        assert!(navigation.complete(forward, "fixture://local/final.html"));
        assert!(!navigation.can_go_forward());
    }

    #[test]
    fn visits_after_back_discard_the_forward_branch() {
        let mut navigation = NavigationController::new("index");
        let details = navigation.navigate("details");
        assert!(navigation.complete(details, "details"));
        let about = navigation.navigate("about");
        assert!(navigation.complete(about, "about"));
        let back = navigation.go_back().unwrap();
        assert!(navigation.complete(back, "details"));

        let replacement = navigation.navigate("replacement");
        assert!(navigation.complete(replacement, "replacement"));
        assert!(!navigation.can_go_forward());
        assert_eq!(navigation.history_len(), 3);
    }

    #[test]
    fn stop_and_later_navigation_reject_stale_completions() {
        let mut navigation = NavigationController::new("index");
        let stopped = navigation.navigate("slow");
        assert!(navigation.stop());
        assert_eq!(navigation.load_state(), LoadState::Stopped);
        assert!(!navigation.complete(stopped, "stale"));
        assert_eq!(navigation.current_location(), &"slow");

        let current = navigation.navigate("current");
        assert!(!navigation.complete(stopped, "stale"));
        assert!(navigation.complete(current, "current"));
        assert_eq!(navigation.load_state(), LoadState::Ready);
    }

    #[test]
    fn failed_loads_keep_the_requested_location_and_report_failure() {
        let mut navigation = NavigationController::new("index");
        let generation = navigation.navigate("missing");
        assert!(navigation.fail(generation));
        assert_eq!(navigation.current_location(), &"missing");
        assert_eq!(navigation.load_state(), LoadState::Failed);
        assert!(!navigation.complete(generation, "unexpected"));
    }

    #[test]
    fn reload_starts_a_new_generation_without_adding_history() {
        let mut navigation = NavigationController::new("index");
        let previous_generation = navigation.current_generation();
        let reload = navigation.reload();
        assert_ne!(reload, previous_generation);
        assert_eq!(navigation.history_len(), 1);
        assert_eq!(navigation.current_location(), &"index");
        assert!(navigation.complete(reload, "index"));
    }

    #[test]
    fn invalid_history_limits_are_rejected() {
        assert!(NavigationController::with_history_limit("index", 0).is_err());
        assert!(
            NavigationController::with_history_limit("index", MAX_HISTORY_ENTRIES + 1).is_err()
        );
    }

    #[test]
    fn history_limit_is_enforced_and_oldest_entries_are_dropped() {
        let mut navigation = NavigationController::with_history_limit("0", 3).unwrap();
        for value in ["1", "2", "3", "4"] {
            let generation = navigation.navigate(value);
            assert!(navigation.complete(generation, value));
        }
        assert_eq!(navigation.history_len(), 3);
        assert_eq!(navigation.current_location(), &"4");
        for expected in ["3", "2"] {
            let generation = navigation.go_back().unwrap();
            assert_eq!(navigation.current_location(), &expected);
            assert!(navigation.complete(generation, expected));
        }
        assert!(!navigation.can_go_back());
        assert_eq!(MAX_HISTORY_ENTRIES, 16);
    }
}
