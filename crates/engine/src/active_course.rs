//! The active course of a running engine (SPEC-0143): what a client asks of it, and how it is kept in
//! the library.

use std::path::{Path, PathBuf};

use database::library::{BACKUP, FILE, Library};
use engine_api::{
    CoursePoint, CourseRefused, Id, LibraryError, LibraryRead, LoggedPoint, Route, Saved,
    SavedCourse,
};

use crate::inputs::Inputs;

/// What a client asks of the course.
#[derive(Debug)]
pub enum CourseOp {
    GoTo(CoursePoint),
    Follow(Id, bool, usize),
    /// The next point, or the one before.
    Step(bool),
    Apply,
    Stop,
}

/// The library that keeps the course, and what it holds.
#[derive(Debug)]
pub struct Keeper {
    data: PathBuf,
    /// Opened when there is one, or when there is first something to keep.
    library: Option<Library>,
    kept: Option<SavedCourse>,
    /// The last write failed; it is tried again at the next look.
    failed: bool,
    /// That it failed has been said, until it succeeds again.
    said: bool,
    /// The same of the track.
    said_of_track: bool,
    /// The same of its correction.
    said_of_retime: bool,
    /// The row of the last point that was added.
    row: Option<i64>,
}

impl Keeper {
    /// Takes up the course that was saved; says what could not be read. A data directory without a
    /// library gets none.
    pub fn open(data: &Path, inputs: &mut Inputs) -> (Self, Option<String>) {
        let mut keeper = Self {
            data: data.to_owned(),
            library: None,
            kept: None,
            failed: false,
            said: false,
            said_of_track: false,
            row: None,
            said_of_retime: false,
        };
        let mut problem = None;
        if keeper.exists() {
            match keeper
                .library()
                .and_then(|library| library.active_course().map_err(|error| error.to_string()))
            {
                Ok(course) => keeper.kept = course,
                Err(why) => problem = Some(format!("the active course: {why}")),
            }
        }
        let restored = keeper.kept.clone();
        let unread = problem.is_some();
        inputs.navigate(|navigator, _, _, _| {
            if unread {
                navigator.cannot_read();
            }
            navigator.restore(restored);
        });
        (keeper, problem)
    }

    fn exists(&self) -> bool {
        self.data.join(FILE).exists() || self.data.join(BACKUP).exists()
    }

    fn library(&mut self) -> Result<&mut Library, String> {
        let library = match self.library.take() {
            Some(library) => library,
            None => Library::open(&self.data).map_err(|error| error.to_string())?,
        };
        Ok(self.library.insert(library))
    }

    pub fn route(&mut self, id: &Id) -> Result<Saved<Route>, CourseRefused> {
        if !self.exists() {
            return Err(CourseRefused::UnknownRoute);
        }
        let library = self.library().map_err(CourseRefused::NotSaved)?;
        library.route(id).map_err(|error| match error {
            LibraryError::NotFound(_) => CourseRefused::UnknownRoute,
            other => CourseRefused::NotSaved(other.to_string()),
        })
    }

    /// Does what was asked and saves it. What cannot be saved is not done, but for a stop, which takes
    /// effect and says that it was not saved.
    pub fn act(&mut self, op: CourseOp, inputs: &mut Inputs) -> Result<(), CourseRefused> {
        let route = match &op {
            CourseOp::Follow(id, ..) => Some(self.route(id)?),
            CourseOp::Apply => {
                let followed = inputs.course().0.and_then(|course| course.route);
                let followed = followed.ok_or(CourseRefused::NotFollowing)?;
                Some(self.route(&followed.id)?)
            }
            _ => None,
        };
        let stop = matches!(op, CourseOp::Stop);
        let before = inputs.navigate(|navigator, _, _, _| navigator.clone());
        inputs.navigate(|navigator, from, alerts, at| match (op, &route) {
            (CourseOp::GoTo(to), _) => navigator.go_to(to, from, alerts, at),
            (CourseOp::Follow(_, reversed, first), Some(route)) => {
                navigator.follow(route, reversed, first, from, alerts, at)
            }
            (CourseOp::Apply, Some(route)) => navigator.apply_changes(route, from, alerts, at),
            (CourseOp::Step(forward), _) => navigator.step_point(forward, from, alerts, at),
            (CourseOp::Stop, _) => {
                navigator.stop(alerts, at);
                Ok(())
            }
            (CourseOp::Follow(..) | CourseOp::Apply, None) => Err(CourseRefused::UnknownRoute),
        })?;
        if let Err(why) = self.write(inputs.course().0) {
            // A course that will steer a pilot must always be one the skipper can end.
            if stop {
                return Err(CourseRefused::NotSaved(why));
            }
            inputs.navigate(|navigator, _, _, _| *navigator = before);
            return Err(CourseRefused::NotSaved(why));
        }
        Ok(())
    }

    fn write(&mut self, course: Option<SavedCourse>) -> Result<(), String> {
        if course == self.kept {
            return Ok(());
        }
        self.library()?
            .set_active_course(course.as_ref())
            .map_err(|error| error.to_string())?;
        self.kept = course;
        Ok(())
    }

    /// Adds where the boat is to the current track (SPEC-0166); says once that it cannot.
    pub fn log_point(&mut self, point: &LoggedPoint, new_segment: bool) -> Option<String> {
        let saved = self.library().and_then(|library| {
            library
                .log_point(point, new_segment)
                .map_err(|error| error.to_string())
        });
        self.row = saved.as_ref().ok().copied();
        match saved {
            Ok(_) => {
                self.said_of_track = false;
                None
            }
            Err(why) => (!std::mem::replace(&mut self.said_of_track, true))
                .then(|| format!("the track is not saved: {why}")),
        }
    }

    /// The row of the point that [`Keeper::log_point`] last added, if it was.
    pub fn last_row(&self) -> Option<i64> {
        self.row
    }

    /// Moves the time of the points of rows `first` to `last` by `shift` milliseconds.
    pub fn retime_points(
        &mut self,
        first: i64,
        last: i64,
        shift: i64,
    ) -> Result<(), Option<String>> {
        let moved = self.library().and_then(|library| {
            library
                .retime_points(first, last, shift)
                .map_err(|error| error.to_string())
        });
        match moved {
            Ok(()) => {
                self.said_of_retime = false;
                Ok(())
            }
            Err(why) => Err((!std::mem::replace(&mut self.said_of_retime, true))
                .then(|| format!("the track is not corrected: {why}"))),
        }
    }

    /// Saves what a tick changed, such as an advance; says once that it cannot.
    pub fn keep(&mut self, inputs: &Inputs) -> Option<String> {
        if self.failed {
            return None;
        }
        match self.write(inputs.course().0) {
            Ok(()) => {
                self.said = false;
                None
            }
            Err(why) => {
                self.failed = true;
                let said = std::mem::replace(&mut self.said, true);
                (!said).then(|| format!("the active course is not saved: {why}"))
            }
        }
    }

    /// Says to the course whether the saved route that it follows has changed.
    pub fn look(&mut self, inputs: &mut Inputs) {
        self.failed = false;
        let followed = inputs.course().0.and_then(|course| course.route);
        let Some(followed) = followed else {
            return;
        };
        let revision = match self.route(&followed.id) {
            Ok(route) => Some(route.revision),
            Err(CourseRefused::UnknownRoute) => None,
            // Cannot tell: what was last known stays.
            Err(_) => return,
        };
        inputs.navigate(|navigator, _, _, _| navigator.saved_revision(&followed.id, revision));
    }
}

#[cfg(test)]
mod tests;
