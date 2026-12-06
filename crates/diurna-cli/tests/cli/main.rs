//! The `diurna` binary end to end (D105). One test target with a module per
//! area (D95), each test running the real binary against a temporary folder.

mod backup;
mod common;
mod edit;
mod errors;
mod folder;
mod item_edit;
mod items;
mod json_shapes;
mod manage;
mod repeat;
mod retype;
mod search;
mod stdin_line;
mod stdin_lines;
mod task_links;
mod tasks;
