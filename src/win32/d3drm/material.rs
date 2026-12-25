//! Retained Mode materials on Windows 98 SE: a power, and the specular,
//! emissive and ambient colors.
//!
//! The object is like a mesh's or a texture's (`visual`). What it draws is
//! in `render`. See fixtures/probe-d3drm-objects.

use super::{
    BAD_TYPE, BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, com, dll_index, scene, visual,
};
use crate::savestate::Since;

#[derive(Clone, Debug)]
pub(super) struct Material {
    pub power: f32,
    pub specular: [f32; 3],
    pub emissive: [f32; 3],
    ambient: [f32; 3],
    /// The program set the ambient color.
    own_ambient: bool,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            power: 0.0,
            specular: [1.0; 3],
            emissive: [0.0; 3],
            ambient: [0.0; 3],
            own_ambient: false,
        }
    }
}

crate::state_fields!(Material {
    power,
    specular,
    emissive,
    ambient,
    own_ambient
});

pub(super) const SPECULAR: usize = 0;
pub(super) const EMISSIVE: usize = 1;
pub(super) const AMBIENT: usize = 2;

impl Material {
    /// A material of an X file.
    pub fn with(power: f32, specular: [f32; 3], emissive: [f32; 3]) -> Self {
        Material {
            power,
            specular,
            emissive,
            ..Material::default()
        }
    }

    /// The color that ambient light shines on in place of the group's,
    /// once the program set it.
    pub fn ambient(&self) -> Option<[f32; 3]> {
        self.own_ambient.then_some(self.ambient)
    }

    fn color(&mut self, which: usize) -> &mut [f32; 3] {
        match which {
            SPECULAR => &mut self.specular,
            EMISSIVE => &mut self.emissive,
            _ => &mut self.ambient,
        }
    }
}

/// CreateMaterial(power, out). IDirect3DRM3's gives an
/// IDirect3DRMMaterial2, whose methods past the first interface's a program
/// can call at once.
pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(root) = super::root(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[2], 0) {
        return Some(BAD_VALUE);
    }
    let power = super::float(args[1]);
    if power < 0.0 {
        return Some(BAD_VALUE);
    }
    let Some(base) = visual::new_material(cpu, root) else {
        return Some(E_OUTOFMEMORY);
    };
    let material = Material {
        power,
        ..Material::default()
    };
    scene::state(cpu, |s| s.materials.insert(base, material));
    let third = com::interface_of(cpu, dll_index(), args[0])
        .is_some_and(|(table, _)| table == super::VT_D3DRM3);
    com::write_out(cpu, args[2], base + u32::from(third) * com::HEADER);
    Some(0)
}

fn with<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Material) -> T) -> Option<T> {
    let base = visual::material(cpu, this)?;
    scene::state(cpu, |s| s.materials.get_mut(&base).map(f))
}

/// SetPower(power). One below 0 fails and changes nothing.
pub(super) fn set_power(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let power = super::float(args[1]);
    let set = with(cpu, args[0], |m| {
        if power < 0.0 {
            return BAD_VALUE;
        }
        m.power = power;
        0
    });
    Some(set.unwrap_or(D3DRMERR_BADVALUE))
}

pub(super) fn power(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let power = with(cpu, args[0], |m| m.power);
    super::ret_float(cpu, power.unwrap_or(0.0))
}

/// SetSpecular, SetEmissive and SetAmbient(red, green, blue), which take
/// values below 0 and over 1 too.
pub(super) fn set<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let color = [1, 2, 3].map(|i| super::float(args[i]));
    let set = with(cpu, args[0], |m| {
        *m.color(WHICH) = color;
        m.own_ambient |= WHICH == AMBIENT;
    });
    Some(set.map_or(D3DRMERR_BADVALUE, |()| 0))
}

pub(super) fn get<const WHICH: usize>(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(color) = with(cpu, args[0], |m| *m.color(WHICH)) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1..4]
        .iter()
        .any(|&out| !cpu.bus.guest_probe(out, 4, true))
    {
        return Some(BAD_VALUE);
    }
    for (&out, value) in args[1..4].iter().zip(color) {
        cpu.bus.guest_write_32(out, value.to_bits());
    }
    Some(0)
}

/// Mesh's SetGroupMaterial(id, material), or none with a null pointer.
/// Unlike the other setters it succeeds without that group.
pub(super) fn set_group(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if visual::mesh(cpu, args[0]).is_none() {
        return Some(D3DRMERR_BADVALUE);
    }
    let new = match args[2] {
        0 => 0,
        at => match visual::material(cpu, at) {
            Some(base) => base,
            None => return Some(BAD_TYPE),
        },
    };
    visual::change_groups(cpu, args, new, |g| {
        std::mem::replace(&mut g.material, Since(new)).0
    })?;
    visual::settle(cpu, 0)
}

/// Mesh's GetGroupMaterial(id, out).
pub(super) fn of_group(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let material = visual::with_mesh(cpu, args[0], |mesh| {
        Some(*mesh.groups.get(args[1] as usize)?.material)
    });
    let Some(material) = material else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, args[2], material.unwrap_or(0)) {
        return Some(BAD_VALUE);
    }
    let Some(material) = material else {
        return Some(BAD_VALUE);
    };
    visual::retain(cpu, material);
    Some(0)
}
