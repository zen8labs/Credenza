//! Updates of the whole machine, where Hub is all there is (ADR-0103).

/// How far the machine is with them.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct SystemUpdate {
    pub state: UpdateState,
    /// Whether the system from before the last one is still there, to go back to.
    pub has_earlier: bool,
}

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub enum UpdateState {
    /// Nobody has looked yet.
    #[default]
    Unknown,
    Looking,
    /// There is nothing newer.
    Newest,
    /// This many packages are newer. If Hub is among them, this version of it.
    Found {
        packages: usize,
        hub: Option<String>,
    },
    /// So many percent of it.
    Downloading(u8),
    Installing(u8),
    /// The next start of the machine is with another system.
    Ready,
    /// What did not work. Nothing has changed then.
    Failed(UpdateStep),
}

impl UpdateState {
    /// Whether another system is being made, or waits for the machine to start again.
    pub(crate) fn is_under_way(&self) -> bool {
        matches!(
            self,
            Self::Downloading(_) | Self::Installing(_) | Self::Ready
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateStep {
    Look,
    Download,
    /// Finding what fits this version of the system: a driver can come some days after it.
    Match,
    /// Finding room on the drive.
    Space,
    Install,
    GoBack,
}

/// What can be asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateRequest {
    Look,
    Install,
    /// Has the machine start with the system from before the last update.
    GoBack,
}
