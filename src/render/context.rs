//! Which OpenGL the program's window asks the host for (`gl_api`), in
//! what order, and what it got. The window draws its picture, its
//! shaders and the 3D cards with OpenGL 3: a desktop context of 3.0 or
//! later, or an OpenGL ES 3.0 context, which the GPU drivers of ARM
//! handhelds are built for (#3032). It needs no GPU to decide, so it
//! lives apart from `display::gl`, which asks SDL for each context.

/// The OpenGL the window tries first (`gl_api`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GlApi {
    /// Desktop OpenGL, then OpenGL ES where the host has no desktop
    /// OpenGL 3.
    #[default]
    Auto,
    /// Desktop OpenGL only.
    Desktop,
    /// OpenGL ES first, then desktop OpenGL: for a device whose desktop
    /// OpenGL is slow or broken.
    Es,
}

impl GlApi {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Desktop, Self::Es];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "desktop" => Some(Self::Desktop),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Desktop => "desktop",
            Self::Es => "es",
        }
    }

    /// The contexts the window asks SDL for, in turn, until one is
    /// made.
    pub fn attempts(self) -> &'static [GlContext] {
        use GlContext::{Compatibility30, Core32, Es30};
        match self {
            Self::Auto => &[Core32, Compatibility30, Es30],
            Self::Desktop => &[Core32, Compatibility30],
            Self::Es => &[Es30, Core32, Compatibility30],
        }
    }
}

/// A context the window asks SDL for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlContext {
    /// OpenGL 3.2 or later with the core profile, the one macOS has.
    Core32,
    /// OpenGL 3.0 or later with the older functions.
    Compatibility30,
    /// OpenGL ES 3.0 or later.
    Es30,
}

impl GlContext {
    /// The version asked for.
    pub fn version(self) -> (u32, u32) {
        match self {
            Self::Core32 => (3, 2),
            Self::Compatibility30 | Self::Es30 => (3, 0),
        }
    }

    /// Whether it is OpenGL ES.
    pub fn is_es(self) -> bool {
        self == Self::Es30
    }

    /// The API, as `/api/status` says it: `desktop` or `es`.
    pub fn api(self) -> &'static str {
        if self.is_es() { "es" } else { "desktop" }
    }

    /// The profile, as `/api/status` says it.
    pub fn profile(self) -> &'static str {
        match self {
            Self::Core32 => "core",
            Self::Compatibility30 => "compatibility",
            Self::Es30 => "es",
        }
    }

    /// What was asked for, for the log: "OpenGL 3.2 core".
    pub fn describe(self) -> String {
        let (major, minor) = self.version();
        match self {
            Self::Es30 => format!("OpenGL ES {major}.{minor}"),
            _ => format!("OpenGL {major}.{minor} {}", self.profile()),
        }
    }
}

/// The OpenGL the window got: the context asked for, and the version the
/// driver gave, which can be later than the one asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowGl {
    pub context: GlContext,
    pub major: u32,
    pub minor: u32,
}

impl WindowGl {
    /// The API and version, for the log: "OpenGL ES 3.0" or "OpenGL 4.6
    /// core".
    pub fn describe(self) -> String {
        match self.context {
            GlContext::Es30 => format!("OpenGL ES {}.{}", self.major, self.minor),
            context => format!("OpenGL {}.{} {}", self.major, self.minor, context.profile()),
        }
    }

    /// For `/api/status`'s `display_gl`.
    pub fn json(self) -> serde_json::Value {
        serde_json::json!({
            "api": self.context.api(),
            "profile": self.context.profile(),
            "version": format!("{}.{}", self.major, self.minor),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gl_api_reads_and_writes_its_values() {
        for api in GlApi::ALL {
            assert_eq!(GlApi::parse(api.name()), Some(api));
            assert_eq!(
                GlApi::parse(&format!(" {} ", api.name().to_uppercase())),
                Some(api)
            );
        }
        assert_eq!(GlApi::default(), GlApi::Auto);
        assert_eq!(GlApi::parse("gles"), None);
        assert_eq!(GlApi::parse(""), None);
    }

    #[test]
    fn each_gl_api_asks_for_its_contexts_in_order() {
        use GlContext::{Compatibility30, Core32, Es30};
        // `auto` tries ES only where the host has no desktop OpenGL 3.
        assert_eq!(GlApi::Auto.attempts(), [Core32, Compatibility30, Es30]);
        assert_eq!(GlApi::Desktop.attempts(), [Core32, Compatibility30]);
        assert_eq!(GlApi::Es.attempts(), [Es30, Core32, Compatibility30]);
        for api in GlApi::ALL {
            assert_eq!(
                api.attempts().iter().filter(|c| c.is_es()).count(),
                (api != GlApi::Desktop) as usize
            );
        }
    }

    #[test]
    fn the_window_says_which_opengl_it_got() {
        let es = WindowGl {
            context: GlContext::Es30,
            major: 3,
            minor: 1,
        };
        assert_eq!(es.describe(), "OpenGL ES 3.1");
        assert_eq!(
            es.json(),
            serde_json::json!({"api": "es", "profile": "es", "version": "3.1"})
        );
        let core = WindowGl {
            context: GlContext::Core32,
            major: 4,
            minor: 6,
        };
        assert_eq!(core.describe(), "OpenGL 4.6 core");
        assert_eq!(core.json()["api"], "desktop");
        assert_eq!(
            GlContext::Compatibility30.describe(),
            "OpenGL 3.0 compatibility"
        );
        assert_eq!(GlContext::Es30.describe(), "OpenGL ES 3.0");
    }
}
