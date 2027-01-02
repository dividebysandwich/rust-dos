//! Lights: IDirect3DLight, Direct3D 3 to 6's lights, which shine on
//! what a device draws when they are in its current viewport. Direct3D
//! 3's D3DLIGHT is always on; Direct3D 5's D3DLIGHT2 has a flag for it.

use super::super::{
    DDERR_ALREADYINITIALIZED, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, State, state,
};
use super::device::RETAINED_SAVED;
use super::pipeline::{
    LIGHT_DIRECTIONAL, LIGHT_GLSPOT, LIGHT_PARALLELPOINT, LIGHT_POINT, LIGHT_SPOT, Law, Light,
};
use super::{D3D_OK, D3dObject, probe, read_dwords, write_dwords};
use crate::cpu::Cpu;
use crate::savestate::Since;

/// A light.
#[derive(Clone, Debug, Default)]
pub struct LightObject {
    /// The version of IDirect3D it was made through.
    pub version: u32,
    pub set: bool,
    /// D3DLIGHT2's words after its size: the type, color, position,
    /// direction, range, falloff, attenuations, theta, phi and flags.
    pub data: [u32; 19],
    /// The viewport it is in.
    pub viewport: u32,
    /// Retained Mode put it there, and changes it with each Render
    /// (`viewport::set_lights`).
    pub retained: Since<RETAINED_SAVED, bool>,
    /// Whether SetLight was given a D3DLIGHT, which lights in its own way
    /// (`old_light`). None for a light set before a state of an older
    /// version was saved, which doesn't say.
    pub first: Since<FIRST_SAVED, Option<bool>>,
}

impl LightObject {
    /// How the light fades and shines. One from an older state that
    /// doesn't say which structure it was set with is taken for a
    /// D3DLIGHT2, unless that would be no light: SetLight takes no GLSPOT
    /// of it, and a point or spot light with a range of 0 lights nothing.
    fn law(&self) -> Law {
        let first = self.first.unwrap_or_else(|| {
            let range = f32::from_bits(self.data[11]);
            match self.data[0] {
                LIGHT_POINT | LIGHT_SPOT => range <= 0.0,
                kind => kind == LIGHT_GLSPOT,
            }
        });
        if first { Law::Light1 } else { Law::Light2 }
    }

    /// Whether the light is on and has a colour, so that a draw lights with
    /// it (`old_light::for_draw`), and then how it fades and shines and its
    /// type. It reads the words alone: every draw before Direct3D 7 on a
    /// card that lights asks it of each light of its viewport.
    fn counts(&self) -> Option<(Law, u32)> {
        let w = &self.data;
        let dark = w[1..4].iter().all(|&c| f32::from_bits(c) == 0.0);
        let on = self.set && w[18] & D3DLIGHT_ACTIVE != 0 && !dark;
        on.then(|| (self.law(), w[0]))
    }

    /// The light as the pipeline has it, or None for one that is off. Its
    /// color is its diffuse and specular color.
    fn shining(&self) -> Option<Light> {
        let w = &self.data;
        if !self.set || w[18] & D3DLIGHT_ACTIVE == 0 {
            return None;
        }
        let f = |i: usize| f32::from_bits(w[i]);
        let color = [f(1), f(2), f(3), f(4)];
        Some(Light {
            kind: w[0],
            diffuse: color,
            specular: if w[18] & D3DLIGHT_NO_SPECULAR != 0 {
                [0.0; 4]
            } else {
                color
            },
            ambient: [0.0; 4],
            position: [f(5), f(6), f(7)],
            direction: [f(8), f(9), f(10)],
            range: f(11),
            falloff: f(12),
            attenuation: [f(13), f(14), f(15)],
            theta: f(16),
            phi: f(17),
            law: self.law(),
        })
    }
}

/// The W32 save-state version from which a light knows whether it is a
/// D3DLIGHT.
pub const FIRST_SAVED: u16 = 272;

crate::state_fields!(LightObject {
    version,
    set,
    data,
    viewport,
    retained,
    first
});

const D3DLIGHT_ACTIVE: u32 = 0x1;
const D3DLIGHT_NO_SPECULAR: u32 = 0x2;

/// The sizes of D3DLIGHT and D3DLIGHT2.
const SIZE1: u32 = 76;
const SIZE2: u32 = 80;

/// The light of the interface `this`: its id.
pub fn light_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let (_, id) = super::of(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    get(cpu, id).ok_or(DDERR_INVALIDOBJECT)?;
    Ok(id)
}

fn get(cpu: &mut Cpu, id: u32) -> Option<&mut LightObject> {
    super::object(cpu, id)?.light.as_mut()
}

/// The light `id` goes: its viewport, which held it, had let it go.
pub fn destroyed(_: &mut Cpu, _id: u32, _l: LightObject) {}

/// The Direct3D object `id`, to read.
fn object(ddraw: &State, id: u32) -> Option<&D3dObject> {
    ddraw.object(id)?.d3d.as_ref()
}

