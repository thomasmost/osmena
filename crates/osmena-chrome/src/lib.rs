//! The egui chrome of an osmena browser, and the pure input rules around
//! it. Nothing here touches an engine: the chrome draws the model from
//! `osmena-core` and returns the [`Command`]s the user issued.
//!
//! - [`chrome`]: the tab strip, toolbar, status overlay, and crash panel;
//!   `launch` (private) draws the Launch Panel for it, and `favicon`
//!   (private) fits icons to the pixel grid.
//! - [`menus`]: the window and tab menus as [`MenuEntry`] data, and
//!   [`native_menu`], which shows them as native popups through `muda`.
//! - [`routing`]: where a pointer or key event goes (chrome, page, or a
//!   command), unit-tested without a window.
//! - [`input`]: winit input to [`EngineInput`], and the one key-routing
//!   rule; [`keyutils`]: winit keys to `keyboard-types`.
//! - [`icon`] and [`fatal`]: the brand's icon and the fatal-error dialog.
//! - `icons` (private): the chrome's own glyphs, drawings built into a
//!   font; `raster` and `sheet` (tests only) render the chrome into
//!   pictures to judge them by.
//!
//! [`Command`]: osmena_core::Command
//! [`EngineInput`]: osmena_core::EngineInput
//! [`MenuEntry`]: menus::MenuEntry

pub mod chrome;
pub mod diagnostics;
pub mod fatal;
mod favicon;
pub mod icon;
mod icons;
pub mod input;
pub mod keyutils;
mod launch;
pub mod menus;
pub mod native_menu;
#[cfg(test)]
mod raster;
#[cfg(test)]
mod raster_tests;
pub mod routing;
#[cfg(test)]
mod sheet;
pub mod theme;

pub use keyboard_types;
