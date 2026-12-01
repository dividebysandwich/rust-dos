//! The built-in Windows' printer: the pages its programs draw with GDI
//! (win32/gdi32/print.rs) go to the `[printer]` output as the Epson
//! printer's do, a job a document. Windows has no printer driver here
//! to make a printer's bytes, so `output=file` makes PDF documents of
//! these jobs.

use super::output::{Event, Output};
use super::page::Picture;
use super::{PrinterOutput, PrinterSettings};

/// Where the built-in Windows' pages go.
pub struct Spool {
    output: Output,
    /// A job is printing: its document's name.
    job: Option<String>,
    pub pages: u64,
    pub jobs: u64,
    notices: Vec<String>,
    log: Vec<String>,
}

impl Spool {
    pub fn new(settings: &PrinterSettings) -> Self {
        let mut settings = settings.clone();
        if settings.output == PrinterOutput::File {
            settings.output = PrinterOutput::Pdf;
        }
        Self {
            output: Output::new(&settings),
            job: None,
            pages: 0,
            jobs: 0,
            notices: Vec::new(),
            log: Vec::new(),
        }
    }

    /// A page of the document `name`, which starts a job if none is
    /// printing. The page of another document than the job's ends that
    /// job first: one left printing when a saved state was loaded, or
    /// one another DC was printing.
    pub fn page(&mut self, name: &str, picture: Picture) {
        if self.job.as_deref().is_some_and(|job| job != name) {
            self.end_job();
        }
        if self.job.is_none() {
            self.jobs += 1;
            self.log
                .push(format!("[PRINTER] Windows prints \"{}\"", name));
            self.job = Some(name.to_string());
        }
        self.pages += 1;
        self.output.picture(picture);
    }

    /// The job ends: its document is finished.
    pub fn end_job(&mut self) {
        if self.job.take().is_some() {
            self.output.end_job();
        }
    }

    /// Hear what became of the pages.
    pub fn poll(&mut self) {
        let events = self.output.events();
        self.take_events(events);
    }

    fn take_events(&mut self, events: Vec<Event>) {
        for event in events {
            let line = match event {
                Event::Saved(path) => format!("Printed to {}", path.display()),
                Event::Printed(message) => message,
                Event::Error(e) => format!("Printing failed: {}", e),
            };
            self.log.push(format!("[PRINTER] {}", line));
            self.notices.push(line);
        }
    }

    /// Wait until what was printed so far is written.
    pub fn sync(&mut self) {
        self.output.sync();
        self.poll();
    }

    /// The machine goes away: the job is finished and written. Returns
    /// what to tell the user.
    pub fn finish(&mut self) -> Vec<String> {
        self.end_job();
        let events = self.output.close();
        self.take_events(events);
        self.take_notices()
    }

    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_file_makes_a_pdf_of_a_job() {
        let dir = crate::test_dir::path("printer-spool");
        let _ = std::fs::remove_dir_all(&dir);
        let settings = PrinterSettings {
            output: PrinterOutput::File,
            dpi: 10,
            docpath: dir.clone(),
            ..Default::default()
        };
        let mut spool = Spool::new(&settings);
        let white = Picture {
            width: 85,
            height: 110,
            dpi: 10,
            gray: true,
            pixels: vec![255; 85 * 110],
        };
        spool.page("Test", white.clone());
        spool.page("Test", white);
        spool.end_job();
        spool.sync();
        assert_eq!((spool.jobs, spool.pages), (1, 2));
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1, "{:?}", files);
        assert!(files[0].extension().is_some_and(|e| e == "pdf"));
        let text = String::from_utf8_lossy(&std::fs::read(&files[0]).unwrap()).to_string();
        assert!(text.contains("/Count 2"));
        assert_eq!(
            spool.take_notices(),
            vec![format!("Printed to {}", files[0].display())]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
