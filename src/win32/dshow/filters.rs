//! IFilterGraph::EnumFilters: an enumerator of the filters in a graph
//! (`filter::in_graph` has their order). The Windows Media
//! Player control walks them to the video renderer, asks that filter's
//! pin for the film's window (IOverlay::GetWindowHandle) and shows the
//! window itself. The enumerator's results are Windows 98 SE's
//! (fixtures/probe-dshow-enum-filters): once a filter has joined or left
//! the graph, Next and Skip fail until Reset reads the filters again.
//!
//! The graph's audio renderer, its splitter and its file source aren't
//! filters here, so the enumerator doesn't give them.

use super::filter::{add_refs, in_graph};
use super::graph::graph_of;
use super::{
    E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, IID_IENUM_FILTERS, Kind, S_FALSE, S_OK,
    VFW_E_ENUM_OUT_OF_SYNC, put32,
};
use crate::cpu::Cpu;

/// A filter in a graph: one of ours by its object, or a program's by its
/// IBaseFilter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    pub own: bool,
    pub at: u32,
}

/// An enumerator of the graph `graph`'s filters: those it had when the
/// enumerator last read them, and the place of the next one to give. It
/// takes no reference on them: it gives one only while the graph still
/// has the same filters.
#[derive(Clone, Debug, Default)]
pub struct FilterEnum {
    pub graph: u32,
    pub filters: Vec<Member>,
    pub next: u32,
}

/// The enumerator `this`: its object and what it holds.
fn enumerator(cpu: &mut Cpu, this: u32) -> Result<(u32, FilterEnum), u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::FilterEnum { e }) => Ok((id, e.clone())),
        _ => Err(E_POINTER),
    }
}

/// `enumerator`, or an error when the graph's filters have changed since
/// it read them.
fn in_sync(cpu: &mut Cpu, this: u32) -> Result<(u32, FilterEnum), u32> {
    let (id, e) = enumerator(cpu, this)?;
    if in_graph(cpu, e.graph) == e.filters {
        Ok((id, e))
    } else {
        Err(VFW_E_ENUM_OUT_OF_SYNC)
    }
}

/// A filter of the program's joined or left the graph `graph`: every
/// enumerator of its filters is out of sync until Reset, also once the
/// graph has the same ones again.
pub(super) fn out_of_sync(cpu: &mut Cpu, graph: u32) {
    for o in &mut super::state(cpu).objects {
        if let Kind::FilterEnum { e } = &mut o.kind
            && e.graph == graph
        {
            // No graph has this one.
            e.filters = vec![Member::default()];
        }
    }
}

/// Keep `new` as the state of the enumerator `id`.
fn keep(cpu: &mut Cpu, id: u32, new: FilterEnum) {
    if let Some(Kind::FilterEnum { e }) = super::kind(cpu, id) {
        *e = new;
    }
}

/// Give a new enumerator to `out`.
fn give(cpu: &mut Cpu, e: FilterEnum, out: u32) -> Option<u32> {
    hr!(put32(cpu, out, 0));
    let id = super::add(cpu, Kind::FilterEnum { e });
    Some(super::give_new(cpu, id, &IID_IENUM_FILTERS, out))
}

/// IFilterGraph::EnumFilters(this, out).
pub fn enum_filters(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let graph = hr!(graph_of(cpu, args[0]));
    let filters = in_graph(cpu, graph);
    let e = FilterEnum {
        graph,
        filters,
        next: 0,
    };
    give(cpu, e, args[1])
}

/// IEnumFilters::Next(this, count, filters, fetched): the next `count`
/// filters, with a reference taken on each. S_FALSE when fewer are left.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, out, fetched] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    if fetched != 0 {
        hr!(put32(cpu, fetched, 0));
    } else if count > 1 {
        return Some(E_INVALIDARG);
    }
    let (id, mut e) = hr!(in_sync(cpu, this));
    let left = &e.filters[(e.next as usize).min(e.filters.len())..];
    let given = left[..left.len().min(count as usize)].to_vec();
    // The array is checked before a reference is taken, which a failed
    // write would leave behind.
    if !given.is_empty() && !cpu.bus.guest_probe(out, 4 * given.len(), true) {
        return Some(E_POINTER);
    }
    let mut places = Vec::new();
    for m in &given {
        let at = if m.own {
            super::pointer(cpu, m.at)
        } else {
            m.at
        };
        if at == 0 {
            // The heap is full: what was taken goes back.
            for m in given.iter().take(places.len()).filter(|m| m.own) {
                super::drop_ref(cpu, m.at);
            }
            return Some(E_OUTOFMEMORY);
        }
        places.push(at);
    }
    for (k, &at) in places.iter().enumerate() {
        cpu.bus.guest_write_32(out + 4 * k as u32, at);
    }
    let n = given.len() as u32;
    e.next += n;
    keep(cpu, id, e);
    if fetched != 0 {
        hr!(put32(cpu, fetched, n));
    }
    let theirs: Vec<u32> = given.iter().filter(|m| !m.own).map(|m| m.at).collect();
    add_refs(cpu, &theirs, if n == count { S_OK } else { S_FALSE })
}

/// IEnumFilters::Skip(this, count): E_INVALIDARG with none left. One past
/// the last goes to the end.
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, mut e) = hr!(in_sync(cpu, args[0]));
    let left = (e.filters.len() as u32).saturating_sub(e.next);
    if left == 0 {
        return Some(E_INVALIDARG);
    }
    e.next += args[1].min(left);
    keep(cpu, id, e);
    Some(if args[1] > left { S_FALSE } else { S_OK })
}

/// IEnumFilters::Reset(this): the graph's filters as they are now, from
/// the first.
pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, mut e) = hr!(enumerator(cpu, args[0]));
    e.filters = in_graph(cpu, e.graph);
    e.next = 0;
    keep(cpu, id, e);
    Some(S_OK)
}

/// IEnumFilters::Clone(this, out): an enumerator at the same place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, e) = hr!(enumerator(cpu, args[0]));
    give(cpu, e, args[1])
}

crate::state_fields!(Member { own, at });
crate::state_fields!(FilterEnum {
    graph,
    filters,
    next
});
