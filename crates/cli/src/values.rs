//! The commands on what was kept (SPEC-0167): `values`, and `export` in its forms.

use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use engine_api::{
    Exported, Id, KeptValues, LibraryRead, Path as Signal, Times, Value, ValuesError,
    ValuesRequest, When, utc_millis, utc_text,
};

use crate::library::shown;

/// What `values` asks for.
pub type Request = ValuesRequest<When>;

/// What `export` writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Gpx,
    Deltas,
    Vtk,
    /// One route (SPEC-0373).
    Rtz,
}

/// What `export` asks for.
#[derive(Debug, Default)]
pub struct Export {
    pub form: Form,
    pub times: Times<When>,
    pub ids: Vec<Id>,
}

/// A time, or a date with the UTC time of day that it stands for.
pub(crate) fn time(text: &str, of_day: &str) -> Option<When> {
    text.parse()
        .ok()
        .or_else(|| utc_millis(&format!("{text}{of_day}")).map(When::Utc))
}

/// Takes `--from` or `--to` with the argument after it; `None` for anything else.
fn bound<'a>(
    times: &mut Times<When>,
    name: &str,
    rest: &mut impl Iterator<Item = Option<&'a str>>,
) -> Option<()> {
    match name {
        "--from" => times.from = Some(time(rest.next()??, "T00:00:00Z")?),
        "--to" => times.to = Some(time(rest.next()??, "T23:59:59.999Z")?),
        _ => return None,
    }
    Some(())
}

/// The request of the arguments after `values`; `None` when they are not ones it takes.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let mut request = Request::default();
    let mut rest = arguments.iter().map(|argument| argument.to_str());
    while let Some(argument) = rest.next() {
        match argument? {
            name if name.starts_with('-') => bound(&mut request.times, name, &mut rest)?,
            path => request.paths.push(Signal::new(path).ok()?),
        }
    }
    Some(request)
}

/// Why the arguments after `export` are not taken.
pub enum Wrong {
    Arguments,
    Id(String),
}

/// The request of the arguments after `export`.
pub fn export(arguments: &[OsString]) -> Result<Export, Wrong> {
    let mut asked = Export::default();
    let mut rest = arguments.iter().map(|argument| argument.to_str());
    while let Some(argument) = rest.next() {
        match argument.ok_or(Wrong::Arguments)? {
            "--deltas" if asked.form == Form::Gpx => asked.form = Form::Deltas,
            "--vtk" if asked.form == Form::Gpx => asked.form = Form::Vtk,
            "--rtz" if asked.form == Form::Gpx => asked.form = Form::Rtz,
            name if name.starts_with('-') => {
                bound(&mut asked.times, name, &mut rest).ok_or(Wrong::Arguments)?;
            }
            id => asked
                .ids
                .push(Id::parse(id).ok_or_else(|| Wrong::Id(id.to_owned()))?),
        }
    }
    let ids = match asked.form {
        Form::Gpx => true,
        Form::Deltas => asked.ids.len() <= 1,
        Form::Vtk => asked.ids.len() == 1,
        Form::Rtz => asked.ids.len() == 1 && asked.times == Times::default(),
    };
    ids.then_some(asked).ok_or(Wrong::Arguments)
}

/// Prints every value of the request, a line each.
pub fn print(data: &Path, request: &Request) -> Result<(), String> {
    let kept = engine::values(data);
    let mut request = request.clone();
    let mut out = io::stdout().lock();
    loop {
        let page = kept.values(&request).map_err(|error| error.to_string())?;
        for moment in &page.moments {
            for measured in &moment.values {
                let value = match &measured.value {
                    Value::Number(number) => number.to_string(),
                    Value::Position(position) => format!(
                        "{:.6} {:.6}",
                        position.latitude_degrees(),
                        position.longitude_degrees()
                    ),
                    Value::Code(code) => shown(code),
                    Value::Time(millis) => utc_text(*millis),
                };
                let written = writeln!(
                    out,
                    "{} {} {} {value}",
                    utc_text(moment.time),
                    measured.path.as_str(),
                    shown(measured.source.as_str()),
                );
                if let Err(error) = written {
                    return ended(&error);
                }
            }
        }
        match page.next {
            Some(next) => request.after = Some(next),
            None => return Ok(()),
        }
    }
}

/// Nobody reads the output any more, which is no failure.
fn ended(error: &io::Error) -> Result<(), String> {
    if error.kind() == ErrorKind::BrokenPipe {
        Ok(())
    } else {
        Err(format!("the output could not be written: {error}"))
    }
}

/// Writes the export to the output.
pub fn write(data: &Path, asked: &Export) -> Result<(), String> {
    let mut out = io::stdout().lock();
    let kept = engine::values(data);
    let done = match asked.form {
        Form::Gpx | Form::Rtz => {
            let library = engine::library(data).map_err(|error| error.to_string())?;
            let file = match (asked.form, asked.ids.first()) {
                (Form::Rtz, Some(id)) => library.export_rtz(id),
                _ => library.export(&asked.ids, asked.times.clone()),
            }
            .map_err(|error| error.to_string())?;
            return out
                .write_all(file.as_bytes())
                .and_then(|()| out.flush())
                .or_else(|error| ended(&error).map_err(io::Error::other))
                .map_err(|error| error.to_string());
        }
        Form::Deltas => {
            let what = match asked.ids.first() {
                Some(id) => Exported::Track(id.clone(), asked.times.clone()),
                None => Exported::Times(asked.times.clone()),
            };
            kept.export_deltas(&what, &mut out)
        }
        Form::Vtk => match asked.ids.first() {
            Some(id) => kept.export_vtk(id, asked.times.clone(), &mut out),
            None => return Err("--vtk takes the id of a track".to_owned()),
        },
    };
    match done {
        Ok(0) => Err("there is nothing to export".to_owned()),
        Ok(_) | Err(ValuesError::Output(ErrorKind::BrokenPipe)) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
