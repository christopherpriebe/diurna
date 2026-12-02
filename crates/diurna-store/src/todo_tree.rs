//! Todo trees: the read side of nested todos.
//!
//! # How trees are built
//!
//! Every read here loads all todos with one query (in creation order) and
//! builds the trees in Rust, so the rules below live in one place and agree
//! for every caller. [`TodoNode`] is a todo together with its children and the
//! values that depend on the tree around it:
//!
//! - **Effective due date**: the earliest of the node's own due date and its
//!   ancestors'. An ancestor's deadline binds its parts.
//! - **Effective priority**: the node's own priority, otherwise the nearest
//!   ancestor's, otherwise [`Priority::Normal`] at the root.
//! - **Parts**: the *open leaves* below a node (open todos without open
//!   children, not counting the node itself). `parts_min` is the sum of their
//!   estimates and `unestimated_parts` counts those without one. A node that
//!   is itself an open leaf has no parts.
//! - **Covering link**: a todo linked to an occurrence *covers* its subtree.
//!   [`TodoNode::covered_by`] is the nearest link, the node's own if it has
//!   one and otherwise the closest ancestor's, so a descendant's own link
//!   wins for itself.
//!
//! Siblings are in creation order. A done todo never has an open descendant
//! (the write methods keep it so), which is why "open" parents always have
//! open ancestors.
//!
//! # The pool and the sidebar groups
//!
//! The *pool* is the work still to be placed: open leaves that no link to an
//! occurrence that has not ended covers. That is the unlinked leaves plus the
//! carried-over ones. An occurrence has *ended* once its end is at or before
//! now, so a block that finished earlier today has ended, like one from a past
//! day. The store has no clock: callers pass `today` and `now` (minutes after
//! local midnight of `today`). [`Store::todo_groups`] places each root tree in
//! exactly one list:
//!
//! 1. **Carried over**, if any open *leaf* in it has its nearest link to an
//!    occurrence that has ended (a leaf's own link wins over an ancestor's, so
//!    a leaf linked ahead is not carried by a parent's old link). Only leaves
//!    count: once the parts of a parent linked to an ended block have been
//!    placed in new blocks, the tree is no longer carried over;
//! 2. otherwise **Inbox**, if any open leaf in it is in the pool;
//! 3. otherwise **Scheduled**, by the earliest slot (day, then the start of
//!    the linked block) any of its open leaves is linked to, then by the
//!    creation of the root.
//!
//! Inbox trees come in *fill order*: by each tree's best pool leaf, which is
//! the one with the earliest effective due date (overdue counts as today,
//! none comes last), then the highest effective priority, then the earliest
//! creation.

use std::cmp::Reverse;
use std::collections::HashMap;

use diurna_core::tasks::{Priority, Unit};
use diurna_core::{Date, Minutes, MINUTES_PER_DAY};
use rusqlite::Connection;

use crate::todos::{query_todos_with_block, BlockLabel, Todo, TodoLink};
use crate::{Store, StoreError};

/// How many finished root trees [`TodoGroups::done_recent_trees`] lists, as
/// in the prototype's sidebar.
const RECENT_DONE: usize = 5;

/// A todo with its subtree and the values that depend on the tree around it.
/// See the module documentation for how each value is derived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoNode {
    /// The todo itself.
    pub todo: Todo,
    /// Its children, done ones included, in creation order. Empty in the flat
    /// lists of [`Store::tasks`], which do not repeat the subtrees.
    pub children: Vec<TodoNode>,
    /// The earliest of its own due date and its ancestors'.
    pub effective_due: Option<Date>,
    /// Its own priority, else the nearest ancestor's, else normal.
    pub effective_priority: Priority,
    /// The sum of the estimates of the open leaves below it. `None` for a
    /// node without open children and when none of those leaves has an
    /// estimate.
    pub parts_min: Option<u32>,
    /// How many open leaves below it have no estimate.
    pub unestimated_parts: u32,
    /// The link that places this todo: its own if it has one, otherwise the
    /// closest linked ancestor's. `None` if neither it nor an ancestor is
    /// linked.
    pub covered_by: Option<CoveringLink>,
}

