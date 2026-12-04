//! The fields that decide whether translated code may read and write a
//! Banshee's or Voodoo3's memory by itself (`Bus::banshee_direct`), kept
//! so that every change to them is counted. The recompiler asks for that
//! answer each time it enters translated code, about a million times a
//! second in Quake II, and nearly always gets the same one. It asks
//! again only when the count moved since it last asked (`dynrec`'s
//! `card_state`), which reads one number instead of fields spread over
//! the card's and the bus's state.
//!
//! The card's fields, and the bus's that change while a program runs
//! (the VGA's adapter, the VESA frame buffer's address, whether an idle
//! proof runs), sit in the wrappers here, whose values only change
//! through methods that count the change. The rest change only as the
//! machine is put together or a state loads (the RAM's and the VESA
//! memory's sizes, which cards are in), and the code that changes them
//! counts it with `bump`. A debug build checks the kept answer each time.
//!
//! The count is the thread's, and the wrappers can't leave the thread
//! they were made on: none of them is `Send` or `Sync` (`Local`), which
//! the compiler checks below. So every change to a watched field, and
//! every check of the count, runs on the thread that owns the machine,
//! and a machine never moves to another thread's count. The machines
//! are already bound to their threads (`frame_cap::Shared` is an `Rc`,
//! and the libretro core keeps its machine in a thread-local), but the
//! wrappers don't rely on that. Machines on one thread, as in tests,
//! share the count: a change on one makes the recompiler of each ask
//! again, which costs a question and leaves every answer right.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::ops::{Deref, DerefMut};

use crate::savestate::{Reader, Result, State, Writer};
use std::marker::PhantomData;

/// Keeps a wrapper on its thread: neither `Send` nor `Sync`.
type Local = PhantomData<*const ()>;

/// `Send` or `Sync` for any of the wrappers wouldn't compile: each
/// `impl` below then applies to them, and `item` is ambiguous.
trait NotSendOrSync<A> {
    fn item() {}
}
impl<T: ?Sized> NotSendOrSync<()> for T {}
impl<T: ?Sized + Send> NotSendOrSync<u8> for T {}
impl<T: ?Sized + Sync> NotSendOrSync<u16> for T {}
const _: fn() = || {
    let _ = <Watched<u8> as NotSendOrSync<_>>::item;
    let _ = <WatchedCell<u8> as NotSendOrSync<_>>::item;
    let _ = <WatchedRefCell<u8> as NotSendOrSync<_>>::item;
};

thread_local! {
    static EPOCH: Cell<u64> = const { Cell::new(0) };
}

/// The count of changes to watched fields on this thread so far.
#[inline]
pub fn epoch() -> u64 {
    EPOCH.with(Cell::get)
}

/// Count a change, and give the count after it.
#[inline]
pub fn bump() -> u64 {
    EPOCH.with(|e| {
        let next = e.get().wrapping_add(1);
        e.set(next);
        next
    })
}

/// A value whose changes are counted: reads through `Deref`, and every
/// mutable borrow (`DerefMut`) counts as a change. So does making one,
/// a copy (`Clone`) included, as one can be put in place of another.
#[derive(Debug, PartialEq, Eq)]
pub struct Watched<T>(T, Local);

impl<T: Clone> Clone for Watched<T> {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

impl<T: Default> Default for Watched<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Watched<T> {
    pub fn new(value: T) -> Self {
        bump();
        Self(value, PhantomData)
    }
}

/// A watched value compares with a plain one as its value does.
impl<T: PartialEq> PartialEq<T> for Watched<T> {
    fn eq(&self, other: &T) -> bool {
        self.0 == *other
    }
}

impl<T> Deref for Watched<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Watched<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        bump();
        &mut self.0
    }
}

impl<T: State> State for Watched<T> {
    fn save(&self, w: &mut Writer) {
        self.0.save(w);
    }

    fn load(&mut self, r: &mut Reader) -> Result<()> {
        bump();
        self.0.load(r)
    }
}

/// A `Cell` whose `set` counts as a change when it changes the value. A
/// set to the value it has, as when the workers are found idle again,
/// leaves the count, so the recompiler keeps its answer.
#[derive(Debug)]
pub struct WatchedCell<T: Copy>(Cell<T>, Local);

impl<T: Copy + PartialEq> WatchedCell<T> {
    pub fn new(value: T) -> Self {
        bump();
        Self(Cell::new(value), PhantomData)
    }

    #[inline]
    pub fn get(&self) -> T {
        self.0.get()
    }

    #[inline]
    pub fn set(&self, value: T) {
        if self.0.get() != value {
            bump();
            self.0.set(value);
        }
    }
}

/// A `RefCell` whose mutable borrows count as a change.
#[derive(Debug)]
pub struct WatchedRefCell<T>(RefCell<T>, Local);

impl<T> WatchedRefCell<T> {
    pub fn new(value: T) -> Self {
        bump();
        Self(RefCell::new(value), PhantomData)
    }

    #[inline]
    pub fn borrow(&self) -> Ref<'_, T> {
        self.0.borrow()
    }

    #[inline]
    pub fn borrow_mut(&self) -> RefMut<'_, T> {
        bump();
        self.0.borrow_mut()
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        bump();
        self.0.get_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_move_the_epoch_and_reads_do_not() {
        let mut value = Watched::new(1u32);
        let cell = WatchedCell::new(false);
        let mut shared = WatchedRefCell::new(vec![1u8]);
        let start = epoch();
        let _ = *value + cell.get() as u32 + shared.borrow().len() as u32;
        assert_eq!(epoch(), start, "reads");
        *value = 2;
        assert_ne!(epoch(), start, "Watched");
        let next = epoch();
        cell.set(true);
        assert_ne!(epoch(), next, "WatchedCell");
        let next = epoch();
        cell.set(true);
        assert_eq!(epoch(), next, "WatchedCell set to its value");
        shared.borrow_mut().push(2);
        assert_ne!(epoch(), next, "WatchedRefCell::borrow_mut");
        let next = epoch();
        shared.get_mut().clear();
        assert_ne!(epoch(), next, "WatchedRefCell::get_mut");
    }
}
