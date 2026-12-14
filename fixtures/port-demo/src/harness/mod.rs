//! The agent program that works a cycle inside its container.

pub mod faulty;
pub mod laws;
mod port;
pub mod run_laws;

pub use port::Harness;

/// An attempt to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// The issue.
    pub issue: u64,
}

/// The limits of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Minutes.
    pub minutes: u32,
}

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The image.
    pub image: String,
}

/// What a harness can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Features(pub Vec<String>);

/// Why a call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HarnessError {
    /// It is not there.
    Missing,
}