/// The link that places a todo, with the title, start and end of the block it
/// points at, so a row can say "→ Deep work, Tue 9am" without another lookup,
/// and a front end can tell when the link stops covering the todo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveringLink {
    /// The occurrence: an item and one of its days.
    pub link: TodoLink,
    /// Title of the linked item.
    pub block_title: String,
    /// Planned start of the linked item, in minutes from midnight of the
    /// occurrence's day.
    pub block_start_min: Minutes,
    /// Planned end of the linked item, in minutes from midnight of the
    /// occurrence's day (past 1440 for a block that runs over midnight). The
    /// occurrence has ended once this moment is at or before now.
    pub block_end_min: Minutes,
}

/// The sidebar's todo lists, as of one day. See [`Store::todo_groups`].
///
/// Each `*_trees` list holds one [`TodoNode`] per root tree, placed as the
/// module documentation describes (a child covered by its parent's link is
/// not "inbox").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoGroups {
    /// How many todos are open, at any depth (the sidebar button's count).
    pub open_count: usize,
    /// How many todos are in done root trees: the ones the Done list shows
    /// and [`Store::clear_done_todos`] removes. Done todos under an open root
    /// stay in their tree and are not counted.
    pub done_count: usize,
    /// Root trees with an open leaf whose nearest link is to an occurrence
    /// that has ended (a past day, or a block that ended earlier today), in
    /// creation order of their roots.
    pub carried_trees: Vec<TodoNode>,
    /// Root trees with a pool leaf (and nothing carried over), in fill order.
    pub inbox_trees: Vec<TodoNode>,
    /// Root trees whose open leaves are all covered by a link to today or
    /// later, by the tree's earliest open leaf's (day, block start), then by
    /// creation of the root.
    pub scheduled_trees: Vec<TodoNode>,
    /// The five done root trees finished most recently, in creation order.
    /// A tree's time is the latest `done_at` of any todo in it; trees with no
    /// `done_at` at all come after every tree that has one, and trees with
    /// the same time are ranked by position, the later-created one first.
    pub done_recent_trees: Vec<TodoNode>,
}

/// Which todos [`Store::tasks`] lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFilter {
    /// Every todo, done or not.
    All,
    /// Todos that are not done.
    Open,
    /// Open todos, parents included, that no link to an occurrence that has
    /// not ended covers: the unlinked ones, the carried-over ones, and those
    /// whose nearest link is to an occurrence that ended (a past day, or
    /// earlier today).
    Unscheduled {
        /// The current day, from the caller's clock.
        today: Date,
        /// Minutes after local midnight of `today`, from the caller's clock.
        now: Minutes,
    },
    /// Open todos without open children: the units of work.
    Leaves,
}

/// What the todos linked to one occurrence add up to; see
/// [`Forest::linked_work`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LinkedWork {
    /// Open leaves the occurrence covers.
    pub(crate) open: u32,
    /// Done leaves the occurrence covers.
    pub(crate) done: u32,
    /// The remaining estimate of the open todos linked to it, in minutes.
    pub(crate) remaining_min: u32,
}

/// The instant the pool and the carried-over rule are read at: a day and the
/// minutes since its local midnight. The store has no clock; the caller's
/// supplies it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moment {
    /// The current day.
    pub(crate) today: Date,
    /// Minutes after local midnight of `today`.
    pub(crate) now: Minutes,
}

impl Moment {
    /// Whether an occurrence of a block on `date` that ends `end_min` minutes
    /// after that day's midnight has ended: its end is at or before now.
    fn has_ended(self, date: Date, end_min: Minutes) -> bool {
        let end = self.today.days_until(date) * i64::from(MINUTES_PER_DAY) + i64::from(end_min);
        end <= i64::from(self.now)
    }
}

/// A fill-order key: lowest sorts first. See [`Forest::fill_key`].
type FillKey = (bool, Option<Date>, Reverse<Priority>, usize);

/// What the placement of one root tree depends on, gathered from its open
/// todos.
#[derive(Default)]
struct TreeFacts {
    /// An open leaf's nearest link is to an occurrence that has ended.
    carried: bool,
    /// The best pool leaf, by fill order.
    pool_best: Option<FillKey>,
    /// The earliest (day, block start) an open leaf's nearest link is to.
    earliest_slot: Option<(Date, Minutes)>,
}

