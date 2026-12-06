//! DTOs of the todo fill: the plan, applying it and the load of each block.
//!
//! Outputs use the typed forms (a [`Date`] serialises to `"YYYY-MM-DD"`, an
//! [`Unplaced`] to `"too_big"`, `"no_space_before_due"` or `"no_space"`). The
//! one input, [`AssignmentInputDto`], carries its date as a string so that a
//! bad one is an `invalid` error, and refuses unknown fields.

use diurna_core::{Date, Minutes};
use diurna_store::{Applied, Assignment, BlockLoad, FillPlan, NotPlaced, Unplaced};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::parse;

/// A proposal to link a todo to an occurrence of a block (`fill_plan`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentDto {
    /// The todo to link.
    pub todo_id: String,
    /// The block item (the series id for a recurring block).
    pub item_id: String,
    /// The day of the occurrence.
    pub date: Date,
    /// Minutes it takes in the block: the todo's estimate.
    pub minutes: u32,
    /// Whether the day is after the todo's due date.
    pub late: bool,
}

impl From<Assignment> for AssignmentDto {
    fn from(a: Assignment) -> Self {
        AssignmentDto {
            todo_id: a.todo_id,
            item_id: a.item_id,
            date: a.date,
            minutes: a.minutes,
            late: a.late,
        }
    }
}

/// An assignment as `apply_fill` receives it: the shape `fill_plan` returns,
/// with the date as a string. Only the todo, the item and the date decide
/// what is applied; the plan is recomputed and its own minutes and late flag
/// are used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignmentInputDto {
    /// The todo to link.
    pub todo_id: String,
    /// The block item.
    pub item_id: String,
    /// The occurrence date (`YYYY-MM-DD`).
    pub date: String,
    /// Minutes it takes, as the plan said.
    pub minutes: u32,
    /// Whether the plan marked it late.
    pub late: bool,
}

impl TryFrom<AssignmentInputDto> for Assignment {
    type Error = ApiError;

    /// Parses `date`; a bad one is an `invalid` error.
    fn try_from(a: AssignmentInputDto) -> Result<Self, ApiError> {
        Ok(Assignment {
            todo_id: a.todo_id,
            item_id: a.item_id,
            date: parse::date(&a.date)?,
            minutes: a.minutes,
            late: a.late,
        })
    }
}

/// A todo the fill could not place, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPlacedDto {
    /// The todo.
    pub todo_id: String,
    /// `"too_big"`, `"no_space_before_due"` or `"no_space"`.
    pub reason: Unplaced,
}

impl From<NotPlaced> for NotPlacedDto {
    fn from(n: NotPlaced) -> Self {
        NotPlacedDto {
            todo_id: n.todo_id,
            reason: n.reason,
        }
    }
}

/// How full one occurrence of a block is (see `diurna_store::BlockLoad`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockLoadDto {
    /// The block item (the series id for a recurring block).
    pub item_id: String,
    /// Title of the block.
    pub title: String,
    /// The day of the occurrence.
    pub date: Date,
    /// Planned start, minutes from midnight of `date`.
    pub start_min: Minutes,
    /// Planned end, minutes from midnight of `date` (may pass 1440).
    pub end_min: Minutes,
    /// Whether the occurrence is open for todos.
    pub open: bool,
    /// Open leaves it covers.
    pub linked_open: u32,
    /// Done leaves it covers.
    pub linked_done: u32,
    /// The planned length.
    pub planned_min: u32,
    /// What is left of the planned length as of now.
    pub remaining_min: u32,
    /// The remaining estimate of the open todos linked to it.
    pub assigned_min: u32,
    /// `remaining_min - assigned_min`, floored at zero.
    pub free_min: u32,
}

impl From<BlockLoad> for BlockLoadDto {
    fn from(b: BlockLoad) -> Self {
        BlockLoadDto {
            item_id: b.item_id,
            title: b.title,
            date: b.date,
            start_min: b.start_min,
            end_min: b.end_min,
            open: b.open,
            linked_open: b.linked_open,
            linked_done: b.linked_done,
            planned_min: b.planned_min,
            remaining_min: b.remaining_min,
            assigned_min: b.assigned_min,
            free_min: b.free_min,
        }
    }
}

/// The fill as of now (`fill_plan`): nothing in it is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillPlanDto {
    /// Proposed links, most urgent todo first.
    pub assignments: Vec<AssignmentDto>,
    /// Todos with an estimate that got no block, most urgent first.
    pub unplaced: Vec<NotPlacedDto>,
    /// The open blocks the fill looked at, in date and start order.
    pub blocks: Vec<BlockLoadDto>,
}

impl From<FillPlan> for FillPlanDto {
    fn from(p: FillPlan) -> Self {
        FillPlanDto {
            assignments: p.assignments.into_iter().map(Into::into).collect(),
            unplaced: p.unplaced.into_iter().map(Into::into).collect(),
            blocks: p.blocks.into_iter().map(Into::into).collect(),
        }
    }
}

/// What `apply_fill` did with the assignments it was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedDto {
    /// The ones that were linked, as the current plan has them.
    pub linked: Vec<AssignmentDto>,
    /// The ones left alone because the plan no longer proposes them.
    pub skipped: Vec<AssignmentDto>,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

impl From<Applied> for AppliedDto {
    fn from(a: Applied) -> Self {
        AppliedDto {
            linked: a.linked.into_iter().map(Into::into).collect(),
            skipped: a.skipped.into_iter().map(Into::into).collect(),
            undo_step: None,
        }
    }
}
