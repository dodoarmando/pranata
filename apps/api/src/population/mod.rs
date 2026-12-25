//! Population data: the Residents and Families of the Village. It is switched
//! on per Installation (D-65); every endpoint stands behind
//! [`access::Population`], and every write starts with [`state::begin_write`].

pub mod access;
pub mod lists;
pub mod numbers;
pub mod state;
