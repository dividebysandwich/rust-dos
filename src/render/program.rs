//! Compiling and linking the 3D cards' shaders on the host's OpenGL,
//! in the dialect of GLSL the context takes. The 3dfx cards and the
//! ToadForce make their programs here; what each program draws is the
//! card's.

use crate::video::shader::Glsl;
use glow::HasContext;

/// A program's uniform locations, found once it is linked.
pub(crate) trait Locations {
    fn resolve(gl: &glow::Context, program: glow::Program) -> Self;
}

/// A linked program and its uniforms.
pub(crate) struct Program<U> {
    pub program: glow::Program,
    pub uniforms: U,
}

/// The first lines of a shader `compile` makes: the version's
/// (`Glsl::preamble`), and on OpenGL ES samplers of high precision. A
/// fragment shader's samplers are of low precision there by default, whose
/// values need only reach from -2 to 2, and the shaders scale what they
/// read by 255.
pub(crate) fn preamble(glsl: Glsl) -> String {
    match glsl {
        Glsl::Es300 => format!(
            "{}precision highp sampler2D;\nprecision highp samplerCube;\n",
            glsl.preamble()
        ),
        Glsl::Gl130 | Glsl::Gl150 => glsl.preamble().to_string(),
    }
}

/// `preamble` with the `#extension` lines of `extensions`, which come
/// after the version's line and before any other.
fn preamble_with(glsl: Glsl, extensions: &str) -> String {
    let preamble = preamble(glsl);
    match preamble.split_once('\n') {
        Some((version, rest)) => format!("{version}\n{extensions}{rest}"),
        None => preamble,
    }
}

/// Compile and link a program with its attributes at their locations, and
/// find its uniforms. `card` names the card in the errors ("a 3dfx
/// shader doesn't compile: ...").
pub(crate) fn compile<U: Locations>(
    gl: &glow::Context,
    glsl: Glsl,
    card: &str,
    vertex: &str,
    fragment: &str,
    attributes: &[(u32, &str)],
) -> Result<Program<U>, String> {
    compile_with(gl, glsl, ("", ""), card, vertex, fragment, attributes)
}

/// `compile` for a vertex and a fragment shader that need `extensions`,
/// `#extension` lines for each.
pub(crate) fn compile_with<U: Locations>(
    gl: &glow::Context,
    glsl: Glsl,
    extensions: (&str, &str),
    card: &str,
    vertex: &str,
    fragment: &str,
    attributes: &[(u32, &str)],
) -> Result<Program<U>, String> {
    Linking::start(gl, glsl, extensions, card, vertex, fragment, attributes)?.finish(gl)
}

/// A program given to the driver, which may still be at it: no call that
/// waits for it was made yet.
pub(crate) struct Linking {
    program: glow::Program,
    stages: Vec<glow::Shader>,
    card: String,
}

impl Linking {
    /// `compile_with` up to where the driver has all it needs.
    pub fn start(
        gl: &glow::Context,
        glsl: Glsl,
        extensions: (&str, &str),
        card: &str,
        vertex: &str,
        fragment: &str,
        attributes: &[(u32, &str)],
    ) -> Result<Self, String> {
        // SAFETY: as everywhere in the cards' renderers, `gl`'s context
        // is current on this thread (`VoodooGl`, `toadforce::gl`). The
        // objects made here are this call's own.
        unsafe {
            let program = gl.create_program()?;
            let mut stages = Vec::new();
            for (kind, extensions, source) in [
                (glow::VERTEX_SHADER, extensions.0, vertex),
                (glow::FRAGMENT_SHADER, extensions.1, fragment),
            ] {
                let stage = gl.create_shader(kind)?;
                gl.shader_source(stage, &(preamble_with(glsl, extensions) + source));
                gl.compile_shader(stage);
                gl.attach_shader(program, stage);
                stages.push(stage);
            }
            for &(index, name) in attributes {
                gl.bind_attrib_location(program, index, name);
            }
            // OpenGL ES has no glBindFragDataLocation: a shader's one
            // output is at location 0 there.
            if glsl != Glsl::Es300 {
                gl.bind_frag_data_location(program, 0, "o_color");
            }
            gl.link_program(program);
            Ok(Self {
                program,
                stages,
                card: card.to_string(),
            })
        }
    }

    /// Whether the driver has finished. Only for one that compiles on
    /// threads of its own (GL_KHR_parallel_shader_compile).
    pub fn done(&self, gl: &glow::Context) -> bool {
        // SAFETY: as in `start`.
        unsafe { gl.get_program_completion_status(self.program) }
    }

    /// The program, once the driver has it, or what is wrong with it.
    pub fn finish<U: Locations>(self, gl: &glow::Context) -> Result<Program<U>, String> {
        let Self {
            program,
            stages,
            card,
        } = self;
        // SAFETY: as in `start`.
        unsafe {
            let problem = (!gl.get_program_link_status(program)).then(|| {
                let bad = stages.iter().find(|s| !gl.get_shader_compile_status(**s));
                match bad {
                    Some(stage) => format!(
                        "a {card} shader doesn't compile: {}",
                        gl.get_shader_info_log(*stage)
                    ),
                    None => format!(
                        "a {card} shader doesn't link: {}",
                        gl.get_program_info_log(program)
                    ),
                }
            });
            for stage in stages {
                gl.detach_shader(program, stage);
                gl.delete_shader(stage);
            }
            if let Some(problem) = problem {
                gl.delete_program(program);
                return Err(problem);
            }
            Ok(Program {
                program,
                uniforms: U::resolve(gl, program),
            })
        }
    }

    /// Give up on it.
    pub fn delete(self, gl: &glow::Context) {
        // SAFETY: as in `start`.
        unsafe {
            for stage in self.stages {
                gl.delete_shader(stage);
            }
            gl.delete_program(self.program);
        }
    }
}
