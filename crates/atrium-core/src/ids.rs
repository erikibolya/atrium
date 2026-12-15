//! Typed UUID identifiers used by the pure domain rules.
//!
//! The server generates `UUIDv7` values and stores them as UUID columns. The core crate only wraps
//! them in distinct types so a scheduler cannot accidentally mix a project id with a task id.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident, $what:literal) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            #[doc = concat!("Wraps a UUID as a ", $what, " identifier.")]
            #[must_use]
            pub const fn new(value: Uuid) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the underlying UUID for this ", $what, " identifier.")]
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Uuid::from_str(value).map(Self)
            }
        }
    };
}

define_id!(
    /// Stable identifier of a project.
    ProjectId,
    "project"
);
define_id!(
    /// Stable identifier of a task, including a goal task that owns children.
    TaskId,
    "task"
);
define_id!(
    /// Stable identifier of one run attempt.
    RunId,
    "run"
);
