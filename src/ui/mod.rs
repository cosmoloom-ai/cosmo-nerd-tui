//! Drawing: a layout ([`tree`], a file) places pieces ([`pieces`]) that
//! [`layouts`] draws, with [`widgets`] and the diagram canvas ([`canvas`]);
//! they draw a [`model::Model`].
//! [`snapshot`] turns a drawn screen into data a web page can show.

pub mod ask;
pub mod canvas;
pub mod logos;
pub mod layouts;
pub mod model;
pub mod mouse;
pub mod pieces;
pub mod sheet;
pub mod chat;
pub mod cursor;
pub mod palette;
pub mod snapshot;
pub mod tree;
pub mod widgets;
