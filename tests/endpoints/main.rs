//! Endpoint tests that read the whole contract. A new API adds its endpoint test modules here,
//! next to `access_matrix`.

#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../session_tokens/mod.rs"]
mod session_tokens;

mod access_matrix;
