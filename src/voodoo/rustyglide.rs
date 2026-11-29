//! Voodoo Graphics mirror adapter for rustyglide/wgpu.
//!
//! DOS overlays reach this through the emulated card, including Redguard.
//! Unsupported register combinations fail explicitly instead of claiming
//! that the translated picture represents the card's output.
use super::mirror::{self, Command as M};
use bytemuck::Zeroable;
use rustyglide_core::{DrawVertex, combine::Combine, command::*, types::*};
use rustyglide_wgpu::{Gpu, Renderer};
use std::collections::HashMap;

type TextureLevels = Vec<(u32, u32, Vec<u8>)>;

pub struct Backend {
    gpu: Gpu,
    renderer: Option<Renderer>,
    buffers: Vec<u32>,
    front: usize,
    pub draws: usize,
    pub vertices: usize,
    accurate: bool,
    textures: HashMap<u32, (u32, u32)>,
    uploads: HashMap<u32, TextureLevels>,
    clut: [u32; 33],
}

fn texture_scale(decoded: (u32, u32), first_level: i32) -> [f32; 2] {
    let level = 2.0f32.powi(first_level);
    [
        1.0 / (decoded.0 as f32 * level),
        1.0 / (decoded.1 as f32 * level),
    ]
}

fn bit(word: u32, index: u32) -> bool {
    word & (1 << index) != 0
}
fn rgba(word: u32) -> [f32; 4] {
    [
        ((word >> 16) & 255) as f32 / 255.0,
        ((word >> 8) & 255) as f32 / 255.0,
        (word & 255) as f32 / 255.0,
        (word >> 24) as f32 / 255.0,
    ]
}
fn expand(word: u16) -> [u8; 4] {
    let r = ((word >> 11) & 31) as u8;
    let g = ((word >> 5) & 63) as u8;
    let b = (word & 31) as u8;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
        255,
    ]
}
fn function(zero: bool, subtract: bool, add: u32) -> Result<u32, String> {
    match (zero, subtract, add) {
        (true, false, 0) => Ok(0),
        (true, false, 1) => Ok(1),
        (true, false, 2) => Ok(2),
        (false, false, 0) => Ok(3),
        (false, false, 1) => Ok(4),
        (false, false, 2) => Ok(5),
        (false, true, 0) => Ok(6),
        (false, true, 1) => Ok(7),
        (false, true, 2) => Ok(8),
        (true, true, 1) => Ok(9),
        (true, true, 2) => Ok(16),
        other => Err(format!("unrepresentable combine equation {other:?}")),
    }
}
fn color_combine(cp: u32, alpha: bool) -> Result<u32, String> {
    let shift = if alpha { 9 } else { 0 };
    let f = function(
        bit(cp, 8 + shift),
        bit(cp, 9 + shift),
        (cp >> (14 + shift)) & 3,
    )?;
    let factor = ((cp >> (10 + shift)) & 7) | if bit(cp, 13 + shift) { 0 } else { 8 };
    let local = if alpha { (cp >> 5) & 3 } else { (cp >> 4) & 1 };
    let other = (cp >> if alpha { 2 } else { 0 }) & 3;
    if local > 2 || other > 2 {
        return Err("unsupported W/zero color source".into());
    }
    Ok(f | factor << 5 | local << 9 | other << 11 | ((cp >> (16 + shift)) & 1) << 13)
}
fn texture_combine(mode: u32) -> Result<u32, String> {
    if (mode >> 14) & 7 == 4 || (mode >> 23) & 7 == 4 {
        return Err("detail texture factors are not supported".into());
    }
    let rgb = function(bit(mode, 12), bit(mode, 13), (mode >> 18) & 3)?;
    let a = function(
        bit(mode, 21),
        bit(mode, 22),
        u32::from((mode >> 27) & 3 != 0),
    )?;
    let rf = (mode >> 14) & 7 | if bit(mode, 17) { 0 } else { 8 };
    let af = (mode >> 23) & 7 | if bit(mode, 26) { 0 } else { 8 };
    Ok(rgb | rf << 5 | a << 9 | af << 14 | ((mode >> 20) & 1) << 18 | ((mode >> 29) & 1) << 19)
}
fn plain(depth: bool, color: bool) -> PipelineKey {
    PipelineKey {
        blend: None,
        depth_compare: None,
        depth_write: depth,
        write_rgb: color,
        write_alpha: color,
    }
}
impl Backend {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            gpu: Gpu::headless().map_err(|e| e.to_string())?,
            renderer: None,
            buffers: Vec::new(),
            front: 0,
            draws: 0,
            vertices: 0,
            accurate: std::env::var("RUSTYGLIDE_HARDWARE_PIXELS").is_ok_and(|v| v != "0"),
            textures: HashMap::new(),
            uploads: HashMap::new(),
            clut: [0; 33],
        })
    }
    fn buffer(&self, dest: u32) -> Result<Buffer, String> {
        let index = self
            .buffers
            .iter()
            .position(|&at| at == dest)
            .ok_or_else(|| format!("unknown color buffer {dest:#x}"))?;
        Ok(if index == self.front {
            Buffer::Front
        } else {
            Buffer::Back
        })
    }
    fn upload_pixels(
        &self,
        dest: Option<u32>,
        rect: Rect,
        words: &[u16],
    ) -> Result<Command, String> {
        let mut state = ShaderState::zeroed();
        let size = self.renderer.as_ref().ok_or("pixels before layout")?.size();
        state.screen = [size.0 as f32, size.1 as f32, 0.0, 0.0];
        state.flags[0] = if dest.is_none() { flag::LFB_DEPTH } else { 0 };
        Ok(Command::LfbWrite {
            buffer: self.buffer(dest.unwrap_or(self.buffers[0]))?,
            rect,
            rgba: if dest.is_some() {
                words.iter().flat_map(|&w| expand(w)).collect()
            } else {
                vec![0; words.len() * 4]
            },
            mask: vec![255; words.len()],
            depth: dest.is_none().then(|| words.to_vec()),
            pipeline: Some((plain(dest.is_none(), dest.is_some()), state)),
            scissor: rect,
        })
    }
    pub fn run(&mut self, frame: mirror::Frame) -> Result<(), String> {
        if frame.scanout.is_some() {
            return Err("Banshee/Voodoo3 scanout is not supported by rustyglide".into());
        }
        self.clut = frame.clut;
        let mut commands = Vec::new();
        for cmd in frame.commands {
            match cmd {
                M::Resync(snapshot) => {
                    if snapshot.layout.color.len() != 2 {
                        return Err(format!(
                            "rustyglide requires two color buffers, got {}",
                            snapshot.layout.color.len()
                        ));
                    }
                    self.renderer = Some(
                        Renderer::new(
                            &self.gpu,
                            None,
                            (snapshot.layout.width, snapshot.layout.height),
                            1,
                        )
                        .map_err(|e| e.to_string())?,
                    );
                    self.buffers = snapshot.layout.color;
                    self.front = 0;
                    // Resync replaces buffers, not the mirror's texture
                    // cache. Recreate every live texture in the new renderer,
                    // including uploads recorded before this Resync.
                    commands.clear();
                    commands.extend(self.uploads.iter().map(|(&id, levels)| {
                        Command::CreateTexture {
                            id,
                            levels: levels.clone(),
                        }
                    }));
                    let rect = Rect {
                        x: 0,
                        y: 0,
                        width: snapshot.layout.width,
                        height: snapshot.layout.height,
                    };
                    for (i, pixels) in snapshot.color.iter().enumerate() {
                        commands.push(self.upload_pixels(Some(self.buffers[i]), rect, pixels)?);
                    }
                    if let Some(aux) = snapshot.aux {
                        commands.push(self.upload_pixels(None, rect, &aux)?);
                    }
                }
                M::Texture(texture) => {
                    let levels: Vec<_> = texture
                        .levels
                        .into_iter()
                        .map(|l| {
                            (
                                l.width,
                                l.height,
                                l.argb
                                    .into_iter()
                                    .flat_map(|p| {
                                        [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]
                                    })
                                    .collect(),
                            )
                        })
                        .collect();
                    if let Some(&(w, h, _)) = levels.first() {
                        self.textures.insert(texture.id, (w, h));
                    }
                    self.uploads.insert(texture.id, levels.clone());
                    commands.push(Command::DestroyTexture(texture.id));
                    commands.push(Command::CreateTexture {
                        id: texture.id,
                        levels,
                    });
                }
                M::FreeTexture(id) => {
                    self.textures.remove(&id);
                    self.uploads.remove(&id);
                    commands.push(Command::DestroyTexture(id));
                }
                M::Pixels(p) => commands.push(self.upload_pixels(
                    p.dest,
                    Rect {
                        x: p.x,
                        y: p.y,
                        width: p.values.len() as u32,
                        height: 1,
                    },
                    &p.values,
                )?),
                M::Fill(f) => {
                    let rect = Rect {
                        x: f.rect[0],
                        y: f.rect[2],
                        width: f.rect[1] - f.rect[0],
                        height: f.rect[3] - f.rect[2],
                    };
                    if f.alpha_planes {
                        return Err("alpha-plane fastfill not implemented".into());
                    }
                    commands.push(Command::Clear {
                        buffer: self.buffer(f.dest)?,
                        rect,
                        color: rgba(f.color.unwrap_or(0)),
                        depth: f.aux.unwrap_or(0) as f32 / 65535.0,
                        write_rgb: f.color.is_some(),
                        write_alpha: false,
                        write_depth: f.aux.is_some(),
                        pixel_mode: 0,
                    });
                    if let Some(pattern) = f.pattern {
                        let words: Vec<_> = (rect.y..rect.y + rect.height)
                            .flat_map(|y| {
                                let pattern = &pattern;
                                (rect.x..rect.x + rect.width)
                                    .map(move |x| pattern[((y & 3) * 4 + (x & 3)) as usize])
                            })
                            .collect();
                        commands.push(self.upload_pixels(Some(f.dest), rect, &words)?);
                    }
                }
                M::Draw(draw) => {
                    self.draws += 1;
                    self.vertices += draw.vertices.len();
                    commands.push(self.draw(*draw)?);
                }
                other => {
                    return Err(format!(
                        "rustyglide does not support hardware command {other:?}"
                    ));
                }
            }
        }
        if let Some(front) = frame.front {
            let index = self
                .buffers
                .iter()
                .position(|&at| at == front)
                .ok_or("unknown scanout buffer")?;
            if index != self.front {
                commands.push(Command::Swap { interval: 0 });
                self.front = index;
            }
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.execute(commands);
        }
        Ok(())
    }
    fn draw(&self, draw: mirror::Draw) -> Result<Command, String> {
        let s = draw.state;
        let (cp, fb, am) = (s.fbz_color_path, s.fbz_mode, s.alpha_mode);
        validate_fog(s.fog_mode)?;
        if bit(fb, 1) && bit(s.chroma_range, 28) {
            return Err("chroma range tests are not supported".into());
        }
        if bit(fb, 2) || bit(fb, 13) || bit(fb, 18) || bit(fb, 20) || bit(fb, 21) {
            return Err(format!("unsupported pixel mode fb={fb:#x} cp={cp:#x}"));
        }
        let size = self.renderer.as_ref().ok_or("draw before layout")?.size();
        let mut state = ShaderState::zeroed();
        state.combine[0] = color_combine(cp, false)?;
        state.combine[1] = color_combine(cp, true)?;
        let local_constant = bit(cp, 4) || (cp >> 5) & 3 == 1 || bit(cp, 7);
        let other_constant = cp & 3 == 2 || (cp >> 2) & 3 == 2;
        if local_constant && other_constant && s.color0 != s.color1 {
            return Err("distinct local and other constants need a core extension".into());
        }
        state.constant = rgba(if other_constant { s.color1 } else { s.color0 });
        state.fog_color = rgba(s.fog_color);
        state.screen = [size.0 as f32, size.1 as f32, 0.0, 0.0];
        state.flags[0] = flag::EXPLICIT_FOG_DELTA
            | if self.accurate { 128 } else { 0 }
            | if bit(fb, 8) {
                if bit(fb, 11) { 1 << 8 } else { 2 << 8 }
            } else {
                0
            }
            | if bit(fb, 1) { flag::CHROMA } else { 0 }
            | if bit(cp, 7) {
                flag::ALPHA_CONTROLS_ITRGB
            } else {
                0
            };
        state.flags[1] = if bit(am, 0) {
            (am >> 1) & 7 | (am >> 24) << 8
        } else {
            CmpFnc::Always as u32
        };
        state.flags[2] = s.chroma_key & 0xffffff;
        for (word, pair) in state
            .fog_delta
            .iter_mut()
            .zip(s.fogdelta.as_chunks::<2>().0)
        {
            *word = u32::from(pair[0] as u16) | (u32::from(pair[1] as u16) << 16);
        }
        let depth = if bit(fb, 3) {
            DepthBufferMode::WBuffer
        } else {
            DepthBufferMode::ZBuffer
        };
        let fog_mode = if bit(s.fog_mode, 0) {
            match (s.fog_mode >> 3) & 3 {
                0 => FogMode::WITH_TABLE,
                1 => FogMode::WITH_ITERATED_ALPHA,
                2 => FogMode::WITH_ITERATED_Z,
                _ => return Err("W fog source not implemented".into()),
            }
        } else {
            0
        };
        state.flags[3] = fog_mode | (depth as u32) << 12;
        state.bias[2] = if bit(fb, 16) {
            s.za_color as u16 as i16 as f32
        } else {
            0.0
        };
        for (i, b) in s.fogblend.as_chunks::<4>().0.iter().enumerate() {
            state.fog_table[i] = u32::from_le_bytes(*b);
        }
        state.blend = if bit(am, 4) {
            [
                (am >> 8) & 15,
                (am >> 12) & 15,
                (am >> 16) & 15,
                (am >> 20) & 15,
            ]
        } else {
            [4, 0, 4, 0]
        };
        let mut textures = [None, None];
        for (i, t) in s.tmu.iter().enumerate() {
            let Some(t) = t else {
                state.combine[2 + i] = Combine::new(
                    CombineFunction::Zero,
                    CombineFactor::Zero,
                    CombineLocal::Iterated,
                    CombineOther::Iterated,
                    false,
                )
                .pack();
                continue;
            };
            state.combine[2 + i] = texture_combine(t.mode)?;
            state.flags[0] |= 1 << i;
            let (w, h) = *self.textures.get(&t.texture).ok_or("texture missing")?;
            let scale = texture_scale((w, h), t.first_level);
            state.tex_scale[i * 2..i * 2 + 2].copy_from_slice(&scale);
            state.bias[i] = t.lodbias as f32 / 256.0;
            state.mipmap[i] =
                3 | (t.first_level as u32 & 15) << 4 | ((t.lodmax as u32 >> 8) & 15) << 8;
            textures[i] = Some(TextureBinding {
                texture: t.texture,
                sampler: SamplerKey {
                    min: if bit(t.mode, 1) {
                        FilterMode::Bilinear
                    } else {
                        FilterMode::PointSampled
                    },
                    mag: if bit(t.mode, 2) {
                        FilterMode::Bilinear
                    } else {
                        FilterMode::PointSampled
                    },
                    mipmap: MipMapMode::Nearest,
                    lod_blend: false,
                    clamp_s: if bit(t.mode, 6) {
                        ClampMode::Clamp
                    } else {
                        ClampMode::Wrap
                    },
                    clamp_t: if bit(t.mode, 7) {
                        ClampMode::Clamp
                    } else {
                        ClampMode::Wrap
                    },
                },
            });
        }
        let scissor = clip_rect(s.clip, size);
        Ok(Command::Draw(DrawBatch {
            buffer: self.buffer(s.dest)?,
            state,
            textures,
            scissor,
            pipeline: PipelineKey {
                blend: if bit(am, 4) && !self.accurate {
                    Some(Blend {
                        rgb_src: BlendFactor::try_from(state.blend[0])
                            .map_err(|e| e.to_string())?,
                        rgb_dst: BlendFactor::try_from(state.blend[1])
                            .map_err(|e| e.to_string())?,
                        alpha_src: BlendFactor::try_from(state.blend[2])
                            .map_err(|e| e.to_string())?,
                        alpha_dst: BlendFactor::try_from(state.blend[3])
                            .map_err(|e| e.to_string())?,
                    })
                } else {
                    None
                },
                depth_compare: bit(fb, 4).then(|| CmpFnc::try_from((fb >> 5) & 7).unwrap()),
                depth_write: bit(fb, 4) && bit(fb, 10),
                write_rgb: bit(fb, 9),
                write_alpha: false,
            },
            vertices: draw
                .vertices
                .into_iter()
                .map(|v| DrawVertex {
                    pos: v.pos,
                    color: v.color,
                    ooz: v.zw[0],
                    oow: v.zw[1],
                    tex0: v.tex[0],
                    tex1: v.tex[1],
                })
                .collect(),
        }))
    }
    /// The scanout through the card's DAC gamma table, for the normal
    /// window compositor, screenshots and recordings. Guest reads continue
    /// to use the card's memory, without this presentation correction.
    pub fn presented_picture(&self) -> Option<crate::video::Frame> {
        let ((width, height), mut rgba) = self.picture()?;
        apply_clut(&mut rgba, &self.clut);
        let mut frame = crate::video::Frame::new(width, height);
        frame.rgba = rgba;
        Some(frame)
    }

    pub fn picture(&self) -> Option<((u32, u32), Vec<u8>)> {
        self.renderer
            .as_ref()
            .map(|r| (r.size(), r.read_color(Buffer::Front)))
    }
}

