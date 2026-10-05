//! Tuple queries over component columns.
//!
//! # Why this module uses `unsafe` (DECISIONS.md D-029)
//!
//! A `for` loop over `(&mut A, &B)` must hand out a `&mut A` for each entity
//! while earlier ones may still be alive. Safe Rust cannot express "many
//! `&mut` into one `Vec`, at different indices, in data-dependent order". The
//! `&mut T` fetch therefore keeps a raw pointer to the column's data and
//! creates each `&mut` from it.
//!
//! This is sound because:
//! 1. The column is held through a `RefMut` for the query's whole lifetime,
//!    so nothing else can read or write it, and it cannot grow or shrink
//!    (which would move the data).
//! 2. A query yields each entity at most once (the driving column's entity
//!    list has no duplicates), and each entity maps to exactly one slot, so
//!    two yielded `&mut` never alias.
//! 3. Items borrow the `Query` (`iter(&mut self)`), so a second iterator or
//!    `get` cannot overlap with the first.
//! 4. Two accesses to the same column in one query (`(&mut A, &A)`) fail at
//!    borrow time via `RefCell`, before any pointer exists.
//!
//! The ECS tests run under Miri in CI to check these claims.

#![allow(unsafe_code)]

use std::cell::{Ref, RefMut};
use std::marker::PhantomData;

use crate::storage::SparseSet;
use crate::world::{World, borrow, borrow_mut};
use crate::{Component, Entity};

mod sealed {
    pub trait Data {}
    pub trait Filter {}
}

/// What a query fetches per entity: `&T`, `&mut T`, or a tuple of up to 4.
/// Sealed: implemented only in this crate.
pub trait QueryData: sealed::Data {
    type Item<'q>;
    #[doc(hidden)]
    type State<'w>;

    #[doc(hidden)]
    fn borrow_state(world: &World) -> Option<Self::State<'_>>;

    /// The smallest entity list among this query's columns, to drive iteration.
    #[doc(hidden)]
    fn driver<'s>(state: &'s Self::State<'_>) -> &'s [Entity];

    /// # Safety
    /// For a given `state`, must not be called twice with the same entity
    /// while an item from the first call is still alive.
    #[doc(hidden)]
    unsafe fn fetch<'q>(state: &'q Self::State<'_>, entity: Entity) -> Option<Self::Item<'q>>;
}

/// A filter that narrows a query without fetching data: `With<T>`,
/// `Without<T>`, `()`, or a tuple of up to 4. Sealed.
pub trait QueryFilter: sealed::Filter {
    #[doc(hidden)]
    type State<'w>;

    /// `None` means the filter can never match (so the query is empty).
    #[doc(hidden)]
    fn borrow_state(world: &World) -> Option<Self::State<'_>>;

    /// A candidate driving list, if this filter requires a component.
    #[doc(hidden)]
    fn driver<'s>(state: &'s Self::State<'_>) -> Option<&'s [Entity]>;

    #[doc(hidden)]
    fn matches(state: &Self::State<'_>, entity: Entity) -> bool;
}

// ---- &T --------------------------------------------------------------------

impl<T: Component> sealed::Data for &T {}

impl<T: Component> QueryData for &T {
    type Item<'q> = &'q T;
    type State<'w> = Ref<'w, SparseSet<T>>;

    fn borrow_state(world: &World) -> Option<Self::State<'_>> {
        world.column::<T>().map(borrow)
    }

    fn driver<'s>(state: &'s Self::State<'_>) -> &'s [Entity] {
        &state.entities
    }

    unsafe fn fetch<'q>(state: &'q Self::State<'_>, entity: Entity) -> Option<Self::Item<'q>> {
        state.get(entity)
    }
}

// ---- &mut T ----------------------------------------------------------------

#[doc(hidden)]
pub struct MutState<'w, T> {
    guard: RefMut<'w, SparseSet<T>>,
    /// Points at `guard.data`'s buffer. Valid while `guard` lives, because the
    /// exclusive borrow prevents the `Vec` from reallocating.
    data: *mut T,
}

impl<T: Component> sealed::Data for &mut T {}

