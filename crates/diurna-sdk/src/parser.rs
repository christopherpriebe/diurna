//! Inputs and outputs of the `parse` hook: the WIT `parser` interface.
//!
//! A plugin with the [`Hook::Parse`](crate::Hook::Parse) hook is asked to read
//! a quick-add line that starts with `/<keyword>` of its `parse_keywords` or
//! with the slash name of one of its item types (D65). The core keeps parsing dates and times
//! itself and hands its reading over as a [`CoreReading`].

use diurna_core::{Date, Minutes, Span};
use serde::{Deserialize, Serialize};

use crate::types::Field;

/// What the core already made of the quick-add text. WIT:
/// `parser.core-reading`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreReading {
    /// The date the core read.
    pub date: Date,
    /// The planned time the core read, if any.
    pub planned: Option<Span>,
    /// The words left over once the date and time are taken out.
    pub words: Vec<String>,
}

/// The input of [`Plugin::parse`](crate::Plugin::parse). WIT:
/// `parser.parse-input`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParseInput {
    /// The text as typed.
    pub text: String,
    /// The current local date.
    pub today: Date,
    /// The current local time.
    pub now: Minutes,
    /// The date selected in the calendar.
    pub selected: Date,
    /// What the core read.
    pub core: CoreReading,
    /// The plugin's own settings, defaults merged in.
    pub settings: Vec<Field>,
}

/// One way to read the text as an item of the plugin's. WIT:
/// `parser.reading`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// How sure the plugin is, 0 to 1; the best reading is offered first.
    pub score: f32,
    /// Full type id of the item to create.
    pub type_id: String,
    /// Title of the item to create.
    pub title: String,
    /// Date of the item to create.
    pub date: Date,
    /// Planned time of the item to create, if the plugin read one.
    pub planned: Option<Span>,
    /// Plan-phase field values of the item to create.
    pub plan: Vec<Field>,
    /// A one-line description shown in the quick-add list.
    pub summary: String,
}
