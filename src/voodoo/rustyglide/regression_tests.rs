use super::*;

const SIDE: u32 = 8;

fn frame(commands: Vec<M>, front: u32) -> mirror::Frame {
    mirror::Frame {
        commands,
        front: Some(front),
        output: true,
        width: SIDE,
        height: SIDE,
        clut: [0; 33],
        scanout: None,
    }
}

fn resync(buffers: usize, aux: bool) -> M {
    M::Resync(Box::new(mirror::Snapshot {
        layout: mirror::Layout {
            width: SIDE,
            height: SIDE,
            color: (0..buffers).map(|i| i as u32 * 64).collect(),
            aux: aux.then_some(1024),
        },
        color: vec![vec![0; 64]; buffers],
        aux: aux.then(|| vec![65535; 64]),
    }))
}

fn state(dest: u32, aux: bool) -> mirror::DrawState {
    mirror::DrawState {
        dest,
        fbz_color_path: (1 << 8) | (1 << 14) | (1 << 17) | (1 << 23),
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
        aux,
        fogblend: [0; 64],
        fogdelta: [0; 64],
        send_config: None,
        tmu: [None, None],
    }
}

fn triangle(state: mirror::DrawState, rgb: [f32; 3], z: f32) -> M {
    M::Draw(Box::new(mirror::Draw {
        state,
        vertices: [[0.0, 0.0], [8.0, 0.0], [0.0, 8.0]]
            .map(|pos| mirror::Vertex {
                pos,
                color: [rgb[0], rgb[1], rgb[2], 255.0],
                zw: [z, 0.25],
                tex: [[1.0, 0.0, 0.25]; 2],
                ..Default::default()
            })
            .to_vec(),
    }))
}

fn rgb(backend: &Backend) -> [u8; 3] {
    let ((width, _), pixels) = backend.picture().unwrap();
    let offset = (width as usize + 1) * 4;
    pixels[offset..offset + 3].try_into().unwrap()
}

#[test]
fn depth_writes_without_testing_affect_the_next_depth_test() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let mut write = state(0, true);
    write.fbz_mode |= 1 << 10;
    let mut test = state(0, true);
    test.fbz_mode |= (1 << 4) | (1 << 5);
    backend
        .run(frame(
            vec![
                resync(1, true),
                triangle(write, [255.0, 0.0, 0.0], 100.0),
                triangle(test, [0.0, 255.0, 0.0], 200.0),
            ],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [255, 0, 0]);
}

#[test]
fn missing_auxiliary_storage_ignores_depth_test_and_write_flags() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let mut draw = state(0, false);
    // GREATER would reject against the renderer's initial far depth.
    draw.fbz_mode |= (1 << 4) | (4 << 5) | (1 << 10);
    backend
        .run(frame(
            vec![resync(1, false), triangle(draw, [0.0, 255.0, 0.0], 100.0)],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 255, 0]);
}

#[test]
fn three_color_buffers_keep_independent_draws_when_scanout_changes() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let colors = [[255.0, 0.0, 0.0], [0.0, 255.0, 0.0], [0.0, 0.0, 255.0]];
    let mut commands = vec![resync(3, false)];
    for (index, color) in colors.into_iter().enumerate() {
        commands.push(triangle(state(index as u32 * 64, false), color, 0.0));
    }
    backend.run(frame(commands, 128)).unwrap();
    assert_eq!(rgb(&backend), [0, 0, 255]);
    for (front, expected) in [(0, [255, 0, 0]), (64, [0, 255, 0]), (128, [0, 0, 255])] {
        backend.run(frame(vec![], front)).unwrap();
        assert_eq!(rgb(&backend), expected);
    }
}

#[test]
fn presentation_reuses_unchanged_frames_but_applies_clut_only_changes() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend
        .run(frame(
            vec![
                resync(1, false),
                triangle(state(0, false), [255.0, 0.0, 0.0], 0.0),
            ],
            0,
        ))
        .unwrap();
    let black = backend.presented_picture().unwrap().unwrap();
    assert_eq!(&black.rgba[(SIDE as usize + 1) * 4..][..3], &[0, 0, 0]);
    backend.run(frame(vec![], 0)).unwrap();
    assert!(backend.presented_picture().unwrap().is_none());
    let mut changed = frame(vec![], 0);
    changed.clut = [0x00ff_ffff; 33];
    backend.run(changed).unwrap();
    let white = backend.presented_picture().unwrap().unwrap();
    assert_eq!(
        &white.rgba[(SIDE as usize + 1) * 4..][..3],
        &[255, 255, 255]
    );
    assert!(backend.presented_picture().unwrap().is_none());
    backend.invalidate_presentation();
    let restored = backend.presented_picture().unwrap().unwrap();
    assert_eq!(restored.rgba, white.rgba);
}

