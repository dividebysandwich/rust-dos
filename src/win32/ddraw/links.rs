//! The links between surfaces: what is attached to what, and which
//! surfaces flip together.
//!
//! DirectDraw keeps a list of attachments on each surface. CreateSurface
//! makes those between the parts of a complex surface, and the program
//! makes others with AddAttachedSurface. This module has the list, the
//! rules by which links come and go, and the caps that follow from them.
//! The surfaces' memory, and the calls that a program makes, are in
//! `surface`.
//!
//! What Windows calls the parts (`ddrawi.h`, the DirectX driver kit's
//! header, names them; the words here are ours):
//!
//! | Here | Windows |
//! |---|---|
//! | `Surface::attached`, newest first | `lpAttachList`, a list of `ATTACHLIST` |
//! | `Link::to`, `Link::held` | `lpAttached`, `lpIAttached` |
//! | `Link::implicit` | `DDAL_IMPLICIT` |
//! | the surfaces that have a link to one (`linked_to`) | `lpAttachListFrom` |
//! | `Surface::made`'s DDSCAPS_BACKBUFFER | `DDRAWISURF_BACKBUFFER` |
//!
//! A link says nothing about its kind in itself. Four follow from the two
//! surfaces:
//!
//! - A mipmap and its next level. One mipmap has one level under it.
//! - A surface and its depth buffer, or a depth buffer and its surface.
//! - Two surfaces that flip (`Link::flips`). They are in a ring: A to B,
//!   B to C and C to A. The program made the links from A to B and from B
//!   to C, so they are explicit. DirectDraw made the one that closes the
//!   ring, which is implicit, and A is the front buffer. In a complex
//!   surface every link is implicit. A surface attached to one of a ring
//!   goes into it right after that one.
//! - A texture and a plain surface, which have nothing to do with each
//!   other.
//!
//! DeleteAttachedSurface takes explicit links only. Where it takes the
//! last buffer of a ring, the one before it gets a new closing link, and
//! that one holds a reference of the front buffer, which the first one
//! doesn't. It goes when the ring does.
//!
//! A surface in a ring has DDSCAPS_FLIP, the front buffer
//! DDSCAPS_FRONTBUFFER too and the one after it DDSCAPS_BACKBUFFER. Out of
//! the ring it loses them, and gets back a DDSCAPS_BACKBUFFER that it was
//! made with.
//!
//! The evidence is the logs of `fixtures/probe-ddraw-attach-mipmap/`,
//! from Windows 98 SE with DirectX 6.1 and 8.0a, on an S3 ViRGE and on a
//! Voodoo3.

use super::surface::{
    DDSCAPS_BACKBUFFER, DDSCAPS_FLIP, DDSCAPS_FRONTBUFFER, DDSCAPS_MIPMAP,
    DDSCAPS2_CUBEMAP_ALLFACES, Surface, vtable_of,
};
use super::{State, state};
use crate::cpu::Cpu;
use crate::win32::Win32;

/// One surface's link to another: the surface that is attached (`to`),
/// the interface of it that the link holds a reference of, or 0
/// (`held`), whether the two flip (`flips`), and whether DirectDraw made
/// it, for a complex surface or to close a ring (`implicit`).
///
/// It takes 8 bytes, the two flags in bits that ids and interfaces leave
/// free: a HAL walks a texture's links at every draw (`level_under`).
/// The flag that the two flip is in the id's top bit, so that the link
/// names no surface for a lookup by its raw id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    to: u32,
    held: u32,
}

/// The bit of `Link::to` that says the two flip.
const FLIPS: u32 = 1 << 31;
/// The bit of `Link::held` that says DirectDraw made the link: an
/// interface's block on the heap is 8-aligned.
const IMPLICIT: u32 = 1;

impl Link {
    pub fn new(to: u32, held: u32, flips: bool, implicit: bool) -> Link {
        debug_assert!(to & FLIPS == 0 && held & IMPLICIT == 0);
        Link {
            to: to | if flips { FLIPS } else { 0 },
            held: held | u32::from(implicit),
        }
    }

    /// The surface that is attached, by its id.
    pub fn to(self) -> u32 {
        self.to & !FLIPS
    }

    /// The interface of it that the link holds a reference of, or 0.
    pub fn held(self) -> u32 {
        self.held & !IMPLICIT
    }

    pub fn flips(self) -> bool {
        self.to & FLIPS != 0
    }

