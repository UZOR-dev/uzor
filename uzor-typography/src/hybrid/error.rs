//! What can go wrong while a hybrid layout project is read, changed, painted
//! or exported.

use std::fmt;

/// A failure of one hybrid layout operation.
#[derive(Debug)]
pub enum Error {
    /// The project is not one this version understands: unreadable JSON, an
    /// unknown field, or a name that is not in the project.
    Project(String),
    /// An asset's file is missing, unreadable, or not an 8-bit PNG.
    Asset { id: String, problem: String },
    /// An asset's bytes do not hash to the checksum recorded for it.
    Checksum { id: String, expected: String, found: String },
    /// The policy of an original does not allow what was about to be done to it.
    Policy { id: String, refused: String },
    /// A vector shape's path data could not be read.
    Path(String),
    /// Reading or writing a file.
    Io(std::io::Error),
    /// Rendering a sheet or writing the PDF.
    Export(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(why) => write!(f, "project: {why}"),
            Self::Asset { id, problem } => write!(f, "asset {id}: {problem}"),
            Self::Checksum { id, expected, found } => {
                write!(f, "asset {id}: the file hashes to {found}, the project records {expected}")
            }
            Self::Policy { id, refused } => write!(f, "asset {id}: its policy does not allow {refused}"),
            Self::Path(why) => write!(f, "path: {why}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Export(why) => write!(f, "export: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