fn textured_state(lod: i32) -> mirror::DrawState {
    let mut draw = state(0, false);
    draw.fbz_color_path = 1 | (1 << 2) | (1 << 10) | (1 << 13);
    draw.tmu[0] = Some(mirror::TexUnit {
        texture: 7,
        mode: (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27),
        unfiltered: false,
        width: 4,
        height: 1,
        first_level: 0,
        lodmin: lod,
        lodmax: lod,
        lodbias: 0,
        lodmask: 7,
        bilinear_mask: 255,
        detailmax: 0,
        detailbias: 0,
        detailscale: 0,
    });
    draw
}

fn texture() -> M {
    M::Texture(Box::new(mirror::Texture {
        id: 7,
        levels: vec![
            mirror::Level {
                width: 4,
                height: 1,
                argb: vec![0xffff0000, 0xff00ff00, 0xffff0000, 0xffff0000],
            },
            mirror::Level {
                width: 2,
                height: 1,
                argb: vec![0xff0000ff; 2],
            },
            mirror::Level {
                width: 1,
                height: 1,
                argb: vec![0xffffffff],
            },
        ],
    }))
}

#[test]
fn affine_texture_coordinates_do_not_divide_by_interpolated_w() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend
        .run(frame(
            vec![
                resync(1, false),
                texture(),
                triangle(textured_state(0), [255.0; 3], 0.0),
            ],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 255, 0]);
}

#[test]
fn programmed_lod_limits_select_a_level_without_texture_gradients() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend
        .run(frame(
            vec![
                resync(1, false),
                texture(),
                triangle(textured_state(256), [255.0; 3], 0.0),
            ],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 0, 255]);
}

#[test]
fn trilinear_reverses_the_combine_fraction_at_odd_absolute_levels() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let solid = |id, argb| {
        M::Texture(Box::new(mirror::Texture {
            id,
            levels: vec![
                mirror::Level {
                    width: 4,
                    height: 1,
                    argb: vec![argb; 4],
                },
                mirror::Level {
                    width: 2,
                    height: 1,
                    argb: vec![argb; 2],
                },
            ],
        }))
    };
    let mut draw = textured_state(320);
    let mut upstream = draw.tmu[0].unwrap();
    upstream.texture = 8;
    draw.tmu[1] = Some(upstream);
    // Interpolate from local red toward the upstream blue using LOD's
    // fraction. At absolute level 1.25, trilinear reverses that fraction.
    draw.tmu[0].as_mut().unwrap().mode =
        (1 << 13) | (5 << 14) | (1 << 17) | (1 << 18) | (1 << 21) | (1 << 27);
    backend
        .run(frame(
            vec![
                resync(1, false),
                solid(7, 0xffff0000),
                solid(8, 0xff0000ff),
                triangle(draw.clone(), [255.0; 3], 0.0),
            ],
            0,
        ))
        .unwrap();
    let ordinary = rgb(&backend);
    assert!(ordinary[0] > 180 && ordinary[2] < 75, "{ordinary:?}");
    draw.tmu[0].as_mut().unwrap().mode |= 1 << 30;
    backend
        .run(frame(vec![triangle(draw, [255.0; 3], 0.0)], 0))
        .unwrap();
    let reversed = rgb(&backend);
    assert!(reversed[0] < 75 && reversed[2] > 180, "{reversed:?}");
}

