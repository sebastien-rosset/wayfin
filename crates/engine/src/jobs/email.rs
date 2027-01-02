//! A forecast asked of Saildocs by email (SPEC-0287): the request is sent through the mail
//! account, its reply looked for and imported. Without an account the client sends and answers.

use std::path::Path;

use engine_api::{
    EmailForecast, EmailRequest, ForecastChange, ForecastError, Imported, JobError, JobId,
    JobRequest, MailProgress, MailRead,
};
use serde_json::{Value, json};

use super::{MODELS, Outcome, Queue, end, failed, model_name, read_request};
use crate::mailbox::{Mail, Mark, Session, Wanted, mailbox_of};
use database::jobs as store;

#[cfg(test)]
mod tests;

/// The subject of a request; Saildocs reads only its text.
const SUBJECT: &str = "forecast request";

pub(super) fn has_account(data: &Path) -> bool {
    // A damaged account lets the job run, to say what is wrong with it.
    !matches!(Mail::new(data).account(), Ok(None))
}

/// Held while a job sends or looks, so that one job is never run twice at once. `None` when
/// another has it.
pub(super) fn alone(data: &Path, id: i64) -> std::io::Result<Option<std::fs::File>> {
    let file = std::fs::File::create(data.join(format!("email-{id}.lock")))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// The email a job sends.
pub(super) fn request(wanted: &EmailForecast) -> Result<EmailRequest, ForecastError> {
    crate::forecast::email_request(&wanted.download, wanted.spacing)
}

/// What is remembered of a request that was sent.
struct Sent {
    at: i64,
    mark: Option<Mark>,
    /// The mailbox the mark is of.
    of: String,
    /// POP3 names of messages that were looked at and are not the reply.
    passed: Vec<String>,
}

impl Sent {
    fn written(&self) -> String {
        let mark = self.mark.as_ref().map(Mark::written);
        json!({ "sent_at": self.at, "mark": mark, "of": self.of, "passed": self.passed })
            .to_string()
    }

    fn read(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        Some(Self {
            at: value.get("sent_at")?.as_i64()?,
            mark: value.get("mark").and_then(Mark::read),
            of: value.get("of")?.as_str()?.to_owned(),
            passed: value
                .get("passed")?
                .as_array()?
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect(),
        })
    }
}

pub(super) fn progress(wanted: &EmailForecast, kept: Option<&str>) -> Option<MailProgress> {
    let request = request(wanted).ok()?;
    Some(match kept.and_then(Sent::read) {
        None => MailProgress::ToSend(request),
        Some(sent) => MailProgress::Awaiting {
            request,
            sent_at: sent.at,
        },
    })
}

/// Sends the request, or looks for its reply. `kept` is what is remembered of it.
pub(super) fn run(
    data: &Path,
    wanted: &EmailForecast,
    kept: &mut Option<String>,
    now: i64,
    go_on: &dyn Fn() -> bool,
) -> Outcome {
    let session = match Mail::new(data).session() {
        Ok(Some(session)) => session,
        // The account was removed since the job was claimed.
        Ok(None) => return Outcome::Stopped,
        Err(error) => return Outcome::Short(error.to_string()),
    };
    let request = match request(wanted) {
        Ok(request) => request,
        Err(error) => return Outcome::Refused(error.to_string()),
    };
    if !go_on() {
        return Outcome::Stopped;
    }
    match kept.as_deref().and_then(Sent::read) {
        None => send(&session, &request, kept, now),
        Some(sent) => look(data, &session, &request, sent, kept, now),
    }
}

/// A sign-in that is refused is not tried again by itself: that costs air time and can lock the
/// account.
fn fell_short(error: &engine_api::MailError) -> Outcome {
    use engine_api::MailError;
    match error {
        MailError::SignIn(_) | MailError::BadRequest(_) => Outcome::Refused(error.to_string()),
        _ => Outcome::Short(error.to_string()),
    }
}

fn send(session: &Session, request: &EmailRequest, kept: &mut Option<String>, now: i64) -> Outcome {
    // What is there before the request tells its reply from older ones, whatever any clock says.
    let sent = session.mark().and_then(|mark| {
        session.send(&request.to, SUBJECT, &request.body, now)?;
        Ok(Sent {
            at: now,
            mark: Some(mark),
            of: mailbox_of(&session.account),
            passed: Vec::new(),
        })
    });
    match sent {
        Ok(sent) => {
            *kept = Some(sent.written());
            Outcome::Later(session.account.check_every)
        }
        Err(error) => fell_short(&error),
    }
}

fn look(
    data: &Path,
    session: &Session,
    request: &EmailRequest,
    mut sent: Sent,
    kept: &mut Option<String>,
    now: i64,
) -> Outcome {
    let same = sent.of == mailbox_of(&session.account);
    let wanted = Wanted {
        request: &request.body,
        sent_at: sent.at,
        mark: sent.mark.as_ref().filter(|_| same),
        passed: if same { &sent.passed } else { &[] },
    };
    let found = session.collect(wanted, |reply| {
        let outcome = answer(data, &reply);
        let taken = matches!(outcome, Outcome::Complete);
        (outcome, taken)
    });
    // Given up in the end, whether the mailbox has nothing or cannot be read.
    let waited = now.saturating_sub(sent.at) >= session.account.give_up_after;
    let given_up = |why: Option<String>| {
        let hours = session.account.give_up_after / 3_600_000;
        let why = why.map_or_else(String::new, |why| format!(": {why}"));
        Outcome::Refused(format!("no reply in {hours} hours{why}"))
    };
    match found {
        Ok(looked) => {
            // A mark of another mailbox is dropped with what was passed over in it.
            if !same {
                sent.of = mailbox_of(&session.account);
                sent.mark = None;
            }
            sent.passed = looked.passed;
            *kept = Some(sent.written());
            match looked.taken {
                Some(outcome) => outcome,
                None if waited => given_up(None),
                None => Outcome::Later(session.account.check_every),
            }
        }
        Err(error) => match fell_short(&error) {
            Outcome::Short(why) if waited => given_up(Some(why)),
            outcome => outcome,
        },
    }
}

/// What a reply of Saildocs comes to: its file imported, or what it says is wrong.
fn answer(data: &Path, reply: &mail::message::Received) -> Outcome {
    let files: Vec<_> = reply
        .attachments
        .iter()
        .filter(|file| file.data.starts_with(b"GRIB"))
        .collect();
    if files.is_empty() {
        // The first lines say what Saildocs made of the request.
        let said: Vec<_> = reply
            .text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .take(3)
            .collect();
        let said: String = said.join(" ").chars().take(300).collect();
        return Outcome::Refused(format!("the reply has no forecast: {said}"));
    }
    let imported = crate::forecast::Forecasts::open(data).and_then(|mut forecasts| {
        files
            .iter()
            .try_for_each(|file| forecasts.import(&file.data).map(drop))
            .and_then(|()| forecasts.remove_outdated(crate::inputs::computer_clock()))
    });
    match imported {
        Ok(()) => Outcome::Complete,
        // The same file would be refused again.
        Err(error @ ForecastError::Refused(_)) => Outcome::Refused(error.to_string()),
        Err(error) => Outcome::Short(error.to_string()),
    }
}

impl Queue {
    /// The request of a job that is an email job.
    fn email_job(&self, id: JobId) -> Result<EmailForecast, JobError> {
        let jobs = self.store.all().map_err(failed)?;
        let job = jobs
            .iter()
            .find(|job| job.id == id.0)
            .ok_or(JobError::NotFound(id))?;
        match read_request(&job.request) {
            Some(JobRequest::Email(wanted)) => Ok(wanted),
            _ => Err(JobError::BadRequest(format!("job {id} is no email job"))),
        }
    }

    /// [`engine_api::JobChange::sent`], with the time given.
    pub(super) fn sent_at(&mut self, id: JobId, now: i64) -> Result<(), JobError> {
        self.email_job(id)?;
        let check = Mail::new(&self.data)
            .account()
            .ok()
            .flatten()
            .map_or(0, |account| account.check_every);
        self.change(id, |job| {
            job.mail = Some(
                Sent {
                    at: now,
                    mark: None,
                    of: String::new(),
                    passed: Vec::new(),
                }
                .written(),
            );
            job.not_before = Some(now.saturating_add(check));
            job.attempts = 0;
            job.problem = None;
            // One that runs goes on, and finds the request already sent.
            if job.state != store::RUNNING {
                job.state = store::WAITING;
            }
        })
    }

    /// [`engine_api::JobChange::reply`], with the time given.
    pub(super) fn answered(
        &mut self,
        id: JobId,
        file: &[u8],
        now: i64,
    ) -> Result<Imported, JobError> {
        self.email_job(id)?;
        let imported = crate::forecast::Forecasts::open(&self.data)
            .and_then(|mut forecasts| forecasts.import(file))
            .map_err(|error| match error {
                ForecastError::Refused(why) => JobError::BadRequest(why),
                other => JobError::Failed(other.to_string()),
            })?;
        self.change(id, |job| {
            // A runner that has it is told to leave it as it now is.
            job.turn += 1;
            end(job, Outcome::Complete, now);
        })?;
        Ok(imported)
    }
}

pub(super) fn written(wanted: &EmailForecast) -> Value {
    let area = wanted.download.area;
    json!({
        "kind": "email",
        "model": model_name(wanted.download.model),
        "area": [area.south, area.west, area.north, area.east],
        "wind": wanted.download.wind,
        "waves": wanted.download.waves,
        "hours": wanted.download.hours,
        "step": wanted.download.step,
        "spacing": wanted.spacing,
    })
}

pub(super) fn read(value: &Value) -> Option<JobRequest> {
    let name = value.get("model")?.as_str()?;
    let (model, _) = MODELS.iter().find(|(_, known)| *known == name)?;
    let edge = |at: usize| value.get("area")?.get(at)?.as_f64();
    let number = |key: &str| u32::try_from(value.get(key)?.as_u64()?).ok();
    Some(JobRequest::Email(EmailForecast {
        download: engine_api::Download {
            model: *model,
            area: engine_api::Area {
                south: edge(0)?,
                west: edge(1)?,
                north: edge(2)?,
                east: edge(3)?,
            },
            wind: value.get("wind")?.as_bool()?,
            waves: value.get("waves")?.as_bool()?,
            hours: number("hours")?,
            step: number("step")?,
        },
        spacing: value.get("spacing")?.as_f64()?,
    }))
}