    pub fn implicit(self) -> bool {
        self.held & IMPLICIT != 0
    }

    fn set_flips(&mut self) {
        self.to |= FLIPS;
    }
}

/// A surface's links, the newest first: the order in which
/// GetAttachedSurface and EnumAttachedSurfaces find them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links(pub Vec<Link>);

impl std::ops::Deref for Links {
    type Target = Vec<Link>;
    fn deref(&self) -> &Vec<Link> {
        &self.0
    }
}

impl std::ops::DerefMut for Links {
    fn deref_mut(&mut self) -> &mut Vec<Link> {
        &mut self.0
    }
}

/// The version of the W32 section whose surfaces have `Link`s. Those
/// before it have (surface, interface) pairs, the oldest first, with
/// interface 0 in a complex surface.
pub const LINKS_SAVED: u16 = 200;

crate::state_fields!(Link { to, held });

impl crate::savestate::State for Links {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.0.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        if r.version().is_none_or(|v| v >= LINKS_SAVED) {
            return self.0.load(r);
        }
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        pairs.load(r)?;
        let link = |&(to, held): &(u32, u32)| Link::new(to, held, false, held == 0);
        let added = pairs.iter().filter(|p| p.1 != 0).rev();
        let own = pairs.iter().filter(|p| p.1 == 0);
        self.0 = added.chain(own).map(link).collect();
        Ok(())
    }
}

/// Make the links of a state saved before `LINKS_SAVED` those of this
/// version: say which ones flip, and close the rings, which had no link
/// from their last buffer to the front one.
pub fn mend(win32: &mut Win32, version: u16) {
    if version >= LINKS_SAVED {
        return;
    }
    let st = &mut win32.ddraw;
    let flipping = |s: &Surface| s.caps[0] & DDSCAPS_FLIP != 0;
    for id in st.ids(|o| o.surface.is_some()) {
        if let Some(s) = st.surface_mut(id) {
            // Only a back buffer joined a chain, and kept that cap in it.
            s.made.0 = s.caps[0] & DDSCAPS_BACKBUFFER;
        }
    }
    let fronts = st.ids(|o| {
        let s = o.surface.as_ref();
        s.is_some_and(|s| s.caps[0] & DDSCAPS_FRONTBUFFER != 0 && flipping(s) && s.backbuffers > 0)
    });
    for front in fronts {
        let mut ring = vec![front];
        // A complex surface's ring, all of whose links DirectDraw made.
        let mut complex = true;
        loop {
            let at = ring[ring.len() - 1];
            let buffer = |l: &Link| st.surface(l.to()).is_some_and(flipping);
            let next = st.surface(at).and_then(|s| {
                let own = s.attached.iter().position(|l| l.implicit() && buffer(l));
                own.or_else(|| s.attached.iter().position(buffer))
            });
            let Some(i) = next else { break };
            let Some(s) = st.surface_mut(at) else { break };
            let to = s.attached[i].to;
            if ring.contains(&to) {
                break;
            }
            complex &= s.attached[i].implicit();
            s.attached[i].set_flips();
            ring.push(to);
        }
        if ring.len() < 2 {
            continue;
        }
        // In a complex surface the closing link comes after the last
        // buffer's own links, as `make_complex` puts it, and its buffers
        // weren't made as back buffers. Elsewhere it is the newest link.
        if complex {
            for &id in &ring {
                if let Some(s) = st.surface_mut(id) {
                    s.made.0 = 0;
                }
            }
        }
        if let Some(s) = st.surface_mut(ring[ring.len() - 1]) {
            if complex {
                s.attached.push(closing(front, 0));
            } else {
                s.attached.insert(0, closing(front, 0));
            }
        }
    }
}

/// The link that closes a ring at its front buffer.
fn closing(front: u32, held: u32) -> Link {
    Link::new(front, held, true, true)
}

/// Give the surfaces of a complex surface, `ids`, the links `pairs`, by
/// their places in `ids` and each surface's in the order they are found.
/// With `flips` they are the buffers of a ring, whose closing link this
/// adds.
pub fn make_complex(st: &mut State, ids: &[u32], pairs: &[(usize, usize)], flips: bool) {
    for &(from, to) in pairs {
        let link = Link::new(ids[to], 0, flips, true);
        if let Some(s) = st.surface_mut(ids[from]) {
            s.attached.push(link);
        }
    }
    if flips
        && let [front, .., last] = *ids
        && let Some(s) = st.surface_mut(last)
    {
        s.attached.push(closing(front, 0));
    }
}