/// The lights that are on in the viewport `viewport`, as the pipeline has
/// them. They come one at a time: a draw that lights makes its list of
/// them (`old_light::of_draw`).
pub fn lights_on(ddraw: &State, viewport: u32) -> impl Iterator<Item = Light> + '_ {
    let held = object(ddraw, viewport).and_then(|o| o.viewport.as_ref());
    held.into_iter()
        .flat_map(|v| &v.lights)
        .filter_map(move |&(id, _)| object(ddraw, id)?.light.as_ref()?.shining())
}

/// Whether a card that transforms and lights can't light with the lights of
/// the viewport `viewport`: what `old_light::card_takes` says of them as a
/// draw has them, asked of the lights' words without making one. Every
/// draw of such a device asks, one without lighting too.
pub fn card_lacks(ddraw: &State, viewport: u32) -> bool {
    const MOST: usize = crate::toadforce::caps::LIGHTS as usize;
    let held = object(ddraw, viewport).and_then(|o| o.viewport.as_ref());
    let lights = held.into_iter().flat_map(|v| &v.lights);
    let mut counted = lights.filter_map(|&(id, _)| object(ddraw, id)?.light.as_ref()?.counts());
    // A D3DLIGHT2's parallel point light goes as a directional one.
    let lacked = |(i, (law, kind)): (usize, (Law, u32))| {
        i >= MOST || law == Law::Light1 && kind == LIGHT_PARALLELPOINT
    };
    counted.by_ref().enumerate().any(lacked)
}

/// Whether Retained Mode put the light `id` into the viewport it is in.
pub fn is_retained(cpu: &mut Cpu, id: u32) -> bool {
    get(cpu, id).is_some_and(|l| *l.retained)
}

/// The light `id` is in no viewport any more. The program can have a
/// reference of it, and put it into one itself.
pub fn leaves_viewport(cpu: &mut Cpu, id: u32) {
    if let Some(l) = get(cpu, id) {
        l.viewport = 0;
        *l.retained = false;
    }
}

/// Give the light `id` a D3DLIGHT: its words after the size. It is on.
pub fn put(cpu: &mut Cpu, id: u32, light: &[u32; 18]) {
    if let Some(l) = get(cpu, id) {
        l.data[..18].copy_from_slice(light);
        l.data[18] = D3DLIGHT_ACTIVE;
        l.set = true;
        l.first = Since(Some(true));
    }
}

/// Initialize(this, d3d): it was.
pub fn initialize(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_ALREADYINITIALIZED)
}

/// The longest range of a D3DLIGHT2 (D3DLIGHT_RANGE_MAX), the square root
/// of the largest number.
const RANGE_MAX: f32 = 1.844_674_3e19;

/// Whether SetLight takes the light `data` (the structure's words after
/// its size, as `LightObject::data`) in a structure of `size` bytes.
/// Windows 98 SE looks at a D3DLIGHT2 only: it refuses GLSPOT and types
/// there aren't, a range below 0, past the longest or that is no number,
/// a spot or a directional light whose direction has no length, and a
/// spot whose angles are out of order or out of 0 to pi
/// (fixtures/probe-d3d-old-lights, the "set", "bad" and "edge" lines). A
/// falloff below 0 it takes, and a spot's angles at their ends: a theta of
/// 0, theta equal to phi, and a phi of pi. A spot's angle that is no number
/// it refuses, and a spot's or a directional light's direction such as 0 0
/// 1e-25, whose square a float takes for 0.
pub fn takes(size: u32, data: &[u32; 19]) -> bool {
    if size == SIZE1 {
        return true;
    }
    let f = |i: usize| f32::from_bits(data[i]);
    let (kind, range, theta, phi) = (data[0], f(11), f(16), f(17));
    let pointing = f(8) * f(8) + f(9) * f(9) + f(10) * f(10) > 0.0;
    let cone = theta >= 0.0 && theta <= phi && phi <= std::f32::consts::PI;
    (LIGHT_POINT..=LIGHT_PARALLELPOINT).contains(&kind)
        && (0.0..=RANGE_MAX).contains(&range)
        && (pointing || !matches!(kind, LIGHT_SPOT | LIGHT_DIRECTIONAL))
        && (cone || kind != LIGHT_SPOT)
}