#[test]
fn memory_scanout_works_without_a_3d_layout_and_caches_unchanged_output() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend.set_scale(2);
    let scanout = mirror::Scanout {
        width: 1,
        height: 1,
        half: false,
        wide: false,
        desktop: mirror::Surface {
            start: 0,
            stride: 2,
            tiled: false,
            format: 1,
            clut: 0,
            bypass: true,
            buffer: None,
        },
        overlay: None,
        cursor: None,
        clut: vec![0; 512],
        held: false,
    };
    let mut recording = frame(
        vec![
            resync(0, false),
            M::Memory {
                size: 4096,
                at: 0,
                bytes: vec![0, 248],
            },
        ],
        0,
    );
    recording.front = None;
    recording.scanout = Some(Box::new(scanout.clone()));
    backend.run(recording).unwrap();
    let picture = backend.presented_picture().unwrap().unwrap();
    assert_eq!(picture.width, 2);
    assert_eq!(picture.height, 2);
    assert_eq!(picture.rgba, [255, 0, 0, 255].repeat(4));
    assert!(backend.presented_picture().unwrap().is_none());
    assert_eq!(backend.readbacks, 0);
    backend.scanout.as_mut().unwrap().held = true;
    assert!(backend.presented_picture().unwrap().is_none());
    // A held scanout restores the actual old picture even if card memory changes.
    backend.composer.write(4096, 0, &[31, 0]).unwrap();
    backend.invalidate_presentation();
    assert_eq!(
        backend.presented_picture().unwrap().unwrap().rgba,
        picture.rgba
    );
    let mut changed = frame(
        vec![M::Memory {
            size: 4096,
            at: 0,
            bytes: vec![224, 7],
        }],
        0,
    );
    changed.front = None;
    changed.scanout = Some(Box::new(scanout));
    backend.run(changed).unwrap();
    assert!(backend.presented_picture().unwrap().is_some());
}

#[test]
fn alpha_plane_write_keeps_the_interpolated_depth_comparison() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let mut draw = state(0, true);
    draw.fbz_mode |= (1 << 4) | (1 << 5) | (1 << 10) | (1 << 18);
    let M::Resync(mut snapshot) = resync(1, true) else {
        unreachable!()
    };
    snapshot.aux = Some(vec![128; 64]);
    backend
        .run(frame(
            vec![
                M::Resync(snapshot),
                triangle(draw, [0.0, 255.0, 0.0], 100.0),
            ],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 255, 0]);
}

#[test]
fn never_depth_comparison_rejects_even_without_auxiliary_storage() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let mut draw = state(0, false);
    draw.fbz_mode |= 1 << 4;
    backend
        .run(frame(
            vec![resync(1, false), triangle(draw, [0.0, 255.0, 0.0], 100.0)],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 0, 0]);
}

#[test]
fn unsupported_drawing_can_recover_from_a_fresh_snapshot() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    let mut unsupported = state(0, false);
    unsupported.fbz_mode |= 1 << 2;
    assert!(
        backend
            .run(frame(
                vec![
                    resync(1, false),
                    triangle(unsupported, [255.0, 0.0, 0.0], 0.0)
                ],
                0
            ))
            .is_err()
    );
    backend.invalidate();
    backend
        .run(frame(
            vec![
                resync(1, false),
                triangle(state(0, false), [0.0, 255.0, 0.0], 0.0),
            ],
            0,
        ))
        .unwrap();
    assert_eq!(rgb(&backend), [0, 255, 0]);
}

#[test]
fn tmu_configuration_output_triggers_fallback() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend
        .run(frame(vec![resync(1, false), texture()], 0))
        .unwrap();
    let mut config = textured_state(0);
    config.send_config = Some(0xff123456);
    let M::Draw(draw) = triangle(config, [255.0; 3], 0.0) else {
        unreachable!()
    };
    assert!(
        backend
            .draw(*draw)
            .unwrap_err()
            .contains("TMU configuration")
    );
}

#[test]
fn destination_dither_blending_works_without_global_hardware_pixel_mode() {
    let mut backend = Backend::new().expect("GPU required for backend regression");
    backend.accurate = false;
    let M::Resync(mut snapshot) = resync(1, false) else {
        unreachable!()
    };
    snapshot.color[0].fill(0x8410);
    let mut draw = state(0, false);
    draw.fbz_mode |= (1 << 19) | (1 << 8);
    draw.alpha_mode = (1 << 4) | (4 << 12);
    backend
        .run(frame(
            vec![M::Resync(snapshot), triangle(draw, [0.0; 3], 0.0)],
            0,
        ))
        .unwrap();
    let (_, pixels) = backend.picture().unwrap();
    assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[..3] == [132, 130, 132]));
}