/// The link from the surface `id` to `other`.
pub fn find(st: &State, id: u32, other: u32) -> Option<Link> {
    let s = st.surface(id)?;
    s.attached.iter().copied().find(|l| l.to() == other)
}

/// Whether the link from the surface `id` to `other` is between mipmaps,
/// which a call names by the right interface only (`named_by`).
pub fn joins_mipmaps(st: &State, id: u32, other: u32) -> bool {
    let mipmap = |id| {
        st.surface(id)
            .is_some_and(|s| s.caps[0] & DDSCAPS_MIPMAP != 0)
    };
    mipmap(id) && mipmap(other)
}

/// Whether the interface `iface` of the surface that `link` goes to names
/// the link. A call names a surface by one of its interfaces, and Windows
/// 98 SE knows an attached one by the interface it was attached with, or
/// the version's that made the complex surface: by another it isn't
/// attached (`fixtures/probe-ddraw-attach-mipmap/`, ddmip7.c). The probe
/// has mipmaps only.
pub fn named_by(st: &State, link: Link, iface: u32) -> bool {
    if link.held() != 0 {
        return link.held() == iface;
    }
    st.object(link.to()).is_some_and(|o| {
        let made = o.surface.as_ref().map(|s| vtable_of(s.version) as u32);
        let mut own = o.ifaces.iter().filter(|i| Some(i.vtable) == made);
        own.any(|i| i.address == iface)
    })
}

/// The surfaces that have a link to the surface `id`. This looks at every
/// surface: calls that draws make walk links forward only.
pub fn linked_to(st: &State, id: u32) -> Vec<u32> {
    st.ids(|o| {
        let s = o.surface.as_ref();
        s.is_some_and(|s| s.attached.iter().any(|l| l.to() == id))
    })
}

/// The next buffer of the ring that the surface `id` is in.
fn next_buffer(st: &State, id: u32) -> Option<Link> {
    let s = st.surface(id)?;
    s.attached.iter().copied().find(|l| l.flips())
}

/// The surfaces that flip with the surface `id`, from it on round the
/// ring. Just `id` if it is in none.
pub fn ring(st: &State, id: u32) -> Vec<u32> {
    let mut ring = vec![id];
    let mut at = id;
    while let Some(next) = next_buffer(st, at).filter(|l| !ring.contains(&l.to())) {
        ring.push(next.to());
        at = next.to();
    }
    ring
}

/// Whether the surface `id` is in a ring.
pub fn in_ring(st: &State, id: u32) -> bool {
    next_buffer(st, id).is_some()
}

/// The front buffer of the ring that the surface `id` is in. A surface
/// made with DDSCAPS_FRONTBUFFER keeps that cap behind the front one.
pub fn front_of(st: &State, id: u32) -> Option<u32> {
    if !in_ring(st, id) {
        return None;
    }
    let ring = ring(st, id);
    let has = |caps: u32| {
        let both = DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER;
        let mut of = ring.iter().copied();
        of.find(|&m| st.surface(m).is_some_and(|s| s.caps[0] & both == caps))
    };
    has(DDSCAPS_FRONTBUFFER).or_else(|| has(DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER))
}

/// The next level of the mipmap `s`: a mipmap no larger than it among
/// its links that don't flip. A HAL asks this for every level of a
/// texture at every draw, so it looks at `s`'s own links alone, and a
/// link that flips is passed over by its raw id, which names no surface
/// (`FLIPS`).
pub fn level_under(st: &State, s: &Surface) -> Option<u32> {
    if s.caps[0] & DDSCAPS_MIPMAP == 0 {
        return None;
    }
    // A cube map's face has the other faces attached too: its levels
    // are of the same face.
    let face = |caps: &[u32; 4]| caps[1] & DDSCAPS2_CUBEMAP_ALLFACES;
    for l in s.attached.iter() {
        let Some(u) = st.surface(l.to) else { continue };
        if u.caps[0] & DDSCAPS_MIPMAP != 0
            && u.width <= s.width
            && u.height <= s.height
            && face(&u.caps) == face(&s.caps)
        {
            return Some(l.to);
        }
    }
    None
}

fn set(st: &mut State, id: u32, clear: u32, caps: u32) {
    if let Some(s) = st.surface_mut(id) {
        s.caps[0] = s.caps[0] & !clear | caps;
    }
}

