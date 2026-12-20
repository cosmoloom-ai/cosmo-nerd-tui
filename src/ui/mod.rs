//! Drawing: the four layouts ([`layouts`]) share pieces ([`widgets`]) and
//! the diagram canvas ([`canvas`]); they draw a [`model::Model`].
//! [`snapshot`] turns a drawn screen into data a web page can show.

pub mod canvas;
pub mod layouts;
pub mod model;
pub mod mouse;
pub mod snapshot;
pub mod widgets;