/// SetLight(this, light): D3DLIGHT or D3DLIGHT2, of a type it takes. The
/// light stays as it was when it is refused.
pub fn set_light(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(light_of(cpu, this));
    if !probe(cpu, at, 4, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(at);
    if !(size == SIZE1 || size == SIZE2) || !probe(cpu, at, size, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let mut data = read_dwords::<19>(cpu, at + 4);
    if size == SIZE1 {
        data[18] = D3DLIGHT_ACTIVE;
    }
    if !takes(size, &data) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if let Some(l) = get(cpu, id) {
        l.data = data;
        l.set = true;
        l.first = Since(Some(size == SIZE1));
    }
    Some(D3D_OK)
}

/// GetLight(this, light): the structure that SetLight was given, its size
/// included, whichever of the two sizes the program asks for
/// (fixtures/probe-d3d-old-lights, the "set" lines).
pub fn get_light(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(light_of(cpu, this));
    if !probe(cpu, at, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(at);
    if !(size == SIZE1 || size == SIZE2) || !probe(cpu, at, size, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let light = get(cpu, id).cloned().unwrap_or_default();
    let size = match *light.first {
        Some(true) => SIZE1,
        Some(false) => SIZE2,
        // Never set, or set before a state that doesn't say was saved.
        None => size,
    };
    if !probe(cpu, at, size, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let n = (size as usize - 4) / 4;
    write_dwords(cpu, at, &[size]);
    write_dwords(cpu, at + 4, &light.data[..n]);
    Some(D3D_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SetLight and GetLight give what they do on Windows 98 SE in the
    /// probe's "set" lines: a structure's own size comes back into a buffer
    /// of either, and a refused light leaves the one before.
    #[test]
    fn a_light_comes_back_in_the_structure_it_was_set_with() {
        use crate::win32::ddraw::{Object, add_object};
        let mut cpu = crate::win32::test_machine::spinning("d3d-old-light-get");
        let at = cpu.esp() - 0x100;
        let ddraw = add_object(&mut cpu, Object::default());
        let object = super::super::D3dObject {
            light: Some(LightObject::default()),
            ..Default::default()
        };
        super::super::add(&mut cpu, ddraw, object, super::super::V_LIGHT, at).unwrap();
        let this = cpu.bus.guest_read_32(at);
        let results = include_str!(
            "../../../../fixtures/probe-d3d-old-lights/results-voodoo3-win98se-86box.txt"
        );
        let mut checked = 0;
        for line in results.lines().filter(|l| l.starts_with("  set ")) {
            let (what, result) = line.split_once(": ").unwrap();
            let number = |text: &str, word: &str| -> String {
                let rest = text.split_once(&format!("{word} ")).unwrap().1;
                rest.split([' ', ',']).next().unwrap().to_string()
            };
            let range = |text: &str| number(text, "range").parse::<f32>().unwrap().to_bits();
            let mut words = [0; 20];
            words[0] = number(what, "set").parse().unwrap();
            words[1] = number(what, "type").parse().unwrap();
            words[12] = range(what);
            words[19] = number(what, "flags").parse().unwrap();
            // The probe's lights point along z, with a cone of 3 to 3.1.
            (words[11], words[17], words[18]) = (1f32.to_bits(), 3f32.to_bits(), 3.1f32.to_bits());
            write_dwords(&mut cpu, at, &words);
            let mut parts = result.split(", ");
            let hex = |text: &str| u32::from_str_radix(text, 16).unwrap();
            let set = set_light(&mut cpu, &[this, at]);
            assert_eq!(set, Some(hex(parts.next().unwrap())), "{line}");
            for size in [SIZE1, SIZE2] {
                let part = parts.next().unwrap();
                write_dwords(&mut cpu, at, &[0xEEEE_EEEE; 20]);
                write_dwords(&mut cpu, at, &[size]);
                let hr = get_light(&mut cpu, &[this, at]);
                assert_eq!(hr, Some(hex(&number(part, &format!("get {size}")))));
                let got = read_dwords::<20>(&mut cpu, at);
                let want = [
                    number(part, "size").parse().unwrap(),
                    number(part, "type").parse().unwrap(),
                    range(part),
                    hex(&number(part, "flags")),
                ];
                assert_eq!([got[0], got[1], got[12], got[19]], want, "{line}");
                checked += 1;
            }
        }
        assert_eq!(checked, 66);
    }

    /// A light from a state that doesn't say which structure it was set
    /// with still lights: a point light with a range of 0, which had no
    /// limit when the state was saved, gives nothing as a D3DLIGHT2.
    #[test]
    fn a_light_of_an_older_state_still_lights() {
        let law = |first: Option<bool>, kind: u32, range: f32| {
            let mut l = LightObject {
                first: Since(first),
                ..LightObject::default()
            };
            (l.data[0], l.data[11]) = (kind, range.to_bits());
            l.law()
        };
        assert_eq!(law(None, LIGHT_POINT, 0.0), Law::Light1);
        assert_eq!(law(None, LIGHT_SPOT, 0.0), Law::Light1);
        assert_eq!(law(None, LIGHT_GLSPOT, 50.0), Law::Light1);
        assert_eq!(law(None, LIGHT_POINT, 50.0), Law::Light2);
        assert_eq!(law(None, LIGHT_DIRECTIONAL, 0.0), Law::Light2);
        // One that SetLight set is what it was set with.
        assert_eq!(law(Some(false), LIGHT_POINT, 0.0), Law::Light2);
        assert_eq!(law(Some(true), LIGHT_POINT, 50.0), Law::Light1);
    }
}
