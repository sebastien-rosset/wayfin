//! Compression of closed recording files (SPEC-0102, ADR-0031).

use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};

use flate2::Compression;
use flate2::write::GzEncoder;

use crate::recording::redate::Stamps;
use crate::recording::writer::order;

/// What the name of a compressed file ends with.
pub const GZ: &str = ".gz";
/// What the name of a file that is being compressed ends with, after [`GZ`].
pub(crate) const PART: &str = ".part";

/// Replaces the file `name` of `folder` with `name.gz`, and says how large that is. The text goes
/// to a `.part` file, which is on the disk before it is renamed and the plain file deleted.
///
/// # Errors
///
/// When it cannot be read or written; the plain file is then kept.
pub fn compress(folder: &Path, name: &str) -> io::Result<u64> {
    let plain = folder.join(name);
    let packed = folder.join(format!("{name}{GZ}"));
    let part = folder.join(format!("{name}{GZ}{PART}"));
    let size = pack(&plain, &part).and_then(|size| {
        std::fs::rename(&part, &packed)?;
        Ok(size)
    });
    match size {
        Ok(size) => {
            sync_folder(folder);
            match std::fs::remove_file(plain) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(size),
            }
        }
        Err(error) => {
            // Nothing to add to the failure that is returned.
            let _ = std::fs::remove_file(part);
            Err(error)
        }
    }
}

/// Writes `plain` as gzip to `part` and syncs it.
fn pack(plain: &Path, part: &Path) -> io::Result<u64> {
    let mut input = File::open(plain)?;
    let mut output = GzEncoder::new(File::create(part)?, Compression::default());
    io::copy(&mut input, &mut output)?;
    output.flush()?;
    let file = output.finish()?;
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

/// Makes a rename last through a loss of power, where the system can open a folder.
pub(crate) fn sync_folder(folder: &Path) {
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

/// Removes what a kill during a compression or a correction (SPEC-0156) left in `folder`: a `.part`
/// file, and a plain file whose compressed one is there. Only files of a recording are touched.
///
/// # Errors
///
/// When the folder cannot be read or a file cannot be removed.
pub fn tidy(folder: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let part = name
            .strip_suffix(PART)
            .is_some_and(|whole| order(whole).is_some());
        let done = !name.ends_with(GZ)
            && order(&name).is_some()
            && folder.join(format!("{name}{GZ}")).is_file();
        if part || done {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// One file to compress.
#[derive(Debug)]
pub struct Job {
    /// The id of its recording.
    pub id: String,
    /// The folder of the recording.
    pub folder: PathBuf,
    /// The name of the file.
    pub name: String,
    /// To correct its times, with how far the date is ahead of the monotonic clock (SPEC-0156);
    /// else the plain file is compressed.
    pub correct: Option<(Stamps, i64)>,
}

/// What became of a job.
#[derive(Debug)]
pub struct Done {
    /// The job.
    pub job: Job,
    /// The size of the compressed file.
    pub result: io::Result<u64>,
}

/// The thread that compresses, one file at a time.
#[derive(Debug)]
pub struct Compressor {
    /// To the thread.
    pub jobs: SyncSender<Job>,
    /// From the thread.
    pub done: Receiver<Done>,
}

impl Compressor {
    /// Starts the thread. It ends after its job when this is dropped, and nothing waits for it.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start() -> io::Result<Self> {
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        let (finished, done) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("compressor".to_owned())
            .spawn(move || {
                for job in taken {
                    let result = match &job.correct {
                        Some((stamps, ahead)) => stamps.rewrite(*ahead, &job.folder, &job.name),
                        None => compress(&job.folder, &job.name),
                    };
                    if finished.send(Done { job, result }).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { jobs, done })
    }
}

#[cfg(test)]
mod tests;