/// The surface `id` is in no ring any more.
fn leave(st: &mut State, id: u32) {
    let made = st.surface(id).map_or(0, |s| s.made.0);
    set(
        st,
        id,
        DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER,
        made & DDSCAPS_BACKBUFFER,
    );
}

/// Attach `other` to the surface `id`, holding its interface `held`,
/// which has a reference for it. With `flips` the two flip: they make a
/// ring, or `other` goes into `id`'s after it.
pub fn add(st: &mut State, id: u32, other: u32, held: u32, flips: bool) {
    let link = Link::new(other, held, flips, false);
    if !flips {
        if let Some(s) = st.surface_mut(id) {
            s.attached.insert(0, link);
        }
        return;
    }
    let old = take_next(st, id);
    let caps = |st: &State, id: u32| st.surface(id).map_or(0, |s| s.caps[0]);
    let Some(old) = old else {
        // A surface made as a back buffer is one here too, and what is
        // attached to it is the front one.
        if caps(st, id) & DDSCAPS_BACKBUFFER != 0 {
            set(st, id, 0, DDSCAPS_FLIP);
            set(st, other, 0, DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER);
        } else {
            set(st, id, 0, DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER);
            set(st, other, 0, DDSCAPS_FLIP | DDSCAPS_BACKBUFFER);
        }
        put_next(st, id, link);
        put_next(st, other, closing(id, 0));
        return;
    };
    put_next(st, id, link);
    put_next(st, other, old);
    set(st, other, DDSCAPS_BACKBUFFER, DDSCAPS_FLIP);
    if front_of(st, id) == Some(id) {
        set(st, old.to(), DDSCAPS_BACKBUFFER, 0);
        set(st, other, 0, DDSCAPS_BACKBUFFER);
    }
}

/// Take the surface `id`'s link to the next buffer of its ring from it.
fn take_next(st: &mut State, id: u32) -> Option<Link> {
    let i = st.surface(id)?.attached.iter().position(|l| l.flips())?;
    Some(st.surface_mut(id)?.attached.remove(i))
}

fn put_next(st: &mut State, id: u32, link: Link) {
    if let Some(s) = st.surface_mut(id) {
        s.attached.insert(0, link);
    }
}

/// Take the link from the surface `id` to `other`, which the program
/// made, away. Returns the interfaces whose references the links that
/// went held, for the caller to release.
pub fn remove(cpu: &mut Cpu, id: u32, other: u32) -> Vec<u32> {
    let Some(link) = find(state(cpu), id, other) else {
        return Vec::new();
    };
    let st = state(cpu);
    if !link.flips() {
        if let Some(s) = st.surface_mut(id) {
            s.attached.retain(|l| l.to() != other);
        }
        return held([link]);
    }
    let front = front_of(st, id);
    take_next(st, id);
    let Some(after) = take_next(st, other) else {
        return held([link]);
    };
    if after.to() == id {
        // The two were all of the ring. A front buffer keeps its caps
        // where the other was made as one too.
        let caps = |id: u32| st.surface(id).map_or(0, |s| s.caps[0]);
        let odd = caps(id) & caps(other) & DDSCAPS_FRONTBUFFER != 0;
        if odd {
            set(st, id, 0, DDSCAPS_BACKBUFFER);
        } else {
            leave(st, id);
        }
        leave(st, other);
        return held([link, after]);
    }
    leave(st, other);
    if front == Some(id) {
        set(st, after.to(), 0, DDSCAPS_BACKBUFFER);
    }
    // The last buffer went: the one before it closes the ring now.
    let mut next = after;
    if after.implicit() && front == Some(after.to()) && after.held() == 0 {
        next = closing(after.to(), hold(cpu, after.to()));
    }
    put_next(state(cpu), id, next);
    held([link])
}

/// A reference of the surface `id`, and the interface that has it.
fn hold(cpu: &mut Cpu, id: u32) -> u32 {
    let version = state(cpu).surface(id).map_or(1, |s| s.version);
    let iface = super::iface(cpu, id, vtable_of(version));
    super::add_ref(cpu, iface);
    iface
}