impl<T: Component> QueryData for &mut T {
    type Item<'q> = &'q mut T;
    type State<'w> = MutState<'w, T>;

    fn borrow_state(world: &World) -> Option<Self::State<'_>> {
        let mut guard = borrow_mut(world.column::<T>()?);
        let data = guard.data.as_mut_ptr();
        Some(MutState { guard, data })
    }

    fn driver<'s>(state: &'s Self::State<'_>) -> &'s [Entity] {
        &state.guard.entities
    }

    unsafe fn fetch<'q>(state: &'q Self::State<'_>, entity: Entity) -> Option<Self::Item<'q>> {
        let slot = state.guard.slot(entity)?;
        // SAFETY: `slot < data.len()` (returned by `slot`), the buffer is
        // exclusively borrowed and stable for `'q` (see `MutState::data`), and
        // the caller guarantees no other live item for this entity, so this
        // `&mut` aliases nothing. See the module docs.
        Some(unsafe { &mut *state.data.add(slot) })
    }
}

// ---- Filters -----------------------------------------------------------------

/// Matches entities that have a `T` (without fetching it).
pub struct With<T>(PhantomData<fn() -> T>);
/// Matches entities that do not have a `T`.
pub struct Without<T>(PhantomData<fn() -> T>);

impl sealed::Filter for () {}
impl<T> sealed::Filter for With<T> {}
impl<T> sealed::Filter for Without<T> {}

impl QueryFilter for () {
    type State<'w> = ();
    fn borrow_state(_: &World) -> Option<()> {
        Some(())
    }
    fn driver(_: &()) -> Option<&[Entity]> {
        None
    }
    fn matches(_: &(), _: Entity) -> bool {
        true
    }
}

impl<T: Component> QueryFilter for With<T> {
    type State<'w> = Ref<'w, SparseSet<T>>;
    fn borrow_state(world: &World) -> Option<Self::State<'_>> {
        world.column::<T>().map(borrow)
    }
    fn driver<'s>(state: &'s Self::State<'_>) -> Option<&'s [Entity]> {
        Some(&state.entities)
    }
    fn matches(state: &Self::State<'_>, entity: Entity) -> bool {
        state.contains(entity)
    }
}

impl<T: Component> QueryFilter for Without<T> {
    type State<'w> = Option<Ref<'w, SparseSet<T>>>;
    fn borrow_state(world: &World) -> Option<Self::State<'_>> {
        Some(world.column::<T>().map(borrow))
    }
    fn driver<'s>(_: &'s Self::State<'_>) -> Option<&'s [Entity]> {
        None
    }
    fn matches(state: &Self::State<'_>, entity: Entity) -> bool {
        state.as_ref().is_none_or(|set| !set.contains(entity))
    }
}

// ---- Tuples ------------------------------------------------------------------

fn shortest<'s>(a: &'s [Entity], b: &'s [Entity]) -> &'s [Entity] {
    if b.len() < a.len() { b } else { a }
}

macro_rules! tuple_impls {
    ($($name:ident),+) => {
        impl<$($name: QueryData),+> sealed::Data for ($($name,)+) {}

        impl<$($name: QueryData),+> QueryData for ($($name,)+) {
            type Item<'q> = ($($name::Item<'q>,)+);
            type State<'w> = ($($name::State<'w>,)+);

            fn borrow_state(world: &World) -> Option<Self::State<'_>> {
                Some(($($name::borrow_state(world)?,)+))
            }

            #[allow(non_snake_case)]
            fn driver<'s>(state: &'s Self::State<'_>) -> &'s [Entity] {
                let ($($name,)+) = state;
                let mut best: Option<&'s [Entity]> = None;
                $(
                    let d = $name::driver($name);
                    best = Some(match best { Some(b) => shortest(b, d), None => d });
                )+
                best.expect("tuple has at least one element")
            }

            #[allow(non_snake_case)]
            unsafe fn fetch<'q>(state: &'q Self::State<'_>, entity: Entity) -> Option<Self::Item<'q>> {
                let ($($name,)+) = state;
                // SAFETY: forwarded from the caller; each element fetches from
                // a different column (same-column pairs fail at borrow time).
                Some(($(unsafe { $name::fetch($name, entity)? },)+))
            }
        }
    };
}

