//! A thread that compiles shaders beside the one that draws, for the
//! programs a 3D card's renderer can do without until they are ready. A
//! driver can take over 100 ms for one (a Mali-G52 does), which would
//! hold up a game that is running.
//!
//! The thread has an OpenGL context of its own that shares its objects
//! with the renderer's, which the frontend makes (`Shared`). Where it
//! can't make one there is no thread, and no such program.

use crate::video::shader::Glsl;
use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Makes the thread's context current on the thread that calls it and
/// gives its functions, or an error.
pub type Enter = Box<dyn FnOnce() -> Result<glow::Context, String> + Send>;

/// A context for the thread that shares its objects with the
/// renderer's.
pub struct Shared {
    pub enter: Enter,
    /// Lets go of the context on the thread, once `enter` made it
    /// current there.
    pub leave: Box<dyn FnOnce() + Send>,
    /// What the context needs to live (itself and its window), dropped
    /// on the thread that made it after the other thread has ended.
    pub keep: Box<dyn Any>,
}

type Job = Box<dyn FnOnce(&glow::Context, Glsl) + Send>;

pub struct Compiler {
    /// None once the thread is to end.
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    /// Set when the thread is to end without the jobs left.
    over: Arc<AtomicBool>,
    _keep: Box<dyn Any>,
}

impl Compiler {
    /// Start the thread, whose context `shared` is of the dialect `glsl`.
    pub fn new(shared: Shared, glsl: Glsl) -> Result<Self, String> {
        let (jobs, work): (Sender<Job>, Receiver<Job>) = channel();
        let (ready, made) = channel();
        let over = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&over);
        let Shared { enter, leave, keep } = shared;
        let thread = std::thread::Builder::new()
            .name("shaders".into())
            .spawn(move || {
                let gl = match enter() {
                    Ok(gl) => gl,
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                for job in work {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    job(&gl, glsl);
                }
                leave();
            })
            .map_err(|e| e.to_string())?;
        // The context is current there before anyone uses `keep`'s.
        let entered = made.recv().unwrap_or_else(|e| Err(e.to_string()));
        let compiler = Self {
            jobs: Some(jobs),
            thread: Some(thread),
            over,
            _keep: keep,
        };
        entered.map(|()| compiler)
    }

    /// Have the thread do `job` with its context, after those before it.
    /// What it made is the renderer's to use once the job has called
    /// glFinish and said so.
    pub fn run(&self, job: impl FnOnce(&glow::Context, Glsl) + Send + 'static) {
        if let Some(jobs) = &self.jobs {
            // A thread that ended has dropped the job, and with it the way
            // it would answer.
            let _ = jobs.send(Box::new(job));
        }
    }
}

/// The thread ends after the job it is at, before its context goes.
impl Drop for Compiler {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