impl TreeFacts {
    /// Folds in the open todo `i` of `forest`.
    fn observe_open(&mut self, forest: &Forest, i: usize, at: Moment) {
        // Only leaves are placed work: a linked parent whose parts have been
        // moved on does not keep the tree carried over, nor does its link
        // decide the order of scheduled trees.
        if forest.open_leaf[i] {
            self.carried |= forest.cover_ended(i, at);
            if let Some(slot) = forest.cover_slot(i) {
                self.earliest_slot = Some(self.earliest_slot.map_or(slot, |s| s.min(slot)));
            }
        }
        if forest.in_pool(i, at) {
            let key = forest.fill_key(i, at.today);
            self.pool_best = Some(self.pool_best.map_or(key, |best| best.min(key)));
        }
    }
}

/// The positions of all todos with every parent before its children (a
/// pre-order walk from the roots, siblings in creation order).
fn parents_first(roots: &[usize], children: &[Vec<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(children.len());
    let mut stack: Vec<usize> = roots.iter().rev().copied().collect();
    while let Some(i) = stack.pop() {
        order.push(i);
        stack.extend(children[i].iter().rev());
    }
    order
}

/// [`parents_first`] over `roots`, made total: a cycle among the parents
/// leaves its todos (and the ones below them) unreachable from any root.
///
/// The store keeps the trees acyclic, but the schema's own triggers only
/// refuse two todos being each other's parent, so a longer cycle written
/// outside the store can exist. The unreachable todos are walked in creation
/// order: each one reached is cut from its parent and becomes a root (added to
/// `roots`, which stays sorted), so every walk over `parent` ends and the
/// todos still show up. Returns the parents-first order of all todos.
fn parents_first_breaking_cycles(
    parent: &mut [Option<usize>],
    children: &mut [Vec<usize>],
    roots: &mut Vec<usize>,
) -> Vec<usize> {
    let mut order = parents_first(roots, children);
    if order.len() == parent.len() {
        return order;
    }
    let mut seen = vec![false; parent.len()];
    for &i in &order {
        seen[i] = true;
    }
    for i in 0..parent.len() {
        if seen[i] {
            continue;
        }
        if let Some(p) = parent[i].take() {
            children[p].retain(|&c| c != i);
        }
        roots.push(i);
        for j in parents_first(&[i], children) {
            seen[j] = true;
            order.push(j);
        }
    }
    roots.sort_unstable();
    order
}

/// All todos with their tree structure and derived values, indexed by
/// position in creation order.
pub(crate) struct Forest {
    todos: Vec<Todo>,
    blocks: Vec<Option<BlockLabel>>,
    index: HashMap<String, usize>,
    parent: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    roots: Vec<usize>,
    effective_due: Vec<Option<Date>>,
    effective_priority: Vec<Priority>,
    /// Per todo, the position of the todo whose link covers it (itself if it
    /// is linked, else the closest linked ancestor).
    cover: Vec<Option<usize>>,
    open_leaf: Vec<bool>,
    parts_min: Vec<Option<u32>>,
    unestimated: Vec<u32>,
    size: Vec<usize>,
    all_done: Vec<bool>,
    root_of: Vec<usize>,
}

impl Forest {
    /// Reads every todo and derives the tree values.
    pub(crate) fn load(conn: &Connection) -> Result<Self, StoreError> {
        let (todos, blocks): (Vec<_>, Vec<_>) =
            query_todos_with_block(conn, "", [])?.into_iter().unzip();
        Ok(Self::new(todos, blocks))
    }

    /// Builds the forest from todos in creation order.
    fn new(todos: Vec<Todo>, blocks: Vec<Option<BlockLabel>>) -> Self {
        let n = todos.len();
        let index: HashMap<String, usize> = todos
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect();
        // A parent that does not exist cannot happen (foreign key); such a
        // todo is treated as a root.
        let mut parent: Vec<Option<usize>> = todos
            .iter()
            .map(|t| t.parent_id.as_ref().and_then(|p| index.get(p).copied()))
            .collect();
        let mut children = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (i, p) in parent.iter().enumerate() {
            match p {
                Some(p) => children[*p].push(i),
                None => roots.push(i),
            }
        }
        let order = parents_first_breaking_cycles(&mut parent, &mut children, &mut roots);

        let mut forest = Forest {
            todos,
            blocks,
            index,
            parent,
            children,
            roots,
            effective_due: vec![None; n],
            effective_priority: vec![Priority::Normal; n],
            cover: vec![None; n],
            open_leaf: vec![false; n],
            parts_min: vec![None; n],
            unestimated: vec![0; n],
            size: vec![1; n],
            all_done: vec![false; n],
            root_of: (0..n).collect(),
        };
        for &i in &order {
            forest.derive_from_parent(i);
        }
        for &i in order.iter().rev() {
            forest.derive_from_children(i);
        }
        forest
    }

    /// Sets the values of `i` that come from its ancestors; its parent is
    /// already done.
    fn derive_from_parent(&mut self, i: usize) {
        let todo = &self.todos[i];
        let parent = self.parent[i];
        self.effective_due[i] = match (todo.due, parent.and_then(|p| self.effective_due[p])) {
            (Some(own), Some(inherited)) => Some(own.min(inherited)),
            (own, inherited) => own.or(inherited),
        };
        self.effective_priority[i] = todo
            .priority
            .or(parent.map(|p| self.effective_priority[p]))
            .unwrap_or(Priority::Normal);
        self.cover[i] = if todo.link.is_some() {
            Some(i)
        } else {
            parent.and_then(|p| self.cover[p])
        };
        self.root_of[i] = parent.map_or(i, |p| self.root_of[p]);
    }

    /// Sets the values of `i` that come from its subtree; its children are
    /// already done.
    fn derive_from_children(&mut self, i: usize) {
        let mut sum = 0u32;
        let mut estimated = false;
        let mut unestimated = 0;
        let mut has_open_child = false;
        let mut size = 1;
        let mut all_done = self.todos[i].done;
        for &c in &self.children[i] {
            size += self.size[c];
            all_done &= self.all_done[c];
            if self.todos[c].done {
                continue;
            }
            has_open_child = true;
            let (part, missing) = self.parts_of_open_child(c);
            unestimated += missing;
            if let Some(part) = part {
                sum = sum.saturating_add(part);
                estimated = true;
            }
        }
        self.open_leaf[i] = !self.todos[i].done && !has_open_child;
        self.parts_min[i] = estimated.then_some(sum);
        self.unestimated[i] = unestimated;
        self.size[i] = size;
        self.all_done[i] = all_done;
    }

    /// What the open todo `c` adds to its parent's parts: the summed estimate
    /// (if any) and how many parts lack one. A leaf is a part itself;
    /// otherwise its own parts are passed up. Needs `c`'s subtree derived.
    fn parts_of_open_child(&self, c: usize) -> (Option<u32>, u32) {
        if !self.open_leaf[c] {
            return (self.parts_min[c], self.unestimated[c]);
        }
        match self.todos[c].estimate_min {
            Some(estimate) => (Some(estimate), 0),
            None => (None, 1),
        }
    }

    /// The position of the todo `id`, if it exists.
    pub(crate) fn position(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// The texts of the ancestors of `i`, root first.
    pub(crate) fn path(&self, i: usize) -> Vec<String> {
        let mut path = Vec::new();
        let mut at = self.parent[i];
        while let Some(p) = at {
            path.push(self.todos[p].text.clone());
            at = self.parent[p];
        }
        path.reverse();
        path
    }

    /// The nearest link of `i`: its own or its closest linked ancestor's.
    pub(crate) fn covered_by(&self, i: usize) -> Option<CoveringLink> {
        let j = self.cover[i]?;
        // A link without its block cannot happen (foreign key); such a todo
        // counts as unlinked, like the sidebar's.
        let block = self.blocks[j].as_ref()?;
        Some(CoveringLink {
            link: self.todos[j].link.clone()?,
            block_title: block.title.clone(),
            block_start_min: block.start_min,
            block_end_min: block.end_min,
        })
    }

    /// The (day, block start) of the nearest link of `i`, if it has one.
    fn cover_slot(&self, i: usize) -> Option<(Date, Minutes)> {
        let j = self.cover[i]?;
        let block = self.blocks[j].as_ref()?;
        Some((self.todos[j].link.as_ref()?.date, block.start_min))
    }

    /// The occurrence (item id and day) todo `j` is itself linked to.
    fn link_key(&self, j: usize) -> Option<(String, Date)> {
        self.todos[j]
            .link
            .as_ref()
            .map(|l| (l.item_id.clone(), l.date))
    }

    /// Whether the nearest link of `i` is to an occurrence that has ended as
    /// of `at`. A link whose block is gone cannot happen (foreign key); its
    /// end is unknown, so it has ended once its day is past.
    fn cover_ended(&self, i: usize, at: Moment) -> bool {
        let Some(j) = self.cover[i] else {
            return false;
        };
        let Some(link) = self.todos[j].link.as_ref() else {
            return false;
        };
        match &self.blocks[j] {
            Some(block) => at.has_ended(link.date, block.end_min),
            None => link.date < at.today,
        }
    }

    /// Whether the nearest link of `i` is to an occurrence that has not
    /// ended as of `at`.
    fn covered_ahead(&self, i: usize, at: Moment) -> bool {
        self.cover[i].is_some() && !self.cover_ended(i, at)
    }

    /// Whether `i` is in the pool: an open leaf that no link to an occurrence
    /// that has not ended covers.
    fn in_pool(&self, i: usize, at: Moment) -> bool {
        self.open_leaf[i] && !self.covered_ahead(i, at)
    }

    /// The order in which the fill takes leaf `i`: earliest effective due
    /// date first (overdue counts as today, none comes last), then highest
    /// priority, then creation order.
    fn fill_key(&self, i: usize, today: Date) -> FillKey {
        let due = self.effective_due[i].map(|d| d.max(today));
        (due.is_none(), due, Reverse(self.effective_priority[i]), i)
    }

    /// The units the fill may place as of `at`: the pool (open leaves no
    /// link to an occurrence that has not ended covers) that have an
    /// estimate, with their effective due date and priority. `position` is
    /// the creation order.
    pub(crate) fn fill_units(&self, at: Moment) -> Vec<Unit> {
        (0..self.todos.len())
            .filter(|&i| self.in_pool(i, at))
            .filter_map(|i| {
                Some(Unit {
                    id: self.todos[i].id.clone(),
                    estimate_min: self.todos[i].estimate_min?,
                    due: self.effective_due[i],
                    priority: self.effective_priority[i],
                    position: i64::try_from(i).unwrap_or(i64::MAX),
                })
            })
            .collect()
    }

    /// For each occurrence (item id and day) any todo is linked to, the
    /// *leaves* it covers and the remaining estimate of the work linked to it.
    ///
    /// A leaf is covered by the occurrence its nearest link points at (its
    /// own, or the closest linked ancestor's), so a linked parent contributes
    /// its leaves and not itself. A leaf is an open todo without open
    /// children, or a done todo without children. `open` and `done` count
    /// those by state. `remaining_min` adds up
    /// [`Forest::remaining_estimate`] over the open todos that are linked to
    /// the occurrence themselves.
    pub(crate) fn linked_work(&self) -> HashMap<(String, Date), LinkedWork> {
        let mut work: HashMap<(String, Date), LinkedWork> = HashMap::new();
        for (i, todo) in self.todos.iter().enumerate() {
            let Some(key) = self.cover[i].and_then(|j| self.link_key(j)) else {
                continue;
            };
            let entry = work.entry(key).or_default();
            if todo.done {
                if self.children[i].is_empty() {
                    entry.done += 1;
                }
            } else if self.open_leaf[i] {
                entry.open += 1;
            }
        }
        for j in (0..self.todos.len()).filter(|&j| !self.todos[j].done) {
            if let Some(key) = self.link_key(j) {
                let entry = work.entry(key).or_default();
                entry.remaining_min = entry
                    .remaining_min
                    .saturating_add(self.remaining_estimate(j));
            }
        }
        work
    }

    /// The minutes of work still to do for the open linked todo `j`: the
    /// estimates of the open leaves its link covers (a descendant with a link
    /// of its own goes with that link). If it covers leaves but none has an
    /// estimate, its own estimate, the original guess, counts instead. If it
    /// covers no open leaves, it counts nothing, so work linked elsewhere is
    /// never counted twice. A leaf covers itself, so it counts its own
    /// estimate, or zero without one.
    fn remaining_estimate(&self, j: usize) -> u32 {
        let guess = self.todos[j].estimate_min.unwrap_or(0);
        if self.open_leaf[j] {
            return guess;
        }
        let open_children = |n: usize| {
            self.children[n]
                .iter()
                .copied()
                .filter(|&c| !self.todos[c].done)
        };
        let mut covered_leaves = false;
        let mut parts: Option<u32> = None;
        let mut stack: Vec<usize> = open_children(j).collect();
        while let Some(c) = stack.pop() {
            if self.todos[c].link.is_some() {
                continue;
            }
            if self.open_leaf[c] {
                covered_leaves = true;
                if let Some(estimate) = self.todos[c].estimate_min {
                    parts = Some(parts.unwrap_or(0).saturating_add(estimate));
                }
            } else {
                stack.extend(open_children(c));
            }
        }
        match (covered_leaves, parts) {
            (_, Some(sum)) => sum,
            (true, None) => guess,
            (false, None) => 0,
        }
    }

    /// The node for `i`, with its subtree if `with_children`.
    fn node(&self, i: usize, with_children: bool) -> TodoNode {
        TodoNode {
            todo: self.todos[i].clone(),
            children: if with_children {
                self.children[i]
                    .iter()
                    .map(|&c| self.node(c, true))
                    .collect()
            } else {
                Vec::new()
            },
            effective_due: self.effective_due[i],
            effective_priority: self.effective_priority[i],
            parts_min: self.parts_min[i],
            unestimated_parts: self.unestimated[i],
            covered_by: self.covered_by(i),
        }
    }

    /// The facts about each root tree that decide its group.
    fn tree_facts(&self, at: Moment) -> HashMap<usize, TreeFacts> {
        let mut facts: HashMap<usize, TreeFacts> = HashMap::new();
        for (i, todo) in self.todos.iter().enumerate() {
            if !todo.done {
                facts
                    .entry(self.root_of[i])
                    .or_default()
                    .observe_open(self, i, at);
            }
        }
        facts
    }

    /// The sidebar lists as of `at`. See [`Store::todo_groups`].
    fn groups(&self, at: Moment) -> TodoGroups {
        let mut groups = TodoGroups {
            open_count: self.todos.iter().filter(|t| !t.done).count(),
            done_count: 0,
            carried_trees: Vec::new(),
            inbox_trees: Vec::new(),
            scheduled_trees: Vec::new(),
            done_recent_trees: Vec::new(),
        };
        self.fill_trees(at, &mut groups);
        groups
    }

    /// Places each root tree in one list of `groups` and fills the `*_trees`
    /// lists and the done count.
    fn fill_trees(&self, at: Moment, groups: &mut TodoGroups) {
        let facts = self.tree_facts(at);
        let mut carried = Vec::new();
        let mut inbox = Vec::new();
        let mut scheduled = Vec::new();
        let mut done_roots = Vec::new();
        for &root in &self.roots {
            if self.all_done[root] {
                groups.done_count += self.size[root];
                done_roots.push(root);
                continue;
            }
            let Some(tree) = facts.get(&root) else {
                continue;
            };
            if tree.carried {
                carried.push(root);
            } else if let Some(key) = tree.pool_best {
                inbox.push((key, root));
            } else {
                // Trees without any link sort last.
                let slot_key = (tree.earliest_slot.is_none(), tree.earliest_slot, root);
                scheduled.push((slot_key, root));
            }
        }
        inbox.sort_by_key(|(key, _)| *key);
        scheduled.sort_by_key(|(key, _)| *key);

        let node = |root: &usize| self.node(*root, true);
        groups.carried_trees = carried.iter().map(node).collect();
        groups.inbox_trees = inbox.iter().map(|(_, r)| r).map(node).collect();
        groups.scheduled_trees = scheduled.iter().map(|(_, r)| r).map(node).collect();
        groups.done_recent_trees = self.recent_done(done_roots).iter().map(node).collect();
    }

    /// The [`RECENT_DONE`] roots of `done_roots` (in creation order) whose
    /// trees were finished last, in creation order. See
    /// [`TodoGroups::done_recent_trees`] for the ranking.
    fn recent_done(&self, mut done_roots: Vec<usize>) -> Vec<usize> {
        // Best first: the latest time (a tree without one last), then the
        // later position.
        done_roots.sort_by_cached_key(|&root| (Reverse(self.latest_done_at(root)), Reverse(root)));
        done_roots.truncate(RECENT_DONE);
        done_roots.sort_unstable();
        done_roots
    }

    /// The latest `done_at` of the todo `i` and everything below it.
    fn latest_done_at(&self, i: usize) -> Option<i64> {
        self.children[i]
            .iter()
            .filter_map(|&c| self.latest_done_at(c))
            .chain(self.todos[i].done_at)
            .max()
    }

    /// The flat nodes selected by `filter`, in creation order.
    fn tasks(&self, filter: TaskFilter) -> Vec<TodoNode> {
        (0..self.todos.len())
            .filter(|&i| {
                let open = !self.todos[i].done;
                match filter {
                    TaskFilter::All => true,
                    TaskFilter::Open => open,
                    TaskFilter::Unscheduled { today, now } => {
                        open && !self.covered_ahead(i, Moment { today, now })
                    }
                    TaskFilter::Leaves => self.open_leaf[i],
                }
            })
            .map(|i| self.node(i, false))
            .collect()
    }
}

impl Store {
    /// The todo `id` with its whole subtree, or `None` if there is no such
    /// todo. Every node carries the values derived from the tree around it
    /// (see [`TodoNode`]), so a subtree reports the due date and priority it
    /// inherits from above it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if a stored date is not a real
    /// day, [`StoreError::MalformedValue`] if a stored priority or estimate is
    /// out of range and [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::{NewTask, Store, TaskFields};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let root = store.add_todo("Write report")?;
    /// store.add_task(&NewTask {
    ///     fields: TaskFields { estimate_min: Some(30), ..TaskFields::new("Draft") },
    ///     parent_id: Some(root.clone()),
    ///     link: None,
    /// })?;
    /// let tree = store.todo_tree(&root)?.expect("exists");
    /// assert_eq!(tree.children.len(), 1);
    /// assert_eq!(tree.parts_min, Some(30));
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn todo_tree(&self, id: &str) -> Result<Option<TodoNode>, StoreError> {
        let forest = Forest::load(&self.conn)?;
        Ok(forest.position(id).map(|i| forest.node(i, true)))
    }

    /// Lists todos as flat nodes in creation order. The nodes carry their
    /// effective values but not their children (use [`Store::todo_tree`] for
    /// a subtree). See [`TaskFilter`] for what each filter keeps.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if a stored date is not a real
    /// day, [`StoreError::MalformedValue`] if a stored priority or estimate is
    /// out of range and [`StoreError::Sqlite`] on database failure.
    pub fn tasks(&self, filter: TaskFilter) -> Result<Vec<TodoNode>, StoreError> {
        Ok(Forest::load(&self.conn)?.tasks(filter))
    }

    /// Builds the sidebar lists as of `today` and `now` (minutes after local
    /// midnight of `today`; the prototype's `renderTodos`, extended for
    /// trees). Every root tree lands in exactly one of
    /// *carried over*, *inbox* or *scheduled*, and finished roots in *done*;
    /// the module documentation has the rules.
    ///
    /// A tree is carried over when an open *leaf* of it is linked (itself or
    /// through an ancestor) to an occurrence that has ended: one on a past
    /// day, or a block that ended earlier today. A parent's own ended link
    /// does not count once its parts have moved on, so refilling the leaves
    /// into new blocks takes the tree out of *carried over*.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if a stored date is not a real
    /// day, [`StoreError::MalformedValue`] if a stored priority or estimate is
    /// out of range and [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::Store;
    ///
    /// let mut store = Store::open_in_memory()?;
    /// store.add_todo("Buy milk")?;
    /// let groups = store.todo_groups(Date::parse("2026-10-11")?, 480)?;
    /// assert_eq!(groups.inbox_trees.len(), 1);
    /// assert!(groups.carried_trees.is_empty() && groups.scheduled_trees.is_empty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn todo_groups(&self, today: Date, now: Minutes) -> Result<TodoGroups, StoreError> {
        Ok(Forest::load(&self.conn)?.groups(Moment { today, now }))
    }
}
