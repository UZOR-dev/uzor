//! Single-writer edit log shared by interactive and headless clients.
//! Undo publishes a fresh revision. Log replay reconstructs the checked
//! state from the initial design without trusting cached measurements.

use crate::{Assembly, CheckMode, Design, Edit, Error, MeshId, OccurrenceId, Revision};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Edit { changes: Vec<Edit> },
    Select { mesh: MeshId },
    Align { mesh: MeshId },
    Undo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub initial: Design,
    pub mode: CheckMode,
    pub commands: Vec<Command>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Proposal {
    pub mesh: MeshId,
    pub occurrence: OccurrenceId,
    pub current_mm: [f64; 2],
    pub proposed_mm: [f64; 2],
    pub residual_mm: f64,
}

impl Assembly {
    /// Hold the driver fixed. Move the driven shaft along its existing
    /// centreline to nominal spacing. Coincident centres have no unique ray.
    pub fn proposal(&self, mesh: MeshId) -> Result<Proposal, Error> {
        let (link, row) = self.mesh(mesh)?;
        let a = self.axis(link.driver)?.0.center_mm;
        let b = self.axis(link.driven)?.0.center_mm;
        if row.actual_mm == 0.0 { return Err(Error::AmbiguousAxis(link.driven)); }
        let target = std::array::from_fn(|i| {
            a[i] + ((b[i] - a[i]) / row.actual_mm) * row.required_mm
        });
        if !target.iter().all(|v| v.is_finite()) { return Err(Error::InvalidCenter(link.driven)); }
        Ok(Proposal {
            mesh, occurrence: link.driven, current_mm: b, proposed_mm: target,
            residual_mm: row.residual_mm,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Editor {
    model: Assembly,
    selected: Option<MeshId>,
    log: Journal,
    undo: Vec<Vec<Edit>>,
}

impl Editor {
    pub fn new(design: Design, mode: CheckMode) -> Result<Self, Error> {
        let model = Assembly::new(design, mode)?;
        let log = Journal { initial: model.revision().design.clone(), mode, commands: Vec::new() };
        Ok(Self { model, log, selected: None, undo: Vec::new() })
    }

    pub fn replay(log: Journal) -> Result<Self, Error> {
        let mut writer = Self::new(log.initial, log.mode)?;
        for command in log.commands {
            let base = writer.model.revision().clone();
            writer.execute(&base, command)?;
        }
        Ok(writer)
    }

    pub fn model(&self) -> &Assembly { &self.model }
    pub fn journal(&self) -> &Journal { &self.log }
    pub fn selection(&self) -> Option<MeshId> { self.selected }

    pub fn execute(&mut self, base: &Revision, command: Command) -> Result<(), Error> {
        if self.model.revision() != base { return Err(Error::StaleRevision); }
        match &command {
            Command::Select { mesh } => {
                self.model.mesh(*mesh)?;
                self.selected = Some(*mesh);
            }
            Command::Undo => {
                let inverse = self.undo.last().ok_or(Error::NothingToUndo)?;
                self.model.apply(base, inverse)?;
                self.undo.pop();
            }
            Command::Edit { changes } => self.commit(base, changes)?,
            Command::Align { mesh } => {
                let p = self.model.proposal(*mesh)?;
                self.commit(base, &[Edit::MoveAxis {
                    occurrence: p.occurrence, center_mm: p.proposed_mm,
                }])?;
                self.selected = Some(*mesh);
            }
        }
        self.log.commands.push(command);
        Ok(())
    }

    fn commit(&mut self, base: &Revision, changes: &[Edit]) -> Result<(), Error> {
        let mut inverse = Vec::with_capacity(changes.len());
        for &edit in changes {
            inverse.push(match edit {
                Edit::MoveAxis { occurrence, .. } => Edit::MoveAxis {
                    occurrence, center_mm: self.model.axis(occurrence)?.0.center_mm,
                },
                Edit::SetTeeth { part, .. } => {
                    part.check_owner(base.design.assembly)?;
                    let prev = base.design.parts.iter().find(|p| p.id == part)
                        .ok_or(Error::MissingPart(part))?;
                    Edit::SetTeeth { part, teeth: prev.teeth }
                }
            });
        }
        self.model.apply(base, changes)?;
        self.undo.push(inverse);
        Ok(())
    }
}
