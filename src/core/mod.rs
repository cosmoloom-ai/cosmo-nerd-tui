//! The TUI's own logic, free of drawing: Cosmo's workspace and sessions
//! ([`engine`]), keys for the agents' terminals ([`keys`]), what keys do
//! ([`keymap`]), diagram editing ([`diagram`]) and the browser ([`browser`]).

pub mod browser;
pub mod commands;
pub mod diagram;
pub mod editor;
pub mod engine;
pub mod keymap;
pub mod keys;