/// The surface `id` goes away: a ring that it is in ends, and its other
/// surfaces flip no more and are free for other rings. All the links to
/// and from it go. Returns the interfaces whose references those that went
/// held, for the caller to release, and the surfaces that lost a link
/// to it.
pub fn dissolve(st: &mut State, id: u32) -> (Vec<u32>, Vec<u32>) {
    let mut gone = Vec::new();
    if in_ring(st, id) {
        for buffer in ring(st, id) {
            gone.extend(take_next(st, buffer));
            leave(st, buffer);
        }
    }
    if let Some(s) = st.surface_mut(id) {
        gone.append(&mut s.attached.0);
    }
    // A link to the surface that goes holds a reference of it: it goes
    // with its last one only, so there is none to release.
    let from = linked_to(st, id);
    for &other in &from {
        if let Some(s) = st.surface_mut(other) {
            s.attached.retain(|l| l.to() != id);
        }
    }
    gone.retain(|l| l.to() != id);
    (held(gone), from)
}

fn held(links: impl IntoIterator<Item = Link>) -> Vec<u32> {
    let links = links.into_iter().map(|l| l.held());
    links.filter(|&held| held != 0).collect()
}

#[cfg(test)]
mod tests {
    use super::super::Object;
    use super::super::surface::{
        DDSCAPS_COMPLEX, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_PRIMARYSURFACE, DDSCAPS_ZBUFFER,
    };
    use super::*;
    use crate::savestate::{Reader, State as _, Writer};

    /// The links of `pairs` as a state from before `LINKS_SAVED` keeps
    /// them, loaded.
    fn loaded(pairs: &[(u32, u32)]) -> Links {
        let old = LINKS_SAVED - 1;
        let mut w = Writer::new();
        w.section(b"W32 ", old, |w| pairs.to_vec().save(w));
        let mut r = Reader::new(&w.buf);
        let mut section = r.section_of(b"W32 ", &[old]).unwrap();
        let mut links = Links::default();
        links.load(&mut section).unwrap();
        links
    }

    fn link(to: u32, held: u32, flips: bool, implicit: bool) -> Link {
        Link::new(to, held, flips, implicit)
    }

    /// A state from before has a complex primary surface (1) with its back
    /// buffer (2), to which the program attached a depth buffer (3), and
    /// a plain surface (4) to which it attached a back buffer (5), which
    /// made the two flip. They load as links: those of the complex surface
    /// implicit, the program's explicit, and each ring closed by an
    /// implicit link from its last buffer to its front one.
    #[test]
    fn an_older_states_attachments_become_links() {
        let flip = DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER;
        let surfaces = [
            (
                DDSCAPS_PRIMARYSURFACE | DDSCAPS_COMPLEX | flip,
                1,
                vec![(2, 0)],
            ),
            (
                DDSCAPS_COMPLEX | DDSCAPS_FLIP | DDSCAPS_BACKBUFFER,
                0,
                vec![(3, 0x5000)],
            ),
            (DDSCAPS_ZBUFFER, 0, vec![]),
            (DDSCAPS_OFFSCREENPLAIN | flip, 1, vec![(5, 0x6000)]),
            (
                DDSCAPS_OFFSCREENPLAIN | DDSCAPS_BACKBUFFER | DDSCAPS_FLIP,
                0,
                vec![],
            ),
        ];
        let mut win32 = Win32::default();
        for (caps, backbuffers, pairs) in surfaces {
            let surface = Surface {
                caps: [caps, 0, 0, 0],
                backbuffers,
                attached: loaded(&pairs),
                ..Default::default()
            };
            let object = Object {
                surface: Some(surface),
                ..Default::default()
            };
            win32.ddraw.add(object);
        }
        mend(&mut win32, LINKS_SAVED - 1);
        let st = &win32.ddraw;
        let links = |id: u32| st.surface(id).unwrap().attached.0.clone();
        assert_eq!(links(1), [link(2, 0, true, true)]);
        let closing = link(1, 0, true, true);
        // As a fresh complex surface has it: the closing link after the
        // one the program made.
        assert_eq!(links(2), [link(3, 0x5000, false, false), closing]);
        assert_eq!(links(3), []);
        assert_eq!(links(4), [link(5, 0x6000, true, false)]);
        assert_eq!(links(5), [link(4, 0, true, true)]);
        assert_eq!(ring(st, 1), [1, 2]);
        assert_eq!(ring(st, 5), [5, 4]);
        assert_eq!(front_of(st, 5), Some(4));
        let made = |id: u32| *st.surface(id).unwrap().made;
        assert_eq!(
            [1, 2, 3, 4, 5].map(made),
            [0, 0, 0, 0, DDSCAPS_BACKBUFFER]
        );
    }
}
