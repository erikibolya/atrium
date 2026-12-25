//! PostgreSQL persistence layer: pool helpers, embedded migrations, and readiness checks.
//!
//! Queries in the server use runtime-checked `sqlx::query*` functions so CI can build without a
//! database or an offline `.sqlx` query cache. Migrations are embedded at compile time with
//! `sqlx::migrate!`.

pub mod health;
pub mod migrations;
pub mod pool;