macro_rules! filter_tuple_impls {
    ($($name:ident),+) => {
        impl<$($name: QueryFilter),+> sealed::Filter for ($($name,)+) {}

        impl<$($name: QueryFilter),+> QueryFilter for ($($name,)+) {
            type State<'w> = ($($name::State<'w>,)+);

            fn borrow_state(world: &World) -> Option<Self::State<'_>> {
                Some(($($name::borrow_state(world)?,)+))
            }

            #[allow(non_snake_case)]
            fn driver<'s>(state: &'s Self::State<'_>) -> Option<&'s [Entity]> {
                let ($($name,)+) = state;
                let mut best: Option<&'s [Entity]> = None;
                $(
                    if let Some(d) = $name::driver($name) {
                        best = Some(match best { Some(b) => shortest(b, d), None => d });
                    }
                )+
                best
            }

            #[allow(non_snake_case)]
            fn matches(state: &Self::State<'_>, entity: Entity) -> bool {
                let ($($name,)+) = state;
                true $(&& $name::matches($name, entity))+
            }
        }
    };
}

tuple_impls!(A);
tuple_impls!(A, B);
tuple_impls!(A, B, C);
tuple_impls!(A, B, C, D);

filter_tuple_impls!(A);
filter_tuple_impls!(A, B);
filter_tuple_impls!(A, B, C);
filter_tuple_impls!(A, B, C, D);

// ---- Query -------------------------------------------------------------------

/// A borrowed view of the world for one query. Holds its column borrows until
/// dropped. Get one from [`World::query`] or [`World::query_filtered`].
pub struct Query<'w, D: QueryData, F: QueryFilter = ()> {
    /// `None` when a required column does not exist (the query is empty).
    state: Option<(D::State<'w>, F::State<'w>)>,
}

impl<'w, D: QueryData, F: QueryFilter> Query<'w, D, F> {
    pub(crate) fn new(world: &'w World) -> Self {
        let state = D::borrow_state(world).and_then(|d| Some((d, F::borrow_state(world)?)));
        Self { state }
    }

    /// Iterates matching entities and their data.
    pub fn iter(&mut self) -> QueryIter<'_, 'w, D, F> {
        let (entities, state) = match &self.state {
            Some((d, f)) => {
                let driver = match F::driver(f) {
                    Some(fd) => shortest(D::driver(d), fd),
                    None => D::driver(d),
                };
                (driver, Some((d, f)))
            }
            None => (&[][..], None),
        };
        QueryIter {
            entities: entities.iter(),
            state,
            _query: PhantomData,
        }
    }

    /// The data for one entity, if it matches.
    pub fn get(&mut self, entity: Entity) -> Option<D::Item<'_>> {
        let (d, f) = self.state.as_ref()?;
        if !F::matches(f, entity) {
            return None;
        }
        // SAFETY: the item borrows `self` mutably, so no other item from this
        // query can be alive at the same time.
        unsafe { D::fetch(d, entity) }
    }

    /// Number of matching entities. Walks the query.
    pub fn count(&mut self) -> usize {
        self.iter().count()
    }
}

/// Iterator returned by [`Query::iter`]. Yields `(Entity, item)`.
pub struct QueryIter<'q, 'w, D: QueryData, F: QueryFilter> {
    entities: std::slice::Iter<'q, Entity>,
    state: Option<(&'q D::State<'w>, &'q F::State<'w>)>,
    _query: PhantomData<&'q mut Query<'w, D, F>>,
}

impl<'q, 'w, D: QueryData, F: QueryFilter> Iterator for QueryIter<'q, 'w, D, F> {
    type Item = (Entity, D::Item<'q>);

    fn next(&mut self) -> Option<Self::Item> {
        let (d, f) = self.state?;
        for &entity in self.entities.by_ref() {
            if !F::matches(f, entity) {
                continue;
            }
            // SAFETY: the driving list has no duplicates and the iterator
            // advances past each entity, so each is fetched at most once.
            if let Some(item) = unsafe { D::fetch(d, entity) } {
                return Some((entity, item));
            }
        }
        None
    }
}