fn validate_fog(mode: u32) -> Result<(), String> {
    if bit(mode, 0) && mode & 0x66 != 0 {
        return Err(format!("unsupported fog equation or dithering: {mode:#x}"));
    }
    Ok(())
}

fn clip_rect(clip: Option<[u32; 4]>, size: (u32, u32)) -> Rect {
    let [left, right, top, bottom] = clip.unwrap_or([0, size.0, 0, size.1]);
    let (x, y) = (left.min(size.0), top.min(size.1));
    Rect {
        x,
        y,
        width: right.min(size.0).saturating_sub(x),
        height: bottom.min(size.1).saturating_sub(y),
    }
}

fn apply_clut(rgba: &mut [u8], clut: &[u32; 33]) {
    let table = super::gamma_table(clut);
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = table[pixel[channel] as usize][channel];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resync_keeps_resident_and_preceding_texture_uploads() {
        fn frame(commands: Vec<M>) -> mirror::Frame {
            mirror::Frame {
                commands,
                front: Some(0),
                output: true,
                width: 16,
                height: 8,
                clut: [0; 33],
                scanout: None,
            }
        }
        fn resync() -> M {
            M::Resync(Box::new(mirror::Snapshot {
                layout: mirror::Layout {
                    width: 16,
                    height: 8,
                    color: vec![0, 128],
                    aux: None,
                },
                color: vec![vec![0; 128]; 2],
                aux: None,
            }))
        }
        fn texture(id: u32, argb: u32) -> M {
            M::Texture(Box::new(mirror::Texture {
                id,
                levels: vec![mirror::Level {
                    width: 1,
                    height: 1,
                    argb: vec![argb],
                }],
            }))
        }
        fn triangle(id: u32, x: f32) -> M {
            let state = mirror::DrawState {
                dest: 0,
                fbz_color_path: 1 | (1 << 2) | (1 << 10) | (1 << 13),
                fbz_mode: 1 << 9,
                alpha_mode: 0,
                fog_mode: 0,
                za_color: 0,
                chroma_key: 0,
                chroma_range: 0,
                color0: 0,
                color1: 0,
                fog_color: 0,
                stipple: 0,
                yorigin: 0,
                clip: None,
                aux: false,
                fogblend: [0; 64],
                fogdelta: [0; 64],
                send_config: None,
                tmu: [
                    Some(mirror::TexUnit {
                        texture: id,
                        mode: (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27),
                        unfiltered: false,
                        width: 1,
                        height: 1,
                        first_level: 0,
                        lodmin: 0,
                        lodmax: 0,
                        lodbias: 0,
                        lodmask: 1,
                        bilinear_mask: 255,
                        detailmax: 0,
                        detailbias: 0,
                        detailscale: 0,
                    }),
                    None,
                ],
            };
            M::Draw(Box::new(mirror::Draw {
                state,
                vertices: [[x, 0.0], [x + 8.0, 0.0], [x, 8.0]]
                    .map(|pos| mirror::Vertex {
                        pos,
                        color: [255.0; 4],
                        zw: [0.0, 1.0],
                        tex: [[0.0, 0.0, 1.0]; 2],
                        ..Default::default()
                    })
                    .to_vec(),
            }))
        }
        let mut backend = Backend::new().expect("GPU required for backend regression");
        backend
            .run(frame(vec![resync(), texture(7, 0xffff0000)]))
            .unwrap();
        backend
            .run(frame(vec![
                texture(8, 0xff00ff00),
                resync(),
                triangle(7, 0.0),
                triangle(8, 8.0),
            ]))
            .unwrap();
        let (_, pixels) = backend.picture().unwrap();
        assert_eq!(&pixels[(16 + 1) * 4..(16 + 1) * 4 + 3], &[255, 0, 0]);
        assert_eq!(&pixels[(16 + 9) * 4..(16 + 9) * 4 + 3], &[0, 255, 0]);
    }

    #[test]
    fn inverted_and_oversized_guest_clips_are_empty_or_bounded() {
        let inverted = clip_rect(Some([30, 10, 20, 5]), (32, 24));
        assert_eq!((inverted.width, inverted.height), (0, 0));
        let outside = clip_rect(Some([100, 120, 80, 90]), (32, 24));
        assert_eq!(
            (outside.x, outside.y, outside.width, outside.height),
            (32, 24, 0, 0)
        );
        let extended = clip_rect(Some([10, 200, 4, 200]), (32, 24));
        assert_eq!(
            (extended.x, extended.y, extended.width, extended.height),
            (10, 4, 22, 20)
        );
    }

    #[test]
    fn unsupported_register_equations_fail_before_rendering() {
        for bit in [1, 2, 5, 6] {
            assert!(validate_fog(1 | (1 << bit)).is_err());
        }
        assert!(validate_fog(1).is_ok());
        assert!(validate_fog(1 | (1 << 7)).is_ok());
        assert!(validate_fog(0).is_ok());
        assert!(texture_combine(4 << 14).is_err());
        assert!(texture_combine(4 << 23).is_err());
    }

    #[test]
    fn presentation_uses_independent_dac_channels_and_preserves_alpha() {
        let clut = [0x204080; 33];
        let mut pixels = [255, 128, 0, 173];
        apply_clut(&mut pixels, &clut);
        assert_eq!(pixels, [32, 64, 128, 173]);
    }

    #[test]
    fn mip_level_two_still_uses_level_zero_texel_coordinates() {
        // A 256x128 texture starts at level 2, uploaded as 64x32.
        // The card's coordinates continue to count level-zero texels.
        let scale = texture_scale((64, 32), 2);
        for (s, t, expected) in [(64.0, 32.0, 0.25), (128.0, 64.0, 0.5), (256.0, 128.0, 1.0)] {
            assert_eq!([s * scale[0], t * scale[1]], [expected; 2]);
        }
    }
}
